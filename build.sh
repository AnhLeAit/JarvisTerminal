#!/bin/bash
# Build lõi Rust + app SwiftUI và đóng gói build/JarvisTerminal.app
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"

(cd core && cargo build --release)
swift build -c release

APP=build/JarvisTerminal.app
rm -rf build/Jarvis.app build/T-Javis.app "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp .build/release/Jarvis "$APP/Contents/MacOS/JarvisTerminal"
cp Resources/Info.plist "$APP/Contents/Info.plist"
# Icon Liquid Glass (.icon -> Assets.car); lỗi thì dùng AppIcon.icns dựng sẵn.
ICONOUT="$(mktemp -d)"
if xcrun actool "$PWD/Resources/AppIcon.icon" --compile "$ICONOUT" --platform macosx --minimum-deployment-target 26.0 \
     --app-icon AppIcon --output-partial-info-plist "$ICONOUT/partial.plist" >/dev/null 2>&1 && [ -f "$ICONOUT/Assets.car" ]; then
  cp "$ICONOUT/Assets.car" "$APP/Contents/Resources/Assets.car"
  cp "$ICONOUT/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
else
  echo "actool lỗi, dùng AppIcon.icns dựng sẵn"
  cp Resources/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
fi
rm -rf "$ICONOUT"
cp Resources/MomoQR.png "$APP/Contents/Resources/MomoQR.png"
cp Resources/WiseQR.png "$APP/Contents/Resources/WiseQR.png"
cp Resources/AboutPicture.png "$APP/Contents/Resources/AboutPicture.png"
cp voice/voice_server.py "$APP/Contents/Resources/voice_server.py"
cp scripts/setup-voice.sh "$APP/Contents/Resources/setup-voice.sh"
cp voice/stt_server.py "$APP/Contents/Resources/stt_server.py"
cp scripts/setup-stt.sh "$APP/Contents/Resources/setup-stt.sh"
# Ký bằng chứng chỉ cố định để macOS nhớ quyền Micro / Nhận dạng giọng nói qua các lần build.
# Ký ad-hoc (-) đổi danh tính mỗi lần build nên lần nào cũng bị hỏi lại quyền.
SIGN_ID="${SIGN_ID:-$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' '/Apple Development|Developer ID Application/ {print $2; exit}')}"
if [ -n "$SIGN_ID" ]; then
  codesign --force --deep --sign "$SIGN_ID" "$APP"
else
  echo "Không tìm thấy chứng chỉ ký, dùng ad-hoc (sẽ bị hỏi quyền lại sau mỗi lần build)"
  codesign --force --deep --sign - "$APP"
fi
echo "OK -> $APP   (mở bằng: open $APP)"
