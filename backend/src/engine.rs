//! Động cơ của ứng dụng (cổng từ Brain.swift), không phụ thuộc giao diện.
//!
//! Mỗi app native (GTK4 trên Linux, WinUI 3 trên Windows) chỉ cần:
//! 1. gọi các hàm lệnh (`submit`, `open_agent`, `key_named`…) khi người dùng thao tác;
//! 2. gọi `tick()` khoảng 30 lần/giây, nếu trả về true thì vẽ lại theo `snapshot()`;
//! 3. thực hiện các `HostAction` lấy từ `take_actions()` (đọc to, thu nhỏ cửa sổ, chọn thư mục…).
//!
//! Mọi hàm chạy trên một luồng (luồng giao diện). Luồng nền chỉ dùng để gửi chữ vào PTY và tìm thư mục.

use crate::ansi::{self, char_width, Run};
use crate::brain::command::{self, Agent, Command, Ctx};
use crate::brain::keys;
use crate::brain::text::fold;
use crate::catalog;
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

enum Pending {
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
        self.cfg.muted = v;
        if v {
            self.stop_speaking();
        }
        self.save();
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
        // Đang chờ chọn thư mục ("cái thứ mấy?"): số 1–5 thì chuyển, "huỷ" thì thôi, câu khác chạy như lệnh thường.
        if !self.dir_choices.is_empty() {
            let choices = std::mem::take(&mut self.dir_choices);
            let words: Vec<String> = fold(t).split(' ').map(String::from).collect();
            if let Some(i) = command::choice_number(&words).filter(|i| *i <= choices.len()) {
                self.switch_dir(choices[i - 1].clone());
                return;
            }
            if words.len() <= 5 && ["huy", "thoi", "khong", "cancel", "never"].iter().any(|w| words.iter().any(|x| x == w)) {
                let m = self.tr("Vâng, giữ nguyên thư mục.", "Okay, staying in this folder.");
                self.say(&m);
                return;
            }
        }
        let personal = std::mem::take(&mut self.cfg.personal);
        let cmd = command::parse(t, &Ctx { agents: &self.agents, has_session: self.running(), personal: &personal });
        self.cfg.personal = personal;
        self.perform(cmd);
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
            if (a..=b).any(|i| is_border(&ansi::plain(&self.lines[i]))) {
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
                work_dir: self.cfg.work_dir.clone(),
                default_agent: self.cfg.default_agent.clone(),
            },
            work_dir_label,
            commands: catalog::COMMANDS
                .iter()
                .map(|c| CmdView { say: if vi { c.vi } else { c.en }.into(), what: if vi { c.what_vi } else { c.what_en }.into() })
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
        if self.watch_due.is_some_and(|d| now >= d) {
            self.watch_due = None;
            self.check_attention();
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

    fn perform(&mut self, cmd: Command) {
        match cmd {
            Command::Empty => {}
            Command::IgnoredEnter => {
                let m = self.tr("Nói “gõ enter”", "Say “press enter”");
                self.flash(&m, true);
                self.actions.push(HostAction::Sound { name: "error".into() });
            }
            Command::Key(id, times) => {
                if !self.running() {
                    let m = self.tr("Chưa có phiên nào đang chạy.", "No session is running.");
                    self.say(&m);
                    return;
                }
                for _ in 0..times {
                    self.press(&id);
                }
            }
            Command::KeySeq(ids) => {
                if self.running() {
                    for id in ids {
                        self.press(&id);
                    }
                }
            }
            Command::Type { text, enter } => self.type_into(&text, enter),
            Command::Open(id) => self.open_agent(&id),
            Command::Stop { interrupt } => self.stop(interrupt),
            Command::DoIt => self.follow_suggestion(),
            Command::Status => self.read_status(),
            Command::ReadAll => {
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
            Command::Repeat => {
                if !self.last_agent_text.is_empty() {
                    self.stop_speaking();
                    let t = self.last_agent_text.clone();
                    self.say(&t);
                }
            }
            Command::Faster | Command::Slower => {
                let up = cmd == Command::Faster;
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
            Command::Mute => self.set_muted(true),
            Command::Unmute => {
                self.set_muted(false);
                if self.cfg.volume < 0.1 {
                    self.cfg.volume = 0.6;
                    self.save();
                }
                let m = self.tr("Đã bật tiếng.", "Sound is back on.");
                self.say(&m);
            }
            Command::Louder | Command::Quieter => {
                let up = cmd == Command::Louder;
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
            Command::Lang(l) => {
                self.set_lang(l);
                let m = if l == "vi" { "Đã chuyển sang tiếng Việt." } else { "Switched to English." };
                self.say(m);
            }
            Command::Close => self.close_session(true),
            Command::ClearLine => {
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
            Command::Hide => {
                let m = self.tr("Vâng, tôi ẩn đi đây.", "Hiding now.");
                self.say(&m);
                self.actions.push(HostAction::Minimize { on: true });
            }
            Command::Front => {
                self.actions.push(HostAction::Minimize { on: false });
                let m = self.tr("Tôi đây, xếp cần gì?", "I'm here, sir.");
                self.say(&m);
            }
            Command::Fullscreen | Command::Unfullscreen => {
                let on = cmd == Command::Fullscreen;
                self.actions.push(HostAction::Fullscreen { on });
                let m = if on { self.tr("Vâng, đã phóng to toàn màn hình.", "Going full screen.") } else { self.tr("Vâng, đã thu nhỏ lại.", "Exiting full screen.") };
                self.say(&m);
            }
            Command::MoveTo(name) => self.find_folders(&name),
            Command::Send(t) => self.send_to_cli(&t),
        }
    }

    fn press(&mut self, id: &str) {
        let Some(k) = keys::key_bytes(id) else { return };
        self.raw(&k);
        if ["esc", "enter", "ctrl-c"].contains(&id) {
            self.typed = 0;
        }
        // Chọn / xác nhận trên menu của CLI: cũng đọc phản hồi. Esc / Ctrl+C: thôi chờ.
        if id == "enter" || id.starts_with("digit:") || id == "yes" || id == "no" {
            self.arm_reply("");
        }
        if id == "esc" || id == "ctrl-c" {
            self.reply = None;
        }
    }

    fn type_into(&mut self, t: &str, enter: bool) {
        let Some(p) = self.pty.clone() else {
            let m = self.tr("Chưa có phiên. Hãy mở một trợ lý trước.", "No session yet. Open an agent first.");
            self.say(&m);
            return;
        };
        if !t.is_empty() {
            // Gõ tiếp vào dòng đang dở thì chèn một dấu cách.
            let chunk = format!("{}{}", if self.typed > 0 { " " } else { "" }, t);
            p.send(&chunk, false);
            self.typed += chunk.chars().count();
            self.flash(&format!("⌨ {t}"), true);
        }
        self.focus_tick += 1;
        if enter {
            self.press("enter");
        } else {
            let m = self.tr("Đã gõ.", "Typed.");
            self.say(&m);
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
        let m = self.tr(&format!("Tôi đã chuyển {text} của bạn cho {title}."), &format!("I've passed your command {text} to {title}."));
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

    /// CLI còn đang xử lý: Claude / Kiro hiện "esc to interrupt" hoặc "esc to cancel" khi đang chạy.
    fn cli_busy(&self) -> bool {
        let low = self.screen.to_lowercase();
        low.contains("esc to interrupt") || low.contains("esc to cancel") || low.contains("esc to stop")
    }

    fn is_auto_allowed(l: &str) -> bool {
        l.to_lowercase().contains("allowed by auto mode")
    }

    /// Các dòng có nội dung (bỏ khung, gợi ý phím tắt); dòng đang chọn (❯) được đánh dấu.
    fn clean_lines(&self, text: &str, keep_auto: bool) -> Vec<String> {
        let deco = |c: char| "─━│┃╭╮╰╯┌┐└┘❯›>●⏺•·*|⎿".contains(c) || c.is_whitespace();
        let selected_label = self.tr("Đang chọn:", "Selected:");
        let mut out = vec![];
        for raw in text.split('\n') {
            let l = raw.trim();
            if !l.chars().any(|c| c.is_alphanumeric()) {
                continue;
            }
            let low = l.to_lowercase();
            if low.contains("esc to interrupt") || low.contains("ctrl+") {
                continue;
            }
            if !keep_auto && Self::is_auto_allowed(l) {
                continue;
            }
            let body = l.trim_matches(deco);
            let selected = l.starts_with('❯') || l.starts_with('›') || (l.starts_with("> ") && !l.starts_with("> /"));
            out.push(if selected { format!("{selected_label} {body}") } else { body.to_string() });
        }
        out
    }

    fn screen_tail(&self, n: usize) -> String {
        let l = self.clean_lines(&self.screen, false);
        l[l.len().saturating_sub(n)..].join("\n")
    }

    /// Có dòng "⎿ Allowed by auto mode" (Claude) thì đọc các dòng ngay sau dòng gần nhất; không thì n dòng cuối.
    fn status_tail(&self, n: usize) -> String {
        let lines = self.clean_lines(&self.screen, true);
        if let Some(i) = lines.iter().rposition(|l| Self::is_auto_allowed(l)) {
            let after: Vec<&String> = lines[i + 1..].iter().filter(|l| !Self::is_auto_allowed(l)).collect();
            if !after.is_empty() {
                return after.into_iter().take(n).cloned().collect::<Vec<_>>().join("\n");
            }
        }
        let f: Vec<&String> = lines.iter().filter(|l| !Self::is_auto_allowed(l)).collect();
        f[f.len().saturating_sub(n)..].iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// Câu hỏi CLI đang chờ trả lời (quyền chạy công cụ, y/n…): câu hỏi + các lựa chọn.
    fn cli_question(&self) -> Option<String> {
        let all = self.clean_lines(&self.screen, false);
        let lines = &all[all.len().saturating_sub(12)..];
        let inline = ["allow this action", "[y/n", "(y/n", "y/n/t", "[yes/no", "(yes/no"];
        let menu = ["do you want", "would you like", "trust this", "proceed?"];
        let selected = self.tr("Đang chọn:", "Selected:");
        let i = lines.iter().rposition(|l| {
            let low = l.to_lowercase();
            inline.iter().any(|p| low.contains(p)) || menu.iter().any(|p| low.contains(p))
        })?;
        let is_inline = inline.iter().any(|p| lines[i].to_lowercase().contains(p));
        let has_options = lines[i + 1..].iter().any(|l| {
            let mut c = l.chars();
            l.starts_with(&selected) || (c.next().is_some_and(|d| d.is_ascii_digit()) && c.as_str().starts_with(". "))
        });
        if !(is_inline || has_options) {
            return None;
        }
        let tail: Vec<&String> = lines[i..]
            .iter()
            .take(6)
            .filter(|l| {
                let low = l.to_lowercase();
                !(low.contains("esc to") || low.contains("tab to") || low.contains("enter to") || low.contains("to navigate"))
            })
            .collect();
        Some(tail.into_iter().cloned().collect::<Vec<_>>().join("\n"))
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
            1 => self.switch_dir(found[0].clone()),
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

/// Dòng viền của ô nhập ("╭────╮", "────────").
fn is_border(l: &str) -> bool {
    let t = l.trim();
    t.contains('─') && t.chars().all(|c| "─━╭╮╰╯┌┐└┘".contains(c))
}

/// Tìm thư mục có tên giống `name` trong thư mục nhà (sâu tối đa 4 cấp), tối đa 5 kết quả: khớp hẳn trước, gần đúng sau.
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
        e.submit("mở cái gì đó không tồn tại nhé bạn ơi"); // không có phiên: báo chưa có phiên
        let a = e.take_actions();
        assert!(a.iter().any(|x| matches!(x, HostAction::Speak { .. })));
        e.submit("dừng");
        let a = e.take_actions();
        assert!(a.contains(&HostAction::StopSpeaking));
        assert_eq!(e.snapshot().phase, Phase::Ready);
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
}
