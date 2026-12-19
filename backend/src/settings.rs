//! Cài đặt, lưu JSON trong thư mục cấu hình của hệ điều hành
//! (Linux: ~/.config/JarvisTerminal, Windows: %APPDATA%\jarvis\JarvisTerminal\config).

use crate::agent::Agent;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub lang: String,
    pub muted: bool,
    pub volume: f32,
    pub rate: f32,
    /// "system" | "dark" | "light"
    pub theme: String,
    pub term_alpha: f32,
    /// Màu nền terminal "#RRGGBB" ("" = đen / trắng theo giao diện).
    pub term_bg: String,
    /// Hệ số phóng chữ terminal (0.5–4), nhân với cỡ chữ tự co theo bề ngang.
    pub term_zoom: f32,
    /// Hiện huy hiệu phím vừa nhấn.
    pub show_key_flash: bool,
    pub work_dir: String,
    pub alert_prompts: bool,
    /// Tự chọn "Allow once" khi Kiro hỏi quyền.
    pub auto_approve: bool,
    /// Chế độ vô lăng: tắt cả mic lẫn loa, tự điều khiển.
    pub manual_mode: bool,
    /// Trạng thái `muted` trước khi bật vô lăng (để trả lại).
    pub manual_prev_muted: bool,
    pub default_agent: String,
    pub custom_agents: Vec<Agent>,
    /// id lệnh -> cách gọi riêng người dùng đã dạy.
    pub personal: HashMap<String, Vec<String>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: "vi".into(),
            muted: false,
            volume: 0.8,
            rate: 0.5,
            theme: "system".into(),
            term_alpha: 0.55,
            term_bg: String::new(),
            term_zoom: 1.0,
            show_key_flash: true,
            work_dir: directories::UserDirs::new().map(|d| d.home_dir().to_string_lossy().into_owned()).unwrap_or_else(|| ".".into()),
            alert_prompts: true,
            auto_approve: false,
            manual_mode: false,
            manual_prev_muted: false,
            default_agent: "kiro".into(),
            custom_agents: vec![],
            personal: HashMap::new(),
        }
    }
}

fn path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("JARVIS_SETTINGS") {
        return Some(PathBuf::from(p));
    }
    directories::ProjectDirs::from("dev", "jarvis", "JarvisTerminal").map(|d| d.config_dir().join("settings.json"))
}

impl Settings {
    pub fn load() -> Settings {
        path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }
}
