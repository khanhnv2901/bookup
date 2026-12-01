#!/usr/bin/env python3
"""Dựng gói thành phần cho BookUp (docs/DISTRIBUTION.md §4.4).

  build_pack.py voice --platform windows-x86_64 --out dist
  build_pack.py ocr --out dist

Mỗi lệnh ghi `<out>/<tên>.tar.zst` và `<out>/<tên>.json` ({size, sha256}).
Chỉ dùng thư viện chuẩn + `zstandard` (pip install zstandard).
"""
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request
import urllib.error
import socket

VIENEU_VERSION = "3.8.5"
KOKORO_ONNX_VERSION = "0.6.1"  # docs/TTS-Kokoro.md §4: cùng Python với vieneu
# Bản tối thiểu của phụ thuộc gián tiếp (lỗ hổng đã công bố, pip-audit); khớp SECURITY_FLOORS trong tts/vieneu.rs.
SECURITY_FLOORS = ["pillow>=13.0.0; python_version >= '3.11'", "filelock>=4.2.1; python_version >= '3.11'"]
KOKORO_BASE = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/"
KOKORO_FILES = {  # sha256 ghim sẵn (kiểm 2026-11-29)
    "kokoro-v1.0.fp16.onnx": "f3a290d384fbb27966d462905c71a46cef9e5fd00516b40df32a0b4afe77ac96",
    "voices-v1.0.bin": "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
}
PBS_REPO = "astral-sh/python-build-standalone"
TRIPLES = {
    "windows-x86_64": "x86_64-pc-windows-msvc",
    "macos-aarch64": "aarch64-apple-darwin",
    "macos-x86_64": "x86_64-apple-darwin",
    "linux-x86_64": "x86_64-unknown-linux-gnu",
}
PLATFORM_PINS = {"macos-x86_64": ["numba==0.62.1", "llvmlite==0.45.1"]}
OCR_BASE = "https://ocrs-models.s3-accelerate.amazonaws.com/"
OCR_MODELS = ["text-detection", "text-recognition"]

# Tesseract chạy-ngay (docs/DISTRIBUTION.md §4.5). Windows: bung bộ cài UB-Mannheim (NSIS) bằng 7-Zip; Linux: apt + patchelf.
TESS_WIN_VERSION = "5.4.0.20240606"
TESS_WIN_URL = f"https://github.com/UB-Mannheim/tesseract/releases/download/v{TESS_WIN_VERSION}/tesseract-ocr-w64-setup-{TESS_WIN_VERSION}.exe"
TESS_WIN_SHA256 = "c885fff6998e0608ba4bb8ab51436e1c6775c2bafc2559a19b423e18678b60c9"
# tessdata_fast ghim theo commit (kiểm 2026-11-30), mỗi file một sha256.
TESSDATA_COMMIT = "87416418657359cb625c412a48b6e1d6d41c29bd"
TESSDATA_BASE = f"https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/{TESSDATA_COMMIT}/"
TESSDATA = {
    "eng": "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
    "vie": "79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1",
    "chi_sim": "a5fcb6f0db1e1d6d8522f39db4e848f05984669172e584e8d76b6b3141e1f730",
    "chi_tra": "529c5b5797d64b126065cd55f2bb4c7fd7b15790798091b1ff259941a829330b",
    "jpn": "1f5de9236d2e85f5fdf4b3c500f2d4926f8d9449f28f5394472d9e8d83b91b4d",
    "kor": "6b85e11d9bbf07863b97b3523b1b112844c43e713df8b66418a081fd1060b3b2",
    "fra": "ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca",
    "deu": "19d219bbb6672c869d20a9636c6816a81eb9a71796cb93ebe0cb1530e2cdb22d",
    "spa": "6f2e04d02774a18f01bed44b1111f2cd7f3ba7ac9dc4373cd3f898a40ea6b464",
    "rus": "e16e5e036cce1d9ec2b00063cf8b54472625b9e14d893a169e2b0dedeb4df225",
    "ita": "b8f89e1e785118dac4d51ae042c029a64edb5c3ee42ef73027a6d412748d8827",
    "por": "c4932b937207a9514b7514d518b931a99938c02a28a5a5a553f8599ed58b7deb",
    "ara": "e3206d3dc87fd50c24a0fb9f01838615911d25168f4e64415244b67d2bb3e729",
    "hin": "4c73ffc59d497c186b19d1e90f5d721d678ea6b2e277b719bee4e2af12271825",
    "tha": "294227cc2d1292b0acb28d61d4115c88252b96d466ca90b417cf4cf0c67bf07c",
    "ukr": "d59e53e2bded32f4445f124b4b00240fcac7e8044c003ab822ccb94f0b3db59b",
}


def http(url, dest=None, token=None):
    req = urllib.request.Request(url, headers={"User-Agent": "bookup-ci"})
    if token and "api.github.com" in url:
        req.add_header("Authorization", f"Bearer {token}")
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=120) as r:
                if dest:
                    with open(dest, "wb") as f:
                        shutil.copyfileobj(r, f)
                    return None
                return r.read()
        except (urllib.error.URLError, TimeoutError, ConnectionError):
            if attempt == 3:
                raise
            time.sleep(2 ** attempt)


def sha256_file(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def write_tar_zst(src_dir, out_base):
    import zstandard
    tar_path = out_base + ".tar"
    with tarfile.open(tar_path, "w") as t:
        for name in sorted(os.listdir(src_dir)):
            t.add(os.path.join(src_dir, name), arcname=name)
    with open(tar_path, "rb") as fi, open(out_base + ".tar.zst", "wb") as fo:
        zstandard.ZstdCompressor(level=19, threads=-1).copy_stream(fi, fo)
    os.remove(tar_path)
    p = out_base + ".tar.zst"
    meta = {"size": os.path.getsize(p), "sha256": sha256_file(p)}
    with open(out_base + ".json", "w") as f:
        json.dump(meta, f)
    print(f"{p}: {meta['size'] / 1e6:.1f} MB sha256={meta['sha256']}")


def find_pbs_asset(triple, token):
    rel = json.loads(http(f"https://api.github.com/repos/{PBS_REPO}/releases/latest", token=token))
    suffix = f"-{triple}-install_only.tar.gz"
    cands = sorted(a for a in rel["assets"] if a["name"].startswith("cpython-3.12.") and a["name"].endswith(suffix))
    if not cands:
        sys.exit(f"Không thấy python-build-standalone 3.12 cho {triple} trong {rel['tag_name']}")
    a = cands[-1]
    print("Python:", a["name"], "(release", rel["tag_name"] + ")")
    return a["browser_download_url"], a["name"]


def py_exe(root):
    return os.path.join(root, "python", "python.exe") if os.name == "nt" else os.path.join(root, "python", "bin", "python3")


def run(cmd, **kw):
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, check=True, **kw)


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def smoke(root, sidecar, fake, mode="v3nano", timeout=900):
    """Chạy sidecar, đợi /health ok, tổng hợp một câu ngắn. Trả về số byte PCM."""
    port = free_port()
    vd = os.path.join(root, "_smoke_voices")
    env = dict(os.environ, PYTHONIOENCODING="utf-8", PYTHONUTF8="1", HF_HOME=os.path.join(root, "_smoke_hf"))
    cmd = [py_exe(root), "-I", "-u", sidecar, "--port", str(port), "--voices-dir", vd, "--mode", mode, "--preload", "vieneu"]
    if fake:
        cmd.append("--fake")
    print("+", " ".join(cmd), flush=True)
    p = subprocess.Popen(cmd, env=env)
    base = f"http://127.0.0.1:{port}"
    try:
        t0 = time.time()
        while True:
            if p.poll() is not None:
                raise RuntimeError("sidecar thoát sớm")
            try:
                h = json.loads(http(base + "/health"))
                if h["status"] == "ok":
                    break
                if h["status"] == "error":
                    raise RuntimeError(h.get("error"))
                print("  health:", h)
            except (urllib.error.URLError, ConnectionError):
                pass
            if time.time() - t0 > timeout:
                raise RuntimeError("hết thời gian chờ sidecar")
            time.sleep(2)
        body = json.dumps({"input": "Xin chào, đây là giọng đọc thử.", "response_format": "pcm", "sample_rate": 24000}).encode()
        req = urllib.request.Request(base + "/v1/audio/speech", data=body, headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=300) as r:
            pcm = r.read()
        if len(pcm) < 10000:
            raise RuntimeError(f"âm thanh quá ngắn ({len(pcm)} byte)")
        if fake:  # engine Kokoro nạp lười, id có tiền tố
            body = json.dumps({"input": "Hello there, this is a test.", "voice": "kokoro:af_heart", "response_format": "pcm"}).encode()
            req = urllib.request.Request(base + "/v1/audio/speech", data=body, headers={"Content-Type": "application/json"})
            for _ in range(20):
                try:
                    with urllib.request.urlopen(req, timeout=60) as r:
                        if len(r.read()) > 5000:
                            break
                except urllib.error.HTTPError:
                    time.sleep(0.5)
            else:
                raise RuntimeError("engine Kokoro (fake) không trả âm thanh")
        print(f"  smoke ({'fake' if fake else 'thật'}): {len(pcm)} byte PCM OK")
        return len(pcm)
    finally:
        p.kill()
        p.wait()
        shutil.rmtree(vd, ignore_errors=True)
        shutil.rmtree(env["HF_HOME"], ignore_errors=True)


KOKORO_CHECK = """
import kokoro_onnx, espeakng_loader, os, sys
lib, data = espeakng_loader.get_library_path(), espeakng_loader.get_data_path()
assert os.path.exists(lib), lib
assert os.path.isdir(data), data
from kokoro_onnx.tokenizer import Tokenizer
ph = Tokenizer().phonemize("Hello world, this is a test.", "en-us")
assert ph and len(ph) > 10, repr(ph)
print("kokoro_onnx import OK; espeak-ng đi kèm:", os.path.basename(lib), "->", ph)
"""


def kokoro_check(root):
    """import kokoro_onnx + espeak-ng chạy được từ wheel espeakng-loader, không cần cài gì vào hệ thống."""
    env = {k: v for k, v in os.environ.items() if k not in ("ESPEAK_DATA_PATH", "PHONEMIZER_ESPEAK_LIBRARY")}
    run([py_exe(root), "-I", "-X", "utf8", "-c", KOKORO_CHECK], env=env)


def write_licenses(root):
    """Báo cáo giấy phép của mọi gói Python trong runtime + file LICENSE (espeak-ng có thể là GPL-3.0)."""
    out = os.path.join(root, "LICENSES")
    os.makedirs(os.path.join(out, "files"), exist_ok=True)
    run([sys.executable, "-m", "pip", "install", "--disable-pip-version-check", "pip-licenses"])
    base = [sys.executable, "-m", "piplicenses", "--python", py_exe(root), "--with-urls", "--with-system"]
    run(base + ["--format=markdown", "--output-file", os.path.join(out, "pip-licenses.md")])
    run(base + ["--format=json", "--with-license-file", "--no-license-path", "--output-file", os.path.join(out, "pip-licenses.json")])
    data = json.load(open(os.path.join(out, "pip-licenses.json"), encoding="utf-8"))
    n = 0
    for d in data:
        text = d.get("LicenseText") or ""
        if text and text != "UNKNOWN":
            safe = "".join(c if c.isalnum() or c in "-_." else "_" for c in f"{d['Name']}-{d['Version']}")
            with open(os.path.join(out, "files", safe + ".LICENSE.txt"), "w", encoding="utf-8") as f:
                f.write(text)
            n += 1
    # Wheel espeakng-loader không kèm file giấy phép: lấy văn bản GPL của espeak-ng từ nguồn chính thức.
    for name, url in (("espeak-ng.COPYING.txt", "https://raw.githubusercontent.com/espeak-ng/espeak-ng/master/COPYING"),):
        http(url, os.path.join(out, "files", name))
        if os.path.getsize(os.path.join(out, "files", name)) < 1000:
            sys.exit(f"{name} quá nhỏ — tải giấy phép espeak-ng thất bại")
    with open(os.path.join(out, "README.txt"), "w", encoding="utf-8") as f:
        f.write("Giấy phép của các thành phần trong gói giọng đọc BookUp.\n"
                "- pip-licenses.md / .json: báo cáo giấy phép các gói Python (kèm URL).\n"
                "- files/: nội dung file LICENSE của từng gói (nếu gói cung cấp).\n"
                "- espeak-ng (đi kèm wheel espeakng-loader, phát âm cho Kokoro) thuộc GPL-3.0-or-later: xem files/espeak-ng.COPYING.txt; mã nguồn: https://github.com/espeak-ng/espeak-ng và https://github.com/thewh1teagle/espeakng-loader\n"
                "- Python: giấy phép PSF (python-build-standalone, astral-sh).\n")
    print(f"LICENSES: {len(data)} gói, {n} file LICENSE")
    miss = [d["Name"] for d in data if d["Name"].lower() in ("espeakng-loader", "kokoro-onnx") and not d.get("LicenseText")]
    if miss:
        print("::warning::Thiếu file LICENSE cho:", miss)


def build_kokoro(a):
    work = os.path.abspath(os.path.join(a.out, "_work-kokoro"))
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    for name, sha in KOKORO_FILES.items():
        dest = os.path.join(work, name)
        http(KOKORO_BASE + name, dest)
        got = sha256_file(dest)
        if got != sha:
            sys.exit(f"{name}: sha256 {got} khác bản ghim {sha} — nguồn đã đổi, cần kiểm tra lại")
    with open(os.path.join(work, "README.txt"), "w", encoding="utf-8") as f:
        f.write("Mô hình Kokoro-82M (ONNX fp16) và bộ giọng, từ https://github.com/thewh1teagle/kokoro-onnx (model-files-v1.1). Giấy phép mô hình: Apache-2.0.\n")
    os.makedirs(a.out, exist_ok=True)
    write_tar_zst(work, os.path.join(a.out, "voice-en-kokoro"))
    shutil.rmtree(work, ignore_errors=True)


def build_voice(a):
    triple = TRIPLES[a.platform]
    token = os.environ.get("GITHUB_TOKEN")
    url, _ = find_pbs_asset(triple, token)
    work = os.path.abspath(os.path.join(a.out, f"_work-{a.platform}"))
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    arc = os.path.join(work, "pbs.tar.gz")
    http(url, arc)
    with tarfile.open(arc) as t:
        t.extractall(work)  # tạo <work>/python/
    os.remove(arc)
    py = py_exe(work)
    # macOS Intel: numba mới nhất không còn wheel x86_64 (kéo theo biên dịch llvmlite) → ghim bản còn wheel.
    extra = PLATFORM_PINS.get(a.platform, [])
    run([py, "-m", "pip", "install", "--disable-pip-version-check", "--no-warn-script-location", "--no-cache-dir", f"vieneu=={VIENEU_VERSION}", f"kokoro-onnx=={KOKORO_ONNX_VERSION}", *SECURITY_FLOORS, *extra])
    run([py, "-I", "-c", "import vieneu;print('vieneu import OK')"])
    kokoro_check(work)
    write_licenses(work)
    # Sidecar hai engine (docs/TTS-Kokoro.md §2): voice_server.py + vieneu_server.py (alias cho tên cũ).
    sidecar = os.path.join(work, "voice_server.py")
    for n in ("voice_server.py", "vieneu_server.py"):
        shutil.copy(os.path.join(os.path.dirname(__file__), "..", "..", "sidecar", n), os.path.join(work, n))
    with open(os.path.join(work, "PACK-INFO.json"), "w") as f:
        json.dump({"id": "voice-vieneu", "platform": a.platform, "vieneu": VIENEU_VERSION}, f)
    smoke(work, sidecar, fake=True)
    if a.real_smoke:
        try:
            smoke(work, sidecar, fake=False)
        except Exception as e:  # noqa: BLE001 - tổng hợp thật là kiểm tra bổ sung (cần tải mô hình từ Hugging Face)
            if a.strict_smoke:
                raise
            print(f"::warning::Tổng hợp thật không chạy được trên runner này: {e}")
    for d in ("_smoke_voices", "_smoke_hf"):
        shutil.rmtree(os.path.join(work, d), ignore_errors=True)
    os.makedirs(a.out, exist_ok=True)
    write_tar_zst(work, os.path.join(a.out, f"voice-vieneu-{a.platform}"))
    shutil.rmtree(work, ignore_errors=True)


def build_ocr(a):
    work = os.path.abspath(os.path.join(a.out, "_work-ocr"))
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    models = os.path.join(work, "models")
    os.makedirs(models)
    for m in OCR_MODELS:
        http(f"{OCR_BASE}{m}.onnx", os.path.join(models, f"{m}.onnx"))
    # rten 0.28 mặc định chỉ nạp .onnx; .rten cần feature `rten_format` → cung cấp cả hai định dạng.
    for m in OCR_MODELS:
        run([shutil.which("rten-convert") or "rten-convert", "--no-infer-shapes", os.path.join(models, f"{m}.onnx"), os.path.join(work, f"{m}.rten")])
        shutil.copy(os.path.join(models, f"{m}.onnx"), os.path.join(work, f"{m}.onnx"))
    shutil.rmtree(models)
    with open(os.path.join(work, "README.txt"), "w", encoding="utf-8") as f:
        f.write("Mô hình nhận diện chữ của dự án ocrs (https://github.com/robertknight/ocrs), giấy phép MIT/Apache-2.0.\n")
    os.makedirs(a.out, exist_ok=True)
    write_tar_zst(work, os.path.join(a.out, "ocr-latin"))
    shutil.rmtree(work, ignore_errors=True)


def find_7z():
    for c in ("7z", "7zz", "7za", r"C:\Program Files\7-Zip\7z.exe"):
        p = shutil.which(c) or (c if os.path.isfile(c) else None)
        if p:
            return p
    sys.exit("Không thấy 7-Zip (7z)")


def tess_smoke(root, tessdata_dir):
    """Chạy tesseract --version và --list-langs với PATH sạch, từ thư mục khác (kiểm tra gói chạy-ngay thật)."""
    exe = os.path.join(root, "tesseract.exe" if os.name == "nt" else "tesseract")
    env = {k: v for k, v in os.environ.items() if k not in ("TESSDATA_PREFIX", "LD_LIBRARY_PATH")}
    env["PATH"] = os.environ.get("SystemRoot", "") + r"\System32" if os.name == "nt" else "/usr/bin:/bin"
    out = subprocess.run([exe, "--version"], env=env, capture_output=True, text=True, cwd=os.path.dirname(root), check=True)
    print("  smoke:", (out.stdout or out.stderr).splitlines()[0])
    out = subprocess.run([exe, "--tessdata-dir", tessdata_dir, "--list-langs"], env=env, capture_output=True, text=True, check=True)
    print("  langs:", (out.stdout + out.stderr).split())


def build_tesseract(a):
    work = os.path.abspath(os.path.join(a.out, f"_work-tess-{a.platform}"))
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    lic = os.path.join(work, "LICENSES")
    os.makedirs(lic)
    if a.platform == "windows-x86_64":
        setup = os.path.join(a.out, "_tess-setup.exe")
        os.makedirs(a.out, exist_ok=True)
        http(TESS_WIN_URL, setup)
        got = sha256_file(setup)
        if got != TESS_WIN_SHA256:
            sys.exit(f"bộ cài Tesseract: sha256 {got} khác bản ghim {TESS_WIN_SHA256}")
        ext = os.path.join(a.out, "_tess-ext")
        shutil.rmtree(ext, ignore_errors=True)
        run([find_7z(), "x", f"-o{ext}", setup, "-y", "-bso0", "-bsp0"])
        for n in os.listdir(ext):
            if n.lower().endswith(".dll") or n.lower() == "tesseract.exe":
                shutil.copy(os.path.join(ext, n), os.path.join(work, n))
        # tessdata/configs chứa cấu hình `tsv` mà app dùng; dữ liệu ngôn ngữ ở gói tessdata-<mã>.
        shutil.copytree(os.path.join(ext, "tessdata", "configs"), os.path.join(work, "tessdata", "configs"))
        for n in ("LICENSE", "AUTHORS", "README.md"):
            shutil.copy(os.path.join(ext, "doc", n), os.path.join(lic, "tesseract-" + n))
        os.remove(setup)
        shutil.rmtree(ext)
        with open(os.path.join(lic, "README.txt"), "w", encoding="utf-8") as f:
            f.write(f"Tesseract {TESS_WIN_VERSION} (bản dựng Windows của UB-Mannheim, https://github.com/UB-Mannheim/tesseract). "
                    "Tesseract: Apache-2.0. Các file .dll đi kèm (leptonica, glib, cairo, pango, harfbuzz, ICU, libarchive...) là thư viện dùng chung "
                    "của MSYS2 với giấy phép riêng từng thư viện (BSD/MIT/LGPL/MPL...), liên kết động nên có thể thay thế; "
                    "mã nguồn và giấy phép: https://www.msys2.org/ và trang dự án của từng thư viện.\n")
    elif a.platform == "linux-x86_64":
        sudo = [] if os.geteuid() == 0 else ["sudo"]
        run(sudo + ["apt-get", "update"])
        run(sudo + ["apt-get", "install", "-y", "tesseract-ocr", "patchelf"])
        exe = shutil.which("tesseract")
        shutil.copy(exe, os.path.join(work, "tesseract"))
        libdir = os.path.join(work, "lib")
        os.makedirs(libdir)
        skip = ("libc.so", "libm.so", "libdl.so", "libpthread.so", "librt.so", "ld-linux", "libresolv.so", "linux-vdso", "libutil.so")
        out = subprocess.run(["ldd", exe], capture_output=True, text=True, check=True).stdout
        for line in out.splitlines():
            if "=>" not in line:
                continue
            name, _, rest = line.strip().partition("=>")
            path = rest.split()[0] if rest.split() else ""
            if not path.startswith("/") or any(name.strip().startswith(s) for s in skip):
                continue
            dest = os.path.join(libdir, name.strip())
            shutil.copy(os.path.realpath(path), dest)
            run(["patchelf", "--set-rpath", "$ORIGIN", dest])
        run(["patchelf", "--set-rpath", "$ORIGIN/lib", os.path.join(work, "tesseract")])
        os.makedirs(os.path.join(work, "tessdata"))
        import glob
        cfg = sorted(glob.glob("/usr/share/tesseract-ocr/*/tessdata/configs"))
        if not cfg:
            sys.exit("Không thấy tessdata/configs của gói tesseract-ocr")
        shutil.copytree(cfg[-1], os.path.join(work, "tessdata", "configs"))
        if os.path.exists("/usr/share/doc/tesseract-ocr/copyright"):
            shutil.copy("/usr/share/doc/tesseract-ocr/copyright", os.path.join(lic, "tesseract-copyright.txt"))
        with open(os.path.join(lic, "README.txt"), "w", encoding="utf-8") as f:
            f.write("Tesseract từ Ubuntu 22.04 (apt, Apache-2.0) cùng các thư viện .so (leptonica...) kèm trong lib/, "
                    "giấy phép riêng từng thư viện (xem /usr/share/doc/<gói>/copyright của Ubuntu 22.04). Cần glibc >= 2.35.\n")
    else:
        sys.exit(f"Chưa đóng gói Tesseract cho {a.platform} (macOS dùng Vision có sẵn)")
    # Thử chạy với PATH sạch + một gói ngôn ngữ thật.
    td = os.path.join(a.out, "_smoke_tessdata")
    shutil.rmtree(td, ignore_errors=True)
    shutil.copytree(os.path.join(work, "tessdata"), td)
    http(TESSDATA_BASE + "eng.traineddata", os.path.join(td, "eng.traineddata"))
    tess_smoke(work, td)
    shutil.rmtree(td, ignore_errors=True)
    write_tar_zst(work, os.path.join(a.out, f"ocr-tesseract-{a.platform}"))
    shutil.rmtree(work, ignore_errors=True)


def build_tessdata(a):
    """Mỗi ngôn ngữ một gói nhỏ `tessdata-<mã>` (bản fast, Apache-2.0), kiểm sha256 ghim sẵn."""
    langs = a.langs.split(",") if a.langs else sorted(TESSDATA)
    os.makedirs(a.out, exist_ok=True)
    for lang in langs:
        work = os.path.abspath(os.path.join(a.out, f"_work-tessdata-{lang}"))
        shutil.rmtree(work, ignore_errors=True)
        os.makedirs(work)
        dest = os.path.join(work, f"{lang}.traineddata")
        http(f"{TESSDATA_BASE}{lang}.traineddata", dest)
        got = sha256_file(dest)
        if got != TESSDATA[lang]:
            sys.exit(f"{lang}.traineddata: sha256 {got} khác bản ghim {TESSDATA[lang]} — nguồn đã đổi")
        with open(os.path.join(work, "README.txt"), "w", encoding="utf-8") as f:
            f.write(f"Dữ liệu ngôn ngữ Tesseract (bản fast) từ https://github.com/tesseract-ocr/tessdata_fast, commit {TESSDATA_COMMIT}. Giấy phép: Apache-2.0.\n")
        write_tar_zst(work, os.path.join(a.out, f"tessdata-{lang}"))
        shutil.rmtree(work, ignore_errors=True)


def main():
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    v = sub.add_parser("voice")
    v.add_argument("--platform", required=True, choices=sorted(TRIPLES))
    v.add_argument("--out", required=True)
    v.add_argument("--real-smoke", action="store_true")
    v.add_argument("--strict-smoke", action="store_true")
    k = sub.add_parser("kokoro")
    k.add_argument("--out", required=True)
    o = sub.add_parser("ocr")
    o.add_argument("--out", required=True)
    t = sub.add_parser("tesseract")
    t.add_argument("--platform", required=True, choices=["windows-x86_64", "linux-x86_64"])
    t.add_argument("--out", required=True)
    d = sub.add_parser("tessdata")
    d.add_argument("--out", required=True)
    d.add_argument("--langs", default="", help="mã cách nhau bằng dấu phẩy; trống = tất cả")
    a = ap.parse_args()
    {"voice": build_voice, "ocr": build_ocr, "kokoro": build_kokoro, "tesseract": build_tesseract, "tessdata": build_tessdata}[a.cmd](a)


if __name__ == "__main__":
    main()
