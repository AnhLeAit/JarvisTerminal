//! Duyệt một thư mục cho panel file bên phải: tên, dung lượng, ngày sửa, trạng thái git.
//! Không đi lên khỏi thư mục làm việc: app tự giữ `root` và chỉ gọi với thư mục nằm trong đó.

use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Clone, Debug, Default)]
pub struct FileItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    /// Dung lượng (byte); 0 với thư mục.
    pub size: u64,
    /// Chữ đã định dạng, vd "12 KB". Rỗng với thư mục.
    pub size_text: String,
    /// Chữ đã định dạng, vd "2 phút trước".
    pub modified_text: String,
    /// "M" | "A" | "D" | "?" | "" (không đổi / không có git).
    pub git: String,
    /// Số thay đổi bên trong (thư mục) hoặc 1 (file).
    pub git_count: u32,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DirListing {
    pub path: String,
    /// Tên thư mục để hiện ở đầu panel.
    pub title: String,
    pub items: Vec<FileItem>,
    /// Nhánh git; None nếu không phải repo.
    pub branch: Option<String>,
    pub changed: u32,
    /// "3 thư mục · 5 file · 1,2 MB"
    pub summary: String,
}

pub fn size_text(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1000.0 && i < U.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i]).replace(".0 ", " ")
    }
}

pub fn relative_text(secs_ago: u64, vi: bool) -> String {
    let (n, vu, eu) = match secs_ago {
        0..=59 => return if vi { "vừa xong".into() } else { "just now".into() },
        60..=3599 => (secs_ago / 60, "phút", "min"),
        3600..=86399 => (secs_ago / 3600, "giờ", "hr"),
        86400..=2591999 => (secs_ago / 86400, "ngày", "day"),
        2592000..=31535999 => (secs_ago / 2592000, "tháng", "mo"),
        _ => (secs_ago / 31536000, "năm", "yr"),
    };
    if vi { format!("{n} {vu} trước") } else { format!("{n} {eu} ago") }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Trạng thái git theo tên mục cấp một của `dir`: (mã, số thay đổi).
fn git_changes(dir: &Path) -> (Option<String>, HashMap<String, (String, u32)>) {
    let mut map: HashMap<String, (String, u32)> = HashMap::new();
    let Some(branch) = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|s| s.trim().to_string()) else { return (None, map) };
    let prefix = git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default().trim().to_string();
    let Some(st) = git(dir, &["status", "--porcelain=v1", "-z", "--untracked-files=normal"]) else { return (Some(branch), map) };
    let mut parts = st.split('\0').filter(|p| !p.is_empty());
    while let Some(e) = parts.next() {
        if e.len() < 4 {
            continue;
        }
        let xy = &e[..2];
        let path = &e[3..];
        if xy.contains('R') || xy.contains('C') {
            parts.next(); // đường dẫn gốc của rename
        }
        let Some(rel) = path.strip_prefix(prefix.as_str()) else { continue };
        let name = rel.trim_start_matches('/').split('/').next().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let code = if xy == "??" {
            "?".to_string()
        } else if xy.starts_with(' ') {
            xy[1..].to_string()
        } else {
            xy[..1].to_string()
        };
        let ent = map.entry(name).or_insert((code, 0));
        ent.1 += 1;
    }
    (Some(branch), map)
}

/// Liệt kê `dir` (bỏ file ẩn; thư mục trước, tên theo thứ tự tự nhiên không phân biệt hoa thường).
pub fn list_dir(dir: &str, vi: bool) -> DirListing {
    let d = Path::new(dir);
    let (branch, changes) = git_changes(d);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    let mut items: Vec<FileItem> = std::fs::read_dir(d)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        return None;
                    }
                    let md = e.metadata().ok()?;
                    let is_dir = md.is_dir();
                    let size = if is_dir { 0 } else { md.len() };
                    let modified_text = md
                        .modified()
                        .ok()
                        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                        .map(|m| relative_text(now.saturating_sub(m.as_secs()), vi))
                        .unwrap_or_default();
                    let (git, git_count) = changes.get(&name).map(|(c, n)| (c.clone(), if is_dir { *n } else { 1 })).unwrap_or_default();
                    Some(FileItem {
                        path: e.path().to_string_lossy().into_owned(),
                        name,
                        is_dir,
                        size,
                        size_text: if is_dir { String::new() } else { size_text(size) },
                        modified_text,
                        git,
                        git_count,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    items.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let dirs = items.iter().filter(|i| i.is_dir).count();
    let files = items.len() - dirs;
    let total: u64 = items.iter().map(|i| i.size).sum();
    let summary = if vi {
        format!("{dirs} thư mục · {files} file · {}", size_text(total))
    } else {
        format!("{dirs} folders · {files} files · {}", size_text(total))
    };
    DirListing {
        path: dir.to_string(),
        title: d.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "/".into()),
        changed: changes.values().map(|(_, n)| *n).sum(),
        items,
        branch,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_relative_times() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(1500), "1.5 KB");
        assert_eq!(size_text(2_000_000), "2 MB");
        assert_eq!(relative_text(120, true), "2 phút trước");
        assert_eq!(relative_text(7200, false), "2 hr ago");
    }

    #[test]
    fn lists_this_crate_with_dirs_first() {
        let l = list_dir(env!("CARGO_MANIFEST_DIR"), false);
        assert!(l.items.iter().any(|i| i.name == "Cargo.toml" && !i.is_dir && i.size > 0));
        let first_file = l.items.iter().position(|i| !i.is_dir).unwrap();
        assert!(l.items[..first_file].iter().all(|i| i.is_dir));
        assert!(!l.items.iter().any(|i| i.name.starts_with('.')));
    }
}
