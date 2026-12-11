//! Động cơ của ứng dụng (cổng từ Brain.swift), không phụ thuộc giao diện.
//! Hiểu lệnh và đọc hiểu màn hình dùng chung với bản macOS ở `jarvis_core::brain`; ở đây chỉ thực thi.
//!
//! Mỗi app native (GTK4 trên Linux, WinUI 3 trên Windows) chỉ cần:
//! 1. gọi các hàm lệnh (`submit`, `open_agent`, `key_named`…) khi người dùng thao tác;
//! 2. gọi `tick()` khoảng 30 lần/giây, nếu trả về true thì vẽ lại theo `snapshot()`;
//! 3. thực hiện các `HostAction` lấy từ `take_actions()` (đọc to, thu nhỏ cửa sổ, chọn thư mục…).
//!
//! Mọi hàm chạy trên một luồng (luồng giao diện). Luồng nền chỉ dùng để gửi chữ vào PTY và tìm thư mục.

use crate::ansi::{self, char_width, Run};
use crate::agent::Agent;
use crate::brain::router::{self, Ctx, Route, RouteAgent};
use crate::brain::screen::{self, Answer};
use crate::brain::text::fold;
use crate::brain::{catalog, keys};
use crate::pty::{Event, Pty};
use crate::settings::Settings;
use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Off,
    Ready,
    Listening,
    Working,
    Speaking,
}

/// Việc app phải làm hộ động cơ (những thứ phụ thuộc hệ điều hành).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostAction {
    /// Đọc to. `lang` "vi" | "en"; `rate`, `volume` trong 0..1. Đọc xong (hoặc lỗi) app gọi `speech_ended()`.
    Speak { text: String, lang: String, rate: f32, volume: f32 },
    StopSpeaking,
    /// true: thu nhỏ; false: khôi phục và đưa cửa sổ lên trên cùng.
    Minimize { on: bool },
    Fullscreen { on: bool },
    /// Mở hộp chọn thư mục; chọn xong gọi `set_work_dir`.
    PickFolder { initial: String },
    /// Âm báo ngắn: "ping" (CLI hỏi), "done" (CLI xong), "error".
    Sound { name: String },
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RunView {
    pub text: String,
    pub col: usize,
    pub cols: usize,
    /// 0xRRGGBB
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct AgentView {
    pub id: String,
    pub title: String,
    pub command: String,
    pub voice: String,
    pub builtin: bool,
    pub running: bool,
    pub default: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct FlashView {
    pub id: i32,
    pub label: String,
    pub wide: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct CmdView {
    pub say: String,
    pub what: String,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct CursorView {
    pub row: usize,
    pub col: usize,
}

#[derive(Serialize, Clone, Debug)]
pub struct SettingsView {
    pub lang: String,
    pub muted: bool,
    pub volume: f32,
    pub rate: f32,
    pub theme: String,
    pub term_alpha: f32,
    pub alert_prompts: bool,
    pub auto_approve: bool,
    pub manual_mode: bool,
    pub work_dir: String,
    pub default_agent: String,
}

/// Mọi thứ app cần để vẽ một khung hình.
#[derive(Serialize, Clone, Debug)]
pub struct Snapshot {
    pub phase: Phase,
    /// Dòng trạng thái lớn cạnh quả cầu.
    pub status: String,
    /// Dòng nhỏ dưới trạng thái (lệnh vừa nhận / gợi ý).
    pub heard: String,
    pub session_running: bool,
    pub agent_title: String,
    pub agents: Vec<AgentView>,
    pub flashes: Vec<FlashView>,
    /// Màn hình terminal theo dòng; chữ mờ khi chưa có phiên nằm ở `hint`.
    pub rows: Vec<Vec<RunView>>,
    pub hint: String,
    pub cursor: Option<CursorView>,
    /// Dark theme đã tính (theo cài đặt hoặc theo hệ thống).
    pub dark: bool,
    pub settings: SettingsView,
    pub work_dir_label: String,
    pub commands: Vec<CmdView>,
    /// Tăng mỗi khi app nên đưa focus về terminal.
    pub focus_tick: i32,
}

/// Phím không phải chữ, đã chuẩn hoá giữa các hệ điều hành.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Escape,
    Backspace,
    Enter,
    Tab,
    BackTab,
}

struct Reply {
    lines: Vec<String>,
    sent: String,
    due: Instant,
    deadline: Instant,
}

enum Async {
    Folders(Vec<String>, String),
}

/// Việc chờ người dùng trả lời "có / không" trước khi làm (vì khó quay lại).
#[derive(Clone, Debug)]
enum Confirm {
    /// Đóng trợ lý đang chạy và mở trợ lý khác.
    Open(usize),
    Close,
    /// Ctrl+D, hoặc Ctrl+C lần hai: có thể thoát hẳn trợ lý.
    Keys(Vec<String>),
    /// Đổi thư mục khi đang có phiên: trợ lý được mở lại ở đó.
    SwitchDir(String),
    /// Trợ lý đang hỏi xác nhận: Esc huỷ câu hỏi đó rồi gửi câu mới.
    DismissAndSend(String),
}

enum Pending {
    /// Gửi câu cho trợ lý (sau khi Esc huỷ hộp hỏi).
    SendText(String),
    /// "Làm đi": Enter sau Tab.
    EnterAfterTab,
    /// Bấm chuột sang dòng khác: chờ CLI vẽ lại rồi chỉnh cột.
    SeekColumn { row: usize, col: usize },
}

pub struct Engine {
    cfg: Settings,
    agents: Vec<Agent>,
    agent: usize,
    pty: Option<Arc<Pty>>,
    rx: Option<Receiver<Event>>,
    screen: String,
    lines: Vec<Vec<Run>>,
    cursor: Option<(usize, usize, bool)>,
    typed: usize,
    phase: Phase,
    heard: String,
    last_change: Instant,
    speaking_until: Option<Instant>,
    watch_due: Option<Instant>,
    approve_due: Option<Instant>,
    last_approve: Option<Instant>,
    /// Lần gửi ↑/↓ gần nhất của tự duyệt và màn hình lúc đó: chờ màn hình vẽ lại rồi mới gửi tiếp.
    approve_move: Option<(Instant, String)>,
    watch_finish: bool,
    alerted: String,
    reply: Option<Reply>,
    last_agent_text: String,
    last_reply_all: Vec<String>,
    flashes: Vec<(i32, String, bool, Instant)>,
    flash_id: i32,
    dir_choices: Vec<String>,
    atx: Sender<Async>,
    arx: Receiver<Async>,
    actions: Vec<HostAction>,
    pending: Vec<(Instant, Pending)>,
    system_dark: bool,
    dirty: bool,
    focus_tick: i32,
    confirm: Option<Confirm>,
    last_ctrl_c: Option<Instant>,
    /// Câu nói lúc chưa có phiên: mở trợ lý rồi gửi khi nó sẵn sàng (câu, lúc bắt đầu chờ).
    queued: Option<(String, Instant)>,
}

const FLASH_MS: u64 = 1150;
const MAX_ROWS: usize = 400;

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Engine {
        Self::with_settings(Settings::load())
    }

    pub fn with_settings(cfg: Settings) -> Engine {
        let (atx, arx) = channel();
        let mut e = Engine {
            cfg,
            agents: vec![],
            agent: 0,
            pty: None,
            rx: None,
            screen: String::new(),
            lines: vec![],
            cursor: None,
            typed: 0,
            phase: Phase::Ready,
            heard: String::new(),
            last_change: Instant::now(),
            speaking_until: None,
            watch_due: None,
            approve_due: None,
            last_approve: None,
            approve_move: None,
            watch_finish: false,
            alerted: String::new(),
            reply: None,
            last_agent_text: String::new(),
            last_reply_all: vec![],
            flashes: vec![],
            flash_id: 0,
            dir_choices: vec![],
            atx,
            arx,
            actions: vec![],
            pending: vec![],
            system_dark: true,
            dirty: true,
            focus_tick: 0,
            confirm: None,
            last_ctrl_c: None,
            queued: None,
        };
        e.reload_agents();
        e
    }

    fn vi(&self) -> bool {
        self.cfg.lang == "vi"
    }
    fn tr(&self, vi: &str, en: &str) -> String {
        if self.vi() { vi } else { en }.to_string()
    }
    fn agent(&self) -> &Agent {
        &self.agents[self.agent]
    }
    fn running(&self) -> bool {
        self.pty.is_some()
    }
    fn is_dark(&self) -> bool {
        match self.cfg.theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => self.system_dark,
        }
    }

    fn reload_agents(&mut self) {
        let current = self.agents.get(self.agent).map(|a| a.id.clone());
        self.agents = Agent::builtin();
        self.agents.extend(self.cfg.custom_agents.iter().cloned().map(|mut a| {
            a.builtin = false;
            a
        }));
        let want = current.unwrap_or_else(|| self.cfg.default_agent.clone());
        self.agent = self.agents.iter().position(|a| a.id == want).unwrap_or(0);
        self.dirty = true;
    }

    // ================= API cho app =================

    /// Các việc app cần làm, mỗi việc chỉ lấy một lần.
    pub fn take_actions(&mut self) -> Vec<HostAction> {
        std::mem::take(&mut self.actions)
    }

    /// App đã đọc xong (hoặc bị ngắt, hoặc không đọc được).
    pub fn speech_ended(&mut self) {
        self.speaking_until = None;
        if self.phase == Phase::Speaking {
            self.phase = Phase::Ready;
            self.dirty = true;
        }
    }

    /// Hệ điều hành đang dùng giao diện tối (dùng khi cài đặt theme = "system").
    pub fn set_system_dark(&mut self, dark: bool) {
        if self.system_dark != dark {
            self.system_dark = dark;
            self.dirty = true;
        }
    }

    pub fn set_lang(&mut self, lang: &str) {
        self.cfg.lang = if lang == "en" { "en" } else { "vi" }.into();
        self.save();
    }
    pub fn set_theme(&mut self, theme: &str) {
        self.cfg.theme = match theme {
            "dark" | "light" => theme,
            _ => "system",
        }
        .into();
        self.save();
    }
    pub fn set_muted(&mut self, v: bool) {
        // Đang ở chế độ vô lăng: loa luôn tắt.
        let v = v || self.cfg.manual_mode;
        self.cfg.muted = v;
        if v {
            self.stop_speaking();
        }
        self.save();
    }
    /// Bật / tắt tự duyệt. Bật: xem ngay màn hình, đang có hộp hỏi quyền thì chọn "Create allow rule" luôn.
    pub fn set_auto_approve(&mut self, v: bool) {
        self.cfg.auto_approve = v;
        self.approve_due = if v { Some(Instant::now()) } else { None };
        self.save();
    }

    /// Chế độ vô lăng: bật thì tắt tiếng loa (và không đọc gì); tắt thì trả loa về trạng thái trước đó.
    pub fn set_manual_mode(&mut self, v: bool) {
        if v == self.cfg.manual_mode {
            return;
        }
        if v {
            self.cfg.manual_prev_muted = self.cfg.muted;
            self.cfg.manual_mode = true;
            self.cfg.muted = true;
            self.stop_speaking();
        } else {
            self.cfg.manual_mode = false;
            self.cfg.muted = self.cfg.manual_prev_muted;
        }
        self.save();
    }

    /// Hộp hỏi quyền: đưa lựa chọn tới "Create allow rule" (↓/↑) rồi Enter; không có mục đó thì Enter trên "Allow once".
    /// Enter tối đa một lần mỗi 0,8 giây; sau khi gửi ↑/↓ thì chờ màn hình vẽ lại (tối đa 1,5 giây) rồi mới xét tiếp.
    fn auto_approve_now(&mut self, now: Instant) {
        if !self.cfg.auto_approve || !self.running() {
            return;
        }
        let Some(step) = approval_step(&self.screen) else { return };
        if let Some((t, ref scr)) = self.approve_move {
            if *scr == self.screen && now.duration_since(t) < Duration::from_millis(1500) {
                self.approve_due = Some(now + Duration::from_millis(300));
                return;
            }
        }
        match step {
            ApprovalStep::Enter => {
                if let Some(t) = self.last_approve.filter(|t| now.duration_since(*t) < Duration::from_millis(800)) {
                    self.approve_due = Some(t + Duration::from_millis(850));
                    return;
                }
                self.last_approve = Some(now);
                self.approve_move = None;
                self.press("enter");
                self.flash("⏎", false);
            }
            ApprovalStep::Move(d) => {
                let id = if d > 0 { "down" } else { "up" };
                for _ in 0..d.unsigned_abs() {
                    self.press(id);
                }
                self.flash(if d > 0 { "↓" } else { "↑" }, false);
                self.approve_move = Some((now, self.screen.clone()));
                self.approve_due = Some(now + Duration::from_millis(400));
            }
        }
    }

    /// Kéo thả / dán file: mỗi đường dẫn (một dòng một đường dẫn) thành ` '/đường/dẫn'`, không nhấn Enter.
    pub fn paste_files(&mut self, paths: &str) {
        let t = quote_paths(paths);
        if !t.is_empty() {
            self.paste(&t);
            self.focus_tick += 1;
        }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.cfg.volume = v.clamp(0.0, 1.0);
        self.save();
    }
    pub fn set_rate(&mut self, v: f32) {
        self.cfg.rate = v.clamp(0.2, 0.9);
        self.save();
    }
    pub fn set_term_alpha(&mut self, v: f32) {
        self.cfg.term_alpha = v.clamp(0.1, 1.0);
        self.save();
    }
    pub fn set_alert_prompts(&mut self, v: bool) {
        self.cfg.alert_prompts = v;
        self.save();
    }
    pub fn set_default_agent(&mut self, id: &str) {
        if self.agents.iter().any(|a| a.id == id) {
            self.cfg.default_agent = id.into();
            if !self.running() {
                self.agent = self.agents.iter().position(|a| a.id == id).unwrap_or(0);
            }
            self.save();
        }
    }

    /// Thêm hoặc sửa trợ lý tuỳ chỉnh. `id` rỗng = thêm mới.
    pub fn save_agent(&mut self, id: &str, title: &str, command: &str, voice: &str) {
        let (title, command) = (title.trim(), command.trim());
        if title.is_empty() || command.is_empty() || self.agents.iter().any(|a| a.builtin && a.id == id) {
            return;
        }
        let voice = if voice.trim().is_empty() { format!("Open {title}") } else { voice.trim().to_string() };
        let new_id = if id.is_empty() { format!("custom-{}", fold(title).replace(' ', "-")) } else { id.to_string() };
        let a = Agent { id: new_id.clone(), title: title.into(), voice, command: command.into(), builtin: false };
        match self.cfg.custom_agents.iter_mut().find(|x| x.id == new_id) {
            Some(x) => *x = a,
            None => self.cfg.custom_agents.push(a),
        }
        self.reload_agents();
        self.save();
    }

    pub fn delete_agent(&mut self, id: &str) {
        if self.running() && self.agent().id == id {
            self.close_session(false);
        }
        self.cfg.custom_agents.retain(|a| a.id != id);
        if self.cfg.default_agent == id {
            self.cfg.default_agent = "kiro".into();
        }
        self.agent = 0;
        self.reload_agents();
        self.save();
    }

    /// Chọn xong thư mục (sau `HostAction::PickFolder`).
    pub fn set_work_dir(&mut self, path: &str) {
        if !path.is_empty() {
            self.switch_dir(path.to_string());
        }
    }
    pub fn request_pick_folder(&mut self) {
        self.actions.push(HostAction::PickFolder { initial: self.cfg.work_dir.clone() });
    }

    pub fn open_agent(&mut self, id: &str) {
        if let Some(i) = self.agents.iter().position(|a| a.id == id) {
            // Trợ lý này đang chạy: không tắt rồi mở lại, chỉ đọc tình hình.
            if self.running() && self.agent == i {
                self.read_status();
            } else {
                self.launch(i);
            }
        }
    }

    pub fn close(&mut self) {
        self.close_session(true);
    }

    /// Chạm quả cầu: đang đọc thì dừng, có phiên thì đọc tình hình.
    pub fn orb_tapped(&mut self) {
        if self.phase == Phase::Speaking {
            self.stop_speaking();
        } else if self.running() {
            self.read_status();
        } else {
            let m = self.tr("Gõ “mở Kiro” hoặc “mở Claude” vào ô bên dưới để bắt đầu.", "Type “open Kiro” or “open Claude” below to begin.");
            self.say(&m);
        }
    }

    /// Nút phím nhanh dưới terminal ("up", "down", "enter", "esc", "yes", "no", "ctrl-c").
    pub fn press_key(&mut self, id: &str) {
        if self.running() {
            self.press(id);
            self.focus_tick += 1;
        }
    }

    /// Một câu lệnh gõ (hoặc nhận dạng được) từ người dùng.
    pub fn submit(&mut self, raw: &str) {
        let t = raw.trim();
        if t.is_empty() {
            return;
        }
        self.heard = format!("“{t}”");
        self.dirty = true;
        let ctx = Ctx {
            // Lệnh gõ tay ở ô lệnh: câu không khớp lệnh nào thì gửi thẳng cho trợ lý (khi nói mới cần "gõ / type").
            spoken: false,
            typing: false,
            has_session: self.running(),
            agent_asking: self.running() && self.cli_question().is_some(),
            confirm_pending: self.confirm.is_some(),
            dir_choices: self.dir_choices.len(),
            agents: self.agents.iter().map(|a| RouteAgent { id: a.id.clone(), title: a.title.clone(), voice: a.voice.clone() }).collect(),
            personal: self.cfg.personal.clone(),
        };
        let route = router::route(t, &ctx);
        if let Route::Confirm { yes } = route {
            self.resolve_confirm(yes);
            return;
        }
        // Đang chờ "có / không" mà gõ câu khác: bỏ câu hỏi đó, chạy câu mới như bình thường.
        if self.confirm.take().is_some() {
            let m = self.tr("Đã bỏ qua câu hỏi xác nhận.", "Confirmation dismissed.");
            self.flash(&m, true);
        }
        let choices = std::mem::take(&mut self.dir_choices);
        match route {
            Route::None | Route::Confirm { .. } => {}
            Route::ChooseDir { index } => self.request_switch_dir(choices[index - 1].clone()),
            Route::CancelDir => {
                let m = self.tr("Vâng, giữ nguyên thư mục.", "Okay, staying in this folder.");
                self.say(&m);
            }
            Route::Personal { id } | Route::Command { id } => self.exec(&id),
            Route::Keys { ids } => self.send_keys(ids),
            Route::MoveDir { name } => self.find_folders(&name),
            Route::Answer { yes } => self.answer_question(yes),
            Route::Open { id } => self.request_open(&id),
            Route::EnterMisheard => {
                let m = self.tr("Nói “gõ enter”", "Say “press enter”");
                self.flash(&m, true);
                self.actions.push(HostAction::Sound { name: "error".into() });
            }
            Route::Send { text } => self.send_command(&text),
            // Câu NÓI không có "gõ / type" (khi app có nhận dạng giọng nói): không gửi, nhắc cách nói.
            Route::Unknown { .. } => {
                let t = self.agent().title.clone();
                let m = self.tr(&format!("Muốn gửi cho {t}, hãy nói gõ, rồi nội dung."), &format!("To send it to {t}, say type, then your message."));
                self.actions.push(HostAction::Sound { name: "error".into() });
                self.say(&m);
            }
        }
    }

    /// Phím đặc biệt khi terminal đang có focus. true nếu đã xử lý.
    pub fn key_named(&mut self, key: NamedKey, shift: bool) -> bool {
        if !self.running() {
            return false;
        }
        let b: &[u8] = match key {
            NamedKey::Up => keys::UP,
            NamedKey::Down => keys::DOWN,
            NamedKey::Right => keys::RIGHT,
            NamedKey::Left => keys::LEFT,
            NamedKey::Home => &[27, 91, 72],
            NamedKey::End => &[27, 91, 70],
            NamedKey::PageUp => &[27, 91, 53, 126],
            NamedKey::PageDown => &[27, 91, 54, 126],
            NamedKey::Delete => &[27, 91, 51, 126],
            NamedKey::Escape => &[27],
            NamedKey::Backspace => &[127],
            NamedKey::Enter => &[13],
            NamedKey::Tab if shift => &[27, 91, 90],
            NamedKey::Tab => &[9],
            NamedKey::BackTab => &[27, 91, 90],
        };
        self.raw(b);
        match b {
            [13] => {
                self.typed = 0;
                self.arm_reply("");
            }
            [27] => {
                self.typed = 0;
                self.reply = None;
            }
            [127] => self.typed = self.typed.saturating_sub(1),
            _ => {}
        }
        true
    }

    /// Chữ gõ vào terminal (đã qua bàn phím / bộ gõ của hệ điều hành, gồm cả tiếng Việt).
    /// `ctrl` + chữ cái gửi mã điều khiển (Ctrl+C = 0x03). true nếu đã xử lý.
    pub fn key_text(&mut self, text: &str, ctrl: bool, alt: bool) -> bool {
        if !self.running() || text.is_empty() {
            return false;
        }
        let first = text.chars().next().unwrap();
        if ctrl && first.is_ascii_alphabetic() {
            let b = [first.to_ascii_lowercase() as u8 & 0x1f];
            self.raw(&b);
            if b[0] == 3 {
                self.typed = 0;
                self.reply = None;
            }
            return true;
        }
        if text.chars().all(|c| c.is_control()) {
            return false;
        }
        let s = if alt { format!("\x1b{text}") } else { text.to_string() };
        if let Some(p) = &self.pty {
            p.send(&s, false);
        }
        self.typed += text.chars().count();
        true
    }

    /// Dán chữ (Ctrl+Shift+V): gửi nguyên văn, không nhấn Enter.
    pub fn paste(&mut self, text: &str) {
        if let Some(p) = self.pty.clone() {
            let t = text.replace("\r\n", "\n");
            self.typed += t.chars().count();
            std::thread::spawn(move || p.send(&t, false));
        }
    }

    /// Bấm chuột vào ô (dòng `row` trong `snapshot().rows`, cột ô `col`): gửi ←/→ (và ↑/↓ trong ô nhập nhiều dòng)
    /// để con trỏ soạn tới đó.
    pub fn terminal_click(&mut self, row: usize, col: usize) {
        if !self.running() || self.lines.is_empty() {
            return;
        }
        let Some((cl, cc)) = self.cursor_position() else { return };
        let row = row + self.row_offset();
        if row != cl {
            // Chỉ đi khi cả hai dòng cùng nằm trong ô nhập (không vắt qua viền ─), để ↑/↓ không mở lịch sử lệnh.
            if row.abs_diff(cl) > 12 || row >= self.lines.len() {
                return;
            }
            let (a, b) = (row.min(cl), row.max(cl));
            if (a..=b).any(|i| screen::is_border(&ansi::plain(&self.lines[i]))) {
                return;
            }
            let up = row < cl;
            for _ in 0..row.abs_diff(cl) {
                self.send_bytes(if up { keys::UP } else { keys::DOWN });
            }
            self.flash(if up { "↑" } else { "↓" }, false);
            self.pending.push((Instant::now() + Duration::from_millis(300), Pending::SeekColumn { row, col }));
        } else {
            self.move_column(row, cc, col);
        }
        self.typed = 0; // không còn biết chắc con trỏ ở cuối dòng: "xoá đi" dùng ⌃U
        self.focus_tick += 1;
    }

    pub fn snapshot(&self) -> Snapshot {
        let skip = self.row_offset();
        let dark = self.is_dark();
        let (dfg, dbg) = if dark { ((0xeb, 0xeb, 0xeb), (0x00, 0x00, 0x00)) } else { ((0x14, 0x14, 0x14), (0xff, 0xff, 0xff)) };
        let hex = |c: (u8, u8, u8)| ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | c.2 as u32;
        let rows = self.lines[skip..]
            .iter()
            .map(|line| {
                line.iter()
                    .map(|r| {
                        let (fg, bg) = ansi::resolve(&r.style, dark, dfg, dbg);
                        RunView {
                            text: r.text.clone(),
                            col: r.col,
                            cols: r.cols,
                            fg: hex(fg),
                            bg: bg.map(hex),
                            bold: r.style.bold,
                            italic: r.style.italic,
                            underline: r.style.underline,
                        }
                    })
                    .collect()
            })
            .collect();
        let cursor = match self.cursor_position() {
            Some((line, col)) if line >= skip && line < self.lines.len() => Some(CursorView { row: line - skip, col }),
            _ => None,
        };
        let vi = self.vi();
        let work_dir_label = std::path::Path::new(&self.cfg.work_dir)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.cfg.work_dir.clone());
        Snapshot {
            phase: self.phase,
            status: self.status_text(),
            heard: if self.heard.is_empty() { self.tr("Gõ lệnh như khi nói: “mở kiro”, “dừng”, “làm đi”…", "Type commands as you'd say them: “open kiro”, “stop”, “do it”…") } else { self.heard.clone() },
            session_running: self.running(),
            agent_title: self.agent().title.clone(),
            agents: self
                .agents
                .iter()
                .enumerate()
                .map(|(i, a)| AgentView {
                    id: a.id.clone(),
                    title: a.title.clone(),
                    command: a.command.clone(),
                    voice: a.voice.clone(),
                    builtin: a.builtin,
                    running: self.running() && i == self.agent,
                    default: a.id == self.cfg.default_agent,
                })
                .collect(),
            flashes: self.flashes.iter().map(|f| FlashView { id: f.0, label: f.1.clone(), wide: f.2 }).collect(),
            rows,
            hint: if self.running() {
                String::new()
            } else {
                self.tr(
                    "Gõ “mở Claude” hoặc “mở Kiro” vào ô bên dưới, hoặc bấm ✦ để chọn trợ lý.\nKhi có phiên: gõ phím như terminal bình thường. Ctrl+Shift+C / V để sao chép / dán.",
                    "Type “open Claude” or “open Kiro” below, or press ✦ to pick an agent.\nWith a session: type as in a normal terminal. Ctrl+Shift+C / V to copy / paste.",
                )
            },
            cursor,
            dark,
            settings: SettingsView {
                lang: self.cfg.lang.clone(),
                muted: self.cfg.muted,
                volume: self.cfg.volume,
                rate: self.cfg.rate,
                theme: self.cfg.theme.clone(),
                term_alpha: self.cfg.term_alpha,
                alert_prompts: self.cfg.alert_prompts,
                auto_approve: self.cfg.auto_approve,
                manual_mode: self.cfg.manual_mode,
                work_dir: self.cfg.work_dir.clone(),
                default_agent: self.cfg.default_agent.clone(),
            },
            work_dir_label,
            commands: [CmdView {
                say: self.tr("gõ <câu> (hoặc gõ thẳng câu vào ô lệnh)", "type <text> (or just type it in the box)"),
                what: self.tr("Gửi câu cho trợ lý kèm Enter. Khi nói, câu không có “gõ” sẽ không được gửi.", "Send it to the agent with Enter. When speaking, sentences without “type” are not sent."),
            }]
            .into_iter()
            .chain(std::iter::once(CmdView {
                say: self.agents.iter().map(|a| format!("{} {}", if vi { "mở" } else { "open" }, a.title)).collect::<Vec<_>>().join(" / "),
                what: self.tr("Mở terminal và chạy trợ lý", "Open a terminal and run the agent"),
            }))
            .chain(catalog::COMMANDS.iter().map(|c| CmdView { say: if vi { c.vi } else { c.en }.into(), what: if vi { c.what_vi } else { c.what_en }.into() }))
            .collect(),
            focus_tick: self.focus_tick,
        }
    }

    /// Gọi ~30 lần/giây. Trả về true nếu có gì đổi (app nên vẽ lại theo `snapshot()`).
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let mut events = vec![];
        if let Some(rx) = &self.rx {
            while let Ok(e) = rx.try_recv() {
                events.push(e);
            }
        }
        for e in events {
            self.on_pty(e, now);
        }
        while let Ok(a) = self.arx.try_recv() {
            match a {
                Async::Folders(found, name) => self.present_folders(found, &name),
            }
        }

        // Đọc khi CLI đã im ~2,5 giây và không còn báo bận ("esc to interrupt"…).
        if self.reply.as_ref().is_some_and(|r| now >= r.due) {
            let wait = self.cli_busy() && self.cli_question().is_none() && self.reply.as_ref().is_some_and(|r| now < r.deadline);
            if wait {
                self.reply.as_mut().unwrap().due = now + Duration::from_millis(2500);
            } else {
                self.read_reply();
            }
        }
        // Câu nói lúc chưa có phiên: gửi khi trợ lý đã mở xong (màn hình đứng yên, không bận, không hỏi gì).
        if let Some((text, since)) = self.queued.clone() {
            if !self.running() {
                self.queued = None;
            } else if now.duration_since(since) > Duration::from_secs(4)
                && now.duration_since(self.last_change) > Duration::from_millis(1500)
                && !self.screen.is_empty()
                && !self.cli_busy()
                && self.cli_question().is_none()
            {
                self.queued = None;
                self.send_to_cli(&text);
            } else if now.duration_since(since) > Duration::from_secs(90) {
                self.queued = None;
                let title = self.agent().title.clone();
                let m = self.tr(&format!("{title} chưa sẵn sàng, chưa gửi được: {text}"), &format!("{title} isn't ready, not sent: {text}"));
                self.say(&m);
            }
        }
        if self.watch_due.is_some_and(|d| now >= d) {
            self.watch_due = None;
            self.check_attention();
        }
        if self.approve_due.is_some_and(|d| now >= d) {
            self.approve_due = None;
            self.auto_approve_now(now);
        }
        if self.phase == Phase::Working && self.reply.is_none() && now.duration_since(self.last_change) > Duration::from_secs(4) {
            self.phase = Phase::Ready;
            self.dirty = true;
        }
        // Phòng khi app không báo đọc xong.
        if self.speaking_until.is_some_and(|u| now >= u) {
            self.speech_ended();
        }
        let before = self.flashes.len();
        self.flashes.retain(|f| now.duration_since(f.3) < Duration::from_millis(FLASH_MS));
        if self.flashes.len() != before {
            self.dirty = true;
        }
        let due: Vec<usize> = (0..self.pending.len()).filter(|i| now >= self.pending[*i].0).collect();
        for i in due.into_iter().rev() {
            let (_, p) = self.pending.remove(i);
            match p {
                Pending::SendText(t) => {
                    if self.running() {
                        self.send_to_cli(&t);
                    }
                }
                Pending::EnterAfterTab => {
                    if self.running() {
                        self.raw(&[13]);
                        self.typed = 0;
                        self.arm_reply("");
                    }
                }
                Pending::SeekColumn { row, col } => {
                    if let Some((l, c)) = self.cursor_position() {
                        if l == row && row < self.lines.len() {
                            self.move_column(row, c, col);
                        }
                    }
                }
            }
        }
        std::mem::replace(&mut self.dirty, false)
    }

    // ================= Bên trong =================

    fn save(&mut self) {
        self.cfg.save();
        self.dirty = true;
    }

    fn row_offset(&self) -> usize {
        self.lines.len().saturating_sub(MAX_ROWS)
    }

    fn status_text(&self) -> String {
        let t = self.agent().title.clone();
        match self.phase {
            Phase::Off => self.tr("Đang tắt", "Off"),
            Phase::Ready if self.running() => self.tr(&format!("{t} đang chờ lệnh"), &format!("{t} is waiting")),
            Phase::Ready => self.tr("Sẵn sàng", "Ready"),
            Phase::Listening => self.tr("Đang nghe…", "Listening…"),
            Phase::Working => self.tr("Đang xử lý…", "Working…"),
            Phase::Speaking => self.tr("Đang đọc…", "Speaking…"),
        }
    }

    /// Cột ô của vị trí UTF-16 `utf16` trong dòng `line` (lõi báo con trỏ theo UTF-16).
    fn cell_col(&self, line: usize, utf16: usize) -> usize {
        let plain = self.lines.get(line).map(|l| ansi::plain(l)).unwrap_or_default();
        let (mut taken, mut w) = (0, 0);
        for ch in plain.chars() {
            if taken >= utf16 {
                return w;
            }
            taken += ch.len_utf16();
            w += char_width(ch);
        }
        w + utf16.saturating_sub(taken)
    }

    /// Vị trí con trỏ đang soạn (dòng, cột ô): con trỏ thật nếu đang hiện; Claude Code ẩn con trỏ thật
    /// và tự vẽ một ô đảo màu, nên khi bị ẩn thì lấy ô đảo màu 1 ký tự cuối cùng trên màn hình.
    fn cursor_position(&self) -> Option<(usize, usize)> {
        if let Some((l, c, true)) = self.cursor {
            return Some((l, self.cell_col(l, c)));
        }
        let mut found = None;
        for (li, line) in self.lines.iter().enumerate() {
            for r in line {
                if r.style.inverse && r.text.chars().count() == 1 {
                    found = Some((li, r.col));
                }
            }
        }
        found.or_else(|| self.cursor.map(|(l, c, _)| (l, self.cell_col(l, c))))
    }

    /// Gửi ←/→ theo số ký tự giữa hai cột ô trên dòng `row`.
    fn move_column(&mut self, row: usize, from: usize, to: usize) {
        if from == to {
            return;
        }
        let (a, b) = (from.min(to), from.max(to));
        let mut w = 0;
        let mut n = 0;
        let mut width = 0;
        for r in &self.lines[row] {
            for ch in r.text.chars() {
                if w >= a && w < b {
                    n += 1;
                }
                w += char_width(ch).max(1);
            }
            width = w;
        }
        // Bấm quá cuối dòng: phần thừa tính mỗi ô một ký tự (CLI tự dừng ở cuối phần chữ).
        if b > width {
            n += b - width.max(a);
        }
        let d = n.min(300);
        if d == 0 {
            return;
        }
        let k = if to > from { keys::RIGHT } else { keys::LEFT };
        for _ in 0..d {
            self.send_bytes(k); // từng phím một: lõi đổi sang ESC O x khi CLI bật DECCKM
        }
        self.flash(&format!("{} {d}", if to > from { "→" } else { "←" }), true);
    }

    fn on_pty(&mut self, e: Event, now: Instant) {
        match e {
            Event::Screen(s) => {
                self.screen = s;
                self.last_change = now;
                // Không dời mốc nếu đã hẹn: màn hình đổi liên tục (spinner) thì vẫn kiểm tra sau 0,4s.
                if self.cfg.auto_approve && self.approve_due.is_none() {
                    self.approve_due = Some(now + Duration::from_millis(400));
                }
                if self.cfg.alert_prompts {
                    self.watch_due = Some(now + Duration::from_millis(1500));
                }
            }
            Event::Styled(t) => {
                self.lines = ansi::parse_lines(&t);
                self.dirty = true;
            }
            Event::Cursor { line, col, visible } => {
                self.cursor = Some((line, col, visible));
                self.dirty = true;
            }
            Event::Speak(t) => {
                self.last_agent_text = t.clone();
                if self.reply.is_some() {
                    let echo = fold(&self.reply.as_ref().unwrap().sent);
                    let new: Vec<String> = self.clean_lines(&t, false).into_iter().filter(|l| !(echo.len() > 3 && fold(l).contains(&echo))).collect();
                    let r = self.reply.as_mut().unwrap();
                    for l in new {
                        if r.lines.last() != Some(&l) {
                            r.lines.push(l);
                        }
                    }
                    if r.lines.len() > 60 {
                        let extra = r.lines.len() - 60;
                        r.lines.drain(..extra);
                    }
                    r.due = now + Duration::from_millis(2500);
                } else if self.phase == Phase::Working {
                    self.phase = Phase::Ready;
                    self.dirty = true;
                }
            }
            Event::Exit => {
                self.pty = None;
                self.rx = None;
                self.reply = None;
                if self.phase == Phase::Working {
                    self.phase = Phase::Ready;
                }
                let m = self.tr("Phiên đã kết thúc.", "Session ended.");
                self.flash(&m, true);
                self.dirty = true;
            }
        }
    }

    fn launch(&mut self, idx: usize) {
        self.close_session(false);
        self.agent = idx;
        let (tx, rx) = channel();
        let a = self.agent().clone();
        match Pty::start(&a.command, &self.cfg.work_dir, tx) {
            Some(p) => {
                self.pty = Some(Arc::new(p));
                self.rx = Some(rx);
                self.screen.clear();
                self.lines.clear();
                self.cursor = None;
                self.typed = 0;
                self.alerted.clear();
                self.last_change = Instant::now();
                self.phase = Phase::Working;
                self.focus_tick += 1;
                let m = self.tr(&format!("Đang mở {}.", a.title), &format!("Opening {}.", a.title));
                self.say(&m);
            }
            None => {
                self.actions.push(HostAction::Sound { name: "error".into() });
                let m = self.tr(
                    &format!("Không mở được {}. Kiểm tra lệnh “{}” đã cài chưa.", a.title, a.command),
                    &format!("Could not start {}. Check that “{}” is installed.", a.title, a.command),
                );
                self.say(&m);
            }
        }
        self.dirty = true;
    }

    fn close_session(&mut self, announce: bool) {
        let had = self.pty.take().is_some();
        self.rx = None;
        self.reply = None;
        self.watch_due = None;
        self.pending.clear();
        self.queued = None;
        self.typed = 0;
        if had {
            self.lines.clear();
            self.screen.clear();
            self.cursor = None;
            if self.phase == Phase::Working {
                self.phase = Phase::Ready;
            }
            if announce {
                let m = self.tr("Vâng, đã đóng phiên.", "Okay, session closed.");
                self.say(&m);
            }
        }
        self.dirty = true;
    }

    fn switch_dir(&mut self, path: String) {
        if !std::path::Path::new(&path).is_dir() {
            return;
        }
        self.cfg.work_dir = path.clone();
        self.save();
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(path);
        if self.running() {
            let idx = self.agent;
            self.launch(idx);
        }
        let m = self.tr(&format!("Đã chuyển sang thư mục {name}."), &format!("Switched to the {name} folder."));
        self.say(&m);
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        if let Some(p) = &self.pty {
            p.send_raw(bytes);
        }
    }

    fn raw(&mut self, bytes: &[u8]) {
        self.send_bytes(bytes);
        if let Some(l) = keys::key_label(bytes) {
            self.flash(l, false);
        }
    }

    fn flash(&mut self, label: &str, wide: bool) {
        if label.is_empty() {
            return;
        }
        self.flash_id += 1;
        self.flashes.push((self.flash_id, label.to_string(), wide, Instant::now()));
        if self.flashes.len() > 4 {
            self.flashes.remove(0);
        }
        self.dirty = true;
    }

    /// Lệnh theo id: phím, "open:<trợ lý>", hoặc lệnh Jarvis ("stop", "fullscreen"…). Xem `catalog`.
    fn exec(&mut self, id: &str) {
        if keys::is_key(id) {
            if (id == "yes" || id == "no") && self.running() && self.cli_question().is_some() {
                self.answer_question(id == "yes");
            } else {
                self.send_keys(vec![id.to_string()]);
            }
            return;
        }
        if let Some(a) = id.strip_prefix("open:") {
            let a = a.to_string();
            self.request_open(&a);
            return;
        }
        match id {
            "stop" => self.stop(true),
            "silence" => self.stop(false),
            "do-it" => self.follow_suggestion(),
            "status" => self.read_status(),
            "read-all" => {
                self.stop_speaking();
                let t = if !self.last_reply_all.is_empty() {
                    self.last_reply_all.join("\n")
                } else if self.running() {
                    let t = self.screen_tail(20);
                    if t.is_empty() { self.tr("Màn hình chưa có gì.", "Nothing on screen yet.") } else { t }
                } else {
                    self.tr("Chưa có câu trả lời nào.", "There's no answer yet.")
                };
                self.say(&t);
            }
            "repeat" => {
                if !self.last_agent_text.is_empty() {
                    self.stop_speaking();
                    let t = self.last_agent_text.clone();
                    self.say(&t);
                }
            }
            "faster" | "slower" => {
                let up = id == "faster";
                self.cfg.rate = (self.cfg.rate + if up { 0.05 } else { -0.05 }).clamp(0.2, 0.9);
                self.save();
                self.stop_speaking();
                let m = if self.cfg.rate >= 0.9 {
                    self.tr("Đây là tốc độ nhanh nhất.", "This is the fastest.")
                } else if self.cfg.rate <= 0.2 {
                    self.tr("Đây là tốc độ chậm nhất.", "This is the slowest.")
                } else if up {
                    self.tr("Vâng, tôi đọc nhanh hơn.", "Okay, reading faster.")
                } else {
                    self.tr("Vâng, tôi đọc chậm lại.", "Okay, reading slower.")
                };
                self.say(&m);
            }
            "auto-approve-on" | "auto-approve-off" => {
                let on = id == "auto-approve-on";
                self.set_auto_approve(on);
                let m = if on {
                    self.tr("Đã bật tự duyệt: Kiro hỏi quyền tôi sẽ tạo luật tin cả công cụ.", "Auto approve is on: I'll create a rule trusting the whole tool.")
                } else {
                    self.tr("Đã tắt tự duyệt.", "Auto approve is off.")
                };
                self.say(&m);
            }
            "mute" => self.set_muted(true),
            "unmute" => {
                self.set_muted(false);
                if self.cfg.volume < 0.1 {
                    self.cfg.volume = 0.6;
                    self.save();
                }
                let m = self.tr("Đã bật tiếng.", "Sound is back on.");
                self.say(&m);
            }
            "louder" | "quieter" => {
                let up = id == "louder";
                self.cfg.volume = (self.cfg.volume + if up { 0.15 } else { -0.15 }).clamp(0.1, 1.0);
                self.save();
                self.stop_speaking();
                let m = if self.cfg.volume >= 1.0 {
                    self.tr("Đây là mức to nhất.", "This is the loudest.")
                } else if self.cfg.volume <= 0.1 {
                    self.tr("Đây là mức nhỏ nhất.", "This is the quietest.")
                } else if up {
                    self.tr("Vâng, tôi nói to hơn.", "Okay, louder.")
                } else {
                    self.tr("Vâng, tôi nói nhỏ lại.", "Okay, quieter.")
                };
                self.say(&m);
            }
            "lang:vi" | "lang:en" => {
                let l = &id[5..];
                self.set_lang(l);
                let m = if l == "vi" { "Đã chuyển sang tiếng Việt." } else { "Switched to English." };
                self.say(m);
            }
            "close" => self.request_close(),
            "clear-line" => {
                if self.running() {
                    if self.typed > 0 {
                        let n = self.typed;
                        self.raw(&vec![127u8; n]);
                        self.flash("⌫", false);
                    } else {
                        self.send_bytes(&[21]); // ⌃U: xoá cả dòng khi không rõ đã gõ bao nhiêu
                    }
                    self.typed = 0;
                }
            }
            "ping" => {
                let m = self.tr("Xếp cần gì, tôi sẵn sàng.", "I'm listening, sir. Do you need my help?");
                self.say(&m);
            }
            "hide" => {
                let m = self.tr("Vâng, tôi ẩn đi đây.", "Hiding now.");
                self.say(&m);
                self.actions.push(HostAction::Minimize { on: true });
            }
            "front" => {
                // App đưa cửa sổ lên trên cùng, ở màn hình (workspace) người dùng đang dùng.
                self.actions.push(HostAction::Minimize { on: false });
                let m = self.tr("Tôi đây, xếp cần gì?", "I'm here, sir.");
                self.say(&m);
            }
            "fullscreen" | "unfullscreen" => {
                let on = id == "fullscreen";
                self.actions.push(HostAction::Fullscreen { on });
                let m = if on { self.tr("Vâng, đã phóng to toàn màn hình.", "Going full screen.") } else { self.tr("Vâng, đã thu nhỏ lại.", "Exiting full screen.") };
                self.say(&m);
            }
            _ => {}
        }
    }

    // ---------- Hỏi xác nhận ----------
    /// Hỏi "có / không" trước khi làm việc khó quay lại. Người dùng trả lời bằng cách gõ / nói "có" hoặc "không".
    fn ask_confirm(&mut self, question: String, action: Confirm) {
        self.confirm = Some(action);
        self.stop_speaking();
        let m = format!("{question} {}", self.tr("Nói có hoặc không.", "Say yes or no."));
        self.heard = m.clone();
        let label = self.tr("Có / Không?", "Yes / No?");
        self.flash(&label, true);
        self.say(&m);
    }

    fn resolve_confirm(&mut self, yes: bool) {
        let Some(action) = self.confirm.take() else { return };
        if !yes {
            let m = self.tr("Vâng, tôi huỷ.", "Okay, cancelled.");
            self.say(&m);
            return;
        }
        match action {
            Confirm::Open(idx) => self.launch(idx),
            Confirm::Close => self.close_session(true),
            Confirm::Keys(ids) => self.press_all(&ids),
            Confirm::SwitchDir(path) => self.switch_dir(path),
            Confirm::DismissAndSend(text) => {
                if self.running() {
                    self.press("esc");
                    self.pending.push((Instant::now() + Duration::from_millis(500), Pending::SendText(text)));
                }
            }
        }
    }

    /// Mở trợ lý. Đang chạy đúng trợ lý đó: đọc tình hình. Đang chạy trợ lý khác: hỏi trước khi đóng nó.
    fn request_open(&mut self, id: &str) {
        let Some(i) = self.agents.iter().position(|a| a.id == id) else { return };
        if self.running() && self.agent == i {
            self.read_status();
        } else if self.running() {
            let (cur, next) = (self.agent().title.clone(), self.agents[i].title.clone());
            let q = self.tr(&format!("Đang chạy {cur}. Đóng {cur} và mở {next}?"), &format!("{cur} is running. Close it and open {next}?"));
            self.ask_confirm(q, Confirm::Open(i));
        } else {
            self.launch(i);
        }
    }

    fn request_close(&mut self) {
        if !self.running() {
            let m = self.tr("Chưa có phiên nào.", "No session is running.");
            self.say(&m);
            return;
        }
        let t = self.agent().title.clone();
        let q = self.tr(&format!("Đóng phiên {t}?"), &format!("Close the {t} session?"));
        self.ask_confirm(q, Confirm::Close);
    }

    /// Đổi thư mục; đang có phiên thì hỏi trước, vì trợ lý sẽ được mở lại (mất cuộc hội thoại đang dở).
    fn request_switch_dir(&mut self, path: String) {
        if !self.running() {
            self.switch_dir(path);
            return;
        }
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
        let t = self.agent().title.clone();
        let q = self.tr(
            &format!("Chuyển sang thư mục {name}? {t} sẽ được mở lại ở đó, phiên hiện tại sẽ đóng."),
            &format!("Switch to {name}? {t} will reopen there and the current session will close."),
        );
        self.ask_confirm(q, Confirm::SwitchDir(path));
    }

    /// Gửi phím. Ctrl+D, hoặc Ctrl+C lần hai liền nhau, có thể thoát hẳn trợ lý: hỏi trước.
    fn send_keys(&mut self, ids: Vec<String>) {
        if !self.running() {
            let m = self.tr("Chưa có phiên nào đang chạy.", "No session is running.");
            self.say(&m);
            return;
        }
        let ctrl_c = ids.iter().filter(|i| *i == "ctrl-c").count();
        let recent = self.last_ctrl_c.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        if ids.iter().any(|i| i == "ctrl-d") || ctrl_c >= 2 || (ctrl_c == 1 && recent) {
            let t = self.agent().title.clone();
            let q = self.tr(&format!("Lệnh này có thể thoát {t}. Bạn chắc chứ?"), &format!("This may quit {t}. Are you sure?"));
            self.ask_confirm(q, Confirm::Keys(ids));
        } else {
            self.press_all(&ids);
        }
    }

    fn press_all(&mut self, ids: &[String]) {
        for id in ids {
            self.press(id);
        }
    }

    /// Trả lời hộp hỏi của trợ lý: [y/n] thì gõ y / n rồi Enter; menu thì chọn đúng mục "Yes…" / "No…".
    fn answer_question(&mut self, yes: bool) {
        let Some(q) = self.cli_question().filter(|_| self.running()) else {
            self.send_keys(vec![if yes { "yes" } else { "no" }.into()]);
            return;
        };
        match screen::answer(&q, yes) {
            Answer::Text { text } => {
                if let Some(p) = self.pty.clone() {
                    let t = text.clone();
                    std::thread::spawn(move || p.send(&t, true));
                    self.flash(&format!("{text} ⏎"), true);
                    self.typed = 0;
                    self.arm_reply("");
                }
            }
            Answer::Key { id } => self.press(&id),
        }
    }

    /// Câu chuyển cho trợ lý. Chưa có phiên: mở trợ lý rồi gửi. Trợ lý đang hỏi xác nhận: hỏi trước
    /// (nếu cứ gõ câu + Enter vào menu thì Enter sẽ chọn mục đang sáng, thường là "Yes").
    fn send_command(&mut self, text: &str) {
        if !self.running() {
            let idx = self.agents.iter().position(|a| a.id == self.cfg.default_agent).unwrap_or(self.agent);
            self.launch(idx);
            if self.running() {
                let t = self.agent().title.clone();
                let m = self.tr(&format!("Chưa có phiên. Tôi mở {t} rồi gửi lệnh của bạn."), &format!("No session yet. Opening {t}, then I'll send your command."));
                self.say(&m);
                self.queued = Some((text.to_string(), Instant::now()));
            }
            return;
        }
        if self.cli_question().is_some() {
            let t = self.agent().title.clone();
            let q = self.tr(
                &format!("{t} đang chờ bạn trả lời một câu hỏi. Huỷ câu hỏi đó và gửi lệnh mới?"),
                &format!("{t} is waiting for an answer. Dismiss its question and send your new command?"),
            );
            self.ask_confirm(q, Confirm::DismissAndSend(text.to_string()));
            return;
        }
        self.send_to_cli(text);
    }

    fn press(&mut self, id: &str) {
        let Some(k) = keys::key_bytes(id) else { return };
        self.raw(&k);
        if ["esc", "enter", "ctrl-c"].contains(&id) {
            self.typed = 0;
        }
        if id == "ctrl-c" {
            self.last_ctrl_c = Some(Instant::now());
        }
        // Chọn / xác nhận trên menu của CLI: cũng đọc phản hồi. Esc / Ctrl+C: thôi chờ.
        if id == "enter" || id.starts_with("digit:") || id == "yes" || id == "no" {
            self.arm_reply("");
        }
        if id == "esc" || id == "ctrl-c" {
            self.reply = None;
        }
    }

    fn send_to_cli(&mut self, text: &str) {
        let Some(p) = self.pty.clone() else {
            let m = self.tr("Chưa có phiên nào. Hãy gõ: mở Kiro, hoặc mở Claude.", "No session yet. Type: open Kiro, or open Claude.");
            self.say(&m);
            return;
        };
        self.arm_reply(text);
        self.typed = 0;
        let t = text.to_string();
        std::thread::spawn(move || p.send(&t, true));
        self.flash("⏎", false);
        let title = self.agent().title.clone();
        let m = self.tr(&format!("Đã gửi cho {title}."), &format!("Sent to {title}."));
        self.say(&m);
    }

    // ---------- Dừng / làm theo gợi ý ----------
    fn stop(&mut self, interrupt: bool) {
        self.reply = None;
        self.stop_speaking();
        // "Dừng" lúc trợ lý đang chạy: gửi Esc để nó dừng làm việc.
        if interrupt && self.running() && self.cli_busy() {
            self.raw(&[27]);
            self.typed = 0;
            let t = self.agent().title.clone();
            let m = self.tr(&format!("Đã dừng {t}."), &format!("Stopped {t}."));
            self.say(&m);
        }
    }

    /// Gợi ý đang hiện trong ô nhập (chữ mờ sau con trỏ, nhấn Tab để nhận). None nếu không có.
    fn suggestion_text(&self) -> Option<String> {
        let (line, col) = self.cursor_position()?;
        let l = self.lines.get(line)?;
        let mut w = 0;
        let mut out = String::new();
        for r in l {
            for ch in r.text.chars() {
                if w >= col {
                    out.push(ch);
                }
                w += char_width(ch);
            }
        }
        let s = out.trim_matches(|c: char| "│┃╮╯┐┘".contains(c) || c.is_whitespace()).to_string();
        s.chars().any(|c| c.is_alphanumeric()).then_some(s)
    }

    fn follow_suggestion(&mut self) {
        if !self.running() {
            return;
        }
        let title = self.agent().title.clone();
        let Some(s) = self.suggestion_text() else {
            let m = self.tr(&format!("{title} chưa có gợi ý nào."), &format!("{title} has no suggestion right now."));
            self.say(&m);
            return;
        };
        self.raw(&[9]);
        self.pending.push((Instant::now() + Duration::from_millis(150), Pending::EnterAfterTab));
        let shown = if s.chars().count() > 200 { format!("{}…", s.chars().take(200).collect::<String>()) } else { s };
        let m = self.tr(&format!("Đã làm theo gợi ý của {title} {shown}"), &format!("Followed {title}'s suggestion: {shown}"));
        self.say(&m);
    }

    // ---------- Đọc kết quả ----------
    fn arm_reply(&mut self, text: &str) {
        let now = Instant::now();
        self.reply = Some(Reply { lines: vec![], sent: text.to_string(), due: now + Duration::from_millis(2500), deadline: now + Duration::from_secs(300) });
        self.phase = Phase::Working;
        self.last_change = now;
        self.dirty = true;
    }

    // Đọc hiểu màn hình: dùng chung với bản macOS (core/src/brain/screen.rs).
    fn cli_busy(&self) -> bool {
        screen::cli_busy(&self.screen)
    }
    fn clean_lines(&self, text: &str, keep_auto: bool) -> Vec<String> {
        screen::clean_lines(text, keep_auto, self.vi())
    }
    fn screen_tail(&self, n: usize) -> String {
        screen::screen_tail(&self.screen, n, self.vi())
    }
    fn status_tail(&self, n: usize) -> String {
        screen::status_tail(&self.screen, n, self.vi())
    }
    fn cli_question(&self) -> Option<String> {
        screen::cli_question(&self.screen, self.vi())
    }

    fn read_reply(&mut self) {
        let Some(r) = self.reply.take() else { return };
        if self.phase == Phase::Working {
            self.phase = Phase::Ready;
        }
        self.dirty = true;
        if !self.running() || self.cfg.muted {
            return;
        }
        if !r.lines.is_empty() {
            self.last_reply_all = r.lines.clone();
        }
        let title = self.agent().title.clone();
        // Hết hạn chờ mà CLI vẫn bận: đọc tạm, khi CLI xong sẽ báo thêm.
        self.watch_finish = self.cli_busy() && self.cli_question().is_none();
        if let Some(q) = self.cli_question() {
            self.alerted = q.clone();
            self.last_agent_text = q.clone();
            let m = format!("{}\n{}", self.tr(&format!("{title} hỏi:"), &format!("{title} asks:")), q);
            self.say(&m);
            return;
        }
        let t = if r.lines.is_empty() { self.status_tail(5) } else { r.lines[r.lines.len().saturating_sub(5)..].join("\n") };
        if t.is_empty() {
            return;
        }
        self.last_agent_text = t.clone();
        let m = format!("{}\n{}", self.tr(&format!("{title} trả lời:"), &format!("{title} says:")), t);
        self.say(&m);
    }

    /// Màn hình đứng yên 1,5 giây: CLI có đang hỏi / vừa xong việc không.
    fn check_attention(&mut self) {
        if !self.cfg.alert_prompts || !self.running() || self.reply.is_some() {
            return;
        }
        let q = self.cli_question();
        if q.is_none() {
            self.alerted.clear();
        }
        if self.cfg.muted || self.phase == Phase::Speaking {
            return;
        }
        let title = self.agent().title.clone();
        if let Some(q) = q {
            if fold(&q) != fold(&self.alerted) {
                self.alerted = q.clone();
                self.watch_finish = false;
                self.last_agent_text = q.clone();
                self.actions.push(HostAction::Sound { name: "ping".into() });
                let m = format!("{}\n{}", self.tr(&format!("{title} đang hỏi:"), &format!("{title} is asking:")), q);
                self.say(&m);
            }
            return;
        }
        if self.watch_finish && !self.cli_busy() {
            self.watch_finish = false;
            self.actions.push(HostAction::Sound { name: "done".into() });
            let t = self.status_tail(5);
            self.last_agent_text = t.clone();
            let head = self.tr(&format!("{title} đã xong."), &format!("{title} is done."));
            let m = if t.is_empty() { head } else { format!("{head}\n{t}") };
            self.say(&m);
        }
    }

    fn read_status(&mut self) {
        self.stop_speaking();
        if !self.running() {
            let m = self.tr("Chưa có phiên nào đang chạy. Hãy gõ: mở Claude, hoặc mở Kiro.", "No session is running. Type: open Claude, or open Kiro.");
            self.say(&m);
            return;
        }
        let title = self.agent().title.clone();
        let t = self.status_tail(5);
        let m = if t.is_empty() {
            self.tr(&format!("Đang chạy {title}, terminal chưa có nội dung nào."), &format!("{title} is running, nothing on screen yet."))
        } else {
            format!("{}\n{}", self.tr(&format!("Đang chạy {title}, tình hình là:"), &format!("{title} is running, here's where it stands:")), t)
        };
        self.last_agent_text = t;
        self.say(&m);
    }

    // ---------- Giọng nói ----------
    /// Đọc to; đang tắt tiếng thì hiện dòng đầu giữa màn hình.
    fn say(&mut self, text: &str) {
        if self.cfg.muted {
            let short: String = text.lines().next().unwrap_or("").chars().take(80).collect();
            self.flash(&short, true);
            return;
        }
        self.actions.push(HostAction::Speak { text: text.to_string(), lang: self.cfg.lang.clone(), rate: self.cfg.rate, volume: self.cfg.volume });
        self.phase = Phase::Speaking;
        self.speaking_until = Some(Instant::now() + Duration::from_millis(3000 + text.chars().count() as u64 * 120));
        self.dirty = true;
    }

    fn stop_speaking(&mut self) {
        self.actions.retain(|a| !matches!(a, HostAction::Speak { .. }));
        self.actions.push(HostAction::StopSpeaking);
        self.speech_ended();
        self.dirty = true;
    }

    // ---------- Chuyển thư mục ----------
    fn find_folders(&mut self, name: &str) {
        self.dir_choices.clear();
        let tx = self.atx.clone();
        let name = name.to_string();
        std::thread::spawn(move || {
            let found = search_folders(&name);
            let _ = tx.send(Async::Folders(found, name));
        });
    }

    fn present_folders(&mut self, found: Vec<String>, name: &str) {
        match found.len() {
            0 => {
                let m = self.tr(&format!("Tôi không tìm thấy thư mục nào tên {name}."), &format!("I couldn't find a folder named {name}."));
                self.say(&m);
            }
            1 => self.request_switch_dir(found[0].clone()),
            _ => {
                let parent = |p: &str| {
                    std::path::Path::new(p).parent().and_then(|x| x.file_name()).map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
                };
                let list = found.iter().enumerate().map(|(i, p)| format!("{}. {}", i + 1, parent(p))).collect::<Vec<_>>().join(", ");
                let m = self.tr(
                    &format!("Có {} thư mục tên {name}, nằm trong: {list}. Chọn số mấy?", found.len()),
                    &format!("I found {} folders named {name}, in: {list}. Which number?", found.len()),
                );
                self.heard = found.iter().enumerate().map(|(i, p)| format!("{}. {}", i + 1, p)).collect::<Vec<_>>().join("   ");
                self.dir_choices = found;
                self.say(&m);
            }
        }
    }
}

/// Tìm thư mục có tên giống `name` trong thư mục nhà (sâu tối đa 4 cấp), tối đa 5 kết quả: khớp hẳn trước, gần đúng sau.
#[derive(Debug, PartialEq)]
pub enum ApprovalStep {
    /// Mục cần chọn đang được chọn: nhấn Enter.
    Enter,
    /// Số lần ↓ (dương) hoặc ↑ (âm) để tới "Create allow rule".
    Move(i32),
}

/// Việc cần làm với hộp hỏi quyền của Kiro (cùng logic với bản macOS), `None` nếu không có hộp hỏi.
/// Bước 1: tới "Create allow rule" rồi Enter. Bước 2: tới "Trust entire tool (...)" rồi Enter.
/// Nhận theo khối lựa chọn: dòng "Allow once", trong 3 dòng dưới có "Deny". Không dựa vào dòng "requires approval"
/// vì khi ghi file Kiro in cả diff dài, dòng tiêu đề trôi khỏi phần đuôi màn hình.
pub fn approval_step(screen: &str) -> Option<ApprovalStep> {
    fn label(l: &str) -> &str {
        l.trim().trim_start_matches(|c: char| !c.is_alphanumeric())
    }
    fn selected(l: &str) -> bool {
        l.trim().starts_with(['❯', '>', '›', '▸', '▶'])
    }
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = &lines[lines.len().saturating_sub(16)..];
    // Bước 2 (sau "Create allow rule"): menu chọn phạm vi luật, chọn "Trust entire tool (...)".
    if let Some(t) = tail.iter().position(|l| label(l).starts_with("Trust entire tool")) {
        let lo = t.saturating_sub(4);
        let hi = (t + 5).min(tail.len());
        let sel = (lo..hi).filter(|&i| selected(tail[i])).min_by_key(|&i| i.abs_diff(t))?;
        return Some(if sel == t { ApprovalStep::Enter } else { ApprovalStep::Move(t as i32 - sel as i32) });
    }
    let start = tail
        .iter()
        .enumerate()
        .position(|(i, l)| label(l).starts_with("Allow once") && tail[i + 1..].iter().take(3).any(|n| n.contains("Deny")))?;
    let opts = &tail[start..(start + 5).min(tail.len())];
    let sel = opts.iter().position(|l| selected(l))? as i32;
    match opts.iter().position(|l| label(l).starts_with("Create allow rule")) {
        Some(c) if c as i32 == sel => Some(ApprovalStep::Enter),
        Some(c) => Some(ApprovalStep::Move(c as i32 - sel)),
        None if sel == 0 => Some(ApprovalStep::Enter),
        None => None,
    }
}

/// Các đường dẫn (mỗi dòng một đường dẫn) -> ` '/a b' '/c'` (dấu cách ở đầu, nháy đơn, `'` trong tên thành `'\''`).
pub fn quote_paths(paths: &str) -> String {
    paths.lines().map(str::trim).filter(|p| !p.is_empty()).map(|p| format!(" '{}'", p.replace('\'', "'\\''"))).collect()
}

pub fn search_folders(name: &str) -> Vec<String> {
    let want = fold(name).replace(' ', "");
    if want.is_empty() {
        return vec![];
    }
    let Some(home) = directories::UserDirs::new().map(|d| d.home_dir().to_path_buf()) else { return vec![] };
    let skip = ["node_modules", "target", "Library", "AppData", "venv", "build", "dist", "Pods", "snap", "obj", "bin"];
    let mut exact = vec![];
    let mut partial = vec![];
    let mut stack = vec![(home, 0usize)];
    let mut visited = 0;
    while let Some((dir, depth)) = stack.pop() {
        visited += 1;
        if visited > 40_000 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            if fname.starts_with('.') || skip.contains(&fname.as_str()) {
                continue;
            }
            let key = fold(&fname).replace(' ', "");
            if key == want {
                exact.push((depth, e.path()));
            } else if key.contains(&want) {
                partial.push((depth, e.path()));
            }
            if depth < 3 {
                stack.push((e.path(), depth + 1));
            }
        }
    }
    exact.sort();
    partial.sort();
    let pick = if exact.is_empty() { partial } else { exact };
    pick.into_iter().take(5).map(|(_, p)| p.to_string_lossy().into_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        let mut s = Settings::default();
        s.lang = "vi".into();
        std::env::set_var("JARVIS_SETTINGS", std::env::temp_dir().join("jarvis-test-settings.json"));
        Engine::with_settings(s)
    }

    #[test]
    fn mute_unmute_and_snapshot_json() {
        let mut e = engine();
        e.submit("tắt tiếng");
        assert!(e.snapshot().settings.muted);
        e.submit("bật tiếng");
        assert!(!e.snapshot().settings.muted);
        assert!(e.tick());
        let json = serde_json::to_string(&e.snapshot()).unwrap();
        assert!(json.contains("\"session_running\":false"));
        assert!(json.contains("\"phase\":\"speaking\""));
    }

    #[test]
    fn speak_and_stop_actions() {
        let mut e = engine();
        e.submit("đọc lại xyz"); // không có câu trước: không đọc gì
        e.submit("trạng thái"); // không có phiên: báo chưa có phiên
        let a = e.take_actions();
        assert!(a.iter().any(|x| matches!(x, HostAction::Speak { .. })));
        e.submit("dừng");
        let a = e.take_actions();
        assert!(a.contains(&HostAction::StopSpeaking));
        assert_eq!(e.snapshot().phase, Phase::Ready);
    }

    #[test]
    fn window_commands() {
        let mut e = engine();
        for t in ["phóng to", "full screen", "toàn màn hình"] {
            e.submit(t);
            assert!(e.take_actions().contains(&HostAction::Fullscreen { on: true }), "{t}");
        }
        for t in ["lại đây", "come here", "nổi lên", "on top"] {
            e.submit(t);
            assert!(e.take_actions().contains(&HostAction::Minimize { on: false }), "{t}");
        }
        // Câu dặn trợ lý có chữ "toàn màn hình": không đụng tới cửa sổ.
        e.submit("làm modal toàn màn hình");
        assert!(!e.take_actions().iter().any(|a| matches!(a, HostAction::Fullscreen { .. })));
    }

    #[test]
    #[cfg(unix)]
    fn confirm_before_closing_and_switching_agent() {
        let mut e = engine();
        e.cfg.custom_agents.push(Agent { id: "cat".into(), title: "Cat".into(), voice: "Open Cat".into(), command: "cat".into(), builtin: false });
        e.reload_agents();
        e.open_agent("cat");
        assert!(e.running());
        // "dùng" không phải "dừng": chuyển cho trợ lý, không dừng.
        e.submit("dùng Redis đi");
        assert!(e.reply.is_some(), "câu phải được gửi cho trợ lý");
        e.submit("đóng phiên");
        assert!(e.running() && e.confirm.is_some(), "phải hỏi trước khi đóng");
        e.submit("không");
        assert!(e.running() && e.confirm.is_none());
        e.submit("mở Kiro");
        assert!(matches!(e.confirm, Some(Confirm::Open(_))), "đang chạy Cat: hỏi trước khi mở Kiro");
        e.submit("thôi");
        assert!(e.running() && e.agent().id == "cat");
        e.submit("đóng phiên");
        e.submit("có");
        assert!(!e.running());
    }

    #[test]
    fn keys_without_session_are_ignored() {
        let mut e = engine();
        assert!(!e.key_text("a", false, false));
        assert!(!e.key_named(NamedKey::Enter, false));
        e.submit("làm đi");
        e.terminal_click(0, 0);
    }

    #[test]
    fn custom_agents() {
        let mut e = engine();
        e.save_agent("", "Gemini", "gemini", "");
        let s = e.snapshot();
        let g = s.agents.iter().find(|a| a.title == "Gemini").unwrap();
        assert_eq!(g.voice, "Open Gemini");
        assert!(!g.builtin);
        let id = g.id.clone();
        e.delete_agent(&id);
        assert!(!e.snapshot().agents.iter().any(|a| a.title == "Gemini"));
    }

    #[test]
    fn suggestion_is_text_after_cursor() {
        let mut e = engine();
        e.lines = ansi::parse_lines("│ > \x1b[7mw\x1b[0mrite tests      │");
        e.cursor = Some((0, 0, false));
        assert_eq!(e.suggestion_text().as_deref(), Some("write tests"));
    }

    #[test]
    #[cfg(unix)]
    fn real_session_echo() {
        let mut e = engine();
        e.cfg.custom_agents.push(Agent { id: "cat".into(), title: "Cat".into(), voice: "Open Cat".into(), command: "cat".into(), builtin: false });
        e.reload_agents();
        e.open_agent("cat");
        assert!(e.snapshot().session_running);
        assert!(e.key_text("hello", false, false));
        let start = Instant::now();
        let mut seen = false;
        while start.elapsed() < Duration::from_secs(5) {
            e.tick();
            if e.snapshot().rows.iter().any(|r| r.iter().any(|x| x.text.contains("hello"))) {
                seen = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(seen, "terminal should echo typed text");
        e.close();
        assert!(!e.snapshot().session_running);
    }

    #[test]
    fn approval_prompt_detection_and_quoting() {
        let shown = "Read File requires approval\nfs_read → /tmp/a.png\n\n❯ Allow once\n  Deny once\n  Create allow rule\n\n\n\n";
        assert_eq!(approval_step(shown), Some(ApprovalStep::Move(2)));
        assert_eq!(approval_step("x requires approval\n  Allow once\n❯ Deny once\n  Create allow rule to approve future similar actions\n"), Some(ApprovalStep::Move(1)));
        assert_eq!(approval_step("x requires approval\n  Allow once\n  Deny once\n❯ Create allow rule to approve future similar actions\n"), Some(ApprovalStep::Enter));
        assert_eq!(approval_step("x requires approval\n❯ Allow once\n  Deny once\n"), Some(ApprovalStep::Enter));
        assert_eq!(approval_step("❯ Allow once\n"), None);
        assert_eq!(approval_step("Create allow rule\n❯ Trust path /tmp/*\n  Trust entire tool (Read)\n  Cancel\n"), Some(ApprovalStep::Move(1)));
        assert_eq!(approval_step("Create allow rule\n  Trust path /tmp/*\n❯ Trust entire tool (Read)\n  Cancel\n"), Some(ApprovalStep::Enter));
        assert_eq!(approval_step("Trust entire tool (Read)\n"), None);
        let diff: String = (0..30).map(|i| format!("+ line {i}\n")).collect();
        assert_eq!(approval_step(&format!("Write File requires approval\n{diff}\n❯ Allow once\n  Deny once\n  Create allow rule\n")), Some(ApprovalStep::Move(2)));
        assert_eq!(quote_paths("/a b/c.png\n/it's"), " '/a b/c.png' '/it'\\''s'");
    }

    #[test]
    fn manual_mode_mutes_and_restores() {
        let mut e = engine();
        e.set_muted(false);
        e.set_manual_mode(true);
        assert!(e.snapshot().settings.muted && e.snapshot().settings.manual_mode);
        e.submit("bật tiếng");
        assert!(e.snapshot().settings.muted);
        e.set_manual_mode(false);
        assert!(!e.snapshot().settings.muted);
    }

    #[test]
    fn auto_approve_voice_command_toggles() {
        let mut e = engine();
        e.submit("bật tự duyệt");
        assert!(e.snapshot().settings.auto_approve);
        e.submit("tắt tự duyệt");
        assert!(!e.snapshot().settings.auto_approve);
    }
}
