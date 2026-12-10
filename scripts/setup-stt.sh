#!/bin/bash
# Cài nhận dạng giọng nói tiếng Việt offline: PhoWhisper-medium (VinAI, BSD-3-Clause) chạy bằng faster-whisper (CTranslate2, int8, CPU).
# Cài vào ~/Library/Application Support/Jarvis/stt. Tự chứa: không cần brew/python có sẵn. Jarvis (màn hình Cài đặt lần đầu) gọi script này.
# Model gốc được chuyển sang CTranslate2 int8 ngay trên máy (~800 MB), rồi xoá bản gốc và công cụ chuyển đổi cho nhẹ.
set -euo pipefail
BASE="$HOME/Library/Application Support/Jarvis"
DIR="$BASE/stt"
MODEL="$DIR/phowhisper-medium-ct2"
mkdir -p "$DIR" "$BASE/bin"
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
export UV_NATIVE_TLS=1 UV_HTTP_TIMEOUT=120              # dùng chứng chỉ của macOS (mạng công ty có proxy kiểm tra SSL)
export HF_HUB_DISABLE_XET=1 HF_HUB_ETAG_TIMEOUT=30 HF_HUB_DOWNLOAD_TIMEOUT=60 HF_HUB_DISABLE_TELEMETRY=1

# Mạng chập chờn (proxy công ty, tải đứt giữa chừng): thử lại vài lần.
retry() { local i; for i in 1 2 3 4 5 6; do "$@" && return 0; echo "Thử lại ($i)…"; sleep 3; done; return 1; }

UV="$(command -v uv || true)"
if [ -z "$UV" ]; then
  UV="$BASE/bin/uv"
  if [ ! -x "$UV" ]; then
    echo "[1/5] Tải công cụ cài đặt (uv)…"
    case "$(uname -m)" in arm64) T=aarch64-apple-darwin ;; *) T=x86_64-apple-darwin ;; esac
    curl -fL --retry 5 --retry-delay 2 "https://github.com/astral-sh/uv/releases/latest/download/uv-$T.tar.gz" \
      | tar -xz -C "$BASE/bin" --strip-components=1
  fi
else
  echo "[1/5] Dùng uv có sẵn"
fi

echo "[2/5] Tạo môi trường Python 3.12…"
[ -x "$DIR/venv/bin/python" ] || "$UV" venv --python 3.12 "$DIR/venv"
retry "$UV" pip install --python "$DIR/venv/bin/python" "faster-whisper>=1.1" numpy

if [ ! -f "$MODEL/model.bin" ]; then
  echo "[3/5] Tải PhoWhisper-medium (lần đầu ~3 GB, chỉ tải một lần)…"
  CONV="$DIR/convert-venv"
  [ -x "$CONV/bin/python" ] || "$UV" venv --python 3.12 "$CONV"
  # Tải model gốc từ Hugging Face bằng curl (dùng chứng chỉ hệ thống, tải tiếp được nếu đứt), song song với công cụ chuyển đổi.
  SRC="$DIR/phowhisper-medium-src"
  mkdir -p "$SRC"
  (
    for f in config.json generation_config.json preprocessor_config.json tokenizer.json tokenizer_config.json \
             vocab.json merges.txt normalizer.json added_tokens.json special_tokens_map.json pytorch_model.bin; do
      curl -fL -# --retry 8 --retry-all-errors --retry-delay 2 -C - -o "$SRC/$f" "https://huggingface.co/vinai/PhoWhisper-medium/resolve/main/$f"
    done
  ) &
  DL=$!
  trap 'kill $DL 2>/dev/null' EXIT
  # Công cụ chuyển đổi (chỉ dùng một lần rồi xoá). torch lấy từ máy chủ của PyTorch (nhanh hơn PyPI);
  # --no-deps: không kéo networkx/setuptools (không cần để chuyển model, và hay bị proxy công ty chặn).
  retry "$UV" pip install --python "$CONV/bin/python" ctranslate2 transformers sympy
  retry "$UV" pip install --python "$CONV/bin/python" --no-deps --index-url https://download.pytorch.org/whl/cpu torch
  wait $DL
  trap - EXIT
  echo "[4/5] Chuyển model sang dạng gọn (int8)…"
  rm -rf "$MODEL.tmp"
  HF_HUB_OFFLINE=1 "$CONV/bin/ct2-transformers-converter" --model "$SRC" \
    --output_dir "$MODEL.tmp" --quantization int8 \
    --copy_files tokenizer.json preprocessor_config.json
  mv "$MODEL.tmp" "$MODEL"
  rm -rf "$CONV" "$SRC"              # bỏ bản gốc 3 GB và torch: chỉ giữ model đã chuyển
else
  echo "[3/5] Model đã có sẵn"
  echo "[4/5] Bỏ qua chuyển đổi"
fi

echo "[5/5] Kiểm tra model…"
"$DIR/venv/bin/python" - "$MODEL" <<'PY'
import sys, numpy as np
from faster_whisper import WhisperModel
m = WhisperModel(sys.argv[1], device="cpu", compute_type="int8")
segs, _ = m.transcribe(np.zeros(16000, dtype=np.float32), language="vi")
list(segs)
print("ok")
PY
touch "$DIR/.installed"
echo "DONE"
