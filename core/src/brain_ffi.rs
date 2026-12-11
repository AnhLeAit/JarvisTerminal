//! C API của "bộ não" dùng chung cho app macOS (Swift). App Windows / Linux dùng thẳng module `brain` (qua `jarvis-backend`).
//! Chuỗi vào: UTF-8 kết thúc bằng NUL. Chuỗi ra: trả lại bằng `jv_free`. NULL nghĩa là "không có".

use crate::brain::{catalog, keys, router, screen, text};
use std::ffi::{c_char, CStr, CString};

unsafe fn s(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

fn out(v: impl Into<String>) -> *mut c_char {
    CString::new(v.into().replace('\0', "")).unwrap_or_default().into_raw()
}

fn json<T: serde::Serialize>(v: &T) -> *mut c_char {
    out(serde_json::to_string(v).unwrap_or_else(|_| "null".into()))
}

/// # Safety
/// `p` do một hàm `jv_*` trả về, chỉ giải phóng một lần.
#[no_mangle]
pub unsafe extern "C" fn jv_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

/// # Safety
/// Chuỗi UTF-8 kết thúc bằng NUL (mọi hàm dưới đây cùng yêu cầu).
#[no_mangle]
pub unsafe extern "C" fn jv_fold(t: *const c_char) -> *mut c_char {
    out(text::fold(&s(t)))
}

/// `min_common` < 0: dùng mặc định.
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_sounds_like(word: *const c_char, key: *const c_char, min_common: i32) -> i32 {
    text::sounds_like(&s(word), &s(key), (min_common >= 0).then_some(min_common as usize)) as i32
}

/// `{"found": bool, "command": "..."}`.
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_wake_split(t: *const c_char) -> *mut c_char {
    let (found, command) = text::wake_split(&s(t));
    json(&serde_json::json!({ "found": found, "command": command }))
}

/// Như `jv_wake_split`, kèm các tên gọi đã dạy (`extra_json`: mảng JSON các chuỗi).
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_wake_split_with(t: *const c_char, extra_json: *const c_char) -> *mut c_char {
    let extra: Vec<String> = serde_json::from_str(&s(extra_json)).unwrap_or_default();
    let (found, command) = text::wake_split_with(&s(t), &extra);
    json(&serde_json::json!({ "found": found, "command": command }))
}

/// Phân loại câu lệnh. `ctx` là JSON của `router::Ctx`; kết quả là JSON của `router::Route` (`{"kind": "...", ...}`).
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_route(ctx: *const c_char, t: *const c_char) -> *mut c_char {
    let ctx: router::Ctx = serde_json::from_str(&s(ctx)).unwrap_or_default();
    json(&router::route(&s(t), &ctx))
}

/// # Safety
/// Như `jv_route`.
#[no_mangle]
pub unsafe extern "C" fn jv_is_direct(ctx: *const c_char, t: *const c_char) -> *mut c_char {
    let ctx: router::Ctx = serde_json::from_str(&s(ctx)).unwrap_or_default();
    router::is_direct(&s(t), &ctx).map_or(std::ptr::null_mut(), out)
}

/// Lệnh lúc đang đọc: "resume" | "pause" | "skip" | "mute" | "louder" | "quieter" | "stop" | "other".
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_barge(t: *const c_char) -> *mut c_char {
    out(router::barge(&s(t)))
}

/// Mảng JSON các dòng đáng đọc.
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_clean_lines(t: *const c_char, keep_auto: i32, vi: i32) -> *mut c_char {
    json(&screen::clean_lines(&s(t), keep_auto != 0, vi != 0))
}

/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_screen_tail(t: *const c_char, n: i32, vi: i32) -> *mut c_char {
    out(screen::screen_tail(&s(t), n.max(0) as usize, vi != 0))
}

/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_status_tail(t: *const c_char, n: i32, vi: i32) -> *mut c_char {
    out(screen::status_tail(&s(t), n.max(0) as usize, vi != 0))
}

/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_cli_busy(t: *const c_char) -> i32 {
    screen::cli_busy(&s(t)) as i32
}

/// Câu hỏi trợ lý đang chờ trả lời, NULL nếu không hỏi gì.
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_cli_question(t: *const c_char, vi: i32) -> *mut c_char {
    screen::cli_question(&s(t), vi != 0).map_or(std::ptr::null_mut(), out)
}

/// JSON của `screen::Answer`: `{"kind":"text","text":"y"}` hoặc `{"kind":"key","id":"digit:1"}`.
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_answer(question: *const c_char, yes: i32) -> *mut c_char {
    json(&screen::answer(&s(question), yes != 0))
}

/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_is_border(t: *const c_char) -> i32 {
    screen::is_border(&s(t)) as i32
}

/// Ghi mã phím của `id` vào `buf` (tối đa `cap` byte). Trả về số byte, -1 nếu `id` không phải phím.
///
/// # Safety
/// Như `jv_fold`; `buf` trỏ tới ít nhất `cap` byte.
#[no_mangle]
pub unsafe extern "C" fn jv_key_bytes(id: *const c_char, buf: *mut u8, cap: usize) -> i32 {
    let Some(b) = keys::key_bytes(&s(id)) else { return -1 };
    if !buf.is_null() {
        let n = b.len().min(cap);
        std::ptr::copy_nonoverlapping(b.as_ptr(), buf, n);
    }
    b.len() as i32
}

/// Nhãn ngắn cho phím (⏎, esc, ↑…), NULL nếu không có.
///
/// # Safety
/// `bytes` trỏ tới `len` byte.
#[no_mangle]
pub unsafe extern "C" fn jv_key_label(bytes: *const u8, len: usize) -> *mut c_char {
    if bytes.is_null() {
        return std::ptr::null_mut();
    }
    keys::key_label(std::slice::from_raw_parts(bytes, len)).map_or(std::ptr::null_mut(), out)
}

/// Câu gửi cho trợ lý sau "gõ / type", NULL nếu câu không mở đầu như vậy.
///
/// # Safety
/// Như `jv_fold`.
#[no_mangle]
pub unsafe extern "C" fn jv_send_text(t: *const c_char) -> *mut c_char {
    keys::send_text(&s(t)).map_or(std::ptr::null_mut(), out)
}

/// Mảng JSON các `catalog::Entry`.
#[no_mangle]
pub extern "C" fn jv_catalog() -> *mut c_char {
    json(&catalog::COMMANDS)
}
