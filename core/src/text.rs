//! Biến các dòng của màn hình terminal thành văn bản có thể đọc thành tiếng.

/// Ký tự dùng để vẽ khung / spinner trong TUI.
fn is_decor(c: char) -> bool {
    matches!(c,
        '\u{2500}'..='\u{257F}' | // box drawing
        '\u{2580}'..='\u{259F}' | // block elements
        '\u{2800}'..='\u{28FF}' | // braille spinner
        '●' | '⏺' | '•' | '·' | '✻' | '✽' | '✶' | '✢' | '✳' | '∙' | '⎿' | '*' | '◆' | '◇' | '▪' | '▸' | '▶' | '>' | '|' | '❯'
    )
}

const NOISE: &[&str] = &[
    "esc to interrupt",
    "esc to cancel",
    "ctrl+c",
    "ctrl-c",
    "ctrl+o",
    "shift+tab",
    "? for shortcuts",
    "press enter",
    "bypass permissions",
    "auto-accept",
    "tokens",
    "/help",
    "thinking",
    "ctrl+",
    "(thought for",
];

/// Làm sạch một dòng. Trả về `None` nếu dòng không đáng đọc.
pub fn clean_line(raw: &str) -> Option<String> {
    let line = raw.trim();
    if line.is_empty() {
        return None;
    }
    // Dòng chỉ gồm ký tự trang trí.
    if !line.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    let lower = line.to_lowercase();
    if NOISE.iter().any(|n| lower.contains(n)) {
        return None;
    }
    // Bỏ trang trí ở hai đầu.
    let trimmed = line
        .trim_matches(|c: char| is_decor(c) || c.is_whitespace());
    // Ô nhập của TUI: "│ > nội dung ..." hay "> nội dung".
    let first = line.trim_start_matches(|c: char| c == '│' || c == '|' || c.is_whitespace());
    if first.starts_with('>') || first.starts_with("!>") {
        return None;
    }
    let mut out = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        match c {
            '`' | '*' | '_' | '#' | '│' => {}
            c if ('\u{2500}'..='\u{259F}').contains(&c) => {}
            c => out.push(c),
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return None;
    }
    Some(out)
}

/// Chuẩn hoá để so sánh trùng lặp.
pub fn key(s: &str) -> String {
    s.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_decor_and_prompt() {
        assert_eq!(clean_line("╭──────╮"), None);
        assert_eq!(clean_line("│ > hello │"), None);
        assert_eq!(clean_line("✻ Thinking… (esc to interrupt)"), None);
    }

    #[test]
    fn keeps_answer() {
        assert_eq!(clean_line("● Xin chào, tôi có thể giúp gì?").as_deref(), Some("Xin chào, tôi có thể giúp gì?"));
        assert_eq!(clean_line("❯ No, exit").as_deref(), Some("No, exit"));
        assert_eq!(clean_line("  Use `cargo build` to compile").as_deref(), Some("Use cargo build to compile"));
    }
}
