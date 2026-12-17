//! Cửa sổ Giới thiệu, cùng bố cục với AboutView của bản macOS: hình minh hoạ “rảnh tay” tự vẽ,
//! logo + phiên bản, lời giới thiệu Hands-free, riêng tư, cài đặt, tác giả và email.

use crate::dialogs::{EMAIL, NAME, VERSION};
use crate::ui::Ui;
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static OPEN: RefCell<Option<adw::Window>> = const { RefCell::new(None) };
}

fn icon(name: &str, size: i32) -> gtk::Image {
    let i = gtk::Image::from_icon_name(&format!("jarvis-{name}-symbolic"));
    i.set_pixel_size(size);
    i
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).wrap(true).max_width_chars(50).css_classes(classes.iter().map(|c| c.to_string()).collect::<Vec<_>>()).build()
}

/// Hình minh hoạ: tay đang bận (nấu ăn, chăm con, lái xe) → gọi “Jarvis” → Kiro / Claude làm việc trong terminal.
fn illustration(ui: &Ui) -> gtk::Widget {
    let row = gtk::Box::builder().css_classes(["hf-bg"]).height_request(170).build();

    let uses = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).valign(gtk::Align::Center).build();
    for (ic, t) in [("frying-pan", ui.tr("Nấu ăn", "Cooking")), ("family", ui.tr("Chăm con", "Kids")), ("steering-wheel", ui.tr("Lái xe", "Driving"))] {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let c = gtk::Box::builder().css_classes(["hf-use"]).width_request(26).height_request(26).valign(gtk::Align::Center).hexpand(false).build();
        let i = icon(ic, 13);
        i.set_hexpand(true);
        c.append(&i);
        b.append(&c);
        b.append(&gtk::Label::builder().label(t).css_classes(["hf-use-label"]).build());
        uses.append(&b);
    }
    row.append(&uses);

    let waves = |flip: bool| {
        let b = gtk::Box::builder().spacing(0).valign(gtk::Align::Center).width_request(20).build();
        for i in 0..2 {
            let c = icon("chevron-right", 12);
            c.set_opacity(0.4 + 0.3 * if flip { i as f64 } else { 1.0 - i as f64 });
            c.add_css_class("hf-white");
            b.append(&c);
        }
        b
    };

    let orb = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).valign(gtk::Align::Center).hexpand(true).halign(gtk::Align::Center).build();
    orb.append(&gtk::Label::builder().label(format!("“Jarvis, {}”", ui.tr("mở Kiro", "open Kiro"))).css_classes(["hf-say"]).halign(gtk::Align::Center).build());
    let ball = gtk::Box::builder().css_classes(["hf-orb"]).width_request(56).height_request(56).halign(gtk::Align::Center).hexpand(false).build();
    let wf = icon("waveform", 20);
    wf.set_hexpand(true);
    wf.add_css_class("hf-wave");
    ball.append(&wf);
    orb.append(&ball);
    orb.append(&gtk::Label::builder().label(ui.tr("Rảnh tay", "Hands-free")).css_classes(["hf-free"]).halign(gtk::Align::Center).build());

    let mid = gtk::Box::builder().hexpand(true).halign(gtk::Align::Center).build();
    mid.append(&waves(false));
    mid.append(&orb);
    mid.append(&waves(true));
    row.append(&mid);

    let term = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["hf-term"]).width_request(122).valign(gtk::Align::Center).hexpand(false).build();
    let bar = gtk::Box::builder().spacing(4).margin_bottom(6).build();
    for c in ["hf-dot-r", "hf-dot-y", "hf-dot-g"] {
        bar.append(&gtk::Box::builder().css_classes(["hf-dot", c]).width_request(6).height_request(6).valign(gtk::Align::Center).build());
    }
    let sp = icon("speaker-2", 8);
    sp.set_hexpand(true);
    sp.set_halign(gtk::Align::End);
    sp.add_css_class("hf-dim");
    bar.append(&sp);
    term.append(&bar);
    for (t, c) in [
        ("$ kiro-cli chat".to_string(), "hf-t-cmd"),
        (format!("> {}", ui.tr("tạo file README", "create a README")), "hf-t-ask"),
        (format!("✓ {}", ui.tr("Đã tạo README.md", "README.md created")), "hf-t-ok"),
        ("> ▮".to_string(), "hf-t-cmd"),
    ] {
        term.append(&gtk::Label::builder().label(t).xalign(0.0).css_classes(["hf-t", c]).ellipsize(gtk::pango::EllipsizeMode::End).build());
    }
    row.append(&term);
    row.upcast()
}

fn note(ic: &str, text: &str, dim: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let i = icon(ic, 18);
    i.set_valign(gtk::Align::Start);
    i.add_css_class("accent");
    b.append(&i);
    let l = label(text, if dim { &["dim-label"] } else { &[] });
    l.set_hexpand(true);
    b.append(&l);
    b
}

fn small_button(ic: &str, text: &str) -> (gtk::Button, gtk::Label) {
    let b = gtk::Button::builder().css_classes(["caption"]).build();
    let c = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    c.append(&icon(ic, 12));
    let l = gtk::Label::new(Some(text));
    c.append(&l);
    b.set_child(Some(&c));
    (b, l)
}

/// (tên, vai trò VI, vai trò EN, giấy phép, liên kết)
type Credit = (&'static str, &'static str, &'static str, &'static str, &'static str);
/// (nhóm VI, nhóm EN, các dự án)
type CreditGroup = (&'static str, &'static str, &'static [Credit]);

/// Giữ khớp với core/Cargo.toml, voice/*.py và các gói mà bước cài đặt tải.
const GROUPS: &[CreditGroup] = &[
    ("Mô hình AI", "AI models", &[
        ("PhoWhisper-medium (VinAI)", "Nhận dạng tiếng Việt offline", "Offline Vietnamese speech recognition", "BSD-3-Clause", "https://github.com/VinAIResearch/PhoWhisper"),
        ("Silero VAD", "Lọc đoạn không có tiếng nói", "Filters out non-speech audio", "MIT", "https://github.com/snakers4/silero-vad"),
        ("VieNeu-TTS", "Giọng đọc tiếng Việt cục bộ (tuỳ chọn)", "Local Vietnamese text-to-speech (optional)", "", ""),
    ]),
    ("Giọng nói (Python)", "Voice (Python)", &[
        ("faster-whisper", "Chạy mô hình Whisper / PhoWhisper", "Runs Whisper / PhoWhisper models", "MIT", "https://github.com/SYSTRAN/faster-whisper"),
        ("CTranslate2", "Bộ suy luận nhanh cho mô hình", "Fast inference engine for the models", "MIT", "https://github.com/OpenNMT/CTranslate2"),
        ("uv", "Cài Python và thư viện", "Installs Python and packages", "MIT / Apache-2.0", "https://github.com/astral-sh/uv"),
    ]),
    ("Lõi terminal (Rust)", "Terminal core (Rust)", &[
        ("portable-pty", "Mở phiên terminal (PTY)", "Opens terminal sessions (PTY)", "MIT", "https://github.com/wezterm/wezterm"),
        ("vt100", "Dựng màn hình terminal", "Terminal screen emulation", "MIT", "https://github.com/doy/vt100-rust"),
        ("Serde · serde_json", "Đọc ghi dữ liệu JSON", "JSON serialization", "MIT / Apache-2.0", "https://serde.rs"),
        ("unicode-normalization", "Chuẩn hoá chữ tiếng Việt có dấu", "Normalizes accented Vietnamese text", "MIT / Apache-2.0", "https://github.com/unicode-rs/unicode-normalization"),
        ("libc", "Gọi hệ thống", "System calls", "MIT / Apache-2.0", "https://github.com/rust-lang/libc"),
    ]),
    ("Giao diện", "User interface", &[
        ("GTK4 / libadwaita", "Giao diện bản Linux", "Linux user interface", "LGPL-2.1+", "https://gtk.org"),
    ]),
];

fn credit_row(ui: &Ui, (name, vi, en, license, link): &Credit) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_hexpand(true);
    let title = label(*name, &["caption-heading"]);
    title.set_halign(gtk::Align::Start);
    let role = label(&ui.tr(*vi, *en), &["caption", "dim-label"]);
    role.set_halign(gtk::Align::Start);
    text.append(&title);
    text.append(&role);
    row.append(&text);
    if !license.is_empty() {
        let l = label(*license, &["caption", "dim-label"]);
        l.set_valign(gtk::Align::Center);
        row.append(&l);
    }
    if !link.is_empty() {
        let b = gtk::LinkButton::with_label(*link, "↗");
        b.set_has_frame(false);
        b.set_valign(gtk::Align::Center);
        b.set_tooltip_text(Some(*link));
        row.append(&b);
    }
    row
}

/// Lời cảm ơn cộng đồng mã nguồn mở: mô hình AI và thư viện đang dùng.
fn credits(ui: &Ui) -> gtk::Box {
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    col.append(&label(&ui.tr("♥ Cảm ơn cộng đồng mã nguồn mở", "♥ Thanks to the open-source community"), &["heading"]));
    col.append(&label(&ui.tr(
        "JarvisTerminal đứng trên vai những dự án và mô hình AI mở dưới đây. Xin cảm ơn các tác giả và người đóng góp.",
        "JarvisTerminal stands on the shoulders of the open projects and AI models below. Thank you to their authors and contributors.",
    ), &["dim-label"]));
    for (vi, en, items) in GROUPS {
        col.append(&label(&ui.tr(*vi, *en), &["caption-heading", "accent"]));
        for c in items.iter() {
            col.append(&credit_row(ui, c));
        }
    }
    col.append(&label(&ui.tr("Mỗi dự án giữ giấy phép riêng của mình.", "Each project keeps its own license."), &["caption", "dim-label"]));
    col
}

/// Nội dung Giới thiệu (dùng cho cửa sổ Giới thiệu và mục Giới thiệu trong Cài đặt).
pub fn content(ui: &Rc<Ui>, embedded: bool) -> gtk::Box {
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).build();
    col.append(&illustration(ui));

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let logo = gtk::Image::from_icon_name("dev.jarvis.JarvisTerminal");
    logo.set_pixel_size(56);
    head.append(&logo);
    let t = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).valign(gtk::Align::Center).build();
    t.append(&label("JarvisTerminal", &["title-2"]));
    t.append(&label(&format!("{} {VERSION} · Linux Edition", ui.tr("Phiên bản", "Version")), &["caption", "dim-label"]));
    head.append(&t);
    col.append(&head);

    if embedded {
        let hf = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let wheel = icon("steering-wheel", 22);
        wheel.add_css_class("accent");
        hf.append(&wheel);
        hf.append(&label("Hands-free", &["heading"]));
        col.append(&hf);

        col.append(&label(&ui.tr(
            "Hands-free là khi đôi tay bận: đang nấu ăn, chăm con, lái xe… không thể chạm vào máy, nhưng ý tưởng cứ tuôn ra và bạn muốn làm ngay.",
            "Hands-free is for when your hands are busy: cooking, looking after the kids, driving… you can't touch the computer, but ideas keep coming and you want to act on them right now.",
        ), &[]));
        col.append(&label(&ui.tr(
            "Chỉ cần gọi “Jarvis”, nói việc cần làm. Jarvis chuyển lệnh cho Kiro hoặc Claude (tiếng Việt / Anh) rồi đọc kết quả cho bạn nghe.",
            "Just say “Jarvis” and tell it what to do. Jarvis passes your words to Kiro or Claude (Vietnamese / English) and reads the result back to you.",
        ), &["dim-label"]));
        col.append(&note("lock-shield", &ui.tr(
            "Riêng tư: nhận dạng giọng nói (speech to text) luôn chạy offline ngay trên máy của bạn, không gửi giọng nói ra ngoài, tránh lộ thông tin nhạy cảm.",
            "Privacy: speech to text always runs offline, on your own device. Your voice is never sent out, so sensitive information stays with you.",
        ), true));
        col.append(&note("download", &ui.tr(
            "Bản Linux: hiện gõ lệnh ở ô dưới terminal. Nhận dạng giọng nói offline (PhoWhisper-medium của VinAI, miễn phí) sẽ có ở bản sau.",
            "Linux edition: type commands in the box under the terminal for now. Offline voice input (VinAI's free PhoWhisper-medium) arrives in a later version.",
        ), false));

        col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        col.append(&credits(ui));
    } else {
        col.append(&label(&ui.tr(
            "Hands-free: gọi “Jarvis”, nói việc cần làm, Jarvis chuyển lệnh cho Kiro hoặc Claude rồi đọc kết quả cho bạn nghe.",
            "Hands-free: say “Jarvis”, tell it what to do, and it passes your words to Kiro or Claude and reads the result back.",
        ), &["dim-label"]));
        let (more, _) = small_button("info", &ui.tr("Xem thêm về JarvisTerminal", "More about JarvisTerminal"));
        more.set_halign(gtk::Align::Start);
        let u = ui.clone();
        more.connect_clicked(move |b| {
            if let Some(w) = b.root().and_downcast::<gtk::Window>() {
                w.close();
            }
            crate::settings_window::show(&u, crate::settings_window::Pane::About);
        });
        col.append(&more);
    }
    col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let author = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
    author.append(&label(&format!("{}{NAME}", ui.tr("Tác giả: ", "Author: ")), &["caption-heading"]));
    let mail = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let addr = label(EMAIL, &["caption"]);
    addr.set_valign(gtk::Align::Center);
    mail.append(&addr);
    let (copy, copy_l) = small_button("copy", &ui.tr("Chép", "Copy"));
    let (done, again) = (ui.tr("Đã chép", "Copied"), ui.tr("Chép", "Copy"));
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(EMAIL);
        copy_l.set_label(&done);
        let (l, again) = (copy_l.clone(), again.clone());
        glib::timeout_add_seconds_local_once(2, move || l.set_label(&again));
    });
    mail.append(&copy);
    let (send, _) = small_button("envelope", &ui.tr("Gửi mail", "Send mail"));
    send.connect_clicked(move |b| {
        let win = b.root().and_downcast::<gtk::Window>();
        gtk::UriLauncher::new(&format!("mailto:{EMAIL}?subject=JarvisTerminal%20feedback")).launch(win.as_ref(), None::<&gio::Cancellable>, |_| {});
    });
    mail.append(&send);
    author.append(&mail);
    col.append(&author);
    col
}

/// Mở (hoặc đưa lên) cửa sổ Giới thiệu.
pub fn show(ui: &Rc<Ui>) {
    if let Some(w) = OPEN.with(|o| o.borrow().clone()) {
        w.present();
        return;
    }
    let col = content(ui, false);
    col.set_margin_start(20);
    col.set_margin_end(20);
    col.set_margin_bottom(20);
    col.set_margin_top(4);
    col.set_width_request(400);
    col.set_hexpand(false);

    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());
    tv.set_content(Some(&col));
    let w = adw::Window::builder()
        .title(ui.tr("Giới thiệu JarvisTerminal", "About JarvisTerminal"))
        .resizable(false)
        .transient_for(&ui.window)
        .content(&tv)
        .build();
    w.add_css_class("about-win");
    let keys = gtk::EventControllerKey::new();
    let w3 = w.clone();
    keys.connect_key_pressed(move |_, k, _, _| {
        if k == gtk::gdk::Key::Escape {
            w3.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    w.add_controller(keys);
    w.connect_close_request(|_| {
        OPEN.with(|o| o.borrow_mut().take());
        glib::Propagation::Proceed
    });
    OPEN.with(|o| *o.borrow_mut() = Some(w.clone()));
    w.present();
}
