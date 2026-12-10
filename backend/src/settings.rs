//! Cài đặt, lưu JSON trong thư mục cấu hình của hệ điều hành
//! (Linux: ~/.config/JarvisTerminal, Windows: %APPDATA%\jarvis\JarvisTerminal\config).

use crate::brain::command::Agent;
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
    pub work_dir: String,
    pub alert_prompts: bool,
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
            work_dir: directories::UserDirs::new().map(|d| d.home_dir().to_string_lossy().into_owned()).unwrap_or_else(|| ".".into()),
            alert_prompts: true,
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
