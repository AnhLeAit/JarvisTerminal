#!/usr/bin/env bash
# Chạy app theo hệ điều hành.
# Dùng: ./scripts/run.sh <mac|linux|windows> [hành động] [tuỳ chọn]
#   mac      -> ./run.sh            (run | build | dev | test | clean)
#   linux    -> scripts/linux.sh    (run | dev | build | test | install | uninstall | deps | clean)
#   windows  -> scripts/windows.cmd (run | dev | build | publish | test | clean, thêm -Arch x64|arm64)
# Không ghi hành động thì là "run" (build nếu mã nguồn đổi rồi mở app).
# Không ghi hệ điều hành thì dùng hệ điều hành của máy đang chạy.
# Ví dụ: ./scripts/run.sh mac dev   ./scripts/run.sh linux build   ./scripts/run.sh windows publish -Arch arm64
set -euo pipefail
cd "$(dirname "$0")/.."

host() {
  case "$(uname -s)" in
    Darwin) echo mac ;;
    Linux) echo linux ;;
    MINGW*|MSYS*|CYGWIN*) echo windows ;;
    *) echo unknown ;;
  esac
}

usage() { sed -n '2,10p' "$0"; }

case "${1:-}" in
  -h|--help|help) usage; exit 0 ;;
  mac|macos|darwin|osx|linux|windows|win|win32|win64) os="$1"; shift ;;
  "") os="$(host)" ;;
  -*|run|dev|build|test|clean|install|uninstall|deps|publish) os="$(host)" ;;   # bỏ qua tên hệ điều hành
  *) echo "Hệ điều hành không hợp lệ: $1 (chọn mac, linux hoặc windows)" >&2; usage >&2; exit 1 ;;
esac

case "$os" in
  mac|macos|darwin|osx)
    [ "$(host)" = mac ] || { echo "Bản macOS chỉ chạy được trên macOS." >&2; exit 1; }
    exec ./run.sh "$@" ;;
  linux)
    [ "$(host)" = linux ] || { echo "Bản Linux cần chạy trên Linux (cần GTK4 + libadwaita)." >&2; exit 1; }
    exec ./scripts/linux.sh "$@" ;;
  windows|win|win32|win64)
    if [ "$(host)" != windows ]; then
      echo "Bản Windows cần chạy trên Windows (Git Bash, hoặc dùng scripts\\windows.cmd trong cmd / PowerShell)." >&2
      exit 1
    fi
    exec cmd.exe //c "scripts\\windows.cmd" "$@" ;;
  *) echo "Không nhận ra hệ điều hành của máy này." >&2; exit 1 ;;
esac
