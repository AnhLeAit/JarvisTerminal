//! Chuẩn hoá chữ để so khớp lệnh, và nhận wake word "Jarvis". Dùng chung cho mọi bản.

use unicode_normalization::UnicodeNormalization;

/// Thường, bỏ dấu, ký tự không phải chữ/số thành dấu cách, gộp khoảng trắng: "Đóng PHIÊN!" → "dong phien".
pub fn fold(s: &str) -> String {
    let lowered = s.to_lowercase().replace('đ', "d");
    let stripped: String = lowered
        .nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn fold_words(s: &str) -> Vec<String> {
    fold(s).split(' ').filter(|x| !x.is_empty()).map(String::from).collect()
}

/// Bỏ dấu thanh (huyền, sắc, hỏi, ngã, nặng) nhưng giữ chữ cái riêng của tiếng Việt (ă â ê ô ơ ư đ):
/// "dừng" → "dưng", "dùng" → "dung", "đúng" → "đung"; "xoá" / "xóa" (hai cách đặt dấu) cùng thành "xoa".
pub fn toneless(s: &str) -> String {
    const TONES: [char; 5] = ['\u{300}', '\u{301}', '\u{303}', '\u{309}', '\u{323}'];
    let t: String = s.to_lowercase().nfd().filter(|c| !TONES.contains(c)).nfc().collect();
    let spaced: String = t.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Hai từ nghe giống nhau: độ dài chênh ≤ 2 và dãy con chung dài nhất đủ dài
/// (mặc định thiếu tối đa 2 ký tự so với từ khoá, không dưới 3). Vd "kilo" ~ "kiro", "cloud" ~ "claude".
pub fn sounds_like(word: &str, key: &str, min_common: Option<usize>) -> bool {
    let a: Vec<char> = word.chars().collect();
    let b: Vec<char> = key.chars().collect();
    if a.len() < 3 || b.len() < 3 || a.len().abs_diff(b.len()) > 2 {
        return false;
    }
    if a == b {
        return true;
    }
    let need = 3.max(min_common.unwrap_or(b.len().saturating_sub(2)));
    let mut prev = vec![0usize; b.len() + 1];
    for x in &a {
        let mut cur = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            cur[j + 1] = if x == y { prev[j] + 1 } else { prev[j + 1].max(cur[j]) };
        }
        prev = cur;
    }
    prev[b.len()] >= need
}

/// Các cách bộ nhận dạng thường nghe "Jarvis" / "Javis" (kể cả giọng Việt).
const WAKE_PHRASES: &[&[&str]] = &[
    &["jarvis"], &["javis"], &["jarvi"], &["jervis"], &["jarvus"], &["javi"],
    &["java", "vis"], &["gia", "vit"], &["ja", "vit"], &["da", "vit"],
    &["gia", "vis"], &["giavis"], &["gavit"], &["gar", "vis"], &["gia", "vi", "t"],
    // Cách PhoWhisper (tiếng Việt) hay nghe "Jarvis" (đo bằng nhiều giọng đọc).
    &["giavas"], &["javez"], &["gia", "vich"], &["jab", "vit"], &["giac", "vit"], &["gia", "vic"],
];
const WAKE_KEYS: &[&str] = &["jarvis", "javis"];

/// Tìm wake word. Trả về (có không, phần lệnh sau wake word giữ nguyên dấu).
/// Ưu tiên các cách nghe quen thuộc; không có thì khớp gần đúng (âm đầu gần "J", chỉ lệch 1 ký tự)
/// để "visual", "David", "đã vì"… không đánh thức nhầm.
pub fn wake_split(text: &str) -> (bool, String) {
    wake_split_with(text, &[])
}

/// Như `wake_split`, thêm các tên gọi người dùng đã dạy (`extra`: câu bộ nhận dạng nghe ra khi họ nói "Jarvis").
pub fn wake_split_with(text: &str, extra: &[String]) -> (bool, String) {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let norm: Vec<String> = tokens.iter().map(|t| fold(t)).collect();
    let rest = |i: usize| tokens[i..].join(" ").trim_matches(|c: char| " ,.!?:;-".contains(c)).to_string();
    let learned: Vec<Vec<String>> = extra.iter().map(|e| fold_words(e)).filter(|w| !w.is_empty()).collect();
    for i in 0..tokens.len() {
        for p in &learned {
            if i + p.len() <= tokens.len() && norm[i..i + p.len()] == p[..] {
                return (true, rest(i + p.len()));
            }
        }
    }
    for i in 0..tokens.len() {
        for p in WAKE_PHRASES {
            if i + p.len() <= tokens.len() && norm[i..i + p.len()].iter().zip(p.iter()).all(|(a, b)| a == b) {
                return (true, rest(i + p.len()));
            }
        }
    }
    // PhoWhisper nghe "Jarvis" thành "giáve", "giávas", "giávviss", "javez", "javi"…: tiếng Việt không có âm tiết nào bắt đầu
    // bằng "giav" / "jav" / "jarv", nên từ bắt đầu như vậy (không quá dài) là tên gọi.
    for (i, w) in norm.iter().enumerate() {
        if w.chars().count() <= 9 && ["giav", "jav", "jarv", "jerv"].iter().any(|p| w.starts_with(p)) {
            return (true, rest(i + 1));
        }
    }
    // Hai chữ: "giá vớt", "gia vích", "già vít"… (chữ sau bắt đầu bằng v, kết thúc bằng phụ âm). Không bắt "gia vị", "giá vé".
    for i in 0..norm.len().saturating_sub(1) {
        let w2 = &norm[i + 1];
        if norm[i] == "gia" && w2.starts_with('v') && w2.chars().count() <= 5 && ["t", "s", "ch", "c", "z"].iter().any(|e| w2.ends_with(e)) {
            return (true, rest(i + 2));
        }
    }
    let near = |w: &str| {
        let Some(c) = w.chars().next() else { return false };
        if !("jgdzy".contains(c) || w.starts_with("ch")) {
            return false;
        }
        WAKE_KEYS.iter().any(|k| sounds_like(w, k, Some(k.chars().count() - 1)))
    };
    for i in 0..tokens.len() {
        if norm[i].chars().count() >= 4 && near(&norm[i]) {
            return (true, rest(i + 1));
        }
        // Bị tách làm hai từ ngắn, vd "gia vít", "ja vis".
        if i + 1 < tokens.len() && norm[i].chars().count() <= 4 && norm[i + 1].chars().count() <= 4 && near(&format!("{}{}", norm[i], norm[i + 1])) {
            return (true, rest(i + 2));
        }
    }
    (false, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_strips_marks() {
        assert_eq!(fold("  Đóng PHIÊN, đi!  "), "dong phien di");
        assert_eq!(fold("Mở Kiro"), "mo kiro");
    }

    #[test]
    fn toneless_keeps_letters() {
        assert_eq!(toneless("Dừng lại!"), "dưng lai");
        assert_eq!(toneless("dùng"), "dung");
        assert_eq!(toneless("đúng"), "đung");
        assert_eq!(toneless("xoá"), toneless("xóa"));
        assert_ne!(toneless("nhỏ"), toneless("nhớ"));
    }

    #[test]
    fn fuzzy_names() {
        assert!(sounds_like("kilo", "kiro", Some(3)));
        assert!(sounds_like("cloud", "claude", Some(3)));
        assert!(!sounds_like("hello", "claude", Some(3)));
    }

    #[test]
    fn wake_word() {
        assert_eq!(wake_split("Jarvis, mở Claude"), (true, "mở Claude".into()));
        assert_eq!(wake_split("gia vít dừng lại"), (true, "dừng lại".into()));
        assert!(wake_split("javit status").0);
        assert!(!wake_split("david said hello").0);
        assert!(!wake_split("visual studio").0);
    }

    #[test]
    fn wake_from_phowhisper() {
        assert_eq!(wake_split("giávas mở Claude."), (true, "mở Claude".into()));
        assert_eq!(wake_split("gia vích phóng to lên"), (true, "phóng to lên".into()));
        assert_eq!(wake_split("warren phóng to lên"), (false, String::new()));
        assert_eq!(wake_split("Giáve."), (true, String::new()));
        assert_eq!(wake_split("giávviss thoát toàn màn hình"), (true, "thoát toàn màn hình".into()));
        assert_eq!(wake_split("javez đọc trạng thái"), (true, "đọc trạng thái".into()));
        assert_eq!(wake_split("gia đình tôi đi chơi"), (false, String::new()));
        assert_eq!(wake_split("giá vớt."), (true, String::new()));
        assert_eq!(wake_split("già vít đọc trạng thái"), (true, "đọc trạng thái".into()));
        assert_eq!(wake_split("thêm gia vị vào"), (false, String::new()));
        assert_eq!(wake_split("giá vé bao nhiêu"), (false, String::new()));
        let learned = vec!["warren".to_string(), "o a ruýt".to_string()];
        assert_eq!(wake_split_with("warren phóng to lên", &learned), (true, "phóng to lên".into()));
        assert_eq!(wake_split_with("O a ruýt ơi đọc trạng thái", &learned), (true, "ơi đọc trạng thái".into()));
    }
}
