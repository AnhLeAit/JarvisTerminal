//! Tab gợi ý tên file / thư mục (và tên lệnh ở từ đầu tiên) cho ô gõ lệnh khi chưa mở terminal, giống zsh:
//! một kết quả thì điền luôn, nhiều kết quả thì điền phần chung, nhấn Tab tiếp để lần lượt qua từng kết quả.
//! Cùng cách làm với `PathCompletion.swift` của bản macOS.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// Các lựa chọn đã escape / đặt trong nháy sẵn để chèn vào dòng lệnh (thư mục có dấu phân cách ở cuối).
    pub options: Vec<String>,
    /// Phần chung dài nhất của các lựa chọn.
    pub common: String,
    /// Chỉ một kết quả và là file / lệnh (không phải thư mục): thêm dấu cách sau khi điền.
    pub finished: bool,
}

const WIN: bool = cfg!(windows);

fn is_sep(c: char) -> bool {
    c == '/' || (WIN && c == '\\')
}

/// Từ đang gõ ngay trước con trỏ `cursor` (tính bằng ký tự): vị trí bắt đầu (ký tự) và chữ gốc.
/// Dấu cách có "\" đứng trước (Unix) hoặc nằm trong nháy kép (Windows) không tách từ.
pub fn token(text: &str, cursor: usize) -> (usize, String) {
    let chars: Vec<char> = text.chars().take(cursor).collect();
    let mut start = 0;
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if WIN {
            if c == '"' {
                quoted = !quoted;
            } else if (c == ' ' || c == '\t') && !quoted {
                start = i + 1;
            }
        } else if c == '\\' {
            i += 1; // ký tự sau "\" là chữ thường
        } else if c == ' ' || c == '\t' {
            start = i + 1;
        }
        i += 1;
    }
    (start, chars[start.min(chars.len())..].iter().collect())
}

fn unescape(s: &str) -> String {
    if WIN {
        return s.replace('"', "");
    }
    let mut out = String::new();
    let mut esc = false;
    for c in s.chars() {
        if esc {
            out.push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// Đưa đường dẫn vào dòng lệnh: Unix thêm "\" trước ký tự đặc biệt; Windows đặt cả từ trong nháy kép khi có dấu cách.
fn escape(s: &str) -> String {
    if WIN {
        return if s.contains(' ') || s.contains('&') { format!("\"{s}\"") } else { s.to_string() };
    }
    let mut out = String::new();
    for c in s.chars() {
        if " \t\\'\"()[]{}&;|<>$`!*?#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if WIN { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn expand(dir_part: &str, cwd: &str) -> PathBuf {
    if let Some(rest) = dir_part.strip_prefix('~') {
        if let Some(h) = home() {
            return h.join(rest.trim_start_matches(is_sep));
        }
    }
    let p = Path::new(dir_part);
    if p.is_absolute() || (!WIN && dir_part.starts_with('/')) {
        p.to_path_buf()
    } else {
        Path::new(cwd).join(dir_part)
    }
}

/// Tên lệnh trong PATH bắt đầu bằng `prefix` (Windows: chỉ .exe / .cmd / .bat, bỏ đuôi).
fn path_commands(prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(path) = std::env::var_os("PATH") else { return out };
    for dir in std::env::split_paths(&path) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let name = if WIN {
                let lower = name.to_lowercase();
                match [".exe", ".cmd", ".bat"].iter().find(|x| lower.ends_with(*x)) {
                    Some(x) => name[..name.len() - x.len()].to_string(),
                    None => continue,
                }
            } else {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    match e.metadata() {
                        Ok(m) if m.is_file() && m.permissions().mode() & 0o111 != 0 => {}
                        _ => continue,
                    }
                }
                name
            };
            if name.starts_with(prefix) {
                out.push(name);
            }
        }
    }
    out
}

/// `first_word`: từ đầu tiên của dòng lệnh; không có dấu phân cách thì gợi ý thêm tên lệnh trong PATH.
pub fn complete(raw: &str, cwd: &str, first_word: bool) -> Option<Completion> {
    let text = unescape(raw);
    if !WIN && text == "~" {
        return Some(Completion { options: vec!["~/".into()], common: "~/".into(), finished: false });
    }
    let (dir_part, prefix) = match text.rfind(is_sep) {
        Some(i) => (text[..=i].to_string(), text[i + 1..].to_string()),
        None => (String::new(), text.clone()),
    };
    let dir = if dir_part.is_empty() { PathBuf::from(cwd) } else { expand(&dir_part, cwd) };
    let show_hidden = prefix.starts_with('.');
    let mut entries: Vec<(String, bool)> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let is_dir = std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false);
                    (name, is_dir)
                })
                .filter(|(n, _)| show_hidden || !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    if first_word && dir_part.is_empty() && !prefix.is_empty() {
        // Từ đầu tiên: lệnh trong PATH và thư mục ở thư mục hiện tại (để cd); bỏ file thường.
        entries.retain(|(_, d)| *d);
        for n in path_commands(&prefix) {
            if !entries.iter().any(|(e, _)| *e == n) {
                entries.push((n, false));
            }
        }
    }
    // Khớp đúng hoa / thường trước, không có thì khớp không phân biệt hoa thường.
    let mut matches: Vec<(String, bool)> = entries.iter().filter(|(n, _)| n.starts_with(&prefix)).cloned().collect();
    if matches.is_empty() {
        let p = prefix.to_lowercase();
        matches = entries.into_iter().filter(|(n, _)| n.to_lowercase().starts_with(&p)).collect();
    }
    if matches.is_empty() {
        return None;
    }
    matches.sort_by_key(|(n, _)| n.to_lowercase());
    matches.dedup();

    let sep = if WIN { '\\' } else { '/' };
    let make = |name: &str, is_dir: bool| -> String {
        let mut p = format!("{dir_part}{name}");
        if is_dir {
            p.push(sep);
        }
        escape(&p)
    };
    let options: Vec<String> = matches.iter().map(|(n, d)| make(n, *d)).collect();
    if options.len() == 1 {
        return Some(Completion { common: options[0].clone(), options, finished: !matches[0].1 });
    }
    let mut common: Vec<char> = matches[0].0.chars().collect();
    for (n, _) in &matches[1..] {
        let k = common.iter().zip(n.chars()).take_while(|(a, b)| a.to_lowercase().eq(b.to_lowercase())).count();
        common.truncate(k);
    }
    let common: String = common.into_iter().collect();
    // Khớp không phân biệt hoa thường mà phần chung ngắn hơn chữ đang gõ: giữ chữ đang gõ.
    let common = if common.chars().count() >= prefix.chars().count() {
        // Phần chung chưa trọn tên: Windows không đóng nháy để còn gõ tiếp.
        let c = escape(&format!("{dir_part}{common}"));
        if WIN && c.ends_with('"') { c[..c.len() - 1].to_string() } else { c }
    } else {
        raw.to_string()
    };
    Some(Completion { options, common, finished: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_files_and_dirs() {
        let d = std::env::temp_dir().join(format!("jarvis-complete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for x in ["Music", "Movies", "My Dir"] {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        std::fs::write(d.join("readme.md"), "").unwrap();
        let cwd = d.to_string_lossy().into_owned();

        let r = complete("Mu", &cwd, false).unwrap();
        assert_eq!(r.options, vec![format!("Music{}", if WIN { '\\' } else { '/' })]);
        assert!(!r.finished);
        let r = complete("r", &cwd, false).unwrap();
        assert_eq!(r.options, vec!["readme.md".to_string()]);
        assert!(r.finished);
        let r = complete("m", &cwd, false).unwrap();
        assert_eq!(r.options.len(), 3);
        assert_eq!(r.common, "M");
        if !WIN {
            assert_eq!(complete("My", &cwd, false).unwrap().options, vec!["My\\ Dir/".to_string()]);
            assert_eq!(token("cd My\\ D", 8), (3, "My\\ D".to_string()));
        }
        assert!(complete("zzz", &cwd, false).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
