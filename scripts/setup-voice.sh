#!/bin/bash
# Cài giọng đọc cục bộ VieNeu-TTS (miễn phí, offline, CPU) vào ~/Library/Application Support/Jarvis/voice.
# Tự chứa: không cần brew/python có sẵn. Jarvis (Cài đặt > Giọng đọc) gọi script này; cũng chạy tay được.
set -euo pipefail
DIR="$HOME/Library/Application Support/Jarvis/voice"
mkdir -p "$DIR/bin"
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

UV="$(command -v uv || true)"
if [ -z "$UV" ]; then
  UV="$DIR/bin/uv"
  if [ ! -x "$UV" ]; then
    echo "[1/4] Tải công cụ cài đặt (uv)…"
    case "$(uname -m)" in arm64) T=aarch64-apple-darwin ;; *) T=x86_64-apple-darwin ;; esac
    curl -fL --retry 5 --retry-delay 2 "https://github.com/astral-sh/uv/releases/latest/download/uv-$T.tar.gz" \
      | tar -xz -C "$DIR/bin" --strip-components=1
  fi
else
  echo "[1/4] Dùng uv có sẵn"
fi

echo "[2/4] Tạo môi trường Python 3.12…"
[ -x "$DIR/venv/bin/python" ] || "$UV" venv --python 3.12 "$DIR/venv"

echo "[3/4] Cài thư viện VieNeu-TTS…"
"$UV" pip install --python "$DIR/venv/bin/python" vieneu numpy

echo "[4/4] Tải model giọng nói (lần đầu, vài trăm MB)…"
HF_HUB_DISABLE_XET=1 HF_HUB_ETAG_TIMEOUT=30 HF_HUB_DOWNLOAD_TIMEOUT=60 "$DIR/venv/bin/python" - <<'PY'
from vieneu import Vieneu
t = Vieneu()
a = t.infer("Xin chào, tôi là Jarvis.", voice="Hải Đăng")
print("ok, samples:", len(a))
PY
touch "$DIR/.installed"
echo "DONE"
