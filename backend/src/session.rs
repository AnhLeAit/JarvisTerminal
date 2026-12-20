//! Bố cục tab lưu lại để mở lại app thì dựng lại như lúc tắt (session.json cạnh settings.json):
//! thư mục và trợ lý của từng tab, tab đang mở, cây chia màn hình và nhóm tab của từng ô.
//! Cây chia màn hình do giao diện (Linux / Windows) giữ; ở đây chỉ là dạng chung để lưu.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Một nút của cây chia màn hình. Lá = chỉ số tab; `h` = hai ô cạnh nhau (ngược lại chồng lên nhau), `ratio` = tỉ lệ nhánh đầu.
/// JSON: `{"leaf":0}` hoặc `{"h":true,"ratio":0.5,"a":{…},"b":{…}}`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(untagged)]
pub enum LayoutNode {
    Leaf { leaf: usize },
    Split { h: bool, ratio: f64, a: Box<LayoutNode>, b: Box<LayoutNode> },
}

impl LayoutNode {
    pub fn leaves(&self) -> Vec<usize> {
        match self {
            LayoutNode::Leaf { leaf } => vec![*leaf],
            LayoutNode::Split { a, b, .. } => {
                let mut v = a.leaves();
                v.extend(b.leaves());
                v
            }
        }
    }
}

/// Bố cục chia màn hình: `tree` = None khi không chia; `groups` = các tab của từng ô (theo thứ tự trên thanh tab của ô).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct SavedLayout {
    pub tree: Option<LayoutNode>,
    pub groups: Vec<Vec<usize>>,
}

impl SavedLayout {
    /// Bỏ bố cục không khớp `count` tab (lá ngoài phạm vi / trùng, ít hơn hai ô); nhóm chỉ giữ tab có thật.
    pub fn validated(mut self, count: usize) -> SavedLayout {
        let ok = self.tree.as_ref().is_some_and(|t| {
            let ls = t.leaves();
            let mut uniq = ls.clone();
            uniq.sort_unstable();
            uniq.dedup();
            ls.len() >= 2 && uniq.len() == ls.len() && ls.iter().all(|l| *l < count)
        });
        if !ok {
            return SavedLayout::default();
        }
        for g in &mut self.groups {
            g.retain(|t| *t < count);
        }
        self.groups.retain(|g| !g.is_empty());
        self
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct SavedTab {
    pub dir: String,
    /// id của trợ lý ("kiro", "claude", …).
    pub agent: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    pub layout: SavedLayout,
}

fn path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("JARVIS_SESSION") {
        return Some(PathBuf::from(p));
    }
    directories::ProjectDirs::from("dev", "jarvis", "JarvisTerminal").map(|d| d.config_dir().join("session.json"))
}

impl Session {
    pub fn load() -> Option<Session> {
        let s: Session = serde_json::from_str(&std::fs::read_to_string(path()?).ok()?).ok()?;
        (!s.tabs.is_empty()).then_some(s)
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string(self) {
            let _ = std::fs::write(p, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_json_round_trip() {
        let l = SavedLayout {
            tree: Some(LayoutNode::Split { h: true, ratio: 0.4, a: Box::new(LayoutNode::Leaf { leaf: 0 }), b: Box::new(LayoutNode::Leaf { leaf: 2 }) }),
            groups: vec![vec![0, 1], vec![2]],
        };
        let j = serde_json::to_string(&l).unwrap();
        assert_eq!(j, r#"{"tree":{"h":true,"ratio":0.4,"a":{"leaf":0},"b":{"leaf":2}},"groups":[[0,1],[2]]}"#);
        assert_eq!(serde_json::from_str::<SavedLayout>(&j).unwrap(), l);
        assert_eq!(l.clone().validated(3), l);
        assert_eq!(l.validated(2), SavedLayout::default());
    }
}
