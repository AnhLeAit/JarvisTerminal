//! Chuẩn hoá chữ để so khớp lệnh (cổng từ Language.swift).

use unicode_normalization::UnicodeNormalization;

/// Thường, bỏ dấu, ký tự không phải chữ/số thành dấu cách, gộp khoảng trắng.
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

/// Hai từ nghe giống nhau (dãy con chung dài nhất đủ dài), để chịu được nhận dạng lệch chữ.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_strips_marks() {
        assert_eq!(fold("  Đóng PHIÊN, đi!  "), "dong phien di");
        assert_eq!(fold("Mở Kiro"), "mo kiro");
    }

    #[test]
    fn fuzzy_names() {
        assert!(sounds_like("kilo", "kiro", Some(3)));
        assert!(sounds_like("cloud", "claude", Some(3)));
        assert!(!sounds_like("hello", "claude", Some(3)));
    }
}
