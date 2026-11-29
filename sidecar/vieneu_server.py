#!/usr/bin/env python3
"""Sidecar VieNeu-TTS cho BookUp (docs/TTS-VieNeu.md §2.1).

Server HTTP nhỏ trên localhost, chỉ dùng thư viện chuẩn + `vieneu` (kèm numpy/scipy).
Nạp mô hình một lần; tuần tự hóa các yêu cầu tổng hợp bằng một khóa.

Endpoint (tập con tương thích server chính thức của VieNeu):
  GET  /health                      -> {"status": "loading"|"downloading"|"ok"|"error", "mode", "sample_rate", "progress"?, ...}
                                       "downloading" kèm "progress" 0..1 khi đang tải mô hình từ Hugging Face
  GET  /v1/voices                   -> {"voices": [{"id", "label", "custom"}]}
  POST /v1/audio/speech             -> JSON {input, voice?, response_format: "pcm"|"wav", sample_rate?}
  POST /v1/voices (multipart)       -> name + file: nhân bản giọng

`--fake` sinh sóng sin thay cho mô hình để test tích hợp mà không cần cài `vieneu`.
"""
import argparse
import hashlib
import io
import json
import math
import os
import struct
import sys
import threading
import time
import wave
from email.parser import BytesParser
from email.policy import default as email_policy
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

STATE = {"status": "loading", "error": None, "sample_rate": 0, "mode": "", "load_seconds": None, "progress": None}
SYNTH_LOCK = threading.Lock()
MODEL = None        # đối tượng Vieneu (None khi --fake)
ARGS = None
CUSTOM = {}         # tên giọng tự thêm -> tên file mẫu (trong voices-dir/custom)
FAKE_VOICES = [("Hải Đăng", 220.0), ("Ngọc Lan", 330.0), ("Minh Tâm", 262.0)]
MAX_INPUT_CHARS = 5000


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


# ---------------------------------------------------------------- giọng tự thêm
def custom_dir():
    d = os.path.join(ARGS.voices_dir, "custom")
    os.makedirs(d, exist_ok=True)
    return d


def manifest_path():
    return os.path.join(custom_dir(), "manifest.json")


def load_manifest():
    try:
        with open(manifest_path(), "r", encoding="utf-8") as f:
            data = json.load(f)
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def save_manifest():
    tmp = manifest_path() + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(CUSTOM, f, ensure_ascii=False, indent=1)
    os.replace(tmp, manifest_path())


def enroll_saved_voices():
    """Đăng ký lại các giọng đã nhân bản từ file mẫu đã lưu."""
    for name, fn in load_manifest().items():
        path = os.path.join(custom_dir(), fn)
        if not os.path.exists(path):
            continue
        try:
            if MODEL is not None:
                MODEL.add_voice(name, path)
            CUSTOM[name] = fn
        except Exception as e:  # noqa: BLE001 - một giọng hỏng không được chặn cả server
            log("Bỏ qua giọng tự thêm", name, "-", e)


# ---------------------------------------------------------------- tiến độ tải mô hình
def tree_size(path):
    total = 0
    for root, _dirs, files in os.walk(path):
        for name in files:
            try:
                total += os.path.getsize(os.path.join(root, name))
            except OSError:
                pass
    return total


def watch_download():
    """Theo dõi dung lượng cache Hugging Face: đang tăng -> status "downloading" + progress 0..1.

    Không phụ thuộc cách `vieneu` tải mô hình; cần HF_HOME do BookUp đặt và --size-hint-mb làm mốc 100%.
    """
    hint = max(1, ARGS.size_hint_mb) * 1024 * 1024
    hub = os.path.join(os.environ.get("HF_HOME", ""), "hub") if os.environ.get("HF_HOME") else ""
    if not hub:
        return
    last, last_change = tree_size(hub), 0.0
    while STATE["status"] in ("loading", "downloading"):
        time.sleep(0.5)
        size = tree_size(hub)
        now = time.time()
        if size > last:
            last, last_change = size, now
        if STATE["status"] == "ok" or STATE["status"] == "error":
            break
        if last_change and now - last_change < 4.0:
            STATE["status"] = "downloading"
            STATE["progress"] = round(min(0.99, last / hint), 3)
        elif STATE["status"] == "downloading":
            STATE["status"] = "loading"  # tải xong, đang nạp vào bộ nhớ


# ---------------------------------------------------------------- mô hình
def load_model():
    global MODEL
    t0 = time.time()
    if not ARGS.fake and os.environ.get("HF_HOME"):
        threading.Thread(target=watch_download, daemon=True).start()
    try:
        if ARGS.fake:
            STATE["sample_rate"] = 24000
            enroll_saved_voices()
        else:
            from vieneu import Vieneu  # nhập muộn để --fake chạy được khi chưa cài
            kwargs = {}
            if ARGS.mode == "v3turbo":
                kwargs.update(backend="onnx", precision=ARGS.precision)
            MODEL = Vieneu(mode=ARGS.mode, **kwargs)
            STATE["sample_rate"] = int(MODEL.sample_rate)
            enroll_saved_voices()
        STATE["load_seconds"] = round(time.time() - t0, 2)
        STATE["progress"] = None
        STATE["status"] = "ok"
        log(f"Sẵn sàng sau {STATE['load_seconds']} giây (mode={ARGS.mode}, sr={STATE['sample_rate']})")
    except Exception as e:  # noqa: BLE001
        STATE["status"] = "error"
        STATE["error"] = f"{type(e).__name__}: {e}"
        log("Lỗi nạp mô hình:", STATE["error"])


def list_voices():
    out = []
    if ARGS.fake:
        for name, _ in FAKE_VOICES:
            out.append({"id": name, "label": name, "custom": False})
    else:
        for label, vid in MODEL.list_preset_voices():
            if vid not in CUSTOM:
                out.append({"id": vid, "label": label, "custom": False})
    for name in CUSTOM:
        out.append({"id": name, "label": name, "custom": True})
    return out


def known_voice(voice):
    return any(v["id"] == voice for v in list_voices())


def resample(samples, sr_from, sr_to):
    import numpy as np
    if sr_from == sr_to or len(samples) == 0:
        return samples
    try:
        from scipy.signal import resample_poly
        g = math.gcd(int(sr_from), int(sr_to))
        return resample_poly(samples, int(sr_to) // g, int(sr_from) // g).astype(np.float32)
    except ImportError:
        n = int(len(samples) * sr_to / sr_from)
        x = np.linspace(0, len(samples) - 1, n)
        return np.interp(x, np.arange(len(samples)), samples).astype(np.float32)


def synthesize(text, voice, sample_rate):
    """Trả về bytes PCM s16le mono ở `sample_rate`."""
    import numpy as np
    if ARGS.fake:
        freq = dict(FAKE_VOICES).get(voice or FAKE_VOICES[0][0], 220.0)
        secs = max(0.3, min(30.0, len(text) * 0.06))
        n = int(sample_rate * secs)
        t = np.arange(n, dtype=np.float32) / sample_rate
        audio = 0.3 * np.sin(2 * math.pi * freq * t).astype(np.float32)
        sr = sample_rate
    else:
        kwargs = {"voice": voice} if voice else {}
        audio = MODEL.infer(text, **kwargs)
        sr = int(STATE["sample_rate"])
        audio = np.asarray(audio, dtype=np.float32).reshape(-1)
        audio = resample(audio, sr, sample_rate)
    pcm = (np.clip(audio, -1.0, 1.0) * 32767.0).astype("<i2")
    return pcm.tobytes()


def add_voice(name, filename, data):
    safe = "".join(c if c.isalnum() or c in "-_." else "_" for c in os.path.basename(filename or "mau.wav"))
    fn = f"{hashlib.sha1(name.encode('utf-8')).hexdigest()[:8]}_{safe}"
    path = os.path.join(custom_dir(), fn)
    with open(path, "wb") as f:
        f.write(data)
    with SYNTH_LOCK:
        if not ARGS.fake:
            MODEL.add_voice(name, path)
        CUSTOM[name] = fn
        save_manifest()


# ---------------------------------------------------------------- HTTP
class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "BookUpVieNeu/1.0"

    def log_message(self, fmt, *args):  # im lặng; log thật đi qua log()
        pass

    def _send(self, code, body=b"", ctype="application/json", headers=None):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def _json(self, code, obj, headers=None):
        self._send(code, json.dumps(obj, ensure_ascii=False).encode("utf-8"), headers=headers)

    def _error(self, code, message):
        self._json(code, {"error": {"message": message, "type": "bookup_vieneu_error"}})

    def _read_body(self):
        n = int(self.headers.get("Content-Length") or 0)
        if n > 64 * 1024 * 1024:
            raise ValueError("Nội dung quá lớn")
        return self.rfile.read(n) if n else b""

    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/health":
            self._json(200, dict(STATE))
        elif path == "/v1/voices":
            if STATE["status"] != "ok":
                return self._error(503, "Mô hình đang nạp" if STATE["status"] == "loading" else (STATE["error"] or "Lỗi mô hình"))
            self._json(200, {"voices": list_voices()})
        else:
            self._error(404, "Không có đường dẫn này")

    def do_POST(self):
        path = self.path.split("?")[0]
        try:
            if path == "/v1/audio/speech":
                self._speech()
            elif path == "/v1/voices":
                self._add_voice()
            else:
                self._error(404, "Không có đường dẫn này")
        except (ConnectionError, BrokenPipeError):
            pass
        except Exception as e:  # noqa: BLE001
            log("Lỗi xử lý", path, "-", type(e).__name__, e)
            try:
                self._error(500, f"{type(e).__name__}: {e}")
            except Exception:  # noqa: BLE001
                pass

    def _speech(self):
        if STATE["status"] != "ok":
            return self._error(503, "Mô hình đang nạp" if STATE["status"] == "loading" else (STATE["error"] or "Lỗi mô hình"))
        try:
            req = json.loads(self._read_body() or b"{}")
        except ValueError:
            return self._error(400, "Nội dung yêu cầu không phải JSON")
        text = str(req.get("input") or "").strip()
        if not text:
            return self._error(400, "Thiếu trường 'input'")
        if len(text) > MAX_INPUT_CHARS:
            return self._error(400, f"Văn bản quá dài (tối đa {MAX_INPUT_CHARS} ký tự mỗi yêu cầu)")
        fmt = str(req.get("response_format") or "wav").lower()
        if fmt not in ("pcm", "wav"):
            return self._error(400, "response_format chỉ hỗ trợ 'pcm' hoặc 'wav'")
        sr = int(req.get("sample_rate") or STATE["sample_rate"] or 24000)
        if sr not in (24000, 48000):
            return self._error(400, "sample_rate chỉ hỗ trợ 24000 hoặc 48000")
        voice = str(req.get("voice") or "").strip()
        fallback = ""
        if voice and not known_voice(voice):
            # Mỗi model có bộ giọng riêng (Nano không có "Hải Đăng"): đổi model không được làm hỏng việc đọc.
            log(f"Giọng '{voice}' không có ở model này, dùng giọng mặc định")
            fallback, voice = voice, ""
        t0 = time.time()
        with SYNTH_LOCK:
            pcm = synthesize(text, voice, sr)
        dur = len(pcm) / 2 / sr
        log(f"speech {len(text)} ký tự -> {dur:.1f}s audio trong {time.time() - t0:.2f}s (voice={voice or 'mặc định'})")
        if not pcm:
            return self._error(500, "Mô hình không tạo ra âm thanh")
        if fmt == "pcm":
            return self._send(200, pcm, "audio/L16", {"X-Sample-Rate": str(sr), "X-Audio-Seconds": f"{dur:.3f}", "X-Voice-Fallback": "1" if fallback else "0"})
        buf = io.BytesIO()
        with wave.open(buf, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(sr)
            w.writeframes(pcm)
        self._send(200, buf.getvalue(), "audio/wav", {"X-Sample-Rate": str(sr)})

    def _add_voice(self):
        if STATE["status"] != "ok":
            return self._error(503, "Mô hình đang nạp")
        ctype = self.headers.get("Content-Type", "")
        if not ctype.startswith("multipart/form-data"):
            return self._error(400, "Cần multipart/form-data với 'name' và 'file'")
        raw = b"Content-Type: " + ctype.encode() + b"\r\nMIME-Version: 1.0\r\n\r\n" + self._read_body()
        msg = BytesParser(policy=email_policy).parsebytes(raw)
        name, fname, data = None, None, None
        for part in msg.iter_parts():
            field = part.get_param("name", header="content-disposition")
            if field == "name":
                name = (part.get_payload(decode=True) or b"").decode("utf-8", "replace").strip()
            elif field == "file":
                fname = part.get_filename()
                data = part.get_payload(decode=True)
        if not name:
            return self._error(400, "Thiếu 'name'")
        if not data:
            return self._error(400, "Thiếu 'file'")
        if any(v["id"] == name and not v["custom"] for v in list_voices()):
            return self._error(400, f"Tên '{name}' trùng với giọng có sẵn")
        try:
            add_voice(name, fname, data)
        except Exception as e:  # noqa: BLE001
            return self._error(400, f"Không nhân bản được giọng: {type(e).__name__}: {e}")
        self._json(200, {"voices": list_voices()})


# ---------------------------------------------------------------- tiến trình cha
def pid_alive(pid):
    if os.name == "nt":
        import ctypes
        k32 = ctypes.windll.kernel32
        h = k32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return False
        code = ctypes.c_ulong()
        ok = k32.GetExitCodeProcess(h, ctypes.byref(code))
        k32.CloseHandle(h)
        return bool(ok) and code.value == 259  # STILL_ACTIVE
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def watch_parent(pid):
    while True:
        time.sleep(2)
        if not pid_alive(pid):
            log("Tiến trình cha đã thoát, dừng sidecar")
            os._exit(0)


def main():
    global ARGS
    for stream in (sys.stdout, sys.stderr):  # log tiếng Việt không được làm sập server trên console cp1252
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError):
            pass
    ap = argparse.ArgumentParser(description="Sidecar VieNeu-TTS cho BookUp")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8000)
    ap.add_argument("--mode", default="v3turbo", choices=["v3turbo", "v3nano"])
    ap.add_argument("--precision", default="fp32", choices=["fp32", "int8"])
    ap.add_argument("--voices-dir", default="voices")
    ap.add_argument("--parent-pid", type=int, default=0)
    ap.add_argument("--size-hint-mb", type=int, default=450, help="Dung lượng mô hình ước lượng (MB) để tính % tải")
    ap.add_argument("--fake", action="store_true", help="Sinh sóng sin, không cần mô hình (để test)")
    ARGS = ap.parse_args()
    if ARGS.host not in ("127.0.0.1", "localhost", "::1"):
        sys.exit("Sidecar chỉ được nghe trên localhost")
    STATE["mode"] = ARGS.mode
    os.makedirs(ARGS.voices_dir, exist_ok=True)
    if ARGS.parent_pid:
        threading.Thread(target=watch_parent, args=(ARGS.parent_pid,), daemon=True).start()
    srv = ThreadingHTTPServer((ARGS.host, ARGS.port), Handler)
    srv.daemon_threads = True
    log(f"Nghe tại http://{ARGS.host}:{ARGS.port} (fake={ARGS.fake})")
    threading.Thread(target=load_model, daemon=True).start()
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
