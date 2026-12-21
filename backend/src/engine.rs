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
use crate::session::{SavedLayout, SavedTab, Session};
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
    /// Tab nhận phím: huy hiệu hiện giữa ô terminal đang hiện tab đó (khi chia màn hình), không phải giữa cả vùng.
    pub tab: usize,
}

#[derive(Serialize, Clone, Debug)]
pub struct CmdView {
    pub say: String,
    pub what: String,
}

/// Màn hình một tab hiện ở ô không phải ô đang chọn.
#[derive(Serialize, Clone, Debug)]
pub struct PaneView {
    pub tab: usize,
    pub rows: Vec<Vec<RunView>>,
    pub cursor: Option<CursorView>,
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
    /// "#RRGGBB" hoặc "" (theo giao diện).
    pub term_bg: String,
    pub term_zoom: f32,
    pub show_key_flash: bool,
    pub alert_prompts: bool,
    pub auto_approve: bool,
    pub manual_mode: bool,
    pub work_dir: String,
    pub default_agent: String,
}

/// Một tab trên thanh tab.
#[derive(Serialize, Clone, Debug)]
pub struct TabView {
    /// "Tên trợ lý • tên thư mục" khi đang chạy, không thì tên thư mục.
    pub title: String,
    pub dir_label: String,
    pub running: bool,
    /// Tab nền có trợ lý đang hỏi hoặc vừa xong việc.
    pub attention: bool,
    /// Lệnh đang gõ ở ô nhập của tab lúc chưa có phiên (ô nằm trong khung terminal của tab).
    pub manual: String,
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
    /// Nền terminal tối (theo màu nền đã chọn, hoặc theo `dark`): chọn bảng màu ANSI.
    pub term_dark: bool,
    /// Màu nền / chữ mặc định của terminal (0xRRGGBB).
    pub term_bg: u32,
    pub term_fg: u32,
    pub settings: SettingsView,
    pub work_dir_label: String,
    pub commands: Vec<CmdView>,
    /// Tăng mỗi khi app nên đưa focus về terminal.
    pub focus_tick: i32,
    pub tabs: Vec<TabView>,
    pub active_tab: usize,
    /// Màn hình của các tab đang hiện ở ô khác (chia màn hình), trừ tab đang chọn; theo `set_visible_tabs`.
    pub panes: Vec<PaneView>,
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
    /// ⌘↑ / Ctrl+↑: về đầu toàn bộ nội dung đang soạn.
    DocStart,
    /// ⌘↓ / Ctrl+↓: về cuối toàn bộ nội dung đang soạn.
    DocEnd,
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

/// Một tab: mỗi tab có phiên terminal (PTY, màn hình, trợ lý) và thư mục làm việc riêng.
pub struct Tab {
    agent: usize,
    /// Thư mục làm việc của tab.
    dir: String,
    pty: Option<Arc<Pty>>,
    /// Số cột vừa khung hiện tại (UI báo qua `set_tab_cols`); phiên mới mở được đặt theo số này.
    cols: u16,
    /// Số hàng vừa chiều cao khung (gửi cho PTY cùng số cột).
    rows: u16,
    rx: Option<Receiver<Event>>,
    screen: String,
    lines: Vec<Vec<Run>>,
    cursor: Option<(usize, usize, bool)>,
    typed: usize,
    last_change: Instant,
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
    dir_choices: Vec<String>,
    pending: Vec<(Instant, Pending)>,
    confirm: Option<Confirm>,
    last_ctrl_c: Option<Instant>,
    /// Câu nói lúc chưa có phiên: mở trợ lý rồi gửi khi nó sẵn sàng (câu, lúc bắt đầu chờ).
    queued: Option<(String, Instant)>,
    /// Terminal thường (không chạy trợ lý): mở khi gõ lệnh bất kỳ ở ô nhập lúc chưa có phiên.
    shell: bool,
    /// Chương trình khác đang chạy trong terminal (vd "nano"), không phải shell hay trợ lý: hiện trên tên tab.
    program: Option<String>,
    /// Lúc mở phiên / chạy trợ lý: vài giây đầu chưa đọc chương trình phía trước (đang khởi động).
    started: Instant,
    /// Tab nền có trợ lý đang hỏi hoặc vừa xong việc; xoá khi chọn tab.
    attention: bool,
    /// Lệnh đang gõ ở ô nhập của tab (lúc chưa có phiên): mỗi tab một ô riêng, nằm trong khung terminal của tab.
    manual_input: String,
}

impl Tab {
    fn new(agent: usize, dir: String) -> Tab {
        Tab {
            agent,
            dir,
            pty: None,
            cols: 110,
            rows: 50,
            rx: None,
            screen: String::new(),
            lines: vec![],
            cursor: None,
            typed: 0,
            last_change: Instant::now(),
            watch_due: None,
            approve_due: None,
            last_approve: None,
            approve_move: None,
            watch_finish: false,
            alerted: String::new(),
            reply: None,
            last_agent_text: String::new(),
            last_reply_all: vec![],
            dir_choices: vec![],
            pending: vec![],
            confirm: None,
            last_ctrl_c: None,
            queued: None,
            shell: false,
            program: None,
            started: Instant::now(),
            attention: false,
            manual_input: String::new(),
        }
    }
}

/// Tên thư mục (phần cuối của đường dẫn) để hiện trên giao diện.
fn dir_name(dir: &str) -> String {
    std::path::Path::new(dir).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.to_string())
}

pub struct Engine {
    visible: Vec<usize>,
    cfg: Settings,
    agents: Vec<Agent>,
    tabs: Vec<Tab>,
    active: usize,
    phase: Phase,
    heard: String,
    speaking_until: Option<Instant>,
    flashes: Vec<(i32, String, bool, Instant, usize)>,
    flash_id: i32,
    atx: Sender<Async>,
    arx: Receiver<Async>,
    actions: Vec<HostAction>,
    system_dark: bool,
    dirty: bool,
    focus_tick: i32,
    /// Lần Tab trước ở ô gõ lệnh, để Tab tiếp lần lượt qua các kết quả (xem `complete_input`).
    tab_cycle: Option<TabCycle>,
    /// Lần đọc thư mục hiện tại của các terminal gần nhất (xem `sync_terminal_state`).
    last_dir_sync: Instant,
    /// Bố cục chia màn hình đọc từ session.json lúc mở app (giao diện dựng lại theo nó, xem `saved_layout`).
    saved_layout: SavedLayout,
    /// JSON của lần ghi session.json gần nhất: không đổi thì không ghi lại.
    session_saved: String,
}

/// Chữ đã chèn bắt đầu ở `start` (ký tự); ô gõ lệnh lúc đó là `text`, con trỏ ở `end`.
struct TabCycle {
    start: usize,
    end: usize,
    text: String,
    options: Vec<String>,
    index: usize,
}

const FLASH_MS: u64 = 1150;
const MAX_ROWS: usize = 400;

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Động cơ của app: đọc cài đặt và mở lại các tab / bố cục lúc tắt app lần trước.
    pub fn new() -> Engine {
        let mut e = Self::with_settings(Settings::load());
        if let Some(s) = Session::load() {
            e.restore_session(s);
        }
        e
    }

    pub fn with_settings(cfg: Settings) -> Engine {
        let (atx, arx) = channel();
        let dir = cfg.work_dir.clone();
        let mut e = Engine {
            cfg,
            agents: vec![],
            tabs: vec![Tab::new(0, dir)],
            visible: vec![],
            active: 0,
            phase: Phase::Ready,
            heard: String::new(),
            speaking_until: None,
            flashes: vec![],
            flash_id: 0,
            atx,
            arx,
            actions: vec![],
            system_dark: true,
            dirty: true,
            focus_tick: 0,
            tab_cycle: None,
            last_dir_sync: Instant::now(),
            saved_layout: SavedLayout::default(),
            session_saved: String::new(),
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
        &self.agents[self.tabs[self.active].agent]
    }
    fn running(&self) -> bool {
        self.tabs[self.active].pty.is_some()
    }
    /// (nền tối?, chữ mặc định, nền) của terminal: màu nền đã chọn, hoặc đen / trắng theo giao diện.
    /// Chữ sáng hay tối theo độ sáng của nền để luôn đọc được.
    fn term_colors(&self) -> (bool, (u8, u8, u8), (u8, u8, u8)) {
        let (dark, bg) = match parse_hex(&self.cfg.term_bg) {
            Some(c) => ((0.2126 * c.0 as f32 + 0.7152 * c.1 as f32 + 0.0722 * c.2 as f32) / 255.0 < 0.5, c),
            None => {
                let d = self.is_dark();
                (d, if d { (0, 0, 0) } else { (0xff, 0xff, 0xff) })
            }
        };
        (dark, if dark { (0xeb, 0xeb, 0xeb) } else { (0x14, 0x14, 0x14) }, bg)
    }
    fn is_dark(&self) -> bool {
        match self.cfg.theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => self.system_dark,
        }
    }

    fn reload_agents(&mut self) {
        let current: Vec<Option<String>> = self.tabs.iter().map(|t| self.agents.get(t.agent).map(|a| a.id.clone())).collect();
        self.agents = Agent::builtin();
        self.agents.extend(self.cfg.custom_agents.iter().cloned().map(|mut a| {
            a.builtin = false;
            a
        }));
        for (t, cur) in self.tabs.iter_mut().zip(current) {
            let want = cur.unwrap_or_else(|| self.cfg.default_agent.clone());
            t.agent = self.agents.iter().position(|a| a.id == want).unwrap_or(0);
        }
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
        // Tự duyệt áp dụng cho mọi tab, kể cả tab nền.
        for t in &mut self.tabs {
            t.approve_due = if v { Some(Instant::now()) } else { None };
        }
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

    /// Hộp hỏi quyền của tab `i` (kể cả tab nền): đưa lựa chọn tới "Create allow rule" (↓/↑) rồi Enter; không có mục đó thì Enter trên "Allow once".
    /// Enter tối đa một lần mỗi 0,8 giây; sau khi gửi ↑/↓ thì chờ màn hình vẽ lại (tối đa 1,5 giây) rồi mới xét tiếp.
    fn auto_approve_now(&mut self, i: usize, now: Instant) {
        if !self.cfg.auto_approve || self.tabs[i].pty.is_none() {
            return;
        }
        let Some(step) = approval_step(&self.tabs[i].screen) else { return };
        if let Some((t, ref scr)) = self.tabs[i].approve_move {
            if *scr == self.tabs[i].screen && now.duration_since(t) < Duration::from_millis(1500) {
                self.tabs[i].approve_due = Some(now + Duration::from_millis(300));
                return;
            }
        }
        let bg = i != self.active;
        match step {
            ApprovalStep::Enter => {
                if let Some(t) = self.tabs[i].last_approve.filter(|t| now.duration_since(*t) < Duration::from_millis(800)) {
                    self.tabs[i].approve_due = Some(t + Duration::from_millis(850));
                    return;
                }
                self.tabs[i].last_approve = Some(now);
                self.tabs[i].approve_move = None;
                self.press_tab(i, "enter");
                if !bg {
                    self.flash("⏎", false);
                }
            }
            ApprovalStep::Move(d) => {
                let id = if d > 0 { "down" } else { "up" };
                for _ in 0..d.unsigned_abs() {
                    self.press_tab(i, id);
                }
                if !bg {
                    self.flash(if d > 0 { "↓" } else { "↑" }, false);
                }
                self.tabs[i].approve_move = Some((now, self.tabs[i].screen.clone()));
                self.tabs[i].approve_due = Some(now + Duration::from_millis(400));
            }
        }
    }

    /// Nhấn phím cho tab `i`. Tab đang chọn đi qua `press` (có theo dõi câu trả lời); tab nền chỉ gửi phím.
    fn press_tab(&mut self, i: usize, id: &str) {
        if i == self.active {
            self.press(id);
        } else if let (Some(k), Some(p)) = (keys::key_bytes(id), &self.tabs[i].pty) {
            p.send_raw(&k);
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
    /// Đặt màu nền terminal: "#RRGGBB", hoặc "" để theo giao diện.
    pub fn set_term_bg(&mut self, hex: &str) {
        self.cfg.term_bg = parse_hex(hex).map(|c| format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)).unwrap_or_default();
        self.save();
    }
    pub fn set_term_alpha(&mut self, v: f32) {
        self.cfg.term_alpha = v.clamp(0.1, 1.0);
        self.save();
    }
    /// Đặt hệ số phóng chữ terminal (0.5–4).
    pub fn set_term_zoom(&mut self, v: f32) {
        self.cfg.term_zoom = v.clamp(0.5, 4.0);
        self.save();
    }
    /// Phóng / thu chữ theo hệ số `k` (Ctrl +/-, Ctrl+cuộn, chụm hai ngón).
    pub fn zoom_by(&mut self, k: f32) {
        self.set_term_zoom(self.cfg.term_zoom * k);
    }
    pub fn set_show_key_flash(&mut self, v: bool) {
        self.cfg.show_key_flash = v;
        if !v {
            self.flashes.retain(|f| f.2);
        }
        self.dirty = true;
        self.save();
    }
    pub fn set_alert_prompts(&mut self, v: bool) {
        self.cfg.alert_prompts = v;
        self.save();
    }
    pub fn set_default_agent(&mut self, id: &str) {
        if self.agents.iter().any(|a| a.id == id) {
            self.cfg.default_agent = id.into();
            let idx = self.agents.iter().position(|a| a.id == id).unwrap_or(0);
            for t in self.tabs.iter_mut().filter(|t| t.pty.is_none()) {
                t.agent = idx;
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
        for i in 0..self.tabs.len() {
            if self.tabs[i].pty.is_some() && self.agents[self.tabs[i].agent].id == id {
                self.close_session_at(i, false);
            }
        }
        self.cfg.custom_agents.retain(|a| a.id != id);
        if self.cfg.default_agent == id {
            self.cfg.default_agent = "kiro".into();
        }
        // Tab đang dùng trợ lý bị xoá quay về trợ lý đầu; tab khác giữ nguyên (reload_agents tìm lại theo id).
        for t in &mut self.tabs {
            if self.agents.get(t.agent).is_some_and(|a| a.id == id) {
                t.agent = 0;
            }
        }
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

    // ---------- Tab ----------

    /// Dựng lại các tab đã lưu (chưa chạy phiên). Thư mục không còn thì dùng thư mục nhà; trợ lý đã xoá thì dùng trợ lý mặc định.
    pub fn restore_session(&mut self, s: Session) {
        if s.tabs.is_empty() {
            return;
        }
        let home = directories::UserDirs::new().map(|d| d.home_dir().to_string_lossy().into_owned()).unwrap_or_else(|| ".".into());
        let def = self.agents.iter().position(|a| a.id == self.cfg.default_agent).unwrap_or(0);
        self.tabs = s
            .tabs
            .iter()
            .map(|t| {
                let dir = if std::path::Path::new(&t.dir).is_dir() { t.dir.clone() } else { home.clone() };
                Tab::new(self.agents.iter().position(|a| a.id == t.agent).unwrap_or(def), dir)
            })
            .collect();
        self.active = s.active.min(self.tabs.len() - 1);
        self.saved_layout = s.layout.validated(self.tabs.len());
        self.session_saved = serde_json::to_string(&self.session(self.saved_layout.clone())).unwrap_or_default();
        self.activate();
    }

    /// Bố cục chia màn hình đã lưu, để giao diện dựng lại lúc mở app (chỉ số tab theo danh sách tab hiện tại).
    pub fn saved_layout(&self) -> SavedLayout {
        self.saved_layout.clone()
    }

    fn session(&self, layout: SavedLayout) -> Session {
        Session {
            tabs: self.tabs.iter().map(|t| SavedTab { dir: t.dir.clone(), agent: self.agents.get(t.agent).map(|a| a.id.clone()).unwrap_or_default() }).collect(),
            active: self.active,
            layout,
        }
    }

    /// Lưu tab và bố cục `layout` của giao diện vào session.json (gọi định kỳ và lúc thoát); giống lần trước thì bỏ qua.
    pub fn save_session(&mut self, layout: SavedLayout) {
        let s = self.session(layout.validated(self.tabs.len()));
        let j = serde_json::to_string(&s).unwrap_or_default();
        if j != self.session_saved {
            s.save();
            self.session_saved = j;
        }
    }

    /// Tab mới: mở ở thư mục của tab đang chọn, chưa chạy trợ lý (như lúc vừa mở app), rồi chọn nó.
    pub fn new_tab(&mut self) {
        let agent = self.agents.iter().position(|a| a.id == self.cfg.default_agent).unwrap_or(0);
        let dir = self.tabs[self.active].dir.clone();
        self.tabs.push(Tab::new(agent, dir));
        self.select_tab(self.tabs.len() - 1);
    }

    /// Đóng tab `i` (dừng PTY của nó, không hỏi lại). Đóng tab cuối cùng thì để lại một tab trống.
    pub fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.close_session_at(i, false);
        let dir = self.tabs[i].dir.clone();
        let agent = self.tabs[i].agent;
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::new(agent, dir));
        }
        if i < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        if i == self.active || self.tabs.len() == 1 {
            // Tab được chọn đã đổi: nạp lại trạng thái chung theo tab mới.
            self.activate();
        }
        self.dirty = true;
    }

    /// Kéo đổi thứ tự tab: chuyển tab `from` sang vị trí `to`; tab đang chọn vẫn là tab đó. Chỉ số sai thì bỏ qua.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        // Vị trí mới của tab đang chọn sau khi chuyển.
        self.active = if self.active == from {
            to
        } else if from < self.active && self.active <= to {
            self.active - 1
        } else if to <= self.active && self.active < from {
            self.active + 1
        } else {
            self.active
        };
        self.dirty = true;
    }

    /// Lưu lệnh đang gõ ở ô nhập của tab `i` (lúc chưa có phiên). Không đánh dấu vẽ lại: ô nhập tự giữ chữ.
    pub fn set_manual_input(&mut self, i: usize, text: &str) {
        if let Some(t) = self.tabs.get_mut(i) {
            if t.manual_input != text {
                t.manual_input = text.to_string();
            }
        }
    }

    pub fn select_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.active = i;
        self.activate();
    }

    /// Đồng bộ trạng thái chung với tab đang chọn: thư mục làm việc, cờ chú ý, trạng thái xử lý.
    fn activate(&mut self) {
        let t = &mut self.tabs[self.active];
        t.attention = false;
        let dir = t.dir.clone();
        if self.phase == Phase::Working {
            self.phase = Phase::Ready;
        }
        if self.tabs[self.active].reply.is_some() {
            self.phase = Phase::Working;
        }
        if self.cfg.work_dir != dir {
            self.cfg.work_dir = dir;
            self.save();
        }
        self.focus_tick += 1;
        self.dirty = true;
    }

    pub fn open_agent(&mut self, id: &str) {
        if let Some(i) = self.agents.iter().position(|a| a.id == id) {
            // Trợ lý này đang chạy: không tắt rồi mở lại, chỉ đọc tình hình.
            if self.running() && self.tabs[self.active].agent == i {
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
            // Enter ở ô trống: mở terminal thường ở thư mục của tab.
            if !self.running() {
                let idx = self.tabs[self.active].agent;
                self.launch_with(idx, true);
            }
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
            confirm_pending: self.tabs[self.active].confirm.is_some(),
            dir_choices: self.tabs[self.active].dir_choices.len(),
            agents: self.agents.iter().map(|a| RouteAgent { id: a.id.clone(), title: a.title.clone(), voice: a.voice.clone() }).collect(),
            personal: self.cfg.personal.clone(),
        };
        let route = router::route(t, &ctx);
        if let Route::Confirm { yes } = route {
            self.resolve_confirm(yes);
            return;
        }
        // Đang chờ "có / không" mà gõ câu khác: bỏ câu hỏi đó, chạy câu mới như bình thường.
        if self.tabs[self.active].confirm.take().is_some() {
            let m = self.tr("Đã bỏ qua câu hỏi xác nhận.", "Confirmation dismissed.");
            self.flash(&m, true);
        }
        let choices = std::mem::take(&mut self.tabs[self.active].dir_choices);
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
        if matches!(key, NamedKey::DocStart | NamedKey::DocEnd) {
            self.doc_edge(matches!(key, NamedKey::DocEnd));
            return true;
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
            // Shift+Enter: xuống dòng (LF, như Ctrl+J), không thực thi lệnh.
            NamedKey::Enter if shift => &[10],
            NamedKey::Enter => {
                if let Some(i) = self.open_command_on_line() {
                    if self.open_from_terminal(i) {
                        return true;
                    }
                }
                &[13]
            }
            NamedKey::Tab if shift => &[27, 91, 90],
            NamedKey::Tab => &[9],
            NamedKey::BackTab => &[27, 91, 90],
            NamedKey::DocStart | NamedKey::DocEnd => return true,
        };
        self.raw(b);
        match b {
            [13] => {
                self.tabs[self.active].typed = 0;
                self.arm_reply("");
            }
            [27] => {
                self.tabs[self.active].typed = 0;
                self.tabs[self.active].reply = None;
            }
            [127] => self.tabs[self.active].typed = self.tabs[self.active].typed.saturating_sub(1),
            _ => {}
        }
        true
    }

    /// Về đầu / cuối toàn bộ nội dung đang soạn. Ô nhập nhiều dòng có viền ─ (Claude / Kiro): ↑/↓ tới dòng đầu / cuối
    /// của ô rồi ^A / ^E. Không có viền (vd. shell) thì chỉ về đầu / cuối dòng, để ↑/↓ không mở lịch sử lệnh.
    fn doc_edge(&mut self, end: bool) {
        if !self.running() {
            return;
        }
        let a = self.active;
        let rows = self.cursor_position().and_then(|(cl, _)| {
            let lines = &self.tabs[a].lines;
            let border = |i: usize| screen::is_border(&ansi::plain(&lines[i]));
            if cl >= lines.len() || border(cl) {
                return None;
            }
            let mut l = cl;
            if end {
                while l + 1 < lines.len() && l - cl < 12 {
                    if border(l + 1) {
                        return Some(l - cl);
                    }
                    l += 1;
                }
            } else {
                while l > 0 && cl - l < 12 {
                    if border(l - 1) {
                        return Some(cl - l);
                    }
                    l -= 1;
                }
            }
            None
        });
        for _ in 0..rows.unwrap_or(0) {
            self.send_bytes(if end { keys::DOWN } else { keys::UP });
        }
        self.send_bytes(if end { &[5] } else { &[1] });
        self.tabs[a].typed = 0;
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
                self.tabs[self.active].typed = 0;
                self.tabs[self.active].reply = None;
            }
            return true;
        }
        if text.chars().all(|c| c.is_control()) {
            return false;
        }
        let s = if alt { format!("\x1b{text}") } else { text.to_string() };
        if let Some(p) = &self.tabs[self.active].pty {
            p.send(&s, false);
        }
        self.tabs[self.active].typed += text.chars().count();
        true
    }

    /// Dán chữ (Ctrl+Shift+V): không nhấn Enter; dùng bracketed paste nếu CLI bật (xem `Pty::paste`).
    pub fn paste(&mut self, text: &str) {
        if let Some(p) = self.tabs[self.active].pty.clone() {
            let t = text.replace("\r\n", "\n");
            self.tabs[self.active].typed += t.chars().count();
            std::thread::spawn(move || p.paste(&t));
        }
    }

    /// Chữ bộ gõ (Telex / VNI) đang soạn đổi từ `old` thành `new`: gửi thẳng vào terminal ngay, như gõ thường.
    /// Chỉ sửa phần khác: Backspace bỏ phần cuối cũ rồi gõ phần mới (vd "tie" → "tiê" gửi ⌫ + "ê"). true nếu đã gửi.
    pub fn compose(&mut self, old: &str, new: &str) -> bool {
        if !self.running() {
            return false;
        }
        let a: Vec<char> = old.chars().collect();
        let b: Vec<char> = new.chars().collect();
        let p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let deleting = a.len() - p;
        let tail: String = b[p..].iter().collect();
        if deleting == 0 && tail.is_empty() {
            return true;
        }
        let mut bytes = vec![127u8; deleting];
        bytes.extend_from_slice(tail.as_bytes());
        self.send_bytes(&bytes);
        let t = &mut self.tabs[self.active];
        t.typed = t.typed.saturating_sub(deleting) + b.len() - p;
        true
    }

    /// Thư mục và chương trình đang chạy phía trước trong terminal của mọi tab (mỗi giây):
    /// - thư mục đổi (cd…): cập nhật thư mục của tab (tên tab, panel file, tab mới mở sau đó đều theo);
    /// - đang chạy một trợ lý (tự tắt trợ lý rồi mở trợ lý khác ngay trong terminal): tab chuyển sang trợ lý đó;
    /// - về dấu nhắc shell: tab là terminal thường; chạy chương trình khác (nano…): tên chương trình hiện trên tab.
    fn sync_terminal_state(&mut self) {
        for i in 0..self.tabs.len() {
            let Some(fg) = self.tabs[i].pty.as_ref().and_then(|p| p.foreground()) else { continue };
            if let Some(d) = fg.cwd.filter(|d| *d != self.tabs[i].dir && std::path::Path::new(d).is_dir()) {
                self.tabs[i].dir = d.clone();
                if i == self.active {
                    self.cfg.work_dir = d;
                    self.save();
                }
                self.dirty = true;
            }
            let Some(name) = fg.program else { continue };
            if self.tabs[i].started.elapsed() < Duration::from_secs(3) {
                continue;
            }
            let agent = self.agents.iter().position(|a| {
                let cmd = a.command.split_whitespace().next().unwrap_or("");
                let cmd = cmd.rsplit(['/', '\\']).next().unwrap_or(cmd);
                [a.id.as_str(), cmd, a.title.as_str()].iter().any(|x| !x.is_empty() && fold(x) == fold(&name))
            });
            let t = &mut self.tabs[i];
            let before = (t.shell, t.agent, t.program.clone());
            if fg.shell {
                t.shell = true;
                t.program = None;
            } else if let Some(a) = agent {
                t.agent = a;
                t.shell = false;
                t.program = None;
            } else {
                t.program = Some(name);
            }
            if before != (t.shell, t.agent, t.program.clone()) {
                self.dirty = true;
            }
        }
    }

    /// Tab đang mở có phiên (terminal / trợ lý) đang chạy.
    pub fn session_running(&self) -> bool {
        self.running()
    }

    /// Tab / Shift+Tab ở ô gõ lệnh lúc chưa mở terminal: gợi ý file / thư mục / lệnh, tính từ thư mục của tab.
    /// `cursor` tính bằng ký tự. Trả về chữ mới và vị trí con trỏ mới; None khi không có gợi ý nào.
    pub fn complete_input(&mut self, text: &str, cursor: usize, backward: bool) -> Option<(String, usize)> {
        let chars: Vec<char> = text.chars().collect();
        let cursor = cursor.min(chars.len());
        let put = |start: usize, ins: &str| -> (String, usize) {
            let mut out: String = chars[..start].iter().collect();
            out.push_str(ins);
            let end = out.chars().count();
            out.extend(&chars[cursor..]);
            (out, end)
        };
        if let Some(c) = &mut self.tab_cycle {
            if c.text == text && c.end == cursor {
                let n = c.options.len();
                c.index = (c.index + if backward { n - 1 } else { 1 }) % n;
                let (out, end) = put(c.start, &c.options[c.index]);
                c.text = out.clone();
                c.end = end;
                return Some((out, end));
            }
        }
        self.tab_cycle = None;
        let (start, raw) = crate::complete::token(text, cursor);
        let first_word = chars[..start].iter().all(|c| c.is_whitespace());
        let dir = self.tabs[self.active].dir.clone();
        let r = crate::complete::complete(&raw, &dir, first_word)?;
        if r.options.len() == 1 {
            let ins = if r.finished { format!("{} ", r.options[0]) } else { r.options[0].clone() };
            return Some(put(start, &ins));
        }
        if r.common != raw {
            return Some(put(start, &r.common));
        }
        // Không điền thêm được: Tab lần lượt qua từng kết quả (Shift+Tab đi ngược).
        let index = if backward { r.options.len() - 1 } else { 0 };
        let (out, end) = put(start, &r.options[index]);
        self.tab_cycle = Some(TabCycle { start, end, text: out.clone(), options: r.options, index });
        Some((out, end))
    }

    /// Dòng lệnh đang gõ trong terminal (sau dấu nhắc %, $, #, >, ❯…) là "open kiro" / "mở claude"…: chỉ số trợ lý.
    /// Tên phải khớp đúng id, tên hiển thị hoặc lệnh của một trợ lý ("open" còn là lệnh mở file); con trỏ phải ở cuối dòng.
    fn open_command_on_line(&self) -> Option<usize> {
        let (row, col) = self.cursor_position()?;
        let line = ansi::plain(self.tabs[self.active].lines.get(row)?);
        let trimmed = line.replace('│', " ");
        let trimmed = trimmed.trim_end();
        let width: usize = trimmed.chars().map(|c| char_width(c).max(1)).sum();
        if col < width {
            return None;
        }
        let lower = trimmed.to_lowercase();
        let mut best = None;
        for kw in ["open ", "mở "] {
            let mut from = 0;
            while let Some(i) = lower[from..].find(kw) {
                let at = from + i;
                let before = lower[..at].trim_end();
                let ok = before.is_empty()
                    || (before.len() < lower[..at].len() && before.ends_with(['%', '$', '#', '>', '❯', '➜', '→', '»', ')', ']']));
                if ok {
                    best = Some(at + kw.len());
                }
                from = at + kw.len();
            }
        }
        let name = fold(trimmed.get(best?..)?.trim());
        self.agents.iter().position(|a| {
            [a.id.clone(), a.title.clone(), a.command.clone(), format!("{} code", a.title)].iter().any(|x| fold(x) == name)
        })
    }

    /// Gõ "open …" rồi Enter trong terminal đang chạy: như ô gõ lệnh lúc chưa có phiên.
    /// Terminal thường: xoá dòng rồi chạy trợ lý ngay trong shell đó (giữ thư mục hiện tại của shell).
    /// Đang chạy trợ lý khác: hỏi đóng nó rồi mở trợ lý mới. false: không xử lý (Enter đi vào terminal như thường).
    fn open_from_terminal(&mut self, i: usize) -> bool {
        if self.tabs[self.active].shell {
            let a = self.agents[i].clone();
            // Xoá dòng đang gõ: cmd.exe dùng Esc, shell Unix dùng Ctrl+U.
            self.send_bytes(if cfg!(windows) { &[27] } else { &[21] });
            if let Some(p) = self.tabs[self.active].pty.clone() {
                let cmd = a.command.clone();
                std::thread::spawn(move || p.send(&cmd, true));
            }
            let t = &mut self.tabs[self.active];
            t.agent = i;
            t.shell = false;
            t.program = None;
            t.started = Instant::now();
            t.typed = 0;
            self.phase = Phase::Working;
            self.flash(&format!("open {} ⏎", a.title), true);
            let m = self.tr(&format!("Đang mở {}.", a.title), &format!("Opening {}.", a.title));
            self.say(&m);
            self.dirty = true;
            return true;
        }
        if self.tabs[self.active].agent == i {
            return false;
        }
        let id = self.agents[i].id.clone();
        self.request_open(&id);
        true
    }

    /// Bấm chuột vào ô (dòng `row` trong `snapshot().rows`, cột ô `col`): gửi ←/→ (và ↑/↓ trong ô nhập nhiều dòng)
    /// để con trỏ soạn tới đó.
    pub fn terminal_click(&mut self, row: usize, col: usize) {
        if !self.running() || self.tabs[self.active].lines.is_empty() {
            return;
        }
        let Some((cl, cc)) = self.cursor_position() else { return };
        let row = row + self.row_offset();
        if row != cl {
            // Chỉ đi khi cả hai dòng cùng nằm trong ô nhập (không vắt qua viền ─), để ↑/↓ không mở lịch sử lệnh.
            if row.abs_diff(cl) > 12 || row >= self.tabs[self.active].lines.len() {
                return;
            }
            let (a, b) = (row.min(cl), row.max(cl));
            if (a..=b).any(|i| screen::is_border(&ansi::plain(&self.tabs[self.active].lines[i]))) || !self.in_bordered_box(a, b) {
                return;
            }
            let up = row < cl;
            for _ in 0..row.abs_diff(cl) {
                self.send_bytes(if up { keys::UP } else { keys::DOWN });
            }
            self.flash(if up { "↑" } else { "↓" }, false);
            self.tabs[self.active].pending.push((Instant::now() + Duration::from_millis(300), Pending::SeekColumn { row, col }));
        } else {
            self.move_column(row, cc, col);
        }
        self.tabs[self.active].typed = 0; // không còn biết chắc con trỏ ở cuối dòng: "xoá đi" dùng ⌃U
        self.focus_tick += 1;
    }

    /// Các dòng `a..=b` nằm trong ô nhập có viền ─ ở trên và dưới (Claude / Kiro). Ngoài ô có viền (vd. shell) là false:
    /// ↑/↓ ở đó mở lịch sử lệnh, nên bấm chuột vào dòng khác không được gửi ↑/↓.
    fn in_bordered_box(&self, a: usize, b: usize) -> bool {
        let lines = &self.tabs[self.active].lines;
        let plain = |i: usize| ansi::plain(&lines[i]);
        let above = (0..a).rev().map(plain).find(|t| !t.trim().is_empty());
        let below = (b + 1..lines.len()).map(plain).find(|t| !t.trim().is_empty());
        matches!((above, below), (Some(x), Some(y)) if screen::is_border(&x) && screen::is_border(&y))
    }

    /// Ctrl+X / Delete trên vùng chọn nhiều dòng trong ô nhập có viền ─ (Claude / Kiro): vùng chọn từ ô (`r1`,`c1`) tới ô (`r2`,`c2`,
    /// không gồm). Con trỏ ở một đầu của vùng chọn (như khi chọn bằng Shift): ở đầu dưới thì Backspace đúng số ký tự,
    /// ở đầu trên thì sang phải hết vùng chọn rồi Backspace. Mỗi chỗ xuống dòng tính một ký tự; chỗ thụt đầu dòng
    /// (dấu nhắc, dấu cách căn lề) không tính.
    pub fn terminal_cut_range(&mut self, r1: usize, c1: usize, r2: usize, c2: usize) {
        if !self.running() || r2 <= r1 {
            return;
        }
        let off = self.row_offset();
        let (r1, r2) = (r1 + off, r2 + off);
        let Some((cl, _)) = self.cursor_position() else { return };
        let a = self.active;
        if r2 >= self.tabs[a].lines.len() || r2 - r1 > 30 || (cl != r1 && cl != r2) {
            return;
        }
        if (r1..=r2).any(|i| screen::is_border(&ansi::plain(&self.tabs[a].lines[i]))) || !self.in_bordered_box(r1, r2) {
            return;
        }
        let mut n = 0;
        for row in r1..=r2 {
            let mut cells: Vec<(char, usize)> = Vec::new();
            let mut w = 0;
            for r in &self.tabs[a].lines[row] {
                for ch in r.text.chars() {
                    cells.push((ch, w));
                    w += char_width(ch).max(1);
                }
            }
            let start = if row == r1 { c1 } else { cells.iter().find(|(c, _)| *c != ' ').map_or(usize::MAX, |(_, w)| *w) };
            let end = if row == r2 { c2 } else { usize::MAX };
            n += cells.iter().filter(|(_, w)| *w >= start && *w < end).count();
            if row < r2 {
                n += 1;
            }
        }
        let n = n.min(2000);
        if n == 0 {
            return;
        }
        if cl == r1 {
            for _ in 0..n {
                self.send_bytes(keys::RIGHT);
            }
        }
        for _ in 0..n {
            self.send_bytes(&[127]);
        }
        self.tabs[a].typed = 0;
        self.focus_tick += 1;
    }

    /// Ctrl+X / ⌘X: chữ đã được copy; xoá phần chọn nằm trên dòng của con trỏ (cột ô `from`..`to`) khỏi dòng lệnh đang soạn:
    /// đưa con trỏ tới cuối vùng chọn rồi gửi Backspace đúng số ký tự. Vùng chọn ngoài dòng con trỏ thì bỏ qua.
    pub fn terminal_cut(&mut self, row: usize, from: usize, to: usize) {
        if !self.running() || from >= to {
            return;
        }
        let row = row + self.row_offset();
        let Some((cl, cc)) = self.cursor_position() else { return };
        if row != cl || row >= self.tabs[self.active].lines.len() {
            return;
        }
        let mut w = 0;
        let mut n = 0;
        for r in &self.tabs[self.active].lines[row] {
            for ch in r.text.chars() {
                if w >= from && w < to {
                    n += 1;
                }
                w += char_width(ch).max(1);
            }
        }
        if n == 0 {
            return;
        }
        self.move_column(row, cc, to);
        for _ in 0..n.min(2000) {
            self.send_bytes(&[127]);
        }
        self.tabs[self.active].typed = 0;
        self.focus_tick += 1;
    }

    pub fn snapshot(&self) -> Snapshot {
        let skip = self.row_offset();
        let dark = self.is_dark();
        let (tdark, dfg, dbg) = self.term_colors();
        let hex = |c: (u8, u8, u8)| ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | c.2 as u32;
        let rows = self.tabs[self.active].lines[skip..]
            .iter()
            .map(|line| {
                line.iter()
                    .map(|r| {
                        let (fg, bg) = ansi::resolve(&r.style, tdark, dfg, dbg);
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
            Some((line, col)) if line >= skip && line < self.tabs[self.active].lines.len() => Some(CursorView { row: line - skip, col }),
            _ => None,
        };
        let vi = self.vi();
        let work_dir_label = dir_name(&self.cfg.work_dir);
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
                    running: self.running() && i == self.tabs[self.active].agent,
                    default: a.id == self.cfg.default_agent,
                })
                .collect(),
            flashes: self.flashes.iter().map(|f| FlashView { id: f.0, label: f.1.clone(), wide: f.2, tab: f.4 }).collect(),
            rows,
            hint: if self.running() {
                String::new()
            } else {
                self.tr(
                    "Gõ lệnh bất kỳ vào ô bên dưới để mở terminal và chạy, hoặc gõ “mở Claude” / “mở Kiro”, hoặc bấm ✦ để chọn trợ lý.\nKhi có phiên: gõ phím như terminal bình thường. Ctrl+Shift+C / V để sao chép / dán.",
                    "Type any command below to open a terminal and run it, or “open Claude” / “open Kiro”, or press ✦ to pick an agent.\nWith a session: type as in a normal terminal. Ctrl+Shift+C / V to copy / paste.",
                )
            },
            cursor,
            dark,
            term_dark: tdark,
            term_bg: hex(dbg),
            term_fg: hex(dfg),
            settings: SettingsView {
                lang: self.cfg.lang.clone(),
                muted: self.cfg.muted,
                volume: self.cfg.volume,
                rate: self.cfg.rate,
                theme: self.cfg.theme.clone(),
                term_alpha: self.cfg.term_alpha,
                term_bg: self.cfg.term_bg.clone(),
                term_zoom: self.cfg.term_zoom.clamp(0.5, 4.0),
                show_key_flash: self.cfg.show_key_flash,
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
            tabs: self
                .tabs
                .iter()
                .map(|t| {
                    let dir_label = dir_name(&t.dir);
                    let running = t.pty.is_some();
                    TabView { title: if running { format!("{} • {}", t.program.as_deref().unwrap_or(if t.shell { "Terminal" } else { self.agents[t.agent].title.as_str() }), dir_label) } else { dir_label.clone() }, dir_label, running, attention: t.attention, manual: t.manual_input.clone() }
                })
                .collect(),
            active_tab: self.active,
            panes: self.visible.iter().copied().filter(|&i| i != self.active && i < self.tabs.len()).map(|i| self.pane_view(i)).collect(),
        }
    }

    /// Gọi ~30 lần/giây. Trả về true nếu có gì đổi (app nên vẽ lại theo `snapshot()`).
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.last_dir_sync) >= Duration::from_secs(1) {
            self.last_dir_sync = now;
            self.sync_terminal_state();
        }
        // Mọi tab đều được rút sự kiện PTY, kể cả tab nền.
        for i in 0..self.tabs.len() {
            let mut events = vec![];
            if let Some(rx) = &self.tabs[i].rx {
                while let Ok(e) = rx.try_recv() {
                    events.push(e);
                }
            }
            for e in events {
                self.on_pty(i, e, now);
            }
        }
        while let Ok(a) = self.arx.try_recv() {
            match a {
                Async::Folders(found, name) => self.present_folders(found, &name),
            }
        }

        // Đọc khi CLI đã im ~2,5 giây và không còn báo bận ("esc to interrupt"…).
        if self.tabs[self.active].reply.as_ref().is_some_and(|r| now >= r.due) {
            let wait = self.cli_busy() && self.cli_question().is_none() && self.tabs[self.active].reply.as_ref().is_some_and(|r| now < r.deadline);
            if wait {
                self.tabs[self.active].reply.as_mut().unwrap().due = now + Duration::from_millis(2500);
            } else {
                self.read_reply();
            }
        }
        // Câu nói lúc chưa có phiên: gửi khi trợ lý đã mở xong (màn hình đứng yên, không bận, không hỏi gì).
        if let Some((text, since)) = self.tabs[self.active].queued.clone() {
            if !self.running() {
                self.tabs[self.active].queued = None;
            } else if self.tabs[self.active].shell
                && now.duration_since(since) > Duration::from_millis(900)
                && now.duration_since(self.tabs[self.active].last_change) > Duration::from_millis(350)
                && !self.tabs[self.active].screen.is_empty()
            {
                // Shell thường: dán lệnh khi dấu nhắc đã hiện (không đọc to, không chờ trợ lý).
                self.tabs[self.active].queued = None;
                if let Some(p) = self.tabs[self.active].pty.clone() {
                    self.tabs[self.active].typed = 0;
                    std::thread::spawn(move || p.send(&text, true));
                    self.flash("⏎", false);
                }
            } else if !self.tabs[self.active].shell
                && now.duration_since(since) > Duration::from_secs(4)
                && now.duration_since(self.tabs[self.active].last_change) > Duration::from_millis(1500)
                && !self.tabs[self.active].screen.is_empty()
                && !self.cli_busy()
                && self.cli_question().is_none()
            {
                self.tabs[self.active].queued = None;
                self.send_to_cli(&text);
            } else if now.duration_since(since) > Duration::from_secs(90) {
                self.tabs[self.active].queued = None;
                let title = self.agent().title.clone();
                let m = self.tr(&format!("{title} chưa sẵn sàng, chưa gửi được: {text}"), &format!("{title} isn't ready, not sent: {text}"));
                self.say(&m);
            }
        }
        for i in 0..self.tabs.len() {
            if i != self.active {
                self.settle_background_reply(i, now);
            }
            if self.tabs[i].watch_due.is_some_and(|d| now >= d) {
                self.tabs[i].watch_due = None;
                self.check_attention(i);
            }
            if self.tabs[i].approve_due.is_some_and(|d| now >= d) {
                self.tabs[i].approve_due = None;
                self.auto_approve_now(i, now);
            }
        }
        if self.phase == Phase::Working && self.tabs[self.active].reply.is_none() && now.duration_since(self.tabs[self.active].last_change) > Duration::from_secs(4) {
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
        let due: Vec<usize> = (0..self.tabs[self.active].pending.len()).filter(|i| now >= self.tabs[self.active].pending[*i].0).collect();
        for i in due.into_iter().rev() {
            let (_, p) = self.tabs[self.active].pending.remove(i);
            match p {
                Pending::SendText(t) => {
                    if self.running() {
                        self.send_to_cli(&t);
                    }
                }
                Pending::EnterAfterTab => {
                    if self.running() {
                        self.raw(&[13]);
                        self.tabs[self.active].typed = 0;
                        self.arm_reply("");
                    }
                }
                Pending::SeekColumn { row, col } => {
                    if let Some((l, c)) = self.cursor_position() {
                        if l == row && row < self.tabs[self.active].lines.len() {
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
        self.tabs[self.active].lines.len().saturating_sub(MAX_ROWS)
    }

    /// UI báo số cột vừa khung của tab `i` (đổi cỡ chữ / cỡ cửa sổ thì số ký tự mỗi dòng đổi theo). Không đổi thì bỏ qua.
    pub fn set_tab_cols(&mut self, i: usize, cols: u16) {
        let rows = self.tabs.get(i).map_or(50, |t| t.rows);
        self.set_tab_size(i, cols, rows);
    }

    /// Số cột và số hàng vừa khung terminal của tab `i`: chương trình dùng cả màn hình (Claude Code ở màn hình phụ,
    /// vim…) vẽ vừa khung như ở terminal thật.
    pub fn set_tab_size(&mut self, i: usize, cols: u16, rows: u16) {
        let Some(t) = self.tabs.get_mut(i) else { return };
        let cols = cols.clamp(20, 500);
        let rows = rows.clamp(8, 300);
        if t.cols == cols && t.rows == rows {
            return;
        }
        t.cols = cols;
        t.rows = rows;
        if let Some(p) = &t.pty {
            p.resize(cols, rows);
        }
    }

    /// Lăn chuột trên terminal của tab đang mở, `count` nấc (dương = lên). true: chương trình trong terminal đang bắt
    /// chuột và đã nhận (nó tự cuộn nội dung); false: giao diện tự cuộn lịch sử như thường. `count` = 0 chỉ hỏi.
    pub fn wheel(&mut self, count: i32) -> bool {
        self.tabs[self.active].pty.as_ref().is_some_and(|p| p.wheel(count))
    }

    /// UI báo những tab đang hiện (chia màn hình); snapshot kèm màn hình của các tab đó.
    pub fn set_visible_tabs(&mut self, v: Vec<usize>) {
        if v != self.visible {
            self.visible = v;
            self.dirty = true;
        }
    }

    fn pane_view(&self, i: usize) -> PaneView {
        let (dark, dfg, dbg) = self.term_colors();
        let hex = |c: (u8, u8, u8)| ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | c.2 as u32;
        let t = &self.tabs[i];
        let skip = t.lines.len().saturating_sub(MAX_ROWS);
        let rows = t.lines[skip..]
            .iter()
            .map(|line| {
                line.iter()
                    .map(|r| {
                        let (fg, bg) = ansi::resolve(&r.style, dark, dfg, dbg);
                        RunView { text: r.text.clone(), col: r.col, cols: r.cols, fg: hex(fg), bg: bg.map(hex), bold: r.style.bold, italic: r.style.italic, underline: r.style.underline }
                    })
                    .collect()
            })
            .collect();
        let cursor = match t.cursor {
            Some((line, utf16, true)) if line >= skip && line < t.lines.len() => {
                let plain = ansi::plain(&t.lines[line]);
                let (mut taken, mut w) = (0, 0);
                for ch in plain.chars() {
                    if taken >= utf16 {
                        break;
                    }
                    taken += ch.len_utf16();
                    w += char_width(ch);
                }
                Some(CursorView { row: line - skip, col: w + utf16.saturating_sub(taken) })
            }
            _ => None,
        };
        PaneView { tab: i, rows, cursor }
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
        let plain = self.tabs[self.active].lines.get(line).map(|l| ansi::plain(l)).unwrap_or_default();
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
        if let Some((l, c, true)) = self.tabs[self.active].cursor {
            return Some((l, self.cell_col(l, c)));
        }
        let mut found = None;
        for (li, line) in self.tabs[self.active].lines.iter().enumerate() {
            for r in line {
                if r.style.inverse && r.text.chars().count() == 1 {
                    found = Some((li, r.col));
                }
            }
        }
        found.or_else(|| self.tabs[self.active].cursor.map(|(l, c, _)| (l, self.cell_col(l, c))))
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
        for r in &self.tabs[self.active].lines[row] {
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

    /// Sự kiện từ PTY của tab `i` (tab nền cũng được xử lý, trừ việc đọc to câu trả lời).
    fn on_pty(&mut self, i: usize, e: Event, now: Instant) {
        let is_active = i == self.active;
        match e {
            Event::Screen(s) => {
                let (auto, alert) = (self.cfg.auto_approve, self.cfg.alert_prompts);
                let t = &mut self.tabs[i];
                t.screen = s;
                t.last_change = now;
                // Không dời mốc nếu đã hẹn: màn hình đổi liên tục (spinner) thì vẫn kiểm tra sau 0,4s.
                if auto && t.approve_due.is_none() {
                    t.approve_due = Some(now + Duration::from_millis(400));
                }
                // Tab nền luôn được xem để đánh dấu "cần chú ý", dù có đọc to hay không.
                if alert || !is_active {
                    t.watch_due = Some(now + Duration::from_millis(1500));
                }
            }
            Event::Styled(t) => {
                self.tabs[i].lines = ansi::parse_lines(&t);
                self.dirty |= is_active || self.visible.contains(&i);
            }
            Event::Cursor { line, col, visible } => {
                self.tabs[i].cursor = Some((line, col, visible));
                self.dirty |= is_active || self.visible.contains(&i);
            }
            Event::Speak(t) => {
                self.tabs[i].last_agent_text = t.clone();
                // Tab nền không theo dõi câu trả lời để đọc to.
                if !is_active {
                    return;
                }
                if self.tabs[i].reply.is_some() {
                    let echo = fold(&self.tabs[i].reply.as_ref().unwrap().sent);
                    let new: Vec<String> = self.clean_lines(&t, false).into_iter().filter(|l| !(echo.len() > 3 && fold(l).contains(&echo))).collect();
                    let r = self.tabs[i].reply.as_mut().unwrap();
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
                let t = &mut self.tabs[i];
                t.pty = None;
                t.rx = None;
                t.reply = None;
                self.dirty = true;
                if is_active {
                    if self.phase == Phase::Working {
                        self.phase = Phase::Ready;
                    }
                    let m = self.tr("Phiên đã kết thúc.", "Session ended.");
                    self.flash(&m, true);
                }
            }
        }
    }

    fn launch(&mut self, idx: usize) {
        self.launch_with(idx, false);
    }

    /// `shell`: mở shell tương tác thường thay vì lệnh của trợ lý.
    fn launch_with(&mut self, idx: usize, shell: bool) {
        self.close_session(false);
        self.tabs[self.active].agent = idx;
        self.tabs[self.active].shell = shell;
        self.tabs[self.active].program = None;
        self.tabs[self.active].started = Instant::now();
        let (tx, rx) = channel();
        let a = self.agent().clone();
        let command = if !shell { a.command.clone() } else if cfg!(windows) { "cmd".to_string() } else { "\"$SHELL\" -i".to_string() };
        match Pty::start(&command, &self.tabs[self.active].dir, tx) {
            Some(p) => {
                p.resize(self.tabs[self.active].cols, self.tabs[self.active].rows);
                self.tabs[self.active].pty = Some(Arc::new(p));
                self.tabs[self.active].rx = Some(rx);
                self.tabs[self.active].screen.clear();
                self.tabs[self.active].lines.clear();
                self.tabs[self.active].cursor = None;
                self.tabs[self.active].typed = 0;
                self.tabs[self.active].alerted.clear();
                self.tabs[self.active].last_change = Instant::now();
                self.phase = Phase::Working;
                self.focus_tick += 1;
                if !shell {
                    let m = self.tr(&format!("Đang mở {}.", a.title), &format!("Opening {}.", a.title));
                    self.say(&m);
                }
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
        self.close_session_at(self.active, announce);
    }

    /// Dừng phiên của tab `i` (PTY dừng khi bỏ). Chỉ cập nhật trạng thái chung / đọc to khi là tab đang chọn.
    fn close_session_at(&mut self, i: usize, announce: bool) {
        let is_active = i == self.active;
        let t = &mut self.tabs[i];
        let had = t.pty.take().is_some();
        t.rx = None;
        t.reply = None;
        t.watch_due = None;
        t.approve_due = None;
        t.pending.clear();
        t.queued = None;
        t.typed = 0;
        t.attention = false;
        if had {
            t.lines.clear();
            t.screen.clear();
            t.cursor = None;
            if is_active && self.phase == Phase::Working {
                self.phase = Phase::Ready;
            }
            if is_active && announce {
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
        // Thư mục là của tab đang chọn; cfg.work_dir đi theo tab đang chọn.
        self.tabs[self.active].dir = path.clone();
        self.cfg.work_dir = path.clone();
        self.save();
        let name = dir_name(&path);
        if self.running() && self.tabs[self.active].shell {
            // Terminal thường: cd ngay trong shell đó (đang chạy chương trình khác như nano thì không gõ gì vào).
            if self.tabs[self.active].program.is_none() {
                self.send_bytes(if cfg!(windows) { &[27] } else { &[21] });
                let cmd = if cfg!(windows) { format!("cd /d \"{path}\"") } else { format!("cd '{}'", path.replace('\'', "'\\''")) };
                if let Some(p) = self.tabs[self.active].pty.clone() {
                    std::thread::spawn(move || p.send(&cmd, true));
                }
            }
        } else if self.running() {
            let idx = self.tabs[self.active].agent;
            self.launch(idx);
        }
        let m = self.tr(&format!("Đã chuyển sang thư mục {name}."), &format!("Switched to the {name} folder."));
        self.say(&m);
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        if let Some(p) = &self.tabs[self.active].pty {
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
        // Tắt hiệu ứng phím: chỉ bỏ huy hiệu phím đơn, huy hiệu rộng (lệnh) vẫn hiện, như bản macOS.
        if label.is_empty() || (!wide && !self.cfg.show_key_flash) {
            return;
        }
        self.flash_id += 1;
        self.flashes.push((self.flash_id, label.to_string(), wide, Instant::now(), self.active));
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
                let t = if !self.tabs[self.active].last_reply_all.is_empty() {
                    self.tabs[self.active].last_reply_all.join("\n")
                } else if self.running() {
                    let t = self.screen_tail(20);
                    if t.is_empty() { self.tr("Màn hình chưa có gì.", "Nothing on screen yet.") } else { t }
                } else {
                    self.tr("Chưa có câu trả lời nào.", "There's no answer yet.")
                };
                self.say(&t);
            }
            "repeat" => {
                if !self.tabs[self.active].last_agent_text.is_empty() {
                    self.stop_speaking();
                    let t = self.tabs[self.active].last_agent_text.clone();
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
                    if self.tabs[self.active].typed > 0 {
                        let n = self.tabs[self.active].typed;
                        self.raw(&vec![127u8; n]);
                        self.flash("⌫", false);
                    } else {
                        self.send_bytes(&[21]); // ⌃U: xoá cả dòng khi không rõ đã gõ bao nhiêu
                    }
                    self.tabs[self.active].typed = 0;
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
        self.tabs[self.active].confirm = Some(action);
        self.stop_speaking();
        let m = format!("{question} {}", self.tr("Nói có hoặc không.", "Say yes or no."));
        self.heard = m.clone();
        let label = self.tr("Có / Không?", "Yes / No?");
        self.flash(&label, true);
        self.say(&m);
    }

    fn resolve_confirm(&mut self, yes: bool) {
        let Some(action) = self.tabs[self.active].confirm.take() else { return };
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
                    self.tabs[self.active].pending.push((Instant::now() + Duration::from_millis(500), Pending::SendText(text)));
                }
            }
        }
    }

    /// Mở trợ lý. Đang chạy đúng trợ lý đó: đọc tình hình. Đang chạy trợ lý khác: hỏi trước khi đóng nó.
    fn request_open(&mut self, id: &str) {
        let Some(i) = self.agents.iter().position(|a| a.id == id) else { return };
        if self.running() && self.tabs[self.active].agent == i {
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
        let recent = self.tabs[self.active].last_ctrl_c.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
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
                if let Some(p) = self.tabs[self.active].pty.clone() {
                    let t = text.clone();
                    std::thread::spawn(move || p.send(&t, true));
                    self.flash(&format!("{text} ⏎"), true);
                    self.tabs[self.active].typed = 0;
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
            // Chưa có phiên: gõ lệnh bất kỳ thì mở terminal thường rồi chạy lệnh đó (mở trợ lý: gõ "open claude / kiro").
            let idx = self.tabs[self.active].agent;
            self.launch_with(idx, true);
            if self.running() {
                self.tabs[self.active].queued = Some((text.to_string(), Instant::now()));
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
            self.tabs[self.active].typed = 0;
        }
        if id == "ctrl-c" {
            self.tabs[self.active].last_ctrl_c = Some(Instant::now());
        }
        // Chọn / xác nhận trên menu của CLI: cũng đọc phản hồi. Esc / Ctrl+C: thôi chờ.
        if id == "enter" || id.starts_with("digit:") || id == "yes" || id == "no" {
            self.arm_reply("");
        }
        if id == "esc" || id == "ctrl-c" {
            self.tabs[self.active].reply = None;
        }
    }

    fn send_to_cli(&mut self, text: &str) {
        let Some(p) = self.tabs[self.active].pty.clone() else {
            let m = self.tr("Chưa có phiên nào. Hãy gõ: mở Kiro, hoặc mở Claude.", "No session yet. Type: open Kiro, or open Claude.");
            self.say(&m);
            return;
        };
        self.arm_reply(text);
        self.tabs[self.active].typed = 0;
        let t = text.to_string();
        std::thread::spawn(move || p.send(&t, true));
        self.flash("⏎", false);
        let title = self.agent().title.clone();
        let m = self.tr(&format!("Đã gửi cho {title}."), &format!("Sent to {title}."));
        self.say(&m);
    }

    // ---------- Dừng / làm theo gợi ý ----------
    fn stop(&mut self, interrupt: bool) {
        self.tabs[self.active].reply = None;
        self.stop_speaking();
        // "Dừng" lúc trợ lý đang chạy: gửi Esc để nó dừng làm việc.
        if interrupt && self.running() && self.cli_busy() {
            self.raw(&[27]);
            self.tabs[self.active].typed = 0;
            let t = self.agent().title.clone();
            let m = self.tr(&format!("Đã dừng {t}."), &format!("Stopped {t}."));
            self.say(&m);
        }
    }

    /// Gợi ý đang hiện trong ô nhập (chữ mờ sau con trỏ, nhấn Tab để nhận). None nếu không có.
    fn suggestion_text(&self) -> Option<String> {
        let (line, col) = self.cursor_position()?;
        let l = self.tabs[self.active].lines.get(line)?;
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
        self.tabs[self.active].pending.push((Instant::now() + Duration::from_millis(150), Pending::EnterAfterTab));
        let shown = if s.chars().count() > 200 { format!("{}…", s.chars().take(200).collect::<String>()) } else { s };
        let m = self.tr(&format!("Đã làm theo gợi ý của {title} {shown}"), &format!("Followed {title}'s suggestion: {shown}"));
        self.say(&m);
    }

    // ---------- Đọc kết quả ----------
    fn arm_reply(&mut self, text: &str) {
        let now = Instant::now();
        self.tabs[self.active].reply = Some(Reply { lines: vec![], sent: text.to_string(), due: now + Duration::from_millis(2500), deadline: now + Duration::from_secs(300) });
        self.phase = Phase::Working;
        self.tabs[self.active].last_change = now;
        self.dirty = true;
    }

    // Đọc hiểu màn hình: dùng chung với bản macOS (core/src/brain/screen.rs).
    fn cli_busy(&self) -> bool {
        self.cli_busy_at(self.active)
    }
    fn cli_busy_at(&self, i: usize) -> bool {
        screen::cli_busy(&self.tabs[i].screen)
    }
    fn clean_lines(&self, text: &str, keep_auto: bool) -> Vec<String> {
        screen::clean_lines(text, keep_auto, self.vi())
    }
    fn screen_tail(&self, n: usize) -> String {
        screen::screen_tail(&self.tabs[self.active].screen, n, self.vi())
    }
    fn status_tail(&self, n: usize) -> String {
        self.status_tail_at(self.active, n)
    }
    fn status_tail_at(&self, i: usize, n: usize) -> String {
        screen::status_tail(&self.tabs[i].screen, n, self.vi())
    }
    fn cli_question(&self) -> Option<String> {
        self.cli_question_at(self.active)
    }
    fn cli_question_at(&self, i: usize) -> Option<String> {
        screen::cli_question(&self.tabs[i].screen, self.vi())
    }

    fn read_reply(&mut self) {
        let Some(r) = self.tabs[self.active].reply.take() else { return };
        if self.phase == Phase::Working {
            self.phase = Phase::Ready;
        }
        self.dirty = true;
        if !self.running() || self.cfg.muted {
            return;
        }
        if !r.lines.is_empty() {
            self.tabs[self.active].last_reply_all = r.lines.clone();
        }
        let title = self.agent().title.clone();
        // Hết hạn chờ mà CLI vẫn bận: đọc tạm, khi CLI xong sẽ báo thêm.
        self.tabs[self.active].watch_finish = self.cli_busy() && self.cli_question().is_none();
        if let Some(q) = self.cli_question() {
            self.tabs[self.active].alerted = q.clone();
            self.tabs[self.active].last_agent_text = q.clone();
            let m = format!("{}\n{}", self.tr(&format!("{title} hỏi:"), &format!("{title} asks:")), q);
            self.say(&m);
            return;
        }
        let t = if r.lines.is_empty() { self.status_tail(5) } else { r.lines[r.lines.len().saturating_sub(5)..].join("\n") };
        if t.is_empty() {
            return;
        }
        self.tabs[self.active].last_agent_text = t.clone();
        let m = format!("{}\n{}", self.tr(&format!("{title} trả lời:"), &format!("{title} says:")), t);
        self.say(&m);
    }

    /// Tab nền đang chờ câu trả lời: khi CLI im và hết bận thì coi như đã xong, để `check_attention` báo.
    /// (Tab nền không đọc to câu trả lời, nhưng vẫn phải báo khi trợ lý làm xong việc vừa giao.)
    fn settle_background_reply(&mut self, i: usize, now: Instant) {
        let Some(r) = self.tabs[i].reply.as_ref().filter(|r| now >= r.due) else { return };
        if self.cli_busy_at(i) && self.cli_question_at(i).is_none() && now < r.deadline {
            self.tabs[i].reply.as_mut().unwrap().due = now + Duration::from_millis(2500);
        } else {
            let t = &mut self.tabs[i];
            t.reply = None;
            t.watch_finish = true;
            t.watch_due = Some(now);
        }
    }

    /// Màn hình tab `i` đứng yên 1,5 giây: CLI có đang hỏi / vừa xong việc không.
    /// Tab nền: đánh dấu `attention`, và nếu bật nhắc thì đọc to kèm "Tab N: ".
    fn check_attention(&mut self, i: usize) {
        let bg = i != self.active;
        if self.tabs[i].pty.is_none() || (!bg && (!self.cfg.alert_prompts || self.tabs[i].reply.is_some())) {
            return;
        }
        let q = self.cli_question_at(i);
        if q.is_none() {
            self.tabs[i].alerted.clear();
        }
        if !bg && (self.cfg.muted || self.phase == Phase::Speaking) {
            return;
        }
        // Chỉ đọc to / kêu khi bật nhắc, không tắt tiếng, và loa đang rảnh.
        let speak = self.cfg.alert_prompts && !self.cfg.muted && self.phase != Phase::Speaking;
        let title = self.agents[self.tabs[i].agent].title.clone();
        let prefix = if bg { format!("Tab {}: ", i + 1) } else { String::new() };
        if let Some(q) = q {
            if fold(&q) != fold(&self.tabs[i].alerted) {
                self.tabs[i].alerted = q.clone();
                self.tabs[i].watch_finish = false;
                self.tabs[i].last_agent_text = q.clone();
                if bg {
                    self.tabs[i].attention = true;
                    self.dirty = true;
                }
                if speak {
                    self.actions.push(HostAction::Sound { name: "ping".into() });
                    let m = format!("{prefix}{}\n{}", self.tr(&format!("{title} đang hỏi:"), &format!("{title} is asking:")), q);
                    self.say(&m);
                }
            }
            return;
        }
        if self.tabs[i].watch_finish && !self.cli_busy_at(i) {
            self.tabs[i].watch_finish = false;
            if bg {
                self.tabs[i].attention = true;
                self.dirty = true;
            }
            if speak {
                self.actions.push(HostAction::Sound { name: "done".into() });
                let t = self.status_tail_at(i, 5);
                self.tabs[i].last_agent_text = t.clone();
                let head = self.tr(&format!("{title} đã xong."), &format!("{title} is done."));
                let m = if t.is_empty() { format!("{prefix}{head}") } else { format!("{prefix}{head}\n{t}") };
                self.say(&m);
            }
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
        self.tabs[self.active].last_agent_text = t;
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
        self.tabs[self.active].dir_choices.clear();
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
                self.tabs[self.active].dir_choices = found;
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
    // Subagent chờ duyệt ("N tool approval pending"): chọn "(a) Approve all pending" (không chọn "(f)" tự duyệt về sau).
    if let Some(h) = tail.iter().rposition(|l| l.to_lowercase().contains("approval pending")) {
        let opts = &tail[h + 1..(h + 6).min(tail.len())];
        let a = opts.iter().position(|l| l.contains("(a)") && l.contains("Approve all pending"))?;
        let sel = opts.iter().position(|l| selected(l))?;
        return Some(if a == sel { ApprovalStep::Enter } else { ApprovalStep::Move(a as i32 - sel as i32) });
    }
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

/// "#RRGGBB" → (r, g, b); None nếu rỗng / sai.
fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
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
        assert!(e.tabs[e.active].reply.is_some(), "câu phải được gửi cho trợ lý");
        e.submit("đóng phiên");
        assert!(e.running() && e.tabs[e.active].confirm.is_some(), "phải hỏi trước khi đóng");
        e.submit("không");
        assert!(e.running() && e.tabs[e.active].confirm.is_none());
        e.submit("mở Kiro");
        assert!(matches!(e.tabs[e.active].confirm, Some(Confirm::Open(_))), "đang chạy Cat: hỏi trước khi mở Kiro");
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
        e.tabs[e.active].lines = ansi::parse_lines("│ > \x1b[7mw\x1b[0mrite tests      │");
        e.tabs[e.active].cursor = Some((0, 0, false));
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
        let sub = "⚠ 1 tool approval pending\n❯ (a) Approve all pending\n  (f) Approve all pending and auto-approve future subagent requests\n  (c) Configure individually (agent monitor)\n  (x) Exit (cancel subagents)\n";
        assert_eq!(approval_step(sub), Some(ApprovalStep::Enter));
        let sub2 = "⚠ 2 tools approval pending\n  (a) Approve all pending\n❯ (f) Approve all pending and auto-approve future subagent requests\n  (c) Configure individually (agent monitor)\n";
        assert_eq!(approval_step(sub2), Some(ApprovalStep::Move(-1)));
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

    #[cfg(unix)]
    fn cat_engine() -> Engine {
        let mut e = engine();
        e.cfg.custom_agents.push(Agent { id: "cat".into(), title: "Cat".into(), voice: "Open Cat".into(), command: "cat".into(), builtin: false });
        e.reload_agents();
        e
    }

    #[test]
    fn tab_create_select_close() {
        let mut e = engine();
        e.tabs[0].dir = std::env::temp_dir().to_string_lossy().into_owned();
        e.cfg.work_dir = e.tabs[0].dir.clone();
        assert_eq!((e.snapshot().tabs.len(), e.snapshot().active_tab), (1, 0));
        e.new_tab();
        e.new_tab();
        let s = e.snapshot();
        assert_eq!((s.tabs.len(), s.active_tab), (3, 2));
        // Tab mới mở ở thư mục của tab đang chọn, chưa chạy trợ lý.
        assert_eq!(e.tabs[2].dir, e.tabs[0].dir);
        assert!(s.tabs.iter().all(|t| !t.running && !t.attention && t.title == t.dir_label));
        e.select_tab(1);
        assert_eq!(e.snapshot().active_tab, 1);
        e.select_tab(9); // chỉ số sai: bỏ qua
        assert_eq!(e.snapshot().active_tab, 1);
        // Đóng tab trước tab đang chọn: tab đang chọn vẫn là cùng một tab.
        e.close_tab(0);
        assert_eq!((e.snapshot().tabs.len(), e.snapshot().active_tab), (2, 0));
        e.close_tab(1);
        assert_eq!((e.snapshot().tabs.len(), e.snapshot().active_tab), (1, 0));
        // Đóng tab cuối: còn lại một tab trống, cùng thư mục.
        let dir = e.tabs[0].dir.clone();
        e.close_tab(0);
        assert_eq!((e.snapshot().tabs.len(), e.snapshot().active_tab), (1, 0));
        assert_eq!(e.tabs[0].dir, dir);
    }

    #[test]
    fn tab_move_keeps_active_tab() {
        let mut e = engine();
        e.tabs[0].dir = "/a".into();
        e.new_tab();
        e.new_tab();
        e.new_tab();
        for (i, d) in ["/b", "/c", "/d"].iter().enumerate() {
            e.tabs[i + 1].dir = (*d).into();
        }
        let dirs = |e: &Engine| e.tabs.iter().map(|t| t.dir.clone()).collect::<Vec<_>>().join("");
        assert_eq!((dirs(&e), e.active), ("/a/b/c/d".to_string(), 3));
        // Kéo tab đang chọn (d) về đầu: vẫn là d.
        e.move_tab(3, 0);
        assert_eq!((dirs(&e), e.active), ("/d/a/b/c".to_string(), 0));
        // Kéo tab khác qua tab đang chọn: tab đang chọn vẫn là d, chỉ đổi chỉ số.
        e.move_tab(2, 0);
        assert_eq!((dirs(&e), e.active), ("/b/d/a/c".to_string(), 1));
        e.move_tab(0, 3);
        assert_eq!((dirs(&e), e.active), ("/d/a/c/b".to_string(), 0));
        // Chỉ số sai hoặc không đổi chỗ: bỏ qua.
        e.move_tab(0, 9);
        e.move_tab(9, 0);
        e.move_tab(1, 1);
        assert_eq!((dirs(&e), e.active), ("/d/a/c/b".to_string(), 0));
    }

    #[test]
    fn restore_session_rebuilds_tabs_and_layout() {
        use crate::session::LayoutNode;
        let mut e = engine();
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let leaf = |i| Box::new(LayoutNode::Leaf { leaf: i });
        e.restore_session(Session {
            tabs: vec![
                SavedTab { dir: tmp.clone(), agent: "claude".into() },
                SavedTab { dir: "/khong/con/thu/muc/nay".into(), agent: "da-xoa".into() },
                SavedTab { dir: tmp.clone(), agent: "kiro".into() },
            ],
            active: 2,
            layout: SavedLayout { tree: Some(LayoutNode::Split { h: true, ratio: 0.3, a: leaf(0), b: leaf(2) }), groups: vec![vec![0, 1], vec![2]] },
        });
        assert_eq!((e.tabs.len(), e.active), (3, 2));
        assert_eq!(e.agents[e.tabs[0].agent].id, "claude");
        assert_eq!(e.tabs[0].dir, tmp);
        // Thư mục không còn: về thư mục nhà; trợ lý đã xoá: trợ lý mặc định.
        assert_ne!(e.tabs[1].dir, "/khong/con/thu/muc/nay");
        assert_eq!(e.agents[e.tabs[1].agent].id, e.cfg.default_agent);
        assert_eq!(e.cfg.work_dir, tmp);
        assert_eq!(e.saved_layout().tree.map(|t| t.leaves()), Some(vec![0, 2]));
        // Bố cục trỏ tới tab không có: bỏ chia.
        e.restore_session(Session { tabs: vec![SavedTab { dir: tmp, agent: "kiro".into() }], active: 5, layout: e.saved_layout() });
        assert_eq!((e.tabs.len(), e.active, e.saved_layout()), (1, 0, SavedLayout::default()));
    }

    #[test]
    fn tab_directory_follows_active_tab() {
        let mut e = engine();
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let first = e.cfg.work_dir.clone();
        e.new_tab();
        e.set_work_dir(&tmp);
        assert_eq!(e.cfg.work_dir, tmp);
        assert_eq!(e.tabs[0].dir, first, "tab cũ giữ thư mục của nó");
        e.select_tab(0);
        assert_eq!(e.cfg.work_dir, first);
        e.select_tab(1);
        assert_eq!(e.cfg.work_dir, tmp);
    }

    #[test]
    #[cfg(unix)]
    fn tab_state_is_isolated() {
        let mut e = cat_engine();
        e.open_agent("cat");
        e.tabs[0].screen = "tab một".into();
        e.tabs[0].lines = ansi::parse_lines("tab một");
        e.new_tab();
        let s = e.snapshot();
        assert!(s.rows.is_empty() && !s.session_running, "tab mới trống");
        assert_eq!(s.tabs.iter().map(|t| t.running).collect::<Vec<_>>(), vec![true, false]);
        assert_eq!(s.tabs[0].title, format!("Cat • {}", s.tabs[0].dir_label));
        assert!(!e.key_text("x", false, false), "tab mới chưa có phiên: không nhận phím");
        e.select_tab(0);
        let s = e.snapshot();
        assert!(s.session_running);
        assert_eq!(s.rows[0][0].text, "tab một");
        e.close_tab(0);
        assert!(!e.snapshot().session_running);
        assert!(e.tabs[0].screen.is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn auto_approve_runs_for_background_tab() {
        let mut e = cat_engine();
        e.open_agent("cat");
        e.new_tab(); // tab 0 thành tab nền
        assert_eq!(e.active, 1);
        e.set_auto_approve(true);
        assert!(e.tabs.iter().all(|t| t.approve_due.is_some()), "tự duyệt áp dụng cho mọi tab");
        e.tabs[0].screen = "Read File requires approval\n\n❯ Allow once\n  Deny once\n  Create allow rule\n".into();
        e.tick();
        assert!(e.tabs[0].approve_move.is_some(), "tab nền phải được chọn Create allow rule");
        assert!(e.tabs[0].reply.is_none(), "tab nền không theo dõi câu trả lời");
        assert!(e.tabs[1].approve_move.is_none());
        e.set_auto_approve(false);
        assert!(e.tabs.iter().all(|t| t.approve_due.is_none()));
    }

    #[test]
    #[cfg(unix)]
    fn background_tab_question_marks_attention() {
        let mut e = cat_engine();
        e.cfg.alert_prompts = true;
        e.cfg.muted = false;
        e.open_agent("cat");
        e.new_tab();
        e.speech_ended(); // lời "Đang mở Cat" đã đọc xong
        e.take_actions();
        e.tabs[0].screen = "Run this command?\n(y/n)".into();
        e.tabs[0].watch_due = Some(Instant::now());
        e.tick();
        assert!(e.snapshot().tabs[0].attention);
        assert!(!e.snapshot().tabs[1].attention);
        let spoken = e.take_actions().into_iter().find_map(|a| match a {
            HostAction::Speak { text, .. } => Some(text),
            _ => None,
        });
        assert!(spoken.is_some_and(|t| t.starts_with("Tab 1: ")));
        // Chọn tab thì xoá cờ chú ý.
        e.select_tab(0);
        assert!(!e.snapshot().tabs[0].attention);
    }
}

