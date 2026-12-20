//! Bọc an toàn quanh lõi Rust (C ABI của `core/`) để chạy CLI trong PTY.

use jarvis_core as core;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::mpsc::Sender;

#[derive(Debug)]
pub enum Event {
    Screen(String),
    Styled(String),
    /// Dòng trong `Styled`, cột UTF-16, hiện / ẩn.
    Cursor { line: usize, col: usize, visible: bool },
    Speak(String),
    Exit,
}

pub struct Pty {
    handle: *mut core::Session,
}

// Session của lõi tự khoá bên trong (Mutex) nên dùng được từ nhiều luồng.
unsafe impl Send for Pty {}
unsafe impl Sync for Pty {}

extern "C" fn callback(user: *mut c_void, kind: i32, text: *const c_char) {
    // SAFETY: `user` là Box<Sender<Event>> cố ý để sống đến hết chương trình (luồng của lõi có thể gọi muộn).
    let tx = unsafe { &*(user as *const Sender<Event>) };
    let s = if text.is_null() { String::new() } else { unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned() };
    let ev = match kind {
        core::EV_SCREEN => Event::Screen(s),
        core::EV_STYLED => Event::Styled(s),
        core::EV_SPEAK => Event::Speak(s),
        core::EV_CURSOR => {
            let p: Vec<usize> = s.split(' ').filter_map(|x| x.parse().ok()).collect();
            if p.len() != 3 {
                return;
            }
            Event::Cursor { line: p[0], col: p[1], visible: p[2] != 0 }
        }
        _ => Event::Exit,
    };
    let _ = tx.send(ev);
}

impl Pty {
    pub fn start(command: &str, cwd: &str, tx: Sender<Event>) -> Option<Pty> {
        let c = CString::new(command).ok()?;
        let d = CString::new(cwd).ok()?;
        let user = Box::into_raw(Box::new(tx)) as *mut c_void;
        let h = unsafe { core::jv_start(c.as_ptr(), d.as_ptr(), callback, user) };
        if h.is_null() {
            drop(unsafe { Box::from_raw(user as *mut Sender<Event>) });
            return None;
        }
        Some(Pty { handle: h })
    }

    /// Dán chữ rồi (tuỳ chọn) nhấn Enter. Có Enter thì chặn ~80 ms: gọi từ luồng nền.
    pub fn send(&self, text: &str, enter: bool) {
        if let Ok(c) = CString::new(text.replace('\0', "")) {
            unsafe { core::jv_send(self.handle, c.as_ptr(), enter as i32) };
        }
    }

    /// Dán chữ: CLI bật bracketed paste thì bọc trong ESC[200~ … ESC[201~ (xuống dòng không thành Enter,
    /// con trỏ nằm cuối đoạn dán), không thì gửi như gõ.
    pub fn paste(&self, text: &str) {
        if let Ok(c) = CString::new(text.replace('\0', "")) {
            unsafe { core::jv_paste(self.handle, c.as_ptr()) };
        }
    }

    /// Đặt số cột và số hàng của terminal cho vừa khung (khi cỡ chữ hoặc cỡ khung đổi).
    pub fn resize(&self, cols: u16, rows: u16) {
        unsafe { core::jv_resize_rows(self.handle, cols, rows) };
    }

    /// Lăn chuột `count` nấc (dương = lên): chương trình đang bắt chuột (Claude Code ở màn hình phụ, vim…) thì gửi
    /// vào nó và trả true; false thì giao diện tự cuộn lịch sử. `count` = 0 chỉ hỏi.
    pub fn wheel(&self, count: i32) -> bool {
        unsafe { core::jv_wheel(self.handle, (count > 0) as i32, count.abs()) != 0 }
    }

    /// Thư mục và chương trình đang chạy phía trước trong terminal (shell sau khi cd, trợ lý, nano…). Windows: None.
    pub fn foreground(&self) -> Option<core::Foreground> {
        unsafe { self.handle.as_ref() }?.foreground()
    }

    pub fn send_raw(&self, bytes: &[u8]) {
        unsafe { core::jv_send_raw(self.handle, bytes.as_ptr(), bytes.len()) };
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        unsafe { core::jv_stop(self.handle) };
    }
}
