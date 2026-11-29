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
    run([py, "-m", "pip", "install", "--disable-pip-version-check", "--no-warn-script-location", "--no-cache-dir", f"vieneu=={VIENEU_VERSION}", f"kokoro-onnx=={KOKORO_ONNX_VERSION}", *extra])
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
    a = ap.parse_args()
    {"voice": build_voice, "ocr": build_ocr, "kokoro": build_kokoro}[a.cmd](a)


if __name__ == "__main__":
    main()
