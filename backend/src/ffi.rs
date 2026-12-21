//! C API cho app Windows (C# / WinUI 3 gọi qua P/Invoke).
//!
//! Quy ước:
//! - Một `JbEngine*` chỉ dùng trên MỘT luồng (luồng giao diện).
//! - Chuỗi vào là UTF-8 kết thúc bằng NUL. Chuỗi ra (JSON) phải trả lại bằng `jb_string_free`.
//! - `jb_snapshot` trả JSON của `Snapshot`, `jb_take_actions` trả mảng JSON các `HostAction` (xem engine.rs).

use crate::engine::{Engine, NamedKey};
use std::ffi::{c_char, CStr, CString};

pub struct JbEngine(Engine);

unsafe fn s(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

fn out(json: String) -> *mut c_char {
    CString::new(json.replace('\0', "")).unwrap_or_default().into_raw()
}

macro_rules! eng {
    ($p:expr) => {
        match $p.as_mut() {
            Some(e) => &mut e.0,
            None => return Default::default(),
        }
    };
}

#[no_mangle]
pub extern "C" fn jb_engine_new() -> *mut JbEngine {
    Box::into_raw(Box::new(JbEngine(Engine::new())))
}

/// # Safety
/// `e` do `jb_engine_new` trả về và chưa giải phóng.
#[no_mangle]
pub unsafe extern "C" fn jb_engine_free(e: *mut JbEngine) {
    if !e.is_null() {
        drop(Box::from_raw(e));
    }
}

/// # Safety
/// `p` do `jb_snapshot` / `jb_take_actions` trả về, chỉ giải phóng một lần.
#[no_mangle]
pub unsafe extern "C" fn jb_string_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

/// Gọi ~30 lần/giây. 1 nếu có gì đổi (nên lấy snapshot mới).
///
/// # Safety
/// `e` hợp lệ (xem `jb_engine_free`). Mọi hàm `jb_*` dưới đây có cùng yêu cầu.
#[no_mangle]
pub unsafe extern "C" fn jb_tick(e: *mut JbEngine) -> i32 {
    eng!(e).tick() as i32
}

/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_snapshot(e: *mut JbEngine) -> *mut c_char {
    let e = eng!(e);
    out(serde_json::to_string(&e.snapshot()).unwrap_or_else(|_| "{}".into()))
}

/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_take_actions(e: *mut JbEngine) -> *mut c_char {
    let e = eng!(e);
    out(serde_json::to_string(&e.take_actions()).unwrap_or_else(|_| "[]".into()))
}

/// Liệt kê thư mục cho panel file: JSON của `files::DirListing`. `vi` != 0: chữ tiếng Việt.
///
/// # Safety
/// `dir` là chuỗi UTF-8 kết thúc bằng NUL; kết quả trả lại bằng `jb_string_free`.
#[no_mangle]
pub unsafe extern "C" fn jb_list_dir(dir: *const c_char, vi: i32) -> *mut c_char {
    out(serde_json::to_string(&crate::files::list_dir(&s(dir), vi != 0)).unwrap_or_else(|_| "{}".into()))
}

macro_rules! str_fn {
    ($name:ident, $method:ident) => {
        /// # Safety
        /// Như `jb_tick`; chuỗi UTF-8 kết thúc bằng NUL.
        #[no_mangle]
        pub unsafe extern "C" fn $name(e: *mut JbEngine, v: *const c_char) {
            eng!(e).$method(&s(v));
        }
    };
}
macro_rules! unit_fn {
    ($name:ident, $method:ident) => {
        /// # Safety
        /// Như `jb_tick`.
        #[no_mangle]
        pub unsafe extern "C" fn $name(e: *mut JbEngine) {
            eng!(e).$method();
        }
    };
}
macro_rules! bool_fn {
    ($name:ident, $method:ident) => {
        /// # Safety
        /// Như `jb_tick`.
        #[no_mangle]
        pub unsafe extern "C" fn $name(e: *mut JbEngine, v: i32) {
            eng!(e).$method(v != 0);
        }
    };
}
macro_rules! f32_fn {
    ($name:ident, $method:ident) => {
        /// # Safety
        /// Như `jb_tick`.
        #[no_mangle]
        pub unsafe extern "C" fn $name(e: *mut JbEngine, v: f32) {
            eng!(e).$method(v);
        }
    };
}

str_fn!(jb_submit, submit);
str_fn!(jb_open_agent, open_agent);
str_fn!(jb_press_key, press_key);
str_fn!(jb_paste, paste);
str_fn!(jb_paste_files, paste_files);
str_fn!(jb_set_work_dir, set_work_dir);
str_fn!(jb_set_lang, set_lang);
str_fn!(jb_set_theme, set_theme);
str_fn!(jb_set_default_agent, set_default_agent);
str_fn!(jb_delete_agent, delete_agent);
unit_fn!(jb_close_session, close);
unit_fn!(jb_new_tab, new_tab);
unit_fn!(jb_orb_tapped, orb_tapped);
unit_fn!(jb_request_pick_folder, request_pick_folder);
unit_fn!(jb_speech_ended, speech_ended);
bool_fn!(jb_set_muted, set_muted);
bool_fn!(jb_set_alert_prompts, set_alert_prompts);
bool_fn!(jb_set_auto_approve, set_auto_approve);
bool_fn!(jb_set_manual_mode, set_manual_mode);
bool_fn!(jb_set_system_dark, set_system_dark);
f32_fn!(jb_set_volume, set_volume);
f32_fn!(jb_set_rate, set_rate);
f32_fn!(jb_set_term_alpha, set_term_alpha);
f32_fn!(jb_set_term_zoom, set_term_zoom);
f32_fn!(jb_zoom_by, zoom_by);
bool_fn!(jb_set_show_key_flash, set_show_key_flash);

/// # Safety
/// Như `jb_tick`; các chuỗi UTF-8 kết thúc bằng NUL. `id` rỗng = thêm mới.
#[no_mangle]
pub unsafe extern "C" fn jb_save_agent(e: *mut JbEngine, id: *const c_char, title: *const c_char, command: *const c_char, voice: *const c_char) {
    eng!(e).save_agent(&s(id), &s(title), &s(command), &s(voice));
}

/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_terminal_click(e: *mut JbEngine, row: i32, col: i32) {
    eng!(e).terminal_click(row.max(0) as usize, col.max(0) as usize);
}

/// Xoá phần chọn (cột ô `from`..`to` trên dòng `row`) khỏi dòng lệnh đang soạn (sau khi đã copy).
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_terminal_cut(e: *mut JbEngine, row: i32, from: i32, to: i32) {
    eng!(e).terminal_cut(row.max(0) as usize, from.max(0) as usize, to.max(0) as usize);
}

/// Ctrl+X / Delete trên vùng chọn nhiều dòng (xem `Engine::terminal_cut_range`).
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_terminal_cut_range(e: *mut JbEngine, r1: i32, c1: i32, r2: i32, c2: i32) {
    eng!(e).terminal_cut_range(r1.max(0) as usize, c1.max(0) as usize, r2.max(0) as usize, c2.max(0) as usize);
}

/// Đóng tab `index` (tính từ 0). Chỉ số sai thì bỏ qua.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_close_tab(e: *mut JbEngine, index: i32) {
    if index >= 0 {
        eng!(e).close_tab(index as usize);
    }
}

/// Chọn tab `index` (tính từ 0). Chỉ số sai thì bỏ qua.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_select_tab(e: *mut JbEngine, index: i32) {
    if index >= 0 {
        eng!(e).select_tab(index as usize);
    }
}

/// Chuyển tab `from` sang vị trí `to` (tính từ 0); tab đang chọn giữ nguyên. Chỉ số sai thì bỏ qua.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_move_tab(e: *mut JbEngine, from: i32, to: i32) {
    if from >= 0 && to >= 0 {
        eng!(e).move_tab(from as usize, to as usize);
    }
}

/// Báo số cột vừa khung của tab `tab` (từ 0); phiên đang chạy được đổi cỡ ngay.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_set_tab_cols(e: *mut JbEngine, tab: i32, cols: i32) {
    if tab >= 0 && cols > 0 {
        eng!(e).set_tab_cols(tab as usize, cols.min(u16::MAX as i32) as u16);
    }
}

/// Số cột và số hàng vừa khung terminal của tab `tab` (xem `Engine::set_tab_size`).
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_set_tab_size(e: *mut JbEngine, tab: i32, cols: i32, rows: i32) {
    if tab >= 0 && cols > 0 && rows > 0 {
        eng!(e).set_tab_size(tab as usize, cols.min(u16::MAX as i32) as u16, rows.min(u16::MAX as i32) as u16);
    }
}

/// Lăn chuột trên terminal của tab đang mở, `count` nấc (dương = lên). Trả 1 nếu chương trình trong terminal
/// đang bắt chuột và đã nhận; 0 thì giao diện tự cuộn lịch sử. `count` = 0 chỉ hỏi.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_wheel(e: *mut JbEngine, count: i32) -> i32 {
    eng!(e).wheel(count) as i32
}

/// Báo các tab đang hiện (chia màn hình), theo chỉ số từ 0; snapshot kèm `panes` cho các tab đó.
///
/// # Safety
/// Như `jb_tick`; `tabs` trỏ tới `len` số i32 (có thể null khi `len` = 0).
#[no_mangle]
pub unsafe extern "C" fn jb_set_visible_tabs(e: *mut JbEngine, tabs: *const i32, len: i32) {
    let v = if tabs.is_null() || len <= 0 { vec![] } else { std::slice::from_raw_parts(tabs, len as usize).iter().filter(|&&x| x >= 0).map(|&x| x as usize).collect() };
    eng!(e).set_visible_tabs(v);
}

fn named_key(code: i32) -> Option<NamedKey> {
    Some(match code {
        1 => NamedKey::Up,
        2 => NamedKey::Down,
        3 => NamedKey::Left,
        4 => NamedKey::Right,
        5 => NamedKey::Home,
        6 => NamedKey::End,
        7 => NamedKey::PageUp,
        8 => NamedKey::PageDown,
        9 => NamedKey::Delete,
        10 => NamedKey::Escape,
        11 => NamedKey::Backspace,
        12 => NamedKey::Enter,
        13 => NamedKey::Tab,
        14 => NamedKey::BackTab,
        15 => NamedKey::DocStart,
        16 => NamedKey::DocEnd,
        _ => return None,
    })
}

/// `code`: 1 Up, 2 Down, 3 Left, 4 Right, 5 Home, 6 End, 7 PageUp, 8 PageDown, 9 Delete, 10 Escape,
/// 11 Backspace, 12 Enter, 13 Tab, 14 BackTab, 15 DocStart (⌘↑), 16 DocEnd (⌘↓). Trả 1 nếu đã xử lý.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_key_named(e: *mut JbEngine, code: i32, shift: i32) -> i32 {
    let e = eng!(e);
    named_key(code).map_or(0, |k| e.key_named(k, shift != 0) as i32)
}

/// Tab / Shift+Tab ở ô gõ lệnh (chưa mở terminal): gợi ý file / thư mục / lệnh như zsh.
/// `cursor` và kết quả tính bằng đơn vị UTF-16 (như TextBox.SelectionStart). Trả JSON {"text","cursor"},
/// hoặc NULL khi không có gợi ý (giải phóng bằng `jb_string_free`).
///
/// # Safety
/// Như `jb_tick`; chuỗi UTF-8 kết thúc bằng NUL.
#[no_mangle]
pub unsafe extern "C" fn jb_complete_input(e: *mut JbEngine, text: *const c_char, cursor: i32, backward: i32) -> *mut c_char {
    let text = s(text);
    // UTF-16 → số ký tự.
    let mut units = 0usize;
    let mut chars = 0usize;
    for c in text.chars() {
        if units >= cursor.max(0) as usize {
            break;
        }
        units += c.len_utf16();
        chars += 1;
    }
    match eng!(e).complete_input(&text, chars, backward != 0) {
        Some((t, end)) => {
            let cur: usize = t.chars().take(end).map(char::len_utf16).sum();
            out(serde_json::json!({ "text": t, "cursor": cur }).to_string())
        }
        None => std::ptr::null_mut(),
    }
}

/// Chữ đã qua bàn phím / bộ gõ. Trả 1 nếu đã xử lý.
///
/// # Safety
/// Như `jb_tick`; chuỗi UTF-8 kết thúc bằng NUL.
#[no_mangle]
pub unsafe extern "C" fn jb_key_text(e: *mut JbEngine, text: *const c_char, ctrl: i32, alt: i32) -> i32 {
    eng!(e).key_text(&s(text), ctrl != 0, alt != 0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        std::env::set_var("JARVIS_SETTINGS", std::env::temp_dir().join("jarvis-ffi-test.json"));
        unsafe {
            let e = jb_engine_new();
            let cmd = CString::new("tắt tiếng").unwrap();
            jb_submit(e, cmd.as_ptr());
            jb_tick(e);
            let p = jb_snapshot(e);
            let json = CStr::from_ptr(p).to_str().unwrap().to_string();
            jb_string_free(p);
            assert!(json.contains("\"muted\":true"));
            let a = jb_take_actions(e);
            jb_string_free(a);
            assert_eq!(jb_key_named(e, 12, 0), 0);
            jb_engine_free(e);
            jb_tick(std::ptr::null_mut());
        }
    }
}

/// Bố cục chia màn hình đã lưu (JSON của `SavedLayout`: `{"tree":…|null,"groups":[[…]]}`), để dựng lại lúc mở app.
///
/// # Safety
/// Như `jb_tick`.
#[no_mangle]
pub unsafe extern "C" fn jb_saved_layout(e: *mut JbEngine) -> *mut c_char {
    let e = eng!(e);
    out(serde_json::to_string(&e.saved_layout()).unwrap_or_else(|_| "{}".into()))
}

/// Lưu tab và bố cục chia màn hình `layout` (JSON như `jb_saved_layout`); gọi định kỳ và lúc thoát.
///
/// # Safety
/// Như `jb_tick`; `layout` là chuỗi UTF-8 kết thúc bằng NUL (hoặc NULL = không chia).
#[no_mangle]
pub unsafe extern "C" fn jb_save_session(e: *mut JbEngine, layout: *const c_char) {
    let e = eng!(e);
    e.save_session(serde_json::from_str(&s(layout)).unwrap_or_default());
}
