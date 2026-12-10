//! Phím gửi vào terminal và cách nói tên phím (cổng từ Brain.swift).

use std::collections::HashMap;
use std::sync::OnceLock;

/// Từ đứng trước tên phím: "nhấn / bấm / ấn / phím / gõ" và các cách nghe lệch của "gõ".
pub const KEY_PREFIXES: &[&str] = &["nhan", "bam", "an", "press", "hit", "phim", "key", "go", "goi", "gop", "goc", "nhap", "type"];

/// Những cách bộ nhận dạng chép chữ "enter".
pub const ENTER_SOUNDS: &[&str] = &[
    "enter", "en to", "in to", "an to", "en tor", "en ter", "in ter", "inter", "entor", "ento", "into", "enta", "en ta", "anh to", "ent",
];

pub const UP: &[u8] = &[27, 91, 65];
pub const DOWN: &[u8] = &[27, 91, 66];
pub const RIGHT: &[u8] = &[27, 91, 67];
pub const LEFT: &[u8] = &[27, 91, 68];

/// Mã phím theo id lệnh.
pub fn key_bytes(id: &str) -> Option<Vec<u8>> {
    let b: &[u8] = match id {
        "up" => UP,
        "down" => DOWN,
        "left" => LEFT,
        "right" => RIGHT,
        "tab" => &[9],
        "shift-tab" => &[27, 91, 90],
        "esc" => &[27],
        "enter" => &[13],
        "space" => &[32],
        "backspace" => &[127],
        "ctrl-c" => &[3],
        "ctrl-d" => &[4],
        "yes" => &[121],
        "no" => &[110],
        "page-up" => &[27, 91, 53, 126],
        "page-down" => &[27, 91, 54, 126],
        "home" => &[27, 91, 72],
        "end" => &[27, 91, 70],
        _ => {
            let d: u8 = id.strip_prefix("digit:")?.parse().ok()?;
            return (1..=9).contains(&d).then(|| vec![48 + d]);
        }
    };
    Some(b.to_vec())
}

/// Nhãn ngắn hiện giữa màn hình khi gửi phím cơ bản.
pub fn key_label(b: &[u8]) -> Option<&'static str> {
    Some(match b {
        [13] => "⏎",
        [27] => "esc",
        [9] => "⇥",
        [127] | [27, 91, 51, 126] => "⌫",
        [3] => "⌃C",
        [27, 91, 65] => "↑",
        [27, 91, 66] => "↓",
        [27, 91, 68] => "←",
        [27, 91, 67] => "→",
        _ => return None,
    })
}

/// Cách nói (đã `fold`) -> id phím.
pub fn key_phrases() -> &'static HashMap<String, String> {
    static M: OnceLock<HashMap<String, String>> = OnceLock::new();
    M.get_or_init(|| {
        let mut m = HashMap::new();
        let mut add = |id: &str, list: &[&str]| {
            for w in list {
                m.insert((*w).to_string(), id.to_string());
            }
        };
        add("up", &["up", "len", "mui ten len", "arrow up", "di len"]);
        add("down", &["down", "xuong", "mui ten xuong", "arrow down", "di xuong"]);
        add("left", &["left", "trai", "sang trai", "qua trai", "arrow left"]);
        add("right", &["right", "phai", "sang phai", "qua phai", "arrow right"]);
        add("enter", &["enter", "ok", "okay", "return", "xac nhan", "dong y", "chon", "select"]);
        add("enter", ENTER_SOUNDS);
        add("esc", &["escape", "esc", "huy", "thoat", "cancel"]);
        add("tab", &["tab"]);
        add("shift-tab", &["shift tab", "sip tab"]);
        add("space", &["space", "dau cach", "khoang trang", "cach"]);
        add("backspace", &["backspace", "back space", "xoa", "xoa lui", "delete"]);
        add("ctrl-c", &["ctrl c", "control c", "control see", "ngat", "ngat lenh", "interrupt"]);
        add("ctrl-d", &["ctrl d", "control d"]);
        add("yes", &["yes", "co", "y"]);
        add("no", &["no", "khong", "n"]);
        add("page-up", &["page up", "len trang"]);
        add("page-down", &["page down", "xuong trang"]);
        add("home", &["home", "dau dong"]);
        add("end", &["end", "cuoi dong"]);
        let vi = ["mot", "hai", "ba", "bon", "nam", "sau", "bay", "tam", "chin"];
        let en = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
        for d in 1..=9usize {
            for w in [d.to_string(), vi[d - 1].to_string(), en[d - 1].to_string()] {
                let id = format!("digit:{d}");
                m.insert(w.clone(), id.clone());
                m.insert(format!("so {w}"), id.clone());
                m.insert(format!("number {w}"), id);
            }
        }
        m
    })
}

fn strip_prefixes(w: &mut Vec<String>) -> bool {
    let mut had = false;
    while w.first().is_some_and(|f| KEY_PREFIXES.contains(&f.as_str())) {
        w.remove(0);
        had = true;
    }
    had
}

/// "[nhấn|press] <phím> [N lần]" -> (id, số lần).
pub fn key_command(words: &[String]) -> Option<(String, usize)> {
    let mut w: Vec<String> = words.to_vec();
    if w.is_empty() || w.len() > 6 {
        return None;
    }
    let had_prefix = strip_prefixes(&mut w);
    let mut times = 1;
    if w.len() >= 2 && ["lan", "times", "time"].contains(&w[w.len() - 1].as_str()) {
        let num = &w[w.len() - 2];
        if let Some(n) = key_phrases().get(num).and_then(|id| id.strip_prefix("digit:")).and_then(|d| d.parse().ok()) {
            times = n;
            w.truncate(w.len() - 2);
        }
    }
    // Không có "nhấn/press" thì chỉ nhận câu ngắn (≤ 3 từ) để khỏi nuốt câu hỏi gửi cho trợ lý.
    if w.is_empty() || !(had_prefix || w.len() <= 3) {
        return None;
    }
    let id = key_phrases().get(&w.join(" "))?.clone();
    // Enter dễ bị nghe lộn ("ok", "anh tơ"…): phải có "gõ / nhấn" phía trước.
    if id == "enter" && !had_prefix {
        return None;
    }
    Some((id, times.min(9)))
}

/// Chuỗi ≥ 2 phím liên tiếp ("xuống xuống enter"), khớp cụm dài nhất trước. None nếu có từ không phải phím.
pub fn key_sequence(words: &[String]) -> Option<Vec<String>> {
    let mut w: Vec<String> = words.to_vec();
    let had_prefix = strip_prefixes(&mut w);
    if w.len() < 2 || w.len() > 8 {
        return None;
    }
    let mut ids = Vec::new();
    let mut i = 0;
    while i < w.len() {
        let mut hit = None;
        for k in (1..=3.min(w.len() - i)).rev() {
            if let Some(id) = key_phrases().get(&w[i..i + k].join(" ")) {
                hit = Some((id.clone(), k));
                break;
            }
        }
        let (id, k) = hit?;
        ids.push(id);
        i += k;
    }
    (ids.len() >= 2 && (had_prefix || !ids.iter().any(|i| i == "enter"))).then_some(ids)
}

/// "gõ <chữ>" / "type <text>" / "nhập <chữ>" -> chữ cần gõ (so trên chữ còn dấu: "gõ" khác "go").
pub fn type_text(text: &str) -> Option<String> {
    let mut it = text.split_whitespace();
    let head = it.next()?.to_lowercase();
    let head = head.trim_matches(|c: char| c.is_ascii_punctuation());
    if !["type", "gõ", "nhập"].contains(&head) {
        return None;
    }
    let rest: Vec<&str> = it.collect();
    Some(rest.join(" ").trim_end_matches(['.', '。']).trim().to_string())
}
