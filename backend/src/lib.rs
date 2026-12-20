//! Phần dùng chung của JarvisTerminal cho Windows và Linux: lõi PTY, trạng thái và cài đặt.
//! Phần hiểu lệnh / đọc hiểu màn hình nằm ở `jarvis_core::brain`, dùng chung với bản macOS.
//! Giao diện native nằm ngoài crate này: `linux/` (GTK4) dùng trực tiếp, `windows/` (WinUI 3) qua `ffi`.

pub mod agent;
pub mod ansi;
pub mod complete;
pub mod engine;
pub mod ffi;
pub mod files;
pub mod pty;
pub mod session;
pub mod settings;

/// "Bộ não" dùng chung với bản macOS (core/src/brain).
pub use jarvis_core::brain;
pub use engine::{Engine, HostAction, NamedKey, Phase, Snapshot};
