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
cp voice/voice_server.py "$APP/Contents/Resources/voice_server.py"
cp scripts/setup-voice.sh "$APP/Contents/Resources/setup-voice.sh"
codesign --force --deep --sign - "$APP"
echo "OK -> $APP   (mở bằng: open $APP)"
