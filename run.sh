#!/bin/bash
# Dùng: ./run.sh [build|run|dev|test|clean]
#   build  Build lõi Rust + app, đóng gói build/JarvisTerminal.app
#   run    Build (nếu mã nguồn đổi) rồi mở app           (mặc định)
#   dev    Build rồi chạy trực tiếp, in log ra terminal
#   test   Chạy test của lõi Rust
#   clean  Xoá mọi thư mục build
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
APP=build/JarvisTerminal.app

stale() {
  [ -x "$APP/Contents/MacOS/JarvisTerminal" ] || return 0
  [ -n "$(find core/src core/Cargo.toml Sources Package.swift Resources -type f -newer "$APP/Contents/MacOS/JarvisTerminal" 2>/dev/null | head -1)" ]
}

case "${1:-run}" in
  build) ./build.sh ;;
  run)
    stale && ./build.sh
    pkill -x JarvisTerminal 2>/dev/null || true
    open "$APP" ;;
  dev)
    stale && ./build.sh
    pkill -x JarvisTerminal 2>/dev/null || true
    exec "$APP/Contents/MacOS/JarvisTerminal" ;;
  test) (cd core && cargo test --release) ;;
  clean) rm -rf build .build core/target ;;
  *) sed -n '2,7p' "$0"; exit 1 ;;
esac
