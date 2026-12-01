"""Test xác thực của sidecar: python -m unittest sidecar/test_voice_server_auth.py (chạy --fake, không cần mô hình)."""
import http.client
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOKEN = "t" * 64


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class AuthTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.port = free_port()
        cls.tmp = tempfile.TemporaryDirectory()
        env = dict(os.environ, BOOKUP_SIDECAR_TOKEN=TOKEN, PYTHONUTF8="1")
        cls.proc = subprocess.Popen(
            [sys.executable, "-I", os.path.join(HERE, "voice_server.py"), "--fake", "--port", str(cls.port),
             "--voices-dir", cls.tmp.name],
            env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        for _ in range(100):
            try:
                socket.create_connection(("127.0.0.1", cls.port), 0.2).close()
                break
            except OSError:
                time.sleep(0.1)

    @classmethod
    def tearDownClass(cls):
        cls.proc.kill()
        cls.proc.wait()
        cls.tmp.cleanup()

    def req(self, method, path, headers=None, body=None):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request(method, path, body=body, headers=headers or {})
        r = c.getresponse()
        data = r.read()
        c.close()
        return r.status, data

    def test_khong_token_401(self):
        self.assertEqual(self.req("GET", "/health")[0], 401)
        self.assertEqual(self.req("POST", "/v1/audio/speech", body=b"{}")[0], 401)
        self.assertEqual(self.req("POST", "/v1/voices", body=b"")[0], 401)

    def test_sai_token_401(self):
        self.assertEqual(self.req("GET", "/health", {"Authorization": "Bearer sai"})[0], 401)
        self.assertEqual(self.req("GET", "/health", {"Authorization": TOKEN})[0], 401)

    def test_dung_token_200(self):
        st, data = self.req("GET", "/health", {"Authorization": "Bearer " + TOKEN})
        self.assertEqual(st, 200)
        self.assertIn("engines", json.loads(data))

    def test_origin_bi_tu_choi_ke_ca_co_token(self):
        h = {"Authorization": "Bearer " + TOKEN, "Origin": "https://evil.example"}
        self.assertEqual(self.req("GET", "/health", h)[0], 403)

    def test_host_la_bi_tu_choi(self):
        h = {"Authorization": "Bearer " + TOKEN, "Host": "evil.example"}
        self.assertEqual(self.req("GET", "/health", h)[0], 403)

    def test_khong_token_khong_chay(self):
        env = {k: v for k, v in os.environ.items() if k != "BOOKUP_SIDECAR_TOKEN"}
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "voice_server.py"), "--fake", "--port", str(free_port()),
                            "--voices-dir", self.tmp.name], env=env, capture_output=True, timeout=30)
        self.assertNotEqual(r.returncode, 0)


class AddVoiceTest(unittest.TestCase):
    """add_voice gọi trực tiếp (không cần mô hình): engine bị gỡ giữa chừng phải báo lỗi rõ, không AttributeError."""

    def setUp(self):
        sys.path.insert(0, HERE)
        import argparse
        import voice_server as vs
        self.vs = vs
        self.tmp = tempfile.TemporaryDirectory()
        self._saved = (vs.ARGS, vs.MODEL, dict(vs.CUSTOM), vs.custom_dir)
        vs.ARGS = argparse.Namespace(fake=False)
        vs.MODEL = None
        vs.CUSTOM.clear()
        vs.custom_dir = lambda: self.tmp.name

    def tearDown(self):
        vs = self.vs
        vs.ARGS, vs.MODEL, custom, vs.custom_dir = self._saved
        vs.CUSTOM.clear()
        vs.CUSTOM.update(custom)
        self.tmp.cleanup()

    def test_engine_bi_go_giua_chung_bao_loi_ro(self):
        with self.assertRaises(RuntimeError) as cm:
            self.vs.add_voice("Giong", "mau.wav", b"RIFF")
        self.assertIn("giải phóng", str(cm.exception))
        self.assertNotIn("Giong", self.vs.CUSTOM)
        self.assertEqual(os.listdir(self.tmp.name), [])  # file mẫu đã được dọn

    def test_engine_con_thi_them_duoc(self):
        added = []
        self.vs.MODEL = type("M", (), {"add_voice": lambda _s, n, p: added.append((n, p))})()
        self.vs.save_manifest = lambda: None
        self.vs.add_voice("Giong", "mau.wav", b"RIFF")
        self.assertEqual(added[0][0], "Giong")
        self.assertIn("Giong", self.vs.CUSTOM)


if __name__ == "__main__":
    unittest.main()
