#!/usr/bin/env python3
"""Sinh components.json từ các gói đã dựng (docs/DISTRIBUTION.md §4.2).

  make_manifest.py --dir dist --repo owner/name --tag components --out dist/components.json
"""
import argparse
import json
import os
import sys

PLATFORMS = ["windows-x86_64", "macos-aarch64", "macos-x86_64", "linux-x86_64"]


LANG_NAMES = {
    "eng": "tiếng Anh", "vie": "tiếng Việt", "chi_sim": "tiếng Trung giản thể", "chi_tra": "tiếng Trung phồn thể",
    "jpn": "tiếng Nhật", "kor": "tiếng Hàn", "fra": "tiếng Pháp", "deu": "tiếng Đức", "spa": "tiếng Tây Ban Nha",
    "rus": "tiếng Nga", "ita": "tiếng Ý", "por": "tiếng Bồ Đào Nha", "ara": "tiếng Ả Rập", "hin": "tiếng Hindi",
    "tha": "tiếng Thái", "ukr": "tiếng Ukraina",
}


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
    ap.add_argument("--tesseract-version", default="5.4.0-1")
    ap.add_argument("--tessdata-version", default="fast-20240801")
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
    tess = {p: pkg(a.dir, f"ocr-tesseract-{p}", a.repo, a.tag) for p in PLATFORMS if os.path.exists(os.path.join(a.dir, f"ocr-tesseract-{p}.json"))}
    if tess:
        comps.append({
            "id": "ocr-tesseract", "version": a.tesseract_version,
            "title": "Tesseract (nhận diện chữ nhiều ngôn ngữ)",
            "description": "Chương trình Tesseract chạy ngoại tuyến, đọc sách scan và ảnh. Cần thêm gói ngôn ngữ bên dưới.",
            "license": "Apache-2.0 (Tesseract); thư viện đi kèm có giấy phép riêng",
            "platforms": tess,
        })
    for name in sorted(f[:-5] for f in os.listdir(a.dir) if f.startswith("tessdata-") and f.endswith(".json")):
        lang = name[len("tessdata-"):]
        comps.append({
            "id": name, "version": a.tessdata_version,
            "title": "Nhận diện " + LANG_NAMES.get(lang, lang),
            "description": f"Dữ liệu ngôn ngữ cho Tesseract ({lang}, bản fast).",
            "license": "Apache-2.0 (tessdata_fast)",
            "platforms": {"any": pkg(a.dir, name, a.repo, a.tag)},
        })
    json.dump({"schema": 1, "components": comps}, open(a.out, "w", encoding="utf-8", newline="\n"), ensure_ascii=False, indent=2)
    print(f"Đã ghi {a.out}: {[c['id'] for c in comps]}")


if __name__ == "__main__":
    main()
