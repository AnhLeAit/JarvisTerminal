#!/usr/bin/env python3
"""Máy chủ TTS cục bộ (127.0.0.1) bọc VieNeu-TTS v3 Turbo. Jarvis gọi: POST /tts {"text": "..."} -> WAV."""
import io, json, os, sys, threading, time, wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import numpy as np
from vieneu import Vieneu

PORT = int(os.environ.get("JARVIS_TTS_PORT", "8765"))
VOICE = os.environ.get("JARVIS_TTS_VOICE", "Hải Đăng")
SR = 48000

tts = Vieneu()
lock = threading.Lock()


def to_wav(audio) -> bytes:
    a = np.asarray(audio, dtype=np.float32).reshape(-1)
    pcm = (np.clip(a, -1, 1) * 32767).astype("<i2").tobytes()
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm)
    return buf.getvalue()


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        self.send_response(200 if self.path == "/health" else 404)
        self.end_headers()
        if self.path == "/health":
            self.wfile.write(b"ok")

    def do_POST(self):
        if self.path != "/tts":
            self.send_response(404); self.end_headers(); return
        try:
            n = int(self.headers.get("Content-Length", "0"))
            req = json.loads(self.rfile.read(n) or b"{}")
            text = (req.get("text") or "").strip()
            with lock:
                audio = tts.infer(text, voice=req.get("voice") or VOICE)
            body = to_wav(audio)
            self.send_response(200)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except Exception as e:  # noqa: BLE001
            msg = str(e).encode()
            self.send_response(500); self.send_header("Content-Length", str(len(msg))); self.end_headers()
            self.wfile.write(msg)


def watch_parent():
    ppid = os.getppid()
    while True:
        time.sleep(2)
        if os.getppid() != ppid:   # Jarvis đã thoát
            os._exit(0)


if __name__ == "__main__":
    threading.Thread(target=watch_parent, daemon=True).start()
    srv = ThreadingHTTPServer(("127.0.0.1", PORT), H)
    print("ready", flush=True)
    srv.serve_forever()
