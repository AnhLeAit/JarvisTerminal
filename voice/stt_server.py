#!/usr/bin/env python3
"""Máy chủ nhận dạng giọng nói cục bộ (127.0.0.1) bọc PhoWhisper-medium (faster-whisper, GPU Apple hoặc CPU).

Jarvis gọi: POST /stt, thân là PCM float32 little-endian, mono, 16 kHz -> {"text": "..."}.
Chỉ nghe trên 127.0.0.1, không gửi gì ra ngoài.
"""
import json, os, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import numpy as np
from faster_whisper import WhisperModel

PORT = int(os.environ.get("JARVIS_STT_PORT", "8766"))
BASE = os.path.expanduser("~/Library/Application Support/Jarvis/stt")
MODEL = os.environ.get("JARVIS_STT_MODEL", os.path.join(BASE, "phowhisper-medium-ct2"))
# Gợi ý từ vựng: tên trợ lý và phím hay dùng, để không nghe "Kiro" thành "Ki rô"...
# Câu Whisper hay "bịa" ra khi chỉ có tiếng ồn (học từ phụ đề video).
HALLUCINATIONS = ("subscribe", "đăng ký kênh", "theo dõi kênh", "cảm ơn các bạn đã xem", "cảm ơn các bạn đã theo dõi",
                  "hẹn gặp lại các bạn", "ghiền mì gõ", "like và share")
# Kèm các lệnh tiếng Việt hay dùng: phòng ồn thì mô hình bám vào các cụm này ("toàn màn hình" từng bị nghe thành "tên mạnh hiền").
PROMPT = ("Jarvis, Kiro, Claude, gõ, enter, escape, tab, mở, đóng phiên, đọc lại, đọc trạng thái, phóng to, "
          "toàn màn hình, thu nhỏ, lại đây, chạy lại đây, nói gì đi, thư mục, dừng lại, tiếp tục.")

def load_model():
    # GPU Apple (Metal) nhanh gấp ~3-4 lần CPU (đo trên M5: ~0,8 s so với ~3 s cho một câu lệnh); lỗi thì dùng CPU.
    try:
        return WhisperModel(MODEL, device="mps", compute_type="int8")
    except Exception:  # noqa: BLE001
        return WhisperModel(MODEL, device="cpu", compute_type="int8", cpu_threads=max(2, (os.cpu_count() or 4) - 2))


model = load_model()
lock = threading.Lock()


def transcribe(audio: np.ndarray) -> str:
    if audio.size < 1600:            # < 0,1 giây: không có gì để nghe
        return ""
    with lock:
        segs, _ = model.transcribe(
            audio, language="vi", beam_size=1, temperature=0.0,
            initial_prompt=PROMPT, condition_on_previous_text=False,
            # PhoWhisper gần như không báo "không có tiếng nói" và hay bịa câu khi chỉ có tiếng ồn:
            # lọc bằng Silero VAD (có sẵn trong faster-whisper) trước khi nhận dạng.
            vad_filter=True, vad_parameters=dict(min_silence_duration_ms=500),
            without_timestamps=True,
        )
        out = []
        for s in segs:
            t = s.text.strip()
            if any(h in t.lower() for h in HALLUCINATIONS):
                continue
            out.append(t)
        return " ".join(out).strip()


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        self.send_response(200 if self.path == "/health" else 404)
        self.end_headers()
        if self.path == "/health":
            self.wfile.write(b"ok")

    def do_POST(self):
        if self.path != "/stt":
            self.send_response(404); self.end_headers(); return
        try:
            n = int(self.headers.get("Content-Length", "0"))
            audio = np.frombuffer(self.rfile.read(n), dtype="<f4").astype(np.float32)
            t = time.time()
            text = transcribe(audio)
            body = json.dumps({"text": text, "seconds": round(time.time() - t, 3)}, ensure_ascii=False).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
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
    transcribe(np.zeros(16000, dtype=np.float32))   # nạp sẵn để lệnh đầu tiên không chậm
    srv = ThreadingHTTPServer(("127.0.0.1", PORT), H)
    print("ready", flush=True)
    srv.serve_forever()
