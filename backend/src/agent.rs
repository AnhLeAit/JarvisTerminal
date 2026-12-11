//! Một trợ lý AI chạy được trong terminal (Kiro, Claude hoặc lệnh do người dùng tự thêm).

use serde::{Deserialize, Serialize};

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
