//! Đọc to bằng giọng của hệ thống: speech-dispatcher (`spd-say`) nếu có, không thì `espeak-ng` / `espeak`.
//! (Trên macOS, chỉ để thử khi phát triển: `say`.) Mỗi câu là một tiến trình; tiến trình thoát = đọc xong.

use gtk::prelude::*;
use std::process::{Child, Command, Stdio};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Engine {
    SpeechDispatcher,
    Espeak(&'static str),
    MacSay,
    None,
}

impl Engine {
    pub fn label(&self) -> &'static str {
        match self {
            Engine::SpeechDispatcher => "speech-dispatcher",
            Engine::Espeak(b) => b,
            Engine::MacSay => "say (macOS)",
            Engine::None => "",
        }
    }
}

pub fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

pub struct Speech {
    pub engine: Engine,
    child: Option<Child>,
}

impl Speech {
    pub fn new() -> Speech {
        let engine = if in_path("spd-say") {
            Engine::SpeechDispatcher
        } else if in_path("espeak-ng") {
            Engine::Espeak("espeak-ng")
        } else if in_path("espeak") {
            Engine::Espeak("espeak")
        } else if cfg!(target_os = "macos") && in_path("say") {
            Engine::MacSay
        } else {
            Engine::None
        };
        Speech { engine, child: None }
    }

    /// Bắt đầu đọc. false nếu máy không có giọng đọc nào.
    pub fn speak(&mut self, text: &str, lang: &str, rate: f32, volume: f32) -> bool {
        self.stop();
        let text = text.replace('\n', ". ");
        let mut cmd = match self.engine {
            Engine::SpeechDispatcher => {
                // rate / volume của spd-say: -100…100. Cài đặt 0,5 = tốc độ bình thường.
                let r = (((rate - 0.5) / 0.4) * 100.0).clamp(-100.0, 100.0).round() as i32;
                let v = ((volume * 2.0 - 1.0) * 100.0).clamp(-100.0, 100.0).round() as i32;
                let mut c = Command::new("spd-say");
                c.args(["-w", "-l", lang, "-r", &r.to_string(), "-i", &v.to_string(), "--", &text]);
                c
            }
            Engine::Espeak(bin) => {
                let wpm = (120.0 + rate as f64 * 160.0).round() as i32;
                let amp = (volume * 200.0).round() as i32;
                let mut c = Command::new(bin);
                c.args(["-v", lang, "-s", &wpm.to_string(), "-a", &amp.to_string(), "--", &text]);
                c
            }
            Engine::MacSay => {
                let wpm = (120.0 + rate as f64 * 240.0).round() as i32;
                let mut c = Command::new("say");
                if lang == "vi" {
                    c.args(["-v", "Linh"]);
                }
                c.args(["-r", &wpm.to_string(), "--", &text]);
                c
            }
            Engine::None => return false,
        };
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        self.child = cmd.spawn().ok();
        self.child.is_some()
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
            // speech-dispatcher vẫn đọc tiếp khi tiến trình khách bị giết: huỷ hẳn.
            if self.engine == Engine::SpeechDispatcher {
                let _ = Command::new("spd-say").arg("-C").stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            }
        }
    }

    /// true đúng một lần khi câu đang đọc vừa xong.
    pub fn poll_ended(&mut self) -> bool {
        match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) | Some(Err(_)) => {
                self.child = None;
                true
            }
            _ => false,
        }
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Âm báo ngắn theo chủ đề âm thanh của máy (libcanberra), không có thì bíp.
pub fn play_sound(name: &str, display: &gtk::gdk::Display) {
    let id = match name {
        "ping" => "message-new-instant",
        "done" => "complete",
        _ => "dialog-warning",
    };
    let ok = in_path("canberra-gtk-play")
        && Command::new("canberra-gtk-play").args(["-i", id]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok();
    if !ok && name == "error" {
        display.beep();
    }
}
