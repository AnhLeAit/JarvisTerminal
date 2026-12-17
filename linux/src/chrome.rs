//! Việc của khung cửa sổ ngoài logic động cơ: cờ giao diện chỉ có ở app (ẩn header / footer) lưu trong file cấu hình
//! của người dùng (`$XDG_CONFIG_HOME/jarvis-terminal/ui.conf`, không đi vào backend), và kéo cửa sổ từ vùng trống.

use gtk::prelude::*;
use gtk::{gdk, glib};
use std::path::PathBuf;

fn conf_path() -> PathBuf {
    glib::user_config_dir().join("jarvis-terminal").join("ui.conf")
}

/// Cờ “ẩn header và footer” đã lưu lần trước.
pub fn load_hide_chrome() -> bool {
    std::fs::read_to_string(conf_path()).is_ok_and(|s| s.lines().any(|l| l.trim() == "hide_chrome=1"))
}

pub fn save_hide_chrome(on: bool) {
    let path = conf_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("hide_chrome={}\n", u8::from(on)));
}

/// Bấm chuột trái vào vùng trống: kéo thì di chuyển cửa sổ, bấm đúp thì chạy `on_double` (bật / tắt toàn màn hình).
pub fn make_draggable(widget: &impl IsA<gtk::Widget>, on_double: impl Fn() + 'static) {
    let click = gtk::GestureClick::builder().button(1).build();
    click.connect_pressed(move |g, n, _, _| {
        if n == 2 {
            on_double();
            g.set_state(gtk::EventSequenceState::Claimed);
        } else {
            begin_move(g);
        }
    });
    widget.add_controller(click);
}

/// Bắt đầu di chuyển cửa sổ bằng sự kiện đang xử lý của cử chỉ `g` (GTK4 không còn `gtk_window_begin_move_drag`).
pub fn begin_move(g: &gtk::GestureClick) {
    let (Some(w), Some(ev), Some(dev)) = (g.widget(), g.current_event(), g.device()) else { return };
    let (Some(native), Some((x, y))) = (w.native(), ev.position()) else { return };
    if let Some(top) = native.surface().and_then(|s| s.downcast::<gdk::Toplevel>().ok()) {
        top.begin_move(&dev, 1, x, y, ev.time());
        g.set_state(gtk::EventSequenceState::Claimed);
    }
}
