//! JarvisTerminal cho Linux: giao diện native GTK4 + libadwaita, logic dùng chung ở `backend/` (Rust).

mod about;
mod chrome;
mod coffee_icon;
mod dialogs;
mod file_panel;
mod help;
mod icons;
mod icons_chrome;
mod icons_extra;
mod settings_window;
mod speech;
mod split;
mod tabs;
mod terminal;
mod ui;
mod visuals;

use adw::prelude::*;
use gtk::{gdk, glib};

const APP_ID: &str = "dev.jarvis.JarvisTerminal";

fn main() -> glib::ExitCode {
    // Chạy thử trên macOS: thay menu ứng dụng của GTK (bỏ "Services", bật "Settings…") bằng G_RESOURCE_OVERLAYS.
    // Trên Linux không có menu này.
    #[cfg(target_os = "macos")]
    if std::env::var_os("G_RESOURCE_OVERLAYS").is_none() {
        let dir = glib::user_cache_dir().join("JarvisTerminal");
        let file = dir.join("gtkapplication-quartz.ui");
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&file, include_str!("../data/macos/gtkapplication-quartz.ui")).is_ok() {
            std::env::set_var("G_RESOURCE_OVERLAYS", format!("/org/gtk/libgtk/ui/gtkapplication-quartz.ui={}", file.display()));
        }
    }
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        install_icons();
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(&gdk::Display::default().expect("display"), &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    });
    app.connect_activate(|app| {
        // Một cửa sổ cho cả ứng dụng: mở lại thì đưa cửa sổ cũ lên.
        if let Some(w) = app.active_window() {
            w.present();
            return;
        }
        let ui = ui::Ui::build(app);
        // Giữ Ui sống cùng cửa sổ.
        unsafe { ui.window.set_data("jarvis-ui", ui.clone()) };
    });
    app.run()
}

/// Đưa bộ icon của app (giống SF Symbols của bản macOS) và icon ứng dụng vào một theme icon riêng,
/// để GTK tự tô màu icon theo theme sáng / tối như icon hệ thống.
fn install_icons() {
    let base = glib::user_cache_dir().join("JarvisTerminal").join("icons");
    let actions = base.join("hicolor").join("scalable").join("actions");
    let apps = base.join("hicolor").join("256x256").join("apps");
    if std::fs::create_dir_all(&actions).is_err() || std::fs::create_dir_all(&apps).is_err() {
        return;
    }
    for (name, svg) in icons::ICONS.iter().chain(icons_extra::ICONS.iter()).chain(icons_chrome::ICONS.iter()) {
        let path = actions.join(format!("{name}.svg"));
        if std::fs::read_to_string(&path).ok().as_deref() != Some(*svg) {
            let _ = std::fs::write(&path, svg);
        }
    }
    let _ = std::fs::write(apps.join(format!("{APP_ID}.png")), include_bytes!("../data/dev.jarvis.JarvisTerminal.png"));
    let theme = gtk::IconTheme::for_display(&gdk::Display::default().expect("display"));
    theme.add_search_path(&base);
    gtk::Window::set_default_icon_name(APP_ID);
}
