#!/usr/bin/env bash
# App Linux (Rust + GTK4 + libadwaita).
# Dùng: ./scripts/linux.sh [run|dev|build|test|install|uninstall|deps|clean]
#   run        Build bản release (nếu mã nguồn đổi) rồi mở app        (mặc định)
#   dev        Build bản debug rồi chạy, in log ra terminal
#   build      Build bản release: target/release/jarvis-terminal
#   test       Chạy test của core và backend
#   install    Cài vào ~/.local (có mục trong menu ứng dụng); đổi chỗ bằng PREFIX=...
#   uninstall  Gỡ bản đã cài
#   deps       Cài thư viện cần thiết (apt / dnf / pacman / zypper cần sudo; macOS: brew)
#   clean      Xoá thư mục build target/
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
BIN=target/release/jarvis-terminal
PREFIX="${PREFIX:-$HOME/.local}"

need_rust() {
  command -v cargo >/dev/null || { echo "Chưa có Rust. Cài: curl https://sh.rustup.rs -sSf | sh"; exit 1; }
}

need_gtk() {
  if ! pkg-config --atleast-version=4.12 gtk4 2>/dev/null || ! pkg-config --atleast-version=1.5 libadwaita-1 2>/dev/null; then
    echo "Cần GTK 4.12+ và libadwaita 1.5+ (bản dev). Chạy: $0 deps"
    exit 1
  fi
}

# Có file nguồn nào mới hơn bản build không.
stale() {
  [ -x "$BIN" ] || return 0
  [ -n "$(find core/src core/Cargo.toml backend linux Cargo.toml Resources -type f -newer "$BIN" -not -path '*/target/*' 2>/dev/null | head -1)" ]
}

build() {
  need_rust
  need_gtk
  cargo build -p jarvis-linux --release
}

deps() {
  if command -v apt-get >/dev/null; then
    sudo apt-get update
    sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev speech-dispatcher
  elif command -v dnf >/dev/null; then
    sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel speech-dispatcher-utils
  elif command -v pacman >/dev/null; then
    sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita speech-dispatcher
  elif command -v zypper >/dev/null; then
    sudo zypper install -y gcc pkgconf gtk4-devel libadwaita-devel speech-dispatcher
  elif [ "$(uname -s)" = Darwin ] && command -v brew >/dev/null; then
    # Chạy thử bản GTK trên macOS: giọng đọc dùng lệnh `say` có sẵn.
    brew install pkgconf gtk4 libadwaita
  else
    echo "Không nhận ra trình quản lý gói. Cần cài: GTK 4.12+ (dev), libadwaita 1.5+ (dev), pkg-config, speech-dispatcher."
    exit 1
  fi
  command -v cargo >/dev/null || echo "Còn thiếu Rust: curl https://sh.rustup.rs -sSf | sh"
}

warn_voice() {
  command -v spd-say >/dev/null || { [ "$(uname -s)" = Darwin ] && command -v say >/dev/null; } || command -v espeak-ng >/dev/null || command -v espeak >/dev/null ||
    echo "Lưu ý: chưa có giọng đọc (speech-dispatcher hoặc espeak-ng), app sẽ hiện chữ thay vì đọc to."
}

case "${1:-run}" in
  run)
    stale && build
    warn_voice
    pkill -x jarvis-terminal 2>/dev/null || true
    nohup "$BIN" >/dev/null 2>&1 &
    echo "Đã mở JarvisTerminal (pid $!)." ;;
  dev)
    need_rust
    need_gtk
    warn_voice
    cargo build -p jarvis-linux
    exec target/debug/jarvis-terminal ;;
  build) build ;;
  test)
    need_rust
    (cd core && cargo test --release)
    cargo test -p jarvis-backend -- --test-threads=1 ;;
  install)
    stale && build
    install -Dm755 "$BIN" "$PREFIX/bin/jarvis-terminal"
    install -Dm644 linux/data/dev.jarvis.JarvisTerminal.desktop "$PREFIX/share/applications/dev.jarvis.JarvisTerminal.desktop"
    install -Dm644 linux/data/dev.jarvis.JarvisTerminal.png "$PREFIX/share/icons/hicolor/256x256/apps/dev.jarvis.JarvisTerminal.png"
    command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
    echo "Đã cài vào $PREFIX. Mở từ menu ứng dụng hoặc chạy: jarvis-terminal" ;;
  uninstall)
    rm -f "$PREFIX/bin/jarvis-terminal" \
          "$PREFIX/share/applications/dev.jarvis.JarvisTerminal.desktop" \
          "$PREFIX/share/icons/hicolor/256x256/apps/dev.jarvis.JarvisTerminal.png"
    echo "Đã gỡ khỏi $PREFIX. Cài đặt của app vẫn còn ở ~/.config/JarvisTerminal." ;;
  deps) deps ;;
  clean) cargo clean ;;
  *) sed -n '2,12p' "$0"; exit 1 ;;
esac
