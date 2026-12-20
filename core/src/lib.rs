//! Jarvis core: bọc một CLI (kiro-cli / claude) trong PTY, dựng lại màn hình
//! bằng một bộ giả lập terminal và phát ra văn bản "đáng đọc" cho UI.

pub mod brain;
mod brain_ffi;
mod text;

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::HashSet;
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const EV_SCREEN: i32 = 1; // toàn bộ nội dung đã làm sạch (để hiển thị)
pub const EV_SPEAK: i32 = 2; // phần văn bản mới, nên đọc lên
pub const EV_EXIT: i32 = 3; // tiến trình kết thúc
pub const EV_STYLED: i32 = 4; // như EV_SCREEN nhưng có mã màu SGR (ESC[...m)
pub const EV_CURSOR: i32 = 5; // vị trí con trỏ: "<dòng> <cột UTF-16> <1|0 hiện/ẩn>", dòng tính trong EV_STYLED

const ROWS: u16 = 50;
const COLS: u16 = 110;
const SCROLLBACK: usize = 3000;
const QUIET_MS: u128 = 1300; // im lặng bao lâu thì coi là đã trả lời xong
const SCREEN_MS: u128 = 150;
const TYPING_SCREEN_MS: u128 = 12; // ngay sau khi người dùng bấm phím: vẽ lại gần như tức thì
const TYPING_WINDOW_MS: u128 = 400;
const SCREEN_MAX_LINES: usize = 400;

pub type Callback = extern "C" fn(user: *mut c_void, kind: i32, text: *const c_char);

enum Msg {
    Data(Vec<u8>),
    Mark,
    /// Phím điều hướng (mũi tên…): không có chữ mới, chỉ báo để màn hình được cập nhật nhanh.
    Input,
    /// Đổi số cột của màn hình giả lập (khớp với PTY).
    Resize(u16, u16),
    Eof,
    Stop,
}

pub struct Session {
    writer: Mutex<Box<dyn Write + Send>>,
    _master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    tx: Sender<Msg>,
    app_cursor: Arc<AtomicBool>,
    /// CLI bật bracketed paste (ESC [ ? 2004 h): chữ dán được bọc trong ESC[200~ … ESC[201~.
    bracketed: Arc<AtomicBool>,
    /// Chương trình đang bắt chuột (ESC [ ? 1000 h…): 0 không, 1 mã hoá kiểu cũ, 2 SGR (ESC [ ? 1006 h).
    /// Khi đó lăn chuột được gửi vào chương trình (vd Claude Code ở màn hình phụ tự cuộn nội dung), xem `jv_wheel`.
    mouse: Arc<AtomicU8>,
    /// Số hàng hiện tại (khớp chiều cao khung terminal của giao diện, xem `jv_resize_rows`).
    rows: AtomicU16,
    cols: AtomicU16,
}

fn emit(cb: Callback, user: usize, kind: i32, s: &str) {
    let c = CString::new(s.replace('\0', "")).unwrap_or_default();
    cb(user as *mut c_void, kind, c.as_ptr());
}

/// Mã SGR cho một màu (`base` = 30 cho chữ, 40 cho nền).
fn color_sgr(c: vt100::Color, base: u8, out: &mut Vec<String>) {
    match c {
        vt100::Color::Default => {}
        vt100::Color::Idx(n) if n < 8 => out.push((base + n).to_string()),
        vt100::Color::Idx(n) if n < 16 => out.push((base + 60 + (n - 8)).to_string()),
        vt100::Color::Idx(n) => out.push(format!("{};5;{}", base + 8, n)),
        vt100::Color::Rgb(r, g, b) => out.push(format!("{};2;{};{};{}", base + 8, r, g, b)),
    }
}

type Attrs = (vt100::Color, vt100::Color, bool, bool, bool, bool);

/// Một hàng của màn hình -> chuỗi có mã SGR (hoặc chữ thuần nếu `styled = false`).
fn fmt_row(screen: &vt100::Screen, r: u16, cols: u16, styled: bool) -> String {
    let default: Attrs = (vt100::Color::Default, vt100::Color::Default, false, false, false, false);
    let mut cells: Vec<(Attrs, String)> = Vec::with_capacity(cols as usize);
    for c in 0..cols {
        let Some(cell) = screen.cell(r, c) else { break };
        if cell.is_wide_continuation() {
            continue;
        }
        let t = cell.contents();
        let attrs: Attrs = (cell.fgcolor(), cell.bgcolor(), cell.bold(), cell.italic(), cell.underline(), cell.inverse());
        cells.push((attrs, if t.is_empty() { " ".into() } else { t.to_string() }));
    }
    // Bỏ phần đuôi trống không có nền.
    while cells.last().map_or(false, |(a, t)| t == " " && (!styled || *a == default || (a.1 == vt100::Color::Default && !a.5))) {
        cells.pop();
    }
    let mut out = String::new();
    let mut prev = default;
    for (a, t) in cells {
        if styled && a != prev {
            let mut p: Vec<String> = vec!["0".into()];
            color_sgr(a.0, 30, &mut p);
            color_sgr(a.1, 40, &mut p);
            if a.2 { p.push("1".into()) }
            if a.3 { p.push("3".into()) }
            if a.4 { p.push("4".into()) }
            if a.5 { p.push("7".into()) }
            out.push_str(&format!("\x1b[{}m", p.join(";")));
            prev = a;
        }
        out.push_str(&t);
    }
    if styled && prev != default {
        out.push_str("\x1b[0m");
    }
    out
}

/// Lấy các dòng (lịch sử cuộn + màn hình hiện tại), chỉ `keep` dòng cuối.
fn collect_rows(p: &mut vt100::Parser, keep: usize, styled: bool) -> Vec<String> {
    let (rows, cols) = p.screen().size();
    p.screen_mut().set_scrollback(usize::MAX);
    let total = p.screen().scrollback();
    let first_needed = (total + rows as usize).saturating_sub(keep).min(total);
    let base = first_needed;
    let mut out: Vec<String> = Vec::new();
    let mut o = total - first_needed;
    loop {
        p.screen_mut().set_scrollback(o);
        let start = total - o;
        for i in 0..rows {
            let abs = start + i as usize;
            if abs >= base + out.len() {
                out.push(fmt_row(p.screen(), i, cols, styled));
            }
        }
        if o == 0 {
            break;
        }
        o = o.saturating_sub(rows as usize);
    }
    p.screen_mut().set_scrollback(0);
    out
}

/// Vị trí con trỏ tính theo danh sách dòng mà `collect_rows(p, keep, _)` trả về:
/// (chỉ số dòng, cột tính bằng đơn vị UTF-16 trong chuỗi của dòng đó, con trỏ có hiện không).
fn cursor_pos(p: &mut vt100::Parser, keep: usize) -> (usize, usize, bool) {
    let (rows, _) = p.screen().size();
    p.screen_mut().set_scrollback(usize::MAX);
    let total = p.screen().scrollback();
    p.screen_mut().set_scrollback(0);
    let first_needed = (total + rows as usize).saturating_sub(keep).min(total);
    let screen = p.screen();
    let (r, c) = screen.cursor_position();
    let mut col = 0usize;
    for x in 0..c {
        let Some(cell) = screen.cell(r, x) else { break };
        if cell.is_wide_continuation() {
            continue;
        }
        let t = cell.contents();
        col += if t.is_empty() { 1 } else { t.encode_utf16().count() };
    }
    (total + r as usize - first_needed, col, !screen.hide_cursor())
}

/// Số dòng trống liền nhau tối đa được giữ khi hiển thị. CLI như Claude Code / Codex vẽ khung nhập ở cuối màn hình
/// giả lập (ROWS dòng), để lại cả khoảng trống lớn giữa nội dung và khung nhập: gộp lại cho gọn.
const MAX_BLANK_RUN: usize = 2;

/// Dòng trống: không có chữ (bỏ qua mã màu SGR và dấu cách).
fn is_blank_row(l: &str) -> bool {
    let mut esc = false;
    for c in l.chars() {
        if esc {
            if c.is_ascii_alphabetic() {
                esc = false;
            }
        } else if c == '\x1b' {
            esc = true;
        } else if !c.is_whitespace() {
            return false;
        }
    }
    true
}

/// Gộp mỗi đoạn hơn `MAX_BLANK_RUN` dòng trống liền nhau thành một dòng. `cursor`: chỉ số dòng con trỏ trước khi gộp,
/// trả về chỉ số mới (con trỏ nằm trong đoạn bị gộp thì về dòng trống còn giữ lại).
fn collapse_blank_runs(rows: Vec<String>, cursor: Option<usize>) -> (Vec<String>, Option<usize>) {
    let mut out = Vec::with_capacity(rows.len());
    let mut new_cursor = None;
    let mut i = 0;
    while i < rows.len() {
        if is_blank_row(&rows[i]) {
            let mut j = i;
            while j < rows.len() && is_blank_row(&rows[j]) {
                j += 1;
            }
            let keep = if j - i > MAX_BLANK_RUN { 1 } else { j - i };
            if let Some(c) = cursor {
                if (i..j).contains(&c) {
                    new_cursor = Some(out.len() + (c - i).min(keep - 1));
                }
            }
            out.extend(rows[i..i + keep].iter().cloned());
            i = j;
        } else {
            if cursor == Some(i) {
                new_cursor = Some(out.len());
            }
            out.push(rows[i].clone());
            i += 1;
        }
    }
    if let Some(c) = cursor {
        if c >= rows.len() {
            new_cursor = Some(out.len() + (c - rows.len()));
        }
    }
    (out, new_cursor)
}

fn all_lines(p: &mut vt100::Parser) -> Vec<String> {
    collect_rows(p, usize::MAX, false)
}

/// Nhận dạng `ESC [ 3 J` (xoá lịch sử cuộn, `clear` gửi kèm) kể cả khi bị cắt giữa hai lần đọc.
#[derive(Default)]
struct ClearScrollback(usize);

impl ClearScrollback {
    const SEQ: &'static [u8] = b"\x1b[3J";

    /// Đưa dữ liệu vào parser; mỗi lần gặp `ESC[3J` thì xoá lịch sử cuộn (vt100 bỏ qua mã này) rồi xử lý tiếp.
    fn feed(&mut self, parser: &mut vt100::Parser, data: &[u8]) {
        let mut start = 0;
        for (i, &b) in data.iter().enumerate() {
            if b == Self::SEQ[self.0] {
                self.0 += 1;
            } else {
                self.0 = (b == Self::SEQ[0]) as usize;
            }
            if self.0 == Self::SEQ.len() {
                self.0 = 0;
                parser.process(&data[start..=i]);
                start = i + 1;
                let state = parser.screen().state_formatted();
                let (rows, cols) = parser.screen().size();
                *parser = vt100::Parser::new(rows, cols, SCROLLBACK);
                parser.process(&state);
            }
        }
        parser.process(&data[start..]);
    }
}

fn worker(rx: std::sync::mpsc::Receiver<Msg>, cb: Callback, user: usize, app_cursor: Arc<AtomicBool>, bracketed: Arc<AtomicBool>, mouse: Arc<AtomicU8>) {
    let mut parser = vt100::Parser::new(ROWS, COLS, SCROLLBACK);
    let mut clear_sb = ClearScrollback::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut screen_dirty = false;
    let mut speak_dirty = false;
    let mut last_data = Instant::now();
    let mut last_screen = Instant::now();
    let mut last_input = Instant::now() - Duration::from_secs(60);

    let flush_speak = |parser: &mut vt100::Parser, seen: &mut HashSet<String>| {
        let mut fresh: Vec<String> = Vec::new();
        for l in all_lines(parser) {
            if let Some(c) = text::clean_line(&l) {
                if seen.insert(text::key(&c)) {
                    fresh.push(c);
                }
            }
        }
        if !fresh.is_empty() {
            emit(cb, user, EV_SPEAK, &fresh.join("\n"));
        }
    };
    // Lần gửi trước: chỉ gửi lại phần đã đổi (di chuyển con trỏ bằng ←/→ thì chỉ gửi vị trí con trỏ, không vẽ lại cả màn hình).
    let mut last_plain = String::new();
    let mut last_styled = String::new();
    let mut last_cursor = String::new();
    let mut flush_screen = |parser: &mut vt100::Parser| {
        // Chỉ cần ~SCREEN_MAX_LINES dòng cuối (kèm chỗ cho các dòng trống cuối màn hình), không quét cả lịch sử cuộn.
        let rows = parser.screen().size().0 as usize;
        let mut lines = collect_rows(parser, SCREEN_MAX_LINES + rows, false);
        while lines.last().map_or(false, |l| l.trim().is_empty()) {
            lines.pop();
        }
        let (lines, _) = collapse_blank_runs(lines, None);
        let skip = lines.len().saturating_sub(SCREEN_MAX_LINES);
        let s = lines[skip..]
            .iter()
            .map(|l| l.trim_end())
            .collect::<Vec<_>>()
            .join("\n");
        if s != last_plain {
            emit(cb, user, EV_SCREEN, &s);
            last_plain = s;
        }

        let styled = collect_rows(parser, SCREEN_MAX_LINES, true);
        let (line, col, visible) = cursor_pos(parser, SCREEN_MAX_LINES);
        // Gộp dòng trống thừa; dòng của con trỏ dời theo để vẫn khớp với chữ hiển thị.
        let (mut styled, line) = collapse_blank_runs(styled, Some(line));
        let line = line.unwrap_or(0);
        while styled.last().map_or(false, |l| l.is_empty()) {
            styled.pop();
        }
        let styled = styled.join("\n");
        if styled != last_styled {
            emit(cb, user, EV_STYLED, &styled);
            last_styled = styled;
        }
        let c = format!("{line} {col} {}", visible as u8);
        if c != last_cursor {
            emit(cb, user, EV_CURSOR, &c);
            last_cursor = c;
        }
    };

    loop {
        // Đang chờ vẽ lại thì chỉ ngủ đến hạn vẽ, không đợi hết 100 ms (nếu không con trỏ nhảy từng nấc khi giữ phím).
        let throttle = if last_input.elapsed().as_millis() < TYPING_WINDOW_MS { TYPING_SCREEN_MS } else { SCREEN_MS };
        let wait = if screen_dirty {
            Duration::from_millis(throttle.saturating_sub(last_screen.elapsed().as_millis()).clamp(1, 100) as u64)
        } else {
            Duration::from_millis(100)
        };
        match rx.recv_timeout(wait) {
            Ok(Msg::Data(d)) => {
                clear_sb.feed(&mut parser, &d);
                app_cursor.store(parser.screen().application_cursor(), Ordering::Relaxed);
                bracketed.store(parser.screen().bracketed_paste(), Ordering::Relaxed);
                let m = match (parser.screen().mouse_protocol_mode(), parser.screen().mouse_protocol_encoding()) {
                    (vt100::MouseProtocolMode::None, _) => 0,
                    (_, vt100::MouseProtocolEncoding::Sgr) => 2,
                    _ => 1,
                };
                mouse.store(m, Ordering::Relaxed);
                screen_dirty = true;
                speak_dirty = true;
                last_data = Instant::now();
            }
            Ok(Msg::Resize(cols, rows)) => {
                parser.screen_mut().set_size(rows, cols);
                screen_dirty = true;
            }
            Ok(Msg::Input) => last_input = Instant::now(),
            Ok(Msg::Mark) => {
                last_input = Instant::now();
                // Mọi thứ đang hiện trên màn hình coi như đã biết, không đọc lại.
                for l in all_lines(&mut parser) {
                    if let Some(c) = text::clean_line(&l) {
                        seen.insert(text::key(&c));
                    }
                }
                speak_dirty = false;
            }
            Ok(Msg::Eof) => {
                flush_screen(&mut parser);
                flush_speak(&mut parser, &mut seen);
                emit(cb, user, EV_EXIT, "");
                break;
            }
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if screen_dirty && last_screen.elapsed().as_millis() >= throttle {
            flush_screen(&mut parser);
            screen_dirty = false;
            last_screen = Instant::now();
        }
        if speak_dirty && last_data.elapsed().as_millis() > QUIET_MS {
            if screen_dirty {
                flush_screen(&mut parser);
                screen_dirty = false;
            }
            flush_speak(&mut parser, &mut seen);
            speak_dirty = false;
        }
    }
}

unsafe fn cstr(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

/// Khởi chạy `command` (chạy qua login shell để có PATH đầy đủ). Trả về NULL nếu lỗi.
#[no_mangle]
pub unsafe extern "C" fn jv_start(
    command: *const c_char,
    cwd: *const c_char,
    cb: Callback,
    user: *mut c_void,
) -> *mut Session {
    let Some(command) = cstr(command) else { return std::ptr::null_mut() };
    let pty = native_pty_system();
    let Ok(pair) = pty.openpty(PtySize { rows: ROWS, cols: COLS, pixel_width: 0, pixel_height: 0 }) else {
        return std::ptr::null_mut();
    };
    #[cfg(unix)]
    let mut cmd = {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| {
            if std::path::Path::new("/bin/zsh").exists() { "/bin/zsh".into() } else { "/bin/bash".into() }
        });
        let mut cmd = CommandBuilder::new(shell);
        cmd.args(["-l", "-i", "-c", &format!("exec {command}")]);
        cmd
    };
    // Windows: chạy qua cmd.exe để tìm được lệnh .cmd / .bat (vd claude.cmd do npm cài).
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = CommandBuilder::new(std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()));
        cmd.args(["/D", "/C", &command]);
        cmd
    };
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("LANG", "en_US.UTF-8");
    if let Some(dir) = cstr(cwd).filter(|d| !d.is_empty()) {
        cmd.cwd(dir);
    }
    let Ok(child) = pair.slave.spawn_command(cmd) else { return std::ptr::null_mut() };
    drop(pair.slave);
    let Ok(mut reader) = pair.master.try_clone_reader() else { return std::ptr::null_mut() };
    let Ok(writer) = pair.master.take_writer() else { return std::ptr::null_mut() };

    let (tx, rx) = channel::<Msg>();
    let user = user as usize;
    let app_cursor = Arc::new(AtomicBool::new(false));
    let ac = app_cursor.clone();
    let bracketed = Arc::new(AtomicBool::new(false));
    let bp = bracketed.clone();
    let mouse = Arc::new(AtomicU8::new(0));
    let mo = mouse.clone();
    thread::spawn(move || worker(rx, cb, user, ac, bp, mo));
    let txr = tx.clone();
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = txr.send(Msg::Eof);
                    break;
                }
                Ok(n) => {
                    if txr.send(Msg::Data(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
            }
        }
    });

    Box::into_raw(Box::new(Session {
        writer: Mutex::new(writer),
        _master: Mutex::new(pair.master),
        child: Mutex::new(child),
        tx,
        app_cursor,
        bracketed,
        mouse,
        rows: AtomicU16::new(ROWS),
        cols: AtomicU16::new(COLS),
    }))
}

/// Gửi văn bản (dán) rồi nhấn Enter nếu `enter != 0`. Chặn ~80ms; gọi từ luồng nền.
#[no_mangle]
pub unsafe extern "C" fn jv_send(s: *mut Session, text: *const c_char, enter: i32) {
    let (Some(s), Some(t)) = (s.as_ref(), cstr(text)) else { return };
    let _ = s.tx.send(Msg::Mark);
    if let Ok(mut w) = s.writer.lock() {
        let _ = w.write_all(t.as_bytes());
        let _ = w.flush();
        if enter != 0 {
            drop(w);
            thread::sleep(Duration::from_millis(80));
            if let Ok(mut w) = s.writer.lock() {
                let _ = w.write_all(b"\r");
                let _ = w.flush();
            }
        }
    }
}

/// Đổi số cột của terminal (số hàng giữ nguyên) khi cỡ chữ hoặc cỡ cửa sổ đổi, để chương trình bên trong xuống dòng đúng chỗ.
#[no_mangle]
pub unsafe extern "C" fn jv_resize(s: *mut Session, cols: u16) {
    let Some(r) = s.as_ref().map(|x| x.rows.load(Ordering::Relaxed)) else { return };
    jv_resize_rows(s, cols, r);
}

/// Đổi cả số cột và số hàng: số hàng khớp chiều cao khung terminal để chương trình dùng cả màn hình
/// (Claude Code ở màn hình phụ, vim, htop…) vẽ vừa khung, không bị che mất phần trên.
#[no_mangle]
pub unsafe extern "C" fn jv_resize_rows(s: *mut Session, cols: u16, rows: u16) {
    let Some(s) = s.as_ref() else { return };
    let cols = cols.clamp(20, 500);
    let rows = rows.clamp(8, 300);
    if s.cols.swap(cols, Ordering::Relaxed) == cols && s.rows.swap(rows, Ordering::Relaxed) == rows {
        return;
    }
    s.rows.store(rows, Ordering::Relaxed);
    if let Ok(m) = s._master.lock() {
        let _ = m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }
    let _ = s.tx.send(Msg::Resize(cols, rows));
}

/// Dán chữ (⌘V): CLI bật bracketed paste thì bọc trong ESC[200~ … ESC[201~ để nó nhận là một lần dán
/// (xuống dòng không bị coi là Enter, con trỏ nằm ở cuối đoạn dán), không thì gửi như gõ.
#[no_mangle]
pub unsafe extern "C" fn jv_paste(s: *mut Session, text: *const c_char) {
    let (Some(s), Some(t)) = (s.as_ref(), cstr(text)) else { return };
    let _ = s.tx.send(Msg::Mark);
    let data = if s.bracketed.load(Ordering::Relaxed) {
        format!("\x1b[200~{}\x1b[201~", t.replace("\x1b[201~", ""))
    } else {
        t
    };
    if let Ok(mut w) = s.writer.lock() {
        let _ = w.write_all(data.as_bytes());
        let _ = w.flush();
    }
}

/// Thư mục hiện tại của tiến trình `pid` (macOS: proc_pidinfo, Linux: /proc). None nếu không đọc được.
#[cfg(target_os = "macos")]
fn cwd_of(pid: libc::pid_t) -> Option<String> {
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, &mut info as *mut _ as *mut c_void, size) };
    if n != size {
        return None;
    }
    let p = unsafe { CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr() as *const c_char) };
    Some(p.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}
#[cfg(all(unix, not(target_os = "macos")))]
fn cwd_of(pid: libc::pid_t) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|p| p.to_string_lossy().into_owned())
}

/// Dòng lệnh (argv) của tiến trình `pid`. macOS: sysctl KERN_PROCARGS2, Linux: /proc/<pid>/cmdline.
#[cfg(target_os = "macos")]
fn argv_of(pid: libc::pid_t) -> Option<Vec<String>> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size: libc::size_t = 0;
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) } != 0 || size < 4 {
        return None;
    }
    let mut buf = vec![0u8; size];
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr() as *mut c_void, &mut size, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    buf.truncate(size);
    // Bố cục: argc (i32), đường dẫn file chạy, các byte 0 đệm, rồi argv[0..argc] cách nhau bằng 0.
    let argc = i32::from_ne_bytes(buf[..4].try_into().ok()?) as usize;
    let mut rest = &buf[4..];
    let exe_end = rest.iter().position(|&b| b == 0)?;
    rest = &rest[exe_end..];
    let start = rest.iter().position(|&b| b != 0)?;
    rest = &rest[start..];
    Some(rest.split(|&b| b == 0).take(argc).map(|a| String::from_utf8_lossy(a).into_owned()).collect())
}
#[cfg(all(unix, not(target_os = "macos")))]
fn argv_of(pid: libc::pid_t) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let v: Vec<String> = raw.split(|&b| b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    (!v.is_empty()).then_some(v)
}

/// Tên chương trình để hiện cho người dùng: tên file chạy, bỏ "-" của login shell. Chạy qua trình thông dịch
/// (node, python, bun…) thì lấy tên script (vd `node /usr/local/bin/codex` → "codex"), bỏ đuôi .js / .py…
pub fn program_name(argv: &[String]) -> Option<String> {
    fn base(s: &str) -> String {
        let b = s.rsplit(['/', '\\']).next().unwrap_or(s).trim_start_matches('-');
        let b = b.strip_suffix(".exe").unwrap_or(b);
        for ext in [".js", ".mjs", ".cjs", ".ts", ".py", ".rb", ".pl", ".sh"] {
            if let Some(x) = b.strip_suffix(ext) {
                return x.to_string();
            }
        }
        b.to_string()
    }
    let name = base(argv.first()?);
    let interp = ["node", "nodejs", "bun", "deno", "ruby", "perl", "tsx", "ts-node"].contains(&name.as_str())
        || name.starts_with("python");
    if interp {
        for a in &argv[1..] {
            if a == "-c" || a == "-e" || a == "-m" {
                break;
            }
            if !a.starts_with('-') {
                return Some(base(a));
            }
        }
    }
    (!name.is_empty()).then_some(name)
}

/// Shell tương tác (đang ở dấu nhắc lệnh, không chạy chương trình nào).
pub fn is_shell_name(name: &str) -> bool {
    ["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "nu", "elvish", "xonsh", "pwsh", "powershell", "cmd"].contains(&name)
}

/// Chương trình đang chạy phía trước trong terminal.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Foreground {
    /// Thư mục hiện tại (None nếu không đọc được).
    pub cwd: Option<String>,
    /// Tên chương trình (xem `program_name`).
    pub program: Option<String>,
    /// Đang ở dấu nhắc của shell.
    pub shell: bool,
}

impl Session {
    /// Tiến trình đang chạy phía trước (shell, trợ lý, nano…), không biết thì tiến trình chính.
    #[cfg(unix)]
    fn foreground_pid(&self) -> Option<libc::pid_t> {
        let fg = self._master.lock().ok().and_then(|m| m.process_group_leader());
        fg.or_else(|| self.child.lock().ok().and_then(|c| c.process_id()).map(|p| p as libc::pid_t))
    }

    /// Thư mục, tên chương trình đang chạy phía trước trong terminal. Windows: chưa hỗ trợ (None).
    pub fn foreground(&self) -> Option<Foreground> {
        #[cfg(unix)]
        {
            let pid = self.foreground_pid()?;
            let program = argv_of(pid).and_then(|a| program_name(&a));
            let shell = program.as_deref().is_some_and(is_shell_name);
            Some(Foreground { cwd: cwd_of(pid), program, shell })
        }
        #[cfg(not(unix))]
        {
            None
        }
    }

    /// Thư mục hiện tại trong terminal: của tiến trình đang chạy phía trước (shell sau khi `cd`, hoặc lệnh / trợ lý
    /// đang chạy), không có thì của tiến trình chính. Windows: chưa hỗ trợ (None).
    pub fn cwd(&self) -> Option<String> {
        #[cfg(unix)]
        {
            let fg = self._master.lock().ok().and_then(|m| m.process_group_leader());
            let main = || self.child.lock().ok().and_then(|c| c.process_id()).map(|p| p as libc::pid_t);
            fg.and_then(cwd_of).or_else(|| main().and_then(cwd_of))
        }
        #[cfg(not(unix))]
        {
            None
        }
    }
}

/// Chương trình đang chạy phía trước trong terminal, dạng JSON {"cwd","program","shell"} (xem `Foreground`);
/// NULL nếu không biết. Giải phóng bằng `jv_free`.
#[no_mangle]
pub unsafe extern "C" fn jv_foreground(s: *mut Session) -> *mut c_char {
    match s.as_ref().and_then(|s| s.foreground()).and_then(|f| serde_json::to_string(&f).ok()).and_then(|j| CString::new(j).ok()) {
        Some(c) => c.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// Thư mục hiện tại trong terminal (xem `Session::cwd`); NULL nếu không biết. Giải phóng bằng `jv_free`.
#[no_mangle]
pub unsafe extern "C" fn jv_cwd(s: *mut Session) -> *mut c_char {
    match s.as_ref().and_then(|s| s.cwd()).and_then(|d| CString::new(d).ok()) {
        Some(c) => c.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// Mã lăn chuột `count` nấc (lên nếu `up`) tại ô (cột, dòng) tính từ 1, theo cách mã hoá chương trình đã chọn
/// (`mouse`: 1 kiểu cũ ESC [ M, 2 SGR ESC [ < …). Rỗng khi chương trình không bắt chuột.
fn wheel_bytes(mouse: u8, up: bool, count: usize, col: u16, row: u16) -> Vec<u8> {
    let button: u16 = if up { 64 } else { 65 };
    let one: Vec<u8> = match mouse {
        2 => format!("\x1b[<{button};{col};{row}M").into_bytes(),
        1 => vec![0x1b, b'[', b'M', (32 + button) as u8, (32 + col.min(223)) as u8, (32 + row.min(223)) as u8],
        _ => return vec![],
    };
    one.repeat(count)
}

/// Lăn chuột trên terminal: chương trình đang bắt chuột (vd Claude Code ở màn hình phụ) thì gửi `count` nấc lăn
/// (lên nếu `up != 0`) vào chương trình để nó tự cuộn và trả 1; không thì trả 0 (giao diện tự cuộn lịch sử như thường).
#[no_mangle]
pub unsafe extern "C" fn jv_wheel(s: *mut Session, up: i32, count: i32) -> i32 {
    let Some(s) = s.as_ref() else { return 0 };
    let m = s.mouse.load(Ordering::Relaxed);
    if m == 0 {
        return 0;
    }
    if count <= 0 {
        return 1;
    }
    // Vị trí: giữa màn hình giả lập (vùng nội dung, không phải khung nhập ở đáy).
    let bytes = wheel_bytes(m, up != 0, count.min(50) as usize, 10, (s.rows.load(Ordering::Relaxed) / 2).max(1));
    let _ = s.tx.send(Msg::Input);
    if let Ok(mut w) = s.writer.lock() {
        let _ = w.write_all(&bytes);
        let _ = w.flush();
    }
    1
}

/// Gửi byte thô (phím điều khiển như ESC, Ctrl-C...).
#[no_mangle]
pub unsafe extern "C" fn jv_send_raw(s: *mut Session, bytes: *const u8, len: usize) {
    let Some(s) = s.as_ref() else { return };
    if bytes.is_null() {
        return;
    }
    let mut data = std::slice::from_raw_parts(bytes, len).to_vec();
    // CLI bật "application cursor keys" (DECCKM) thì mũi tên/Home/End phải là ESC O x, không phải ESC [ x.
    if s.app_cursor.load(Ordering::Relaxed)
        && data.len() == 3
        && data[0] == 0x1b
        && data[1] == b'['
        && matches!(data[2], b'A' | b'B' | b'C' | b'D' | b'H' | b'F')
    {
        data[1] = b'O';
    }
    // Phím điều hướng (ESC [ ...) không tạo chữ mới: không cần quét lại toàn bộ lịch sử.
    let _ = s.tx.send(if data.len() > 1 && data[0] == 0x1b { Msg::Input } else { Msg::Mark });
    if let Ok(mut w) = s.writer.lock() {
        let _ = w.write_all(&data);
        let _ = w.flush();
    }
}

/// Dừng và giải phóng phiên.
#[no_mangle]
pub unsafe extern "C" fn jv_stop(s: *mut Session) {
    if s.is_null() {
        return;
    }
    let s = Box::from_raw(s);
    let _ = s.tx.send(Msg::Stop);
    if let Ok(mut c) = s.child.lock() {
        // Child là trưởng phiên (setsid) nên pid cũng là id nhóm: giết cả nhóm, gồm các tiến trình con (MCP server...).
        #[cfg(unix)]
        if let Some(pid) = c.process_id() {
            let pg = pid as libc::pid_t;
            libc::killpg(pg, libc::SIGHUP);
            libc::killpg(pg, libc::SIGTERM);
            thread::sleep(Duration::from_millis(150));
            libc::killpg(pg, libc::SIGKILL);
        }
        let _ = c.kill();
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_history_scrolled_out_of_top_scroll_region() {
        // Như Codex: vùng cuộn dòng 1..=40 (khung nhập ở dưới), in 100 dòng ở đáy vùng cuộn.
        let mut p = vt100::Parser::new(50, 80, 1000);
        p.process(b"\x1b[1;40r\x1b[40;1H");
        for i in 0..100 {
            p.process(format!("\r\nline {i}").as_bytes());
        }
        p.process(b"\x1b[r");
        let all = super::collect_rows(&mut p, usize::MAX, false).join("\n");
        assert!(all.contains("line 0\n"), "dòng đầu tiên phải còn trong lịch sử cuộn");
        assert!(all.contains("line 99"));
    }

    #[test]
    fn wheel_encodings() {
        assert_eq!(super::wheel_bytes(2, true, 2, 10, 25), b"\x1b[<64;10;25M\x1b[<64;10;25M".to_vec());
        assert_eq!(super::wheel_bytes(1, false, 1, 10, 25), vec![0x1b, b'[', b'M', 32 + 65, 42, 57]);
        assert!(super::wheel_bytes(0, true, 3, 10, 25).is_empty());
    }

    #[test]
    fn program_names() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(super::program_name(&v(&["-zsh"])).as_deref(), Some("zsh"));
        assert_eq!(super::program_name(&v(&["/usr/bin/nano", "a.txt"])).as_deref(), Some("nano"));
        assert_eq!(super::program_name(&v(&["node", "--no-warnings", "/opt/homebrew/bin/codex"])).as_deref(), Some("codex"));
        assert_eq!(super::program_name(&v(&["node", "/x/bin/codex.js"])).as_deref(), Some("codex"));
        assert_eq!(super::program_name(&v(&["python3", "-m", "http.server"])).as_deref(), Some("python3"));
        assert_eq!(super::program_name(&v(&["kiro-cli", "chat"])).as_deref(), Some("kiro-cli"));
        assert!(super::is_shell_name("zsh"));
    }

    #[cfg(unix)]
    #[test]
    fn reads_foreground_program() {
        extern "C" fn cb(_: *mut c_void, _: i32, _: *const c_char) {}
        let cmd = CString::new("sleep 5").unwrap();
        let cwd = CString::new("/").unwrap();
        unsafe {
            let s = jv_start(cmd.as_ptr(), cwd.as_ptr(), cb, std::ptr::null_mut());
            assert!(!s.is_null());
            std::thread::sleep(Duration::from_millis(1500));
            let f = (*s).foreground();
            jv_stop(s);
            let f = f.expect("đọc được tiến trình phía trước");
            assert_eq!(f.program.as_deref(), Some("sleep"));
            assert!(!f.shell);
            assert_eq!(f.cwd.as_deref(), Some("/"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn reads_terminal_cwd() {
        extern "C" fn cb(_: *mut c_void, _: i32, _: *const c_char) {}
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let cmd = CString::new("sleep 5").unwrap();
        let cwd = CString::new(dir.to_string_lossy().as_ref()).unwrap();
        unsafe {
            let s = jv_start(cmd.as_ptr(), cwd.as_ptr(), cb, std::ptr::null_mut());
            assert!(!s.is_null());
            std::thread::sleep(Duration::from_millis(1500));
            let got = (*s).cwd();
            jv_stop(s);
            assert_eq!(got.map(std::path::PathBuf::from), Some(dir));
        }
    }

    #[test]
    fn collapses_long_blank_runs() {
        let rows: Vec<String> = ["a", "", "", "", "", "b", "", "c"].iter().map(|s| s.to_string()).collect();
        let (out, cur) = super::collapse_blank_runs(rows.clone(), Some(5));
        assert_eq!(out, vec!["a", "", "b", "", "c"]);
        assert_eq!(cur, Some(2));
        assert_eq!(super::collapse_blank_runs(rows.clone(), Some(3)).1, Some(1));
        assert_eq!(super::collapse_blank_runs(rows, Some(7)).1, Some(4));
        assert!(super::is_blank_row("\x1b[0m   \x1b[44m "));
    }

    use super::*;
    use std::sync::Mutex as M;
    static OUT: M<Vec<(i32, String)>> = M::new(Vec::new());
    extern "C" fn cb(_: *mut c_void, k: i32, t: *const c_char) {
        OUT.lock().unwrap().push((k, unsafe { CStr::from_ptr(t) }.to_string_lossy().into()));
    }

    #[test]
    fn cursor_pos_matches_styled_rows() {
        let mut p = vt100::Parser::new(ROWS, COLS, SCROLLBACK);
        p.process("ab\r\nxin chào".as_bytes());
        assert_eq!(cursor_pos(&mut p, SCREEN_MAX_LINES), (1, 8, true));
        // Ký tự rộng chiếm 2 ô nhưng chỉ là 1 ký tự trong chuỗi của dòng.
        p.process("\r\n中x\x1b[?25l".as_bytes());
        assert_eq!(cursor_pos(&mut p, SCREEN_MAX_LINES), (2, 2, false));
        // Có lịch sử cuộn: chỉ số dòng vẫn khớp với danh sách collect_rows.
        for i in 0..80 { p.process(format!("\r\nrow {i}").as_bytes()); }
        let rows = collect_rows(&mut p, SCREEN_MAX_LINES, false);
        let (l, c, _) = cursor_pos(&mut p, SCREEN_MAX_LINES);
        assert_eq!(rows[l], "row 79");
        assert_eq!(c, 6);
    }

    #[test]
    fn clear_command_drops_scrollback() {
        let mut p = vt100::Parser::new(5, 20, 100);
        let mut c = ClearScrollback::default();
        for i in 0..30 { c.feed(&mut p, format!("row {i}\r\n").as_bytes()); }
        assert!(collect_rows(&mut p, 100, false).len() > 5);
        // Chuỗi `clear` của xterm-256color, bị cắt đôi giữa hai lần đọc.
        c.feed(&mut p, b"\x1b[3");
        c.feed(&mut p, b"J\x1b[H\x1b[2Jprompt$ ");
        let rows = collect_rows(&mut p, 100, false);
        assert_eq!(rows.iter().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>(), vec!["prompt$"], "{rows:?}");
        assert_eq!(rows.len(), 5);
    }

    #[test]
    fn styled_rows_keep_colors() {
        let mut p = vt100::Parser::new(5, 20, 100);
        p.process(b"\x1b[31mred\x1b[0m ok\r\n\x1b[1;42mBAR\x1b[0m");
        let rows = collect_rows(&mut p, 10, true);
        assert!(rows.iter().any(|l| l.starts_with("\x1b[0;31mred") && l.contains(" ok")), "{rows:?}");
        assert!(rows.iter().any(|l| l.contains("\x1b[0;42;1mBAR")), "{rows:?}");
        let plain = collect_rows(&mut p, 10, false);
        assert!(plain.iter().any(|l| l == "red ok"), "{plain:?}");
    }

    #[test]
    fn stop_kills_whole_process_group() {
        extern "C" fn nop(_: *mut c_void, _: i32, _: *const c_char) {}
        unsafe {
            let c = CString::new("sleep 4711 & sleep 4712 & wait").unwrap();
            let s = jv_start(c.as_ptr(), std::ptr::null(), nop, std::ptr::null_mut());
            assert!(!s.is_null());
            thread::sleep(Duration::from_millis(1500));
            let alive = || std::process::Command::new("pgrep").args(["-f", "sleep 471[12]"]).output().unwrap().stdout.len() > 0;
            assert!(alive(), "children should be running");
            jv_stop(s);
            thread::sleep(Duration::from_millis(600));
            assert!(!alive(), "children should be gone after stop");
        }
    }

    #[test]
    fn echo_roundtrip() {
        unsafe {
            let c = CString::new("printf 'line one\\nxin chào bạn\\n'; sleep 2").unwrap();
            let s = jv_start(c.as_ptr(), std::ptr::null(), cb, std::ptr::null_mut());
            assert!(!s.is_null());
            thread::sleep(Duration::from_millis(3500));
            jv_stop(s);
        }
        let out = OUT.lock().unwrap();
        let spoken: String = out.iter().filter(|(k, _)| *k == EV_SPEAK).map(|(_, t)| t.clone()).collect::<Vec<_>>().join("\n");
        assert!(spoken.contains("line one"), "{spoken}");
        assert!(spoken.contains("xin chào bạn"), "{spoken}");
    }
}
