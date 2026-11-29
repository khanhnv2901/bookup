#!/usr/bin/env python3
"""Sinh components.json từ các gói đã dựng (docs/DISTRIBUTION.md §4.2).

  make_manifest.py --dir dist --repo owner/name --tag components --out dist/components.json
"""
import argparse
import json
import os
import sys

PLATFORMS = ["windows-x86_64", "macos-aarch64", "macos-x86_64", "linux-x86_64"]


def pkg(dirp, name, repo, tag):
    meta = json.load(open(os.path.join(dirp, name + ".json")))
    return {"url": f"https://github.com/{repo}/releases/download/{tag}/{name}.tar.zst", "size": meta["size"], "sha256": meta["sha256"]}


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", required=True)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--tag", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--voice-version", default="3.8.5-1")
    ap.add_argument("--ocr-version", default="1")
    a = ap.parse_args()
    comps = []
    voice = {p: pkg(a.dir, f"voice-vieneu-{p}", a.repo, a.tag) for p in PLATFORMS if os.path.exists(os.path.join(a.dir, f"voice-vieneu-{p}.json"))}
    if voice:
        comps.append({
            "id": "voice-vieneu", "version": a.voice_version,
            "title": "Giọng đọc tiếng Việt VieNeu",
            "description": "Đọc sách thành tiếng Việt tự nhiên, chạy hoàn toàn trên máy bạn, không cần mạng sau khi tải.",
            "license": "Apache-2.0 (mã nguồn VieNeu-TTS); xem model card của mô hình",
            "platforms": voice, "extra_download_mb": 450,
        })
    if os.path.exists(os.path.join(a.dir, "ocr-latin.json")):
        comps.append({
            "id": "ocr-latin", "version": a.ocr_version,
            "title": "Nhận diện chữ (Anh, Pháp, Đức…)",
            "description": "Đọc chữ trong sách scan và ảnh (chữ Latin), chạy ngoại tuyến.",
            "license": "MIT/Apache-2.0 (ocrs)",
            "platforms": {"any": pkg(a.dir, "ocr-latin", a.repo, a.tag)},
        })
    if os.path.exists(os.path.join(a.dir, "voice-en-kokoro.json")):
        comps.append({
            "id": "voice-en-kokoro", "version": "1.0-fp16-1",
            "title": "Giọng đọc tiếng Anh Kokoro",
            "description": "Giọng tiếng Anh tự nhiên, chạy ngoại tuyến (cần gói giọng đọc VieNeu làm môi trường chạy).",
            "license": "Apache-2.0 (mô hình Kokoro-82M); kokoro-onnx MIT",
            "platforms": {"any": pkg(a.dir, "voice-en-kokoro", a.repo, a.tag)},
        })
    json.dump({"schema": 1, "components": comps}, open(a.out, "w", encoding="utf-8", newline="\n"), ensure_ascii=False, indent=2)
    print(f"Đã ghi {a.out}: {[c['id'] for c in comps]}")


if __name__ == "__main__":
    main()
