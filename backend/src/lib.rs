//! Phần dùng chung của JarvisTerminal cho Windows và Linux: lõi PTY, hiểu lệnh, trạng thái và cài đặt.
//! Giao diện native nằm ngoài crate này: `linux/` (GTK4) dùng trực tiếp, `windows/` (WinUI 3) qua `ffi`.

pub mod ansi;
pub mod brain;
pub mod catalog;
pub mod engine;
pub mod ffi;
pub mod pty;
pub mod settings;

pub use engine::{Engine, HostAction, NamedKey, Phase, Snapshot};
