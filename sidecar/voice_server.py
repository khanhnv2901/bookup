#!/usr/bin/env python3
"""Sidecar giọng đọc cho BookUp: hai engine trong một tiến trình (docs/TTS-Kokoro.md §2).

  - VieNeu-TTS (tiếng Việt): id `vieneu:<tên>`; id không tiền tố được hiểu là VieNeu.
  - Kokoro-82M ONNX (tiếng Anh, qua `kokoro-onnx`): id `kokoro:<tên>`, vd `kokoro:af_heart`.

Mỗi engine nạp LƯỜI: khi có yêu cầu cần engine đó (hoặc `GET /health?load=<engine>`). Chỉ dùng thư viện chuẩn
+ `vieneu` / `kokoro_onnx` (kèm numpy). Tuần tự hóa tổng hợp bằng một khóa.

Endpoint:
  GET  /health[?load=vieneu|kokoro]  -> {"engines": {"vieneu": {"status", ...}, "kokoro": {...}}, "status", "sample_rate", ...}
        status engine: "idle" | "loading" | "downloading" | "ok" | "error" | "not_installed"
        Trường "status"/"mode"/"sample_rate"/"progress" ở gốc phản chiếu VieNeu (tương thích bản cũ).
  GET  /v1/voices[?engine=...]       -> {"voices": [{"id","label","engine","lang","gender","grade","custom"}]}
  POST /v1/audio/speech              -> JSON {input, voice?, speed?, response_format: "pcm"|"wav", sample_rate?}
  POST /v1/voices (multipart)        -> name + file: nhân bản giọng (VieNeu)

PCM luôn 24 kHz mono s16le. `speed` (0,5–2,0) chỉ Kokoro dùng. `--fake` sinh sóng sin cho cả hai engine
(tần số khác nhau theo engine/giọng để test phân biệt được).
"""
import argparse
import hashlib
import hmac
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

# Trạng thái từng engine. "status" của VieNeu cũng được phản chiếu ở gốc /health (tương thích bản cũ).
STATE = {"status": "idle", "error": None, "sample_rate": 0, "mode": "", "load_seconds": None, "progress": None}
KSTATE = {"status": "idle", "error": None, "sample_rate": 24000, "load_seconds": None, "progress": None}
ENGINE_STATES = {"vieneu": STATE, "kokoro": KSTATE}
LOAD_LOCK = threading.Lock()
KOKORO = None       # đối tượng kokoro_onnx.Kokoro (None khi --fake)
OUT_RATE = 24000    # mọi engine trả PCM 24 kHz
# Mỗi engine một khóa: VieNeu và Kokoro tổng hợp song song được, không chặn nhau.
VIENEU_LOCK = threading.Lock()
KOKORO_LOCK = threading.Lock()
ENGINE_LOCKS = {"vieneu": VIENEU_LOCK, "kokoro": KOKORO_LOCK}
LAST_USED = {"vieneu": time.time(), "kokoro": time.time()}
IDLE_UNLOAD_SECONDS = 20 * 60   # tự giải phóng engine không dùng (RAM)
PRESETS = []        # danh sách giọng preset của VieNeu, cache một lần khi nạp model
MODEL = None        # đối tượng Vieneu (None khi --fake)
ARGS = None
CUSTOM = {}         # tên giọng tự thêm -> tên file mẫu (trong voices-dir/custom)
FAKE_VOICES = [("Hải Đăng", 220.0), ("Ngọc Lan", 330.0), ("Minh Tâm", 262.0)]
FAKE_KOKORO = [("af_heart", 440.0), ("af_bella", 494.0), ("bf_emma", 523.0), ("bm_george", 587.0)]
# Điểm chất lượng theo VOICES.md của Kokoro-82M (chỉ giọng tiếng Anh).
KOKORO_GRADES = {
    "af_heart": "A", "af_alloy": "C", "af_aoede": "C+", "af_bella": "A-", "af_jessica": "D", "af_kore": "C+",
    "af_nicole": "B-", "af_nova": "C", "af_river": "D", "af_sarah": "C+", "af_sky": "C-",
    "am_adam": "F+", "am_echo": "D", "am_eric": "D", "am_fenrir": "C+", "am_liam": "D", "am_michael": "C+",
    "am_onyx": "D", "am_puck": "C+", "am_santa": "D-",
    "bf_alice": "D", "bf_emma": "B-", "bf_isabella": "C", "bf_lily": "D",
    "bm_daniel": "D", "bm_fable": "C", "bm_george": "C", "bm_lewis": "D+",
}
KOKORO_FILES = ("kokoro-v1.0.fp16.onnx", "kokoro-v1.0.int8.onnx", "kokoro-v1.0.onnx")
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
def load_vieneu():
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
            PRESETS[:] = list(MODEL.list_preset_voices())  # trước enroll: chưa lẫn giọng tự thêm
            enroll_saved_voices()
        STATE["load_seconds"] = round(time.time() - t0, 2)
        STATE["progress"] = None
        LAST_USED["vieneu"] = time.time()
        STATE["status"] = "ok"
        log(f"VieNeu sẵn sàng sau {STATE['load_seconds']} giây (mode={ARGS.mode}, sr={STATE['sample_rate']})")
    except Exception as e:  # noqa: BLE001
        STATE["status"] = "error"
        STATE["error"] = f"{type(e).__name__}: {e}"
        log("Lỗi nạp VieNeu:", STATE["error"])


def split_voice(voice):
    """`kokoro:af_heart` -> ("kokoro","af_heart"); không tiền tố -> VieNeu."""
    voice = (voice or "").strip()
    for eng in ("vieneu", "kokoro"):
        if voice.startswith(eng + ":"):
            return eng, voice[len(eng) + 1:]
    return "vieneu", voice


def vi_voice(vid, label, custom):
    return {"id": "vieneu:" + vid, "label": label, "engine": "vieneu", "lang": "vi", "gender": "", "grade": "", "custom": custom}


def vieneu_voices():
    out = []
    if ARGS.fake:
        out += [vi_voice(n, n, False) for n, _ in FAKE_VOICES]
    elif MODEL is not None:
        out += [vi_voice(vid, label, False) for label, vid in PRESETS if vid not in CUSTOM]
    out += [vi_voice(n, n, True) for n in CUSTOM]
    return out


def kokoro_voice_info(name):
    """`af_heart` -> nhóm (a=Mỹ, b=Anh), giới tính (f/m), điểm. Chỉ giọng tiếng Anh."""
    if len(name) < 4 or name[0] not in "ab" or name[1] not in "fm" or name[2] != "_":
        return None
    return {"id": "kokoro:" + name, "label": name[3:].replace("_", " ").title(), "engine": "kokoro",
            "lang": "en-us" if name[0] == "a" else "en-gb", "gender": "female" if name[1] == "f" else "male",
            "grade": KOKORO_GRADES.get(name, ""), "custom": False}


def kokoro_voices():
    if ARGS.fake:
        names = [n for n, _ in FAKE_KOKORO]
    elif KOKORO is not None:
        names = list(KOKORO.get_voices())
    else:
        return []
    return [v for v in (kokoro_voice_info(n) for n in names) if v]


def list_voices(engine=None):
    out = []
    if engine in (None, "vieneu") and STATE["status"] == "ok":
        out += vieneu_voices()
    if engine in (None, "kokoro") and KSTATE["status"] == "ok":
        out += kokoro_voices()
    return out


def known_voice(voice):
    eng, name = split_voice(voice)
    return any(v["id"] == eng + ":" + name for v in list_voices(eng))


# ---------------------------------------------------------------- Kokoro
def find_kokoro_files():
    d = ARGS.kokoro_dir
    if not d or not os.path.isdir(d):
        return None
    voices = os.path.join(d, "voices-v1.0.bin")
    if not os.path.exists(voices):
        return None
    for n in KOKORO_FILES:  # fp16 ưu tiên
        if os.path.exists(os.path.join(d, n)):
            return os.path.join(d, n), voices
    return None


def kokoro_installed():
    return True if ARGS.fake else find_kokoro_files() is not None


def physical_cores():
    """Xấp xỉ số nhân vật lý (psutil nếu có, không thì một nửa số luồng logic)."""
    try:
        import psutil
        n = psutil.cpu_count(logical=False)
        if n:
            return int(n)
    except Exception:  # noqa: BLE001
        pass
    return max(1, (os.cpu_count() or 2) // 2)


def make_kokoro(Kokoro, model_path, voices_path):
    """Kokoro với ONNX intra_op_num_threads ≈ số nhân vật lý (mặc định ORT dùng cả luồng logic, tranh nhau nhân)."""
    try:
        import onnxruntime as ort
        so = ort.SessionOptions()
        so.intra_op_num_threads = physical_cores()
        sess = ort.InferenceSession(model_path, sess_options=so, providers=["CPUExecutionProvider"])
        return Kokoro.from_session(sess, voices_path)
    except Exception as e:  # noqa: BLE001  (phiên bản kokoro_onnx cũ không có from_session...)
        log("Không đặt được số luồng ONNX cho Kokoro, dùng mặc định:", f"{type(e).__name__}: {e}")
        return Kokoro(model_path, voices_path)


def load_kokoro():
    global KOKORO
    t0 = time.time()
    try:
        if not ARGS.fake:
            files = find_kokoro_files()
            if files is None:
                KSTATE["status"] = "not_installed"
                return
            from kokoro_onnx import Kokoro  # nhập muộn
            KOKORO = make_kokoro(Kokoro, files[0], files[1])
            KSTATE["model"] = os.path.basename(files[0])
        KSTATE["load_seconds"] = round(time.time() - t0, 2)
        LAST_USED["kokoro"] = time.time()
        KSTATE["status"] = "ok"
        log(f"Kokoro sẵn sàng sau {KSTATE['load_seconds']} giây")
    except Exception as e:  # noqa: BLE001
        KSTATE["status"] = "error"
        KSTATE["error"] = f"{type(e).__name__}: {e}"
        log("Lỗi nạp Kokoro:", KSTATE["error"])


def ensure_engine(engine):
    """Bắt đầu nạp engine nếu chưa nạp (không chặn). Trả về trạng thái hiện tại."""
    with LOAD_LOCK:
        st = ENGINE_STATES[engine]
        if engine == "kokoro":
            if st["status"] in ("idle", "not_installed"):
                if kokoro_installed():
                    st["status"], st["error"] = "loading", None
                    threading.Thread(target=load_kokoro, daemon=True).start()
                else:
                    st["status"] = "not_installed"
        elif st["status"] == "idle":
            st["status"] = "loading"
            threading.Thread(target=load_vieneu, daemon=True).start()
        return st["status"]


def unload_idle():
    """Giải phóng engine không dùng quá IDLE_UNLOAD_SECONDS; lần gọi sau sẽ nạp lại (ensure_engine)."""
    global MODEL, KOKORO
    import gc
    now = time.time()
    for eng, st in ENGINE_STATES.items():
        if ARGS.fake or st["status"] != "ok" or now - LAST_USED[eng] < IDLE_UNLOAD_SECONDS:
            continue
        if not ENGINE_LOCKS[eng].acquire(blocking=False):
            continue  # đang tổng hợp
        try:
            with LOAD_LOCK:
                if eng == "vieneu":
                    MODEL = None
                    PRESETS.clear()
                else:
                    KOKORO = None
                st["status"], st["error"] = "idle", None
            log(f"Giải phóng {eng} vì không dùng {IDLE_UNLOAD_SECONDS // 60} phút")
        finally:
            ENGINE_LOCKS[eng].release()
    gc.collect()


def idle_watcher():
    while True:
        time.sleep(60)
        try:
            unload_idle()
        except Exception as e:  # noqa: BLE001
            log("Lỗi giải phóng engine:", e)


def wait_loaded(eng, timeout=300):
    """Chờ engine nạp xong (sau khi bị giải phóng vì rảnh, lần dùng kế tiếp phải nạp lại)."""
    t0 = time.time()
    while ENGINE_STATES[eng]["status"] in ("loading", "downloading") and time.time() - t0 < timeout:
        time.sleep(0.2)


def engine_health():
    out = {}
    for eng, st in ENGINE_STATES.items():
        d = {k: v for k, v in st.items() if k in ("status", "error", "progress", "load_seconds", "model")}
        if eng == "vieneu":
            d["mode"] = ARGS.mode
        out[eng] = d
    return out


def engine_error(engine):
    st = ENGINE_STATES[engine]["status"]
    name = "VieNeu" if engine == "vieneu" else "Kokoro"
    if st == "not_installed":
        return 503, f"Chưa cài thành phần giọng {name}"
    if st == "error":
        return 500, ENGINE_STATES[engine]["error"] or f"Lỗi nạp {name}"
    return 503, f"{name} đang nạp"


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


def to_pcm(audio):
    import numpy as np
    return (np.clip(audio, -1.0, 1.0) * 32767.0).astype("<i2").tobytes()


def fake_audio(text, freq, sample_rate):
    import numpy as np
    secs = max(0.3, min(30.0, len(text) * 0.06))
    t = np.arange(int(sample_rate * secs), dtype=np.float32) / sample_rate
    return 0.3 * np.sin(2 * math.pi * freq * t).astype(np.float32)


def synthesize(text, voice, sample_rate, speed=1.0):
    """Trả về bytes PCM s16le mono ở `sample_rate`. `voice` có thể mang tiền tố engine."""
    import numpy as np
    eng, name = split_voice(voice)
    if eng == "kokoro":
        if ARGS.fake:
            return to_pcm(fake_audio(text, dict(FAKE_KOKORO).get(name or FAKE_KOKORO[0][0], 440.0), sample_rate))
        name = name or "af_heart"
        audio, sr = KOKORO.create(text, voice=name, speed=float(speed), lang="en-gb" if name.startswith("b") else "en-us")
        return to_pcm(resample(np.asarray(audio, dtype=np.float32).reshape(-1), int(sr), sample_rate))
    if ARGS.fake:
        return to_pcm(fake_audio(text, dict(FAKE_VOICES).get(name or FAKE_VOICES[0][0], 220.0), sample_rate))
    audio = MODEL.infer(text, **({"voice": name} if name else {}))
    audio = np.asarray(audio, dtype=np.float32).reshape(-1)
    return to_pcm(resample(audio, int(STATE["sample_rate"]), sample_rate))


def add_voice(name, filename, data):
    safe = "".join(c if c.isalnum() or c in "-_." else "_" for c in os.path.basename(filename or "mau.wav"))
    fn = f"{hashlib.sha1(name.encode('utf-8')).hexdigest()[:8]}_{safe}"
    path = os.path.join(custom_dir(), fn)
    with open(path, "wb") as f:
        f.write(data)
    with VIENEU_LOCK:
        if not ARGS.fake and MODEL is None:  # unload_idle chạy chen vào giữa
            try:
                os.remove(path)
            except OSError:
                pass
            raise RuntimeError("Engine VieNeu vừa bị giải phóng vì rảnh, hãy thử lại sau vài giây")
        if not ARGS.fake:
            MODEL.add_voice(name, path)
        CUSTOM[name] = fn
        save_manifest()


# ---------------------------------------------------------------- HTTP
TOKEN = ""  # Bearer token do BookUp sinh mỗi lần chạy, truyền qua biến môi trường BOOKUP_SIDECAR_TOKEN


def check_request(headers, token, port=None):
    """Trả (mã, thông báo) nếu phải từ chối yêu cầu, None nếu hợp lệ.

    - Có header Origin (trình duyệt gọi chéo trang) → 403.
    - Host không phải localhost/127.0.0.1 (DNS rebinding) → 403.
    - Thiếu/sai `Authorization: Bearer <token>` → 401 (so sánh hằng thời gian).
    """
    if headers.get("Origin") is not None:
        return 403, "Không nhận yêu cầu từ trình duyệt"
    host = (headers.get("Host") or "").rsplit(":", 1)[0].strip("[]").lower()
    if host not in ("127.0.0.1", "localhost", "::1"):
        return 403, "Host không hợp lệ"
    got = headers.get("Authorization") or ""
    scheme, _, cred = got.partition(" ")
    ok = scheme.lower() == "bearer" and bool(token) and hmac.compare_digest(cred.strip().encode("utf-8"), token.encode("utf-8"))
    if not ok:
        return 401, "Thiếu hoặc sai token"
    return None


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "BookUpVoice/2.0"

    def _guard(self):
        """True nếu được phép xử lý; nếu không đã trả lỗi. Kết nối được đóng sau khi từ chối."""
        bad = check_request(self.headers, TOKEN)
        if bad is None:
            return True
        self.close_connection = True
        self._error(*bad)
        return False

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
        self._json(code, {"error": {"message": message, "type": "bookup_voice_error"}})

    def _read_body(self):
        n = int(self.headers.get("Content-Length") or 0)
        if n > 64 * 1024 * 1024:
            raise ValueError("Nội dung quá lớn")
        return self.rfile.read(n) if n else b""

    def do_GET(self):
        if not self._guard():
            return
        path, _, query = self.path.partition("?")
        q = dict(kv.split("=", 1) for kv in query.split("&") if "=" in kv)
        if path == "/health":
            if q.get("load") in ENGINE_STATES:
                ensure_engine(q["load"])
            body = dict(STATE)  # gốc phản chiếu VieNeu (tương thích bản cũ)
            body["engines"] = engine_health()
            self._json(200, body)
        elif path == "/v1/voices":
            eng = q.get("engine") or None
            if eng is not None and eng not in ENGINE_STATES:
                return self._error(400, "engine phải là vieneu hoặc kokoro")
            if eng is not None:
                ensure_engine(eng)
                if ENGINE_STATES[eng]["status"] != "ok":
                    return self._error(*engine_error(eng))
            self._json(200, {"voices": list_voices(eng)})
        else:
            self._error(404, "Không có đường dẫn này")

    def do_POST(self):
        if not self._guard():
            return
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
        sr = int(req.get("sample_rate") or OUT_RATE)
        if sr not in (24000, 48000):
            return self._error(400, "sample_rate chỉ hỗ trợ 24000 hoặc 48000")
        try:
            speed = float(req.get("speed") or 1.0)
        except (TypeError, ValueError):
            return self._error(400, "speed không hợp lệ")
        speed = min(2.0, max(0.5, speed))
        voice = str(req.get("voice") or "").strip()
        eng, _name = split_voice(voice)
        ensure_engine(eng)
        wait_loaded(eng)
        if ENGINE_STATES[eng]["status"] != "ok":
            return self._error(*engine_error(eng))
        fallback = ""
        if voice and not known_voice(voice):
            # Mỗi model có bộ giọng riêng (Nano không có "Hải Đăng"): đổi model không được làm hỏng việc đọc.
            log(f"Giọng '{voice}' không có ở model này, dùng giọng mặc định")
            fallback, voice = voice, eng + ":"
        t0 = time.time()
        with ENGINE_LOCKS[eng]:
            if ENGINE_STATES[eng]["status"] != "ok":  # bị giải phóng ngay trước khi lấy khóa
                return self._error(*engine_error(eng))
            pcm = synthesize(text, voice, sr, speed)
            LAST_USED[eng] = time.time()
        dur = len(pcm) / 2 / sr
        log(f"speech {len(text)} ký tự -> {dur:.1f}s audio trong {time.time() - t0:.2f}s (voice={voice or 'mặc định'}, speed={speed:g})")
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
        ensure_engine("vieneu")
        wait_loaded("vieneu")  # sau khi bị giải phóng vì rảnh, phải chờ nạp lại như _speech()
        if STATE["status"] != "ok":
            return self._error(*engine_error("vieneu"))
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
        name = split_voice(name)[1]  # chấp nhận "vieneu:Tên"
        if any(v["id"] == "vieneu:" + name and not v["custom"] for v in list_voices("vieneu")):
            return self._error(400, f"Tên '{name}' trùng với giọng có sẵn")
        try:
            add_voice(name, fname, data)
        except Exception as e:  # noqa: BLE001
            return self._error(400, f"Không nhân bản được giọng: {type(e).__name__}: {e}")
        self._json(200, {"voices": list_voices("vieneu")})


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
    global ARGS, TOKEN
    for stream in (sys.stdout, sys.stderr):  # log tiếng Việt không được làm sập server trên console cp1252
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError):
            pass
    ap = argparse.ArgumentParser(description="Sidecar giọng đọc (VieNeu + Kokoro) cho BookUp")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8000)
    ap.add_argument("--mode", default="v3turbo", choices=["v3turbo", "v3nano"])
    ap.add_argument("--precision", default="fp32", choices=["fp32", "int8"])
    ap.add_argument("--voices-dir", default="voices")
    ap.add_argument("--parent-pid", type=int, default=0)
    ap.add_argument("--size-hint-mb", type=int, default=450, help="Dung lượng mô hình ước lượng (MB) để tính % tải")
    ap.add_argument("--kokoro-dir", default="", help="Thư mục chứa kokoro-v1.0.fp16.onnx và voices-v1.0.bin")
    ap.add_argument("--preload", default="", help="Engine nạp ngay khi khởi động (vieneu,kokoro); mặc định nạp lười")
    ap.add_argument("--fake", action="store_true", help="Sinh sóng sin cho cả hai engine, không cần mô hình (để test)")
    ARGS = ap.parse_args()
    if ARGS.host not in ("127.0.0.1", "localhost", "::1"):
        sys.exit("Sidecar chỉ được nghe trên localhost")
    TOKEN = os.environ.get("BOOKUP_SIDECAR_TOKEN", "").strip()
    if len(TOKEN) < 32:
        sys.exit("Thiếu biến môi trường BOOKUP_SIDECAR_TOKEN (>= 32 ký tự): sidecar không chạy khi không có token")
    os.environ.pop("BOOKUP_SIDECAR_TOKEN", None)  # không để lọt sang tiến trình con
    STATE["mode"] = ARGS.mode
    os.makedirs(ARGS.voices_dir, exist_ok=True)
    if ARGS.parent_pid:
        threading.Thread(target=watch_parent, args=(ARGS.parent_pid,), daemon=True).start()
    threading.Thread(target=idle_watcher, daemon=True).start()
    srv = ThreadingHTTPServer((ARGS.host, ARGS.port), Handler)
    srv.daemon_threads = True
    log(f"Nghe tại http://{ARGS.host}:{ARGS.port} (fake={ARGS.fake})")
    for eng in [e for e in ARGS.preload.split(",") if e in ENGINE_STATES]:
        ensure_engine(eng)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
