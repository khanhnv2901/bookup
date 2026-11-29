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
    cmd = [py_exe(root), "-I", "-u", sidecar, "--port", str(port), "--voices-dir", vd, "--mode", mode]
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
        print(f"  smoke ({'fake' if fake else 'thật'}): {len(pcm)} byte PCM OK")
        return len(pcm)
    finally:
        p.kill()
        p.wait()
        shutil.rmtree(vd, ignore_errors=True)
        shutil.rmtree(env["HF_HOME"], ignore_errors=True)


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
    run([py, "-m", "pip", "install", "--disable-pip-version-check", "--no-warn-script-location", "--no-cache-dir", f"vieneu=={VIENEU_VERSION}", *extra])
    run([py, "-I", "-c", "import vieneu;print('vieneu import OK')"])
    sidecar = os.path.join(work, "vieneu_server.py")
    shutil.copy(os.path.join(os.path.dirname(__file__), "..", "..", "sidecar", "vieneu_server.py"), sidecar)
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
    o = sub.add_parser("ocr")
    o.add_argument("--out", required=True)
    a = ap.parse_args()
    build_voice(a) if a.cmd == "voice" else build_ocr(a)


if __name__ == "__main__":
    main()
