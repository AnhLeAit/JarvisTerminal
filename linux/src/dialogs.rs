//! Cài đặt (AdwPreferencesDialog), sửa lệnh mở trợ lý (AdwAlertDialog), mời cà phê và giới thiệu.

use crate::ui::Ui;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use jarvis_backend::engine::AgentView;
use std::rc::Rc;

pub(crate) const EMAIL: &str = "anhle.ait@gmail.com";
const PHONE: &str = "0838059792";
pub(crate) const NAME: &str = "LÊ NGỌC ANH";
const WISE_URL: &str = "https://wise.com/pay/me/ngocl293";
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

fn texture(bytes: &'static [u8]) -> Option<gdk::Texture> {
    gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok()
}

fn copy(w: &impl IsA<gtk::Widget>, text: &str) {
    w.clipboard().set_text(text);
}

fn open_uri(ui: &Ui, uri: &str) {
    gtk::UriLauncher::new(uri).launch(Some(&ui.window), None::<&gio::Cancellable>, |_| {});
}

/// Ảnh QR rộng đúng `width` px. GtkPicture tự báo kích thước thật của ảnh (744 px) làm bảng phình to,
/// nên bọc trong AdwClamp và cho phép thu nhỏ.
fn qr(t: &gdk::Texture, width: i32) -> gtk::Widget {
    let pic = gtk::Picture::for_paintable(t);
    pic.set_can_shrink(true);
    pic.set_content_fit(gtk::ContentFit::Contain);
    pic.set_size_request(width, width * t.height() / t.width().max(1));
    pic.add_css_class("qr");
    adw::Clamp::builder().maximum_size(width).tightening_threshold(width).child(&pic).halign(gtk::Align::Center).build().upcast()
}

/// Nút ly cà phê động và thẻ mời cà phê (MoMo / VietQR hoặc Wise), dựng lại khi đổi ngôn ngữ.
pub fn build_coffee(ui: &Rc<Ui>, btn: &gtk::MenuButton) {
    btn.set_child(Some(&crate::coffee_icon::new()));
    btn.set_tooltip_text(Some(&ui.tr("Mời mình ly cà phê", "Buy me a coffee")));

    // Rộng 340 như CoffeeView của bản macOS (308 + lề 16 mỗi bên).
    let outer = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).width_request(308).margin_top(16).margin_bottom(16).margin_start(16).margin_end(16).build();
    outer.append(&gtk::Label::builder().label(format!("☕ {}", ui.tr("Mời mình ly cà phê", "Buy me a coffee"))).xalign(0.0).css_classes(["heading"]).build());
    outer.append(
        &gtk::Label::builder()
            .label(ui.tr(
                "Mình làm app này để bạn không phải làm nó nữa. Nếu bạn thấy thích những gì mình đang làm, hãy mời mình một ly cà phê nhé. Cảm ơn bạn rất nhiều!",
                "I built this so you don’t have to. If you like what I’m doing, feel free to buy me a coffee. Thank you so much!",
            ))
            .wrap(true)
            .xalign(0.0)
            .max_width_chars(44)
            .build(),
    );

    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vhomogeneous(false).build();
    let switcher = gtk::StackSwitcher::builder().stack(&stack).halign(gtk::Align::Center).build();
    outer.append(&switcher);

    // MoMo / VietQR
    let momo = gtk::Box::new(gtk::Orientation::Vertical, 10);
    if let Some(t) = texture(include_bytes!("../../Resources/MomoQR.png")) {
        momo.append(&qr(&t, 230));
    }
    momo.append(&gtk::Label::builder().label(ui.tr("Quét bằng MoMo hoặc app ngân hàng (VietQR)", "Scan with MoMo or any banking app (VietQR)")).wrap(true).justify(gtk::Justification::Center).css_classes(["caption", "dim-label"]).build());
    let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).css_classes(["card", "pad"]).build();
    card.append(&gtk::Label::builder().label("MoMo").xalign(0.0).css_classes(["caption", "dim-label"]).build());
    card.append(&gtk::Label::builder().label(PHONE).xalign(0.0).selectable(true).css_classes(["title-2", "monospace"]).build());
    card.append(&gtk::Label::builder().label(NAME).xalign(0.0).css_classes(["heading"]).build());
    momo.append(&card);
    let copy_phone = gtk::Button::with_label(&ui.tr("Sao chép số MoMo", "Copy MoMo number"));
    let done = ui.tr("Đã sao chép ✓", "Copied ✓");
    let d = done.clone();
    copy_phone.connect_clicked(move |b| {
        copy(b, PHONE);
        b.set_label(&d);
    });
    momo.append(&copy_phone);
    stack.add_titled(&momo, Some("momo"), "MoMo");

    // Wise
    let wise = gtk::Box::new(gtk::Orientation::Vertical, 10);
    if let Some(t) = texture(include_bytes!("../../Resources/WiseQR.png")) {
        wise.append(&qr(&t, 200));
    }
    wise.append(&gtk::Label::builder().label(ui.tr("Quét bằng điện thoại, hoặc trả từ tài khoản Wise", "Scan with your phone, or pay from your Wise account")).wrap(true).justify(gtk::Justification::Center).css_classes(["caption", "dim-label"]).build());
    let row = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    let open = gtk::Button::with_label(&ui.tr("Mở Wise", "Open Wise"));
    open.add_css_class("suggested-action");
    let w = Rc::downgrade(ui);
    open.connect_clicked(move |_| {
        if let Some(ui) = w.upgrade() {
            open_uri(&ui, WISE_URL);
        }
    });
    let copy_link = gtk::Button::with_label(&ui.tr("Sao chép link", "Copy link"));
    let d = done.clone();
    copy_link.connect_clicked(move |b| {
        copy(b, WISE_URL);
        b.set_label(&d);
    });
    row.append(&open);
    row.append(&copy_link);
    wise.append(&row);
    stack.add_titled(&wise, Some("wise"), "Wise");
    outer.append(&stack);

    outer.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    outer.append(&gtk::Label::builder().label(ui.tr("Góp ý / phản hồi", "Feedback / contact")).xalign(0.0).css_classes(["caption", "dim-label"]).build());
    outer.append(&gtk::Label::builder().label(EMAIL).xalign(0.0).selectable(true).css_classes(["monospace"]).build());
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let copy_mail = gtk::Button::with_label(&ui.tr("Sao chép email", "Copy email"));
    copy_mail.connect_clicked(move |b| {
        copy(b, EMAIL);
        b.set_label(&done);
    });
    let send = gtk::Button::with_label(&ui.tr("Gửi email", "Send email"));
    let w = Rc::downgrade(ui);
    send.connect_clicked(move |_| {
        if let Some(ui) = w.upgrade() {
            open_uri(&ui, &format!("mailto:{EMAIL}?subject=JarvisTerminal%20feedback"));
        }
    });
    row.append(&copy_mail);
    row.append(&send);
    outer.append(&row);

    // Mũi tên chỉ vào nút Coffee, nền đặc giống bảng cài đặt ⚙.
    let pop = gtk::Popover::builder().child(&outer).has_arrow(true).position(gtk::PositionType::Top).css_classes(["settings-pop"]).build();
    btn.set_popover(Some(&pop));
}

fn scale_row(title: &str, icon: &str, min: f64, max: f64, value: f64, on: impl Fn(f64) + 'static) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(title).build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 0.05);
    s.set_value(value);
    s.set_width_request(180);
    s.set_draw_value(false);
    s.set_valign(gtk::Align::Center);
    s.connect_value_changed(move |s| on(s.value()));
    row.add_suffix(&s);
    row
}

fn combo_row(title: &str, icon: &str, items: &[String], selected: usize, on: impl Fn(u32) + 'static) -> adw::ComboRow {
    let model = gtk::StringList::new(&items.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let row = adw::ComboRow::builder().title(title).model(&model).selected(selected as u32).build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    row.connect_selected_notify(move |r| on(r.selected()));
    row
}

/// Màu nền có sẵn cho terminal ("" = đen / trắng theo giao diện).
const TERM_BG_PRESETS: [(&str, &str, &str); 8] = [
    ("", "Theo giao diện", "Match appearance"),
    ("#000000", "Đen", "Black"),
    ("#1E1E1E", "Xám đậm", "Charcoal"),
    ("#282A36", "Tím than", "Midnight"),
    ("#002B36", "Xanh đêm", "Deep teal"),
    ("#0C2340", "Xanh navy", "Navy"),
    ("#FDF6E3", "Giấy cũ", "Paper"),
    ("#FFFFFF", "Trắng", "White"),
];

thread_local! {
    /// Hộp chọn màu tuỳ ý đang mở (dùng chung cho popover và cửa sổ Cài đặt): huỷ để đóng nó.
    static COLOR_DIALOG: std::cell::RefCell<Option<gio::Cancellable>> = const { std::cell::RefCell::new(None) };
}

/// Đóng hộp chọn màu tuỳ ý nếu đang mở.
fn close_color_dialog() {
    if let Some(c) = COLOR_DIALOG.with(|d| d.borrow_mut().take()) {
        c.cancel();
    }
}

fn hex_rgb(h: &str) -> Option<(f64, f64, f64)> {
    let h = h.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6)?;
    Some((((v >> 16) & 0xff) as f64 / 255.0, ((v >> 8) & 0xff) as f64 / 255.0, (v & 0xff) as f64 / 255.0))
}

/// Chọn màu nền terminal: ô màu có sẵn + nút chọn màu tuỳ ý (như bản macOS).
pub(crate) fn term_bg_picker(ui: &Rc<Ui>) -> gtk::Box {
    let current = Rc::new(std::cell::RefCell::new(ui.engine.borrow().snapshot().settings.term_bg.to_uppercase()));
    let bx = gtk::Box::builder().spacing(4).valign(gtk::Align::Center).build();
    let swatches: Rc<std::cell::RefCell<Vec<gtk::DrawingArea>>> = Rc::default();
    // Màu đang hiện: màu đã chọn, hoặc đen / trắng theo giao diện.
    let shown = |hex: &str, dark: bool| hex_rgb(hex).unwrap_or(if dark { (0.0, 0.0, 0.0) } else { (1.0, 1.0, 1.0) });
    let apply: Rc<dyn Fn(String)> = {
        let (w, current, swatches) = (Rc::downgrade(ui), current.clone(), swatches.clone());
        Rc::new(move |hex: String| {
            let Some(ui) = w.upgrade() else { return };
            ui.engine.borrow_mut().set_term_bg(&hex);
            ui.refresh();
            *current.borrow_mut() = hex.to_uppercase();
            for s in swatches.borrow().iter() {
                s.queue_draw();
            }
        })
    };
    for (hex, vi, en) in TERM_BG_PRESETS {
        let area = gtk::DrawingArea::builder().content_width(24).content_height(24).build();
        let cur = current.clone();
        area.set_draw_func(move |a, cr, w, h| {
            let (cx, cy, r) = (w as f64 / 2.0, h as f64 / 2.0, 9.0);
            let pi = std::f64::consts::PI;
            if hex.is_empty() {
                // "Theo giao diện": nửa trắng nửa đen.
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.arc(cx, cy, r, -pi / 2.0, pi / 2.0);
                let _ = cr.fill();
                cr.set_source_rgb(0.0, 0.0, 0.0);
                cr.arc(cx, cy, r, pi / 2.0, 3.0 * pi / 2.0);
                let _ = cr.fill();
            } else if let Some((rr, gg, bb)) = hex_rgb(hex) {
                cr.set_source_rgb(rr, gg, bb);
                cr.arc(cx, cy, r, 0.0, 2.0 * pi);
                let _ = cr.fill();
            }
            let fg = a.color();
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.25);
            cr.set_line_width(1.0);
            cr.arc(cx, cy, r - 0.5, 0.0, 2.0 * pi);
            let _ = cr.stroke();
            if *cur.borrow() == hex {
                cr.set_source_rgb(0.21, 0.52, 0.89);
                cr.set_line_width(2.0);
                cr.arc(cx, cy, r + 2.0, 0.0, 2.0 * pi);
                let _ = cr.stroke();
            }
        });
        let btn = gtk::Button::builder().child(&area).css_classes(["flat", "circular"]).tooltip_text(ui.tr(vi, en)).build();
        btn.set_valign(gtk::Align::Center);
        let apply = apply.clone();
        btn.connect_clicked(move |_| {
            close_color_dialog(); // chọn ô có sẵn: đóng hộp chọn màu tuỳ ý nếu đang mở
            apply(hex.to_string())
        });
        swatches.borrow_mut().push(area);
        bx.append(&btn);
    }
    // Màu tuỳ ý: hộp chọn màu gắn với cửa sổ chính (modal) nên hiện giữa cửa sổ, không trôi lung tung.
    let area = gtk::DrawingArea::builder().content_width(24).content_height(24).build();
    let cur = current.clone();
    area.set_draw_func(move |a, cr, w, h| {
        let (cx, cy, r) = (w as f64 / 2.0, h as f64 / 2.0, 9.0);
        let pi = std::f64::consts::PI;
        // Vòng cầu vồng: 6 múi màu.
        let cols = [(1.0, 0.0, 0.0), (1.0, 1.0, 0.0), (0.0, 0.8, 0.0), (0.0, 0.9, 0.9), (0.0, 0.3, 1.0), (0.7, 0.0, 0.9)];
        for (i, (rr, gg, bb)) in cols.iter().enumerate() {
            let a0 = -pi / 2.0 + i as f64 * pi / 3.0;
            cr.move_to(cx, cy);
            cr.arc(cx, cy, r, a0, a0 + pi / 3.0);
            cr.close_path();
            cr.set_source_rgb(*rr, *gg, *bb);
            let _ = cr.fill();
        }
        let fg = a.color();
        cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.25);
        cr.set_line_width(1.0);
        cr.arc(cx, cy, r - 0.5, 0.0, 2.0 * pi);
        let _ = cr.stroke();
        let c = cur.borrow();
        if !TERM_BG_PRESETS.iter().any(|p| p.0 == c.as_str()) {
            cr.set_source_rgb(0.21, 0.52, 0.89);
            cr.set_line_width(2.0);
            cr.arc(cx, cy, r + 2.0, 0.0, 2.0 * pi);
            let _ = cr.stroke();
        }
    });
    swatches.borrow_mut().push(area.clone());
    let custom = gtk::Button::builder().child(&area).css_classes(["flat", "circular"]).tooltip_text(ui.tr("Màu khác…", "Other color…")).valign(gtk::Align::Center).build();
    let w = Rc::downgrade(ui);
    custom.connect_clicked(move |_| {
        let Some(ui) = w.upgrade() else { return };
        let (r, g, b) = shown(&current.borrow(), ui.engine.borrow().snapshot().dark);
        let dlg = gtk::ColorDialog::builder().with_alpha(false).modal(true).title(ui.tr("Màu nền terminal", "Terminal background")).build();
        let apply = apply.clone();
        close_color_dialog();
        let cancel = gio::Cancellable::new();
        COLOR_DIALOG.with(|d| *d.borrow_mut() = Some(cancel.clone()));
        let mine = cancel.clone();
        dlg.choose_rgba(Some(&ui.window), Some(&gdk::RGBA::new(r as f32, g as f32, b as f32, 1.0)), Some(&cancel), move |res| {
            // Chỉ gỡ nếu vẫn là hộp này (hộp cũ bị huỷ có thể báo về sau khi hộp mới đã mở).
            COLOR_DIALOG.with(|d| {
                let mut d = d.borrow_mut();
                if d.as_ref() == Some(&mine) {
                    *d = None;
                }
            });
            if let Ok(c) = res {
                let to = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
                apply(format!("#{:02X}{:02X}{:02X}", to(c.red()), to(c.green()), to(c.blue())));
            }
        });
    });
    bx.append(&custom);
    bx
}

/// Bảng cài đặt dạng popover có mũi tên chỉ vào nút ⚙ (như SettingsView của bản macOS, 360×560).
pub fn show_settings(ui: &Rc<Ui>, anchor: &impl IsA<gtk::Widget>) {
    let s = ui.engine.borrow().snapshot();
    let set = s.settings.clone();
    let dlg = gtk::Popover::builder().has_arrow(true).position(gtk::PositionType::Top).css_classes(["settings-pop"]).build();
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_start(16).margin_end(16).margin_bottom(16).build();
    let head = gtk::Box::builder().margin_start(22).margin_end(14).margin_top(14).margin_bottom(8).build();
    head.append(&gtk::Label::builder().label(ui.tr("Cài đặt", "Settings")).xalign(0.0).hexpand(true).css_classes(["title-3"]).build());
    let info = gtk::Button::builder().icon_name("jarvis-info-symbolic").css_classes(["flat", "circular"]).tooltip_text(ui.tr(&format!("Giới thiệu JarvisTerminal {VERSION}"), &format!("About JarvisTerminal {VERSION}"))).build();
    let (w, d) = (Rc::downgrade(ui), dlg.clone());
    info.connect_clicked(move |_| {
        if let Some(ui) = w.upgrade() {
            d.popdown();
            show_about(&ui);
        }
    });
    head.append(&info);
    let scroll = gtk::ScrolledWindow::builder().child(&page).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(360).height_request(560).build();
    col.append(&head);
    col.append(&scroll);
    dlg.set_child(Some(&col));

    macro_rules! with_engine {
        ($ui:expr, |$e:ident| $body:expr) => {{
            let w = Rc::downgrade($ui);
            move |v| {
                if let Some(ui) = w.upgrade() {
                    {
                        let mut $e = ui.engine.borrow_mut();
                        #[allow(clippy::redundant_closure_call)]
                        ($body)(v);
                    }
                    ui.refresh();
                }
            }
        }};
    }

    // Chung
    let general = adw::PreferencesGroup::new();
    general.add(&combo_row(&ui.tr("Ngôn ngữ", "Language"), "jarvis-globe-symbolic", &["Tiếng Việt".into(), "English".into()], if set.lang == "en" { 1 } else { 0 }, with_engine!(ui, |e| |i: u32| e.set_lang(if i == 1 { "en" } else { "vi" }))));
    let agents: Vec<(String, String)> = s.agents.iter().map(|a| (a.id.clone(), a.title.clone())).collect();
    let sel = agents.iter().position(|a| a.0 == set.default_agent).unwrap_or(0);
    let ids: Vec<String> = agents.iter().map(|a| a.0.clone()).collect();
    general.add(&combo_row(&ui.tr("Trợ lý mặc định", "Default agent"), "jarvis-wand-symbolic", &agents.iter().map(|a| a.1.clone()).collect::<Vec<_>>(), sel, with_engine!(ui, |e| |i: u32| {
        if let Some(id) = ids.get(i as usize) {
            e.set_default_agent(id)
        }
    })));
    let themes = ["system", "dark", "light"];
    general.add(&combo_row(
        &ui.tr("Giao diện", "Appearance"),
        "jarvis-contrast-symbolic",
        &[ui.tr("Theo hệ thống", "System"), ui.tr("Tối", "Dark"), ui.tr("Sáng", "Light")],
        themes.iter().position(|t| *t == set.theme).unwrap_or(0),
        with_engine!(ui, |e| |i: u32| e.set_theme(themes[(i as usize).min(2)])),
    ));
    let bg_row = adw::ActionRow::builder().title(ui.tr("Nền terminal", "Terminal background")).build();
    bg_row.add_prefix(&gtk::Image::from_icon_name("jarvis-contrast-symbolic"));
    general.add(&bg_row);
    let picker = term_bg_picker(ui);
    picker.set_margin_top(6);
    picker.set_margin_bottom(6);
    picker.set_margin_start(12);
    general.add(&picker);
    page.append(&general);

    // Giọng đọc
    let voice = adw::PreferencesGroup::builder().title(ui.tr("Giọng đọc", "Voice")).build();
    let engine_label = ui.speech.borrow().engine.label();
    voice.set_description(Some(&if engine_label.is_empty() {
        ui.tr("Chưa có giọng đọc: cài speech-dispatcher (vd: sudo apt install speech-dispatcher) hoặc espeak-ng.", "No voice found: install speech-dispatcher (e.g. sudo apt install speech-dispatcher) or espeak-ng.")
    } else {
        ui.tr(&format!("Đang dùng: {engine_label}"), &format!("Using: {engine_label}"))
    }));
    let mute = adw::SwitchRow::builder().title(ui.tr("Tắt tiếng", "Mute")).active(set.muted).build();
    mute.add_prefix(&gtk::Image::from_icon_name("jarvis-speaker-slash-symbolic"));
    mute.connect_active_notify(with_engine!(ui, |e| |r: &adw::SwitchRow| e.set_muted(r.is_active())));
    voice.add(&mute);
    voice.add(&scale_row(&ui.tr("Âm lượng", "Volume"), "jarvis-speaker-3-symbolic", 0.0, 1.0, set.volume as f64, with_engine!(ui, |e| |v: f64| e.set_volume(v as f32))));
    voice.add(&scale_row(&ui.tr("Tốc độ đọc", "Speech rate"), "jarvis-gauge-symbolic", 0.2, 0.9, set.rate as f64, with_engine!(ui, |e| |v: f64| e.set_rate(v as f32))));
    let test = adw::ActionRow::builder().title(ui.tr("Thử giọng", "Test voice")).activatable(true).build();
    test.add_prefix(&gtk::Image::from_icon_name("jarvis-play-symbolic"));
    let w = Rc::downgrade(ui);
    test.connect_activated(move |_| {
        if let Some(ui) = w.upgrade() {
            let (lang, rate, vol) = {
                let s = ui.engine.borrow().snapshot();
                (s.settings.lang, s.settings.rate, s.settings.volume)
            };
            let t = if lang == "vi" { "Xin chào, tôi là JarvisTerminal." } else { "Hello, I am JarvisTerminal." };
            ui.speech.borrow_mut().speak(t, &lang, rate, vol);
        }
    });
    voice.add(&test);
    page.append(&voice);

    // Hành vi
    let behavior = adw::PreferencesGroup::builder().title(ui.tr("Hành vi", "Behavior")).build();
    let alert = adw::SwitchRow::builder()
        .title(ui.tr("Tự báo khi CLI hỏi / xong việc", "Announce prompts and completion"))
        .subtitle(ui.tr("Đọc câu hỏi xin quyền và báo khi trợ lý làm xong", "Read permission prompts aloud and say when the agent is done"))
        .active(set.alert_prompts)
        .build();
    alert.add_prefix(&gtk::Image::from_icon_name("jarvis-bell-symbolic"));
    alert.connect_active_notify(with_engine!(ui, |e| |r: &adw::SwitchRow| e.set_alert_prompts(r.is_active())));
    behavior.add(&alert);
    let flash = adw::SwitchRow::builder()
        .title(ui.tr("Hiệu ứng phím vừa nhấn", "Key press animation"))
        .subtitle(ui.tr("Hiện phím vừa nhấn giữa ô terminal đang gõ", "Show the key you just pressed in the middle of the terminal pane"))
        .active(set.show_key_flash)
        .build();
    flash.add_prefix(&gtk::Image::from_icon_name("jarvis-keyboard-symbolic"));
    flash.connect_active_notify(with_engine!(ui, |e| |r: &adw::SwitchRow| e.set_show_key_flash(r.is_active())));
    behavior.add(&flash);
    behavior.add(&scale_row(&ui.tr("Độ trong suốt terminal", "Terminal opacity"), "jarvis-contrast-symbolic", 0.1, 1.0, set.term_alpha as f64, with_engine!(ui, |e| |v: f64| e.set_term_alpha(v as f32))));
    page.append(&behavior);

    // Thư mục
    let folder = adw::PreferencesGroup::builder().title(ui.tr("Thư mục làm việc", "Working folder")).build();
    let frow = adw::ActionRow::builder().title(s.work_dir_label.clone()).subtitle(set.work_dir.clone()).subtitle_selectable(true).build();
    frow.add_prefix(&gtk::Image::from_icon_name("jarvis-folder-symbolic"));
    let choose = gtk::Button::builder().label(ui.tr("Chọn…", "Choose…")).valign(gtk::Align::Center).build();
    let (w, d) = (Rc::downgrade(ui), dlg.clone());
    choose.connect_clicked(move |_| {
        if let Some(ui) = w.upgrade() {
            d.popdown();
            ui.engine.borrow_mut().request_pick_folder();
            ui.refresh();
        }
    });
    frow.add_suffix(&choose);
    folder.add(&frow);
    page.append(&folder);

    // Mở cửa sổ cài đặt đầy đủ (như “Tất cả cài đặt…” của bản macOS).
    let all = gtk::Button::builder().label(ui.tr("Tất cả cài đặt…", "All Settings…")).css_classes(["flat", "link-btn"]).halign(gtk::Align::Center).build();
    let (w, d) = (Rc::downgrade(ui), dlg.clone());
    all.connect_clicked(move |_| {
        if let Some(ui) = w.upgrade() {
            d.popdown();
            crate::settings_window::show(&ui, crate::settings_window::Pane::General);
        }
    });

    // Giới thiệu
    let about = adw::PreferencesGroup::new();
    let arow = adw::ActionRow::builder().title(ui.tr("Giới thiệu JarvisTerminal", "About JarvisTerminal")).subtitle(VERSION).activatable(true).build();
    arow.add_prefix(&gtk::Image::from_icon_name("jarvis-info-symbolic"));
    let w = Rc::downgrade(ui);
    let d = dlg.clone();
    arow.connect_activated(move |_| {
        if let Some(ui) = w.upgrade() {
            d.popdown();
            show_about(&ui);
        }
    });
    about.add(&arow);
    page.append(&about);
    page.append(&all);

    dlg.set_parent(anchor);
    // Giữ bảng trong cửa sổ: dời sang trái nếu nút nằm sát mép phải (mũi tên vẫn chỉ vào nút).
    let half = 360.0 / 2.0 + 2.0;
    if let Some(p) = anchor.compute_point(&ui.window, &gtk::graphene::Point::new(anchor.width() as f32 / 2.0, 0.0)) {
        let right = ui.window.width() as f32 - 12.0;
        let over = p.x() + half - right;
        if over > 0.0 {
            dlg.set_offset(-(over.round() as i32), 0);
        }
    }
    // Dựng lại mỗi lần mở để luôn đúng giá trị hiện tại; đóng thì gỡ ra.
    dlg.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    dlg.popup();
}

pub fn show_about(ui: &Rc<Ui>) {
    crate::about::show(ui);
}

/// Thêm (agent = None) hoặc sửa một lệnh mở trợ lý AI.
pub fn edit_agent(ui: &Rc<Ui>, agent: Option<&AgentView>) {
    let dlg = adw::AlertDialog::builder().heading(ui.tr("Lệnh mở trợ lý AI", "AI assistant launcher")).build();
    let group = adw::PreferencesGroup::new();
    let title = adw::EntryRow::builder().title(ui.tr("Tên (vd: Claude)", "Name (e.g. Claude)")).build();
    let voice = adw::EntryRow::builder().title(ui.tr("Câu gọi (vd: Open Claude)", "Phrase (e.g. Open Claude)")).build();
    let command = adw::EntryRow::builder().title(ui.tr("Lệnh (vd: claude)", "Command (e.g. claude)")).build();
    command.add_css_class("monospace");
    if let Some(a) = agent {
        title.set_text(&a.title);
        voice.set_text(&a.voice);
        command.set_text(&a.command);
    }
    group.add(&title);
    group.add(&voice);
    group.add(&command);
    let col = gtk::Box::new(gtk::Orientation::Vertical, 10);
    col.append(&group);
    col.append(
        &gtk::Label::builder()
            .label(ui.tr("Gõ câu gọi vào ô lệnh hoặc chọn trong menu ✦ để chạy lệnh này trong terminal.", "Type the phrase in the command box or pick it from the ✦ menu to run this command in the terminal."))
            .wrap(true)
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build(),
    );
    dlg.set_extra_child(Some(&col));
    dlg.add_response("cancel", &ui.tr("Huỷ", "Cancel"));
    if agent.is_some() {
        dlg.add_response("delete", &ui.tr("Xoá", "Delete"));
        dlg.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    }
    dlg.add_response("save", &ui.tr("Lưu", "Save"));
    dlg.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("save"));
    dlg.set_close_response("cancel");
    let valid = {
        let (t, c, d) = (title.clone(), command.clone(), dlg.clone());
        move || d.set_response_enabled("save", !t.text().trim().is_empty() && !c.text().trim().is_empty())
    };
    valid();
    let v = valid.clone();
    title.connect_changed(move |_| v());
    command.connect_changed(move |_| valid());

    let id = agent.map(|a| a.id.clone()).unwrap_or_default();
    let w = Rc::downgrade(ui);
    dlg.connect_response(None, move |_, r| {
        let Some(ui) = w.upgrade() else { return };
        match r {
            "save" => ui.engine.borrow_mut().save_agent(&id, &title.text(), &command.text(), &voice.text()),
            "delete" => ui.engine.borrow_mut().delete_agent(&id),
            _ => return,
        }
        ui.refresh();
    });
    dlg.present(Some(&ui.window));
}

/// Đóng một tab (nút × trên tab, Ctrl+W): tab đang chạy trợ lý thì hỏi trước, không thì đóng luôn.
pub fn confirm_close_tab(ui: &Rc<Ui>, i: usize) {
    let Some(t) = ui.engine.borrow().snapshot().tabs.into_iter().nth(i) else { return };
    if !t.running {
        ui.tab_closing(i);
        ui.engine.borrow_mut().close_tab(i);
        ui.refresh_force();
        return;
    }
    let body = ui.tr("Phiên trợ lý đang chạy trong tab này sẽ bị dừng.", "The assistant session running in this tab will be stopped.");
    let dlg = adw::AlertDialog::builder()
        .heading(ui.tr(&format!("Đóng tab “{}”?", t.title), &format!("Close tab “{}”?", t.title)))
        .body(body)
        .build();
    dlg.add_response("cancel", &ui.tr("Huỷ", "Cancel"));
    dlg.add_response("close", &ui.tr("Đóng tab", "Close Tab"));
    dlg.set_response_appearance("close", adw::ResponseAppearance::Destructive);
    dlg.set_default_response(Some("close"));
    dlg.set_close_response("cancel");
    let w = Rc::downgrade(ui);
    dlg.connect_response(None, move |_, r| {
        let Some(ui) = w.upgrade() else { return };
        if r == "close" {
            ui.tab_closing(i);
            ui.engine.borrow_mut().close_tab(i);
        }
        ui.refresh_force();
    });
    dlg.present(Some(&ui.window));
}
