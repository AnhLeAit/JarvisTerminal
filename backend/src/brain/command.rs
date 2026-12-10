//! Hiểu một câu thành lệnh (cổng từ `Brain.handleCommand`). Chỉ phân tích chữ, không I/O, nên kiểm thử được.
//! Phần thực thi nằm ở `engine.rs`.

use super::keys::*;
use super::text::{fold, fold_words, sounds_like};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub title: String,
    /// Cụm nói, vd "Open Claude".
    pub voice: String,
    /// Lệnh chạy trong terminal, vd "claude".
    pub command: String,
    #[serde(default)]
    pub builtin: bool,
}

impl Agent {
    pub fn builtin() -> Vec<Agent> {
        vec![
            Agent { id: "kiro".into(), title: "Kiro".into(), voice: "Open Kiro".into(), command: "kiro-cli".into(), builtin: true },
            Agent { id: "claude".into(), title: "Claude".into(), voice: "Open Claude".into(), command: "claude".into(), builtin: true },
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Một phím, lặp n lần.
    Key(String, usize),
    KeySeq(Vec<String>),
    /// Gõ chữ; `enter` = nhấn Enter sau đó.
    Type { text: String, enter: bool },
    Open(String),
    /// Dừng đọc; `interrupt` = nếu agent đang chạy thì gửi thêm Esc.
    Stop { interrupt: bool },
    /// Tab rồi Enter để làm theo gợi ý của agent.
    DoIt,
    Status,
    ReadAll,
    Repeat,
    Faster,
    Slower,
    Mute,
    Unmute,
    Louder,
    Quieter,
    Lang(&'static str),
    Close,
    ClearLine,
    Hide,
    Front,
    Fullscreen,
    Unfullscreen,
    MoveTo(String),
    /// Chỉ nghe được "enter" mà không có "gõ / nhấn": có thể nghe lộn, bỏ qua.
    IgnoredEnter,
    /// Không phải lệnh: chuyển nguyên văn cho agent.
    Send(String),
    Empty,
}

pub struct Ctx<'a> {
    pub agents: &'a [Agent],
    pub has_session: bool,
    /// id lệnh -> các cụm người dùng đã dạy.
    pub personal: &'a HashMap<String, Vec<String>>,
}

pub const DONE: &[&str] = &["ok roi", "okay roi", "oke roi", "duoc roi"];
pub const MUTE: &[&str] = &["mute", "tat tieng", "tat am thanh", "tat loa", "tat giong"];
pub const UNMUTE: &[&str] = &["unmute", "un mute", "bat tieng", "bat am thanh", "bat loa", "mo tieng", "mo loa", "mo am thanh", "bat giong"];
pub const LOUDER: &[&str] = &["noi to", "doc to", "to len", "to hon", "to nua", "lon hon", "tang am", "tang tieng", "tang volume", "louder", "volume up", "speak up", "turn up", "turn it up", "increase volume"];
pub const QUIETER: &[&str] = &["noi nho", "doc nho", "nho lai", "nho hon", "nho di", "be hon", "giam am", "giam tieng", "giam volume", "quieter", "softer", "volume down", "turn down", "turn it down", "decrease volume", "lower volume"];
pub const DO_IT: &[&str] = &["lam di", "cu lam di", "lam theo goi y", "lam theo di", "lam nhu goi y", "do it", "go for it", "go ahead", "follow the suggestion", "take the suggestion"];

fn any(n: &str, list: &[&str]) -> bool {
    list.iter().any(|p| n.contains(p))
}

/// Khớp nguyên từ ("làm đi" không khớp trong "làm điều này").
fn any_word(n: &str, list: &[&str]) -> bool {
    let padded = format!(" {n} ");
    list.iter().any(|p| padded.contains(&format!(" {p} ")))
}

/// Cụm người dùng đã dạy, ưu tiên cụm dài nhất.
pub fn personal_match(n: &str, personal: &HashMap<String, Vec<String>>) -> Option<String> {
    let mut best: Option<(&String, usize)> = None;
    for (id, list) in personal {
        for p in list {
            let f = fold(p);
            if f.is_empty() {
                continue;
            }
            let hit = n == f || (f.split(' ').count() >= 2 && format!(" {n} ").contains(&format!(" {f} ")));
            if hit && f.len() > best.map_or(0, |b| b.1) {
                best = Some((id, f.len()));
            }
        }
    }
    best.map(|b| b.0.clone())
}

/// id lệnh (từ cụm đã dạy) -> lệnh.
pub fn from_id(id: &str) -> Option<Command> {
    if let Some(a) = id.strip_prefix("open:") {
        return Some(Command::Open(a.to_string()));
    }
    if key_bytes(id).is_some() {
        return Some(Command::Key(id.to_string(), 1));
    }
    Some(match id {
        "stop" => Command::Stop { interrupt: true },
        "do-it" => Command::DoIt,
        "status" => Command::Status,
        "read-all" => Command::ReadAll,
        "repeat" => Command::Repeat,
        "faster" => Command::Faster,
        "slower" => Command::Slower,
        "mute" => Command::Mute,
        "unmute" => Command::Unmute,
        "louder" => Command::Louder,
        "quieter" => Command::Quieter,
        "lang:vi" => Command::Lang("vi"),
        "lang:en" => Command::Lang("en"),
        "close" => Command::Close,
        "clear-line" => Command::ClearLine,
        "hide" => Command::Hide,
        "front" => Command::Front,
        "fullscreen" => Command::Fullscreen,
        "unfullscreen" => Command::Unfullscreen,
        _ => return None,
    })
}

/// "move to X", "chuyển đến (thư mục) X", "cd X" -> "x".
pub fn move_target(words: &[String]) -> Option<String> {
    const PREFIXES: &[&[&str]] = &[
        &["move", "to"], &["go", "to"], &["change", "to"], &["switch", "to"], &["cd"],
        &["chuyen", "den"], &["chuyen", "toi"], &["chuyen", "sang"], &["chuyen", "vao"],
        &["di", "den"], &["di", "toi"], &["vao", "thu", "muc"], &["mo", "thu", "muc"],
    ];
    let p = PREFIXES.iter().find(|p| words.len() >= p.len() && words.iter().zip(p.iter()).all(|(a, b)| a == b))?;
    let filler = ["thu", "muc", "folder", "directory", "ten", "la", "the", "named", "called"];
    let rest: Vec<&str> = words[p.len()..].iter().map(|s| s.as_str()).skip_while(|w| filler.contains(w)).collect();
    let name = rest.join(" ");
    (!name.is_empty() && !["tieng viet", "tieng anh", "vietnamese", "english"].contains(&name.as_str())).then_some(name)
}

pub fn open_target<'a>(n: &str, ctx: &Ctx<'a>) -> Option<&'a Agent> {
    let words: Vec<&str> = n.split(' ').collect();
    if words.len() > 5 {
        return None;
    }
    // 1) Cụm nói của từng trợ lý (ưu tiên cụm dài).
    let mut by_voice: Vec<&Agent> = ctx.agents.iter().collect();
    by_voice.sort_by_key(|a| std::cmp::Reverse(a.voice.chars().count()));
    for a in &by_voice {
        let v = fold(&a.voice);
        if !v.is_empty() && n.contains(&v) {
            return Some(a);
        }
    }
    // 2) Tên trợ lý + động từ mở (hoặc khi chưa có phiên nào).
    let verbs = ["open", "start", "launch", "run", "mo", "chay", "khoi dong", "bat"];
    if !(verbs.iter().any(|v| n.starts_with(&format!("{v} "))) || !ctx.has_session) {
        return None;
    }
    let mut by_title: Vec<&Agent> = ctx.agents.iter().collect();
    by_title.sort_by_key(|a| std::cmp::Reverse(a.title.chars().count()));
    for a in &by_title {
        let t = fold(&a.title);
        if !t.is_empty() && n.contains(&t) {
            return Some(a);
        }
    }
    // 3) Nghe lệch: "kilo" -> Kiro. Cùng chữ cái đầu để "open folder" không thành Claude.
    for a in &by_title {
        let t = fold(&a.title).replace(' ', "");
        if t.chars().count() < 4 {
            continue;
        }
        if words.iter().filter(|w| !verbs.contains(w)).any(|w| w.chars().next() == t.chars().next() && sounds_like(w, &t, Some(3))) {
            return Some(a);
        }
    }
    None
}

/// "1", "một", "thứ hai"… -> 1..=5 (chọn thư mục).
pub fn choice_number(words: &[String]) -> Option<usize> {
    const MAP: &[(&str, usize)] = &[
        ("1", 1), ("mot", 1), ("nhat", 1), ("one", 1), ("first", 1),
        ("2", 2), ("hai", 2), ("nhi", 2), ("two", 2), ("second", 2),
        ("3", 3), ("ba", 3), ("three", 3), ("third", 3),
        ("4", 4), ("bon", 4), ("tu", 4), ("four", 4), ("fourth", 4),
        ("5", 5), ("nam", 5), ("five", 5), ("fifth", 5),
    ];
    words.iter().find_map(|w| MAP.iter().find(|(k, _)| k == w).map(|(_, v)| *v))
}

pub fn parse(raw: &str, ctx: &Ctx) -> Command {
    let text = raw.trim();
    if text.is_empty() {
        return Command::Empty;
    }
    let n = fold(text);
    let words: Vec<String> = n.split(' ').filter(|s| !s.is_empty()).map(String::from).collect();
    let short = words.len() <= 5;

    // "gõ …" / "type …": gõ chữ, không nhấn Enter. "gõ enter", "gõ xuống enter"… vẫn là phím.
    if let Some(t) = type_text(text) {
        let tw = fold_words(&t);
        let wordy = ["ok", "okay", "chon", "select", "dong", "xac", "return"];
        if ctx.has_session && !tw.is_empty() && !tw.iter().any(|w| wordy.contains(&w.as_str())) {
            let mut pre = vec!["nhan".to_string()];
            pre.extend(tw.iter().cloned());
            if let Some((id, times)) = key_command(&pre) {
                return Command::Key(id, times);
            }
            if let Some(ids) = key_sequence(&pre) {
                return Command::KeySeq(ids);
            }
        }
        // "gõ abc enter": gõ "abc" rồi nhấn Enter.
        let parts: Vec<&str> = t.split_whitespace().collect();
        for k in [2usize, 1] {
            if parts.len() > k {
                let tail = fold(&parts[parts.len() - k..].join(" "));
                if ["enter", "en to", "in to", "an to", "en ter", "in ter", "inter", "entor", "ento"].contains(&tail.as_str()) {
                    return Command::Type { text: parts[..parts.len() - k].join(" "), enter: true };
                }
            }
        }
        return Command::Type { text: t, enter: false };
    }

    if words.len() <= 10 && any(&n, &["dau roi mau ra", "mau ra day", "ra day mau", "ra day di", "jarvis dau roi", "where are you", "get over here", "come out here"]) {
        return Command::Front;
    }

    // Hỏi trạng thái: kể cả khi câu có tên trợ lý, không bao giờ hiểu thành lệnh mở.
    let asks_status = words.len() <= 10
        && any(&n, &["ket qua", "trang thai", "tinh hinh", "tinh trang", "dong cuoi", "doc status", "last lines", "the nao roi", "sao roi", "ra sao roi", "xong chua", "toi dau roi",
            "result", "how is it going", "how s it going", "how did it go", "what s the status", "status"]);

    if let Some(id) = personal_match(&n, ctx.personal) {
        if !(asks_status && id.starts_with("open:")) {
            if let Some(c) = from_id(&id) {
                return c;
            }
        }
    }

    if let Some(name) = move_target(&words) {
        return Command::MoveTo(name);
    }

    if short {
        // Thứ tự quan trọng: "nhanh lên" có chữ "lên", "unmute" chứa "mute".
        if any(&n, &["doc nhanh", "noi nhanh", "nhanh len", "tang toc", "faster", "speed up", "speak faster", "read faster"]) { return Command::Faster; }
        if any(&n, &["doc cham", "noi cham", "cham lai", "giam toc", "slower", "slow down", "speak slower", "read slower"]) { return Command::Slower; }
        if any(&n, UNMUTE) { return Command::Unmute; }
        if any(&n, MUTE) { return Command::Mute; }
        if any(&n, LOUDER) { return Command::Louder; }
        if any(&n, QUIETER) { return Command::Quieter; }
        if any(&n, &["doc het", "doc toan bo", "doc day du", "doc tat ca", "doc ca cau", "read all", "read everything", "read the whole", "read it all", "full answer"]) { return Command::ReadAll; }
        if any_word(&n, DO_IT) { return Command::DoIt; }
        if any(&n, DONE) { return Command::Stop { interrupt: false }; }
        if any(&n, &["stop", "dung", "im lang", "be quiet", "silence", "shut up"]) { return Command::Stop { interrupt: true }; }
        if any(&n, &["tieng viet", "vietnamese"]) { return Command::Lang("vi"); }
        if any(&n, &["tieng anh", "english"]) { return Command::Lang("en"); }
        if any(&n, &["doc lai", "nhac lai", "repeat", "read again", "say again"]) { return Command::Repeat; }
    }
    if asks_status {
        return Command::Status;
    }
    if short {
        if any(&n, &["dong phien", "close session", "end session"]) { return Command::Close; }
        if any(&n, &["xoa di", "xoa het", "xoa sach", "xoa dong", "xoa tat ca", "clear line", "delete all", "erase all", "erase it", "delete it"]) { return Command::ClearLine; }
        if any(&n, &["an di", "tron di", "an minh", "bien di", "hide", "go away", "minimize", "get out of sight"]) { return Command::Hide; }
        if any(&n, &["thoat toan man hinh", "thoat full", "exit full screen", "exit fullscreen", "thu nho lai", "restore window"]) { return Command::Unfullscreen; }
        if any(&n, &["phong to", "phong lon", "toan man hinh", "full screen", "fullscreen", "maximize", "zoom in"]) { return Command::Fullscreen; }
        if any(&n, &["on top", "ontop", "noi len", "bring to front", "hien len", "where r you", "dau roi", "nghe nay", "lai day", "come here", "listen up"]) { return Command::Front; }
    }
    if ctx.has_session && (1..=3).contains(&words.len()) && (ENTER_SOUNDS.contains(&n.as_str()) || words.iter().all(|w| ENTER_SOUNDS.contains(&w.as_str()))) {
        return Command::IgnoredEnter;
    }
    if ctx.has_session {
        if let Some((id, times)) = key_command(&words) {
            return Command::Key(id, times);
        }
        if let Some(ids) = key_sequence(&words) {
            return Command::KeySeq(ids);
        }
    }
    if let Some(a) = open_target(&n, ctx) {
        return Command::Open(a.id.clone());
    }
    Command::Send(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str, session: bool) -> Command {
        let agents = Agent::builtin();
        let personal = HashMap::new();
        parse(s, &Ctx { agents: &agents, has_session: session, personal: &personal })
    }

    #[test]
    fn stop_and_do_it() {
        assert_eq!(run("Dừng", true), Command::Stop { interrupt: true });
        assert_eq!(run("stop", true), Command::Stop { interrupt: true });
        assert_eq!(run("OK rồi", true), Command::Stop { interrupt: false });
        assert_eq!(run("Làm đi", true), Command::DoIt);
        assert_eq!(run("do it", true), Command::DoIt);
        assert_ne!(run("làm điều này cho tôi", true), Command::DoIt);
    }

    #[test]
    fn keys() {
        assert_eq!(run("nhấn enter", true), Command::Key("enter".into(), 1));
        assert_eq!(run("xuống 3 lần", true), Command::Key("down".into(), 3));
        assert_eq!(run("en to", true), Command::IgnoredEnter);
        assert_eq!(run("xuống xuống", true), Command::KeySeq(vec!["down".into(), "down".into()]));
    }

    #[test]
    fn open_and_send() {
        assert_eq!(run("mở Kiro", false), Command::Open("kiro".into()));
        assert_eq!(run("open claude", true), Command::Open("claude".into()));
        assert_eq!(run("open cloud", true), Command::Open("claude".into()));
        assert_eq!(run("open folder", true), Command::Send("open folder".into()));
        assert_eq!(run("viết hàm sắp xếp một mảng số nguyên", true), Command::Send("viết hàm sắp xếp một mảng số nguyên".into()));
        assert_eq!(run("Kiro sao rồi", true), Command::Status);
    }

    #[test]
    fn typing_and_folders() {
        assert_eq!(run("gõ hello world", true), Command::Type { text: "hello world".into(), enter: false });
        assert_eq!(run("gõ hello enter", true), Command::Type { text: "hello".into(), enter: true });
        assert_eq!(run("gõ enter", true), Command::Key("enter".into(), 1));
        assert_eq!(run("move to documents", true), Command::MoveTo("documents".into()));
        assert_eq!(run("chuyển đến thư mục dự án", true), Command::MoveTo("du an".into()));
    }

    #[test]
    fn personal_phrases_win() {
        let agents = Agent::builtin();
        let mut personal = HashMap::new();
        personal.insert("do-it".to_string(), vec!["triển luôn".to_string()]);
        let c = parse("triển luôn", &Ctx { agents: &agents, has_session: true, personal: &personal });
        assert_eq!(c, Command::DoIt);
    }
}
