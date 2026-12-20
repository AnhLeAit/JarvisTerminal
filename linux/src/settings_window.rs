//! Cửa sổ Cài đặt đầy đủ (Ctrl+,), cùng cấu trúc với SettingsWindow.swift của bản macOS:
//! thanh bên có ô tìm kiếm, chia nhóm Ứng dụng / Tích hợp / Khác, bên phải là các nhóm cài đặt
//! với ô icon màu như System Settings. Bảng ⚙ trong cửa sổ chính vẫn giữ các cài đặt hay dùng.

use crate::dialogs;
use crate::ui::Ui;
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    General,
    Voice,
    Microphone,
    Agents,
    Offline,
    Advanced,
    About,
}

impl Pane {
    const ALL: [Pane; 7] = [Pane::General, Pane::Voice, Pane::Microphone, Pane::Agents, Pane::Offline, Pane::Advanced, Pane::About];

    fn icon(self) -> &'static str {
        match self {
            Pane::General => "gear",
            Pane::Voice => "speaker-2",
            Pane::Microphone => "mic",
            Pane::Agents => "wand",
            Pane::Offline => "download",
            Pane::Advanced => "gears",
            Pane::About => "info",
        }
    }

    fn color(self) -> &'static str {
        match self {
            Pane::General | Pane::Advanced => "gray",
            Pane::Voice => "pink",
            Pane::Microphone => "orange",
            Pane::Agents => "purple",
            Pane::Offline => "blue",
            Pane::About => "teal",
        }
    }

    fn title(self, ui: &Ui) -> String {
        match self {
            Pane::General => ui.tr("Chung", "General"),
            Pane::Voice => ui.tr("Giọng đọc", "Voice"),
            Pane::Microphone => ui.tr("Micro", "Microphone"),
            Pane::Agents => ui.tr("Trợ lý AI", "AI Agents"),
            Pane::Offline => ui.tr("Thành phần offline", "Offline Components"),
            Pane::Advanced => ui.tr("Nâng cao", "Advanced"),
            Pane::About => ui.tr("Giới thiệu", "About"),
        }
    }

    /// Từ khoá cho ô tìm kiếm (cả Việt lẫn Anh).
    fn keywords(self) -> &'static str {
        match self {
            Pane::General => "ngôn ngữ language giao diện theme dark light tối sáng màu nền background color login khởi động thư mục folder độ trong opacity báo alert phím key hiệu ứng animation flash",
            Pane::Voice => "giọng đọc voice tốc độ rate âm lượng volume tắt tiếng mute thử test speech-dispatcher espeak",
            Pane::Microphone => "micro microphone mic quyền permission",
            Pane::Agents => "trợ lý agent kiro claude lệnh command",
            Pane::Offline => "offline phowhisper vieneu tải download cài install",
            Pane::Advanced => "nâng cao advanced lệnh commands phím tắt shortcuts",
            Pane::About => "giới thiệu about phiên bản version",
        }
    }

    fn group(self) -> usize {
        match self {
            Pane::General | Pane::Voice | Pane::Microphone => 0,
            Pane::Agents | Pane::Offline => 1,
            Pane::Advanced | Pane::About => 2,
        }
    }
}

struct Win {
    ui: Weak<Ui>,
    window: adw::Window,
    split: adw::NavigationSplitView,
    content: adw::NavigationPage,
    sidebar: gtk::ListBox,
    search: gtk::SearchEntry,
    pane: std::cell::Cell<Pane>,
    lang: RefCell<String>,
    // Lịch sử điều hướng giữa các mục, cho nút ‹ › như System Settings của macOS.
    back: RefCell<Vec<Pane>>,
    forward: RefCell<Vec<Pane>>,
    me: RefCell<Weak<Win>>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Win>>> = const { RefCell::new(None) };
}

/// Ô vuông bo góc có màu + biểu tượng trắng, giống IconTile của bản macOS.
pub fn tile(icon: &str, color: &str, size: i32) -> gtk::Widget {
    let img = gtk::Image::from_icon_name(&format!("jarvis-{icon}-symbolic"));
    img.set_pixel_size((size as f64 * 0.56).round() as i32);
    let b = gtk::Box::builder().width_request(size).height_request(size).halign(gtk::Align::Center).valign(gtk::Align::Center).hexpand(false).vexpand(false).css_classes(["tile", &format!("tile-{color}")]).build();
    img.set_hexpand(true);
    img.set_vexpand(true);
    img.set_halign(gtk::Align::Center);
    img.set_valign(gtk::Align::Center);
    b.append(&img);
    if size <= 22 {
        b.add_css_class("tile-small");
    }
    b.upcast()
}

/// Một dòng cài đặt: icon, tiêu đề, mô tả ngắn, điều khiển bên phải.
fn row(icon: &str, color: &str, title: &str, detail: Option<&str>, control: Option<&gtk::Widget>) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).build();
    if let Some(d) = detail {
        r.set_subtitle(&glib::markup_escape_text(d));
    }
    r.add_prefix(&tile(icon, color, 28));
    if let Some(c) = control {
        c.set_valign(gtk::Align::Center);
        r.add_suffix(c);
    }
    r
}

/// Hàng có control rộng (vd dãy ô màu): tiêu đề + mô tả ở trên, control xuống dòng dưới, thẳng hàng với tiêu đề.
/// Đặt control bên phải như `row` thì nó chiếm hết chỗ, tiêu đề bị ép thành từng chữ một dòng.
fn wide_row(icon: &str, color: &str, title: &str, detail: Option<&str>, control: &gtk::Widget) -> gtk::ListBoxRow {
    let head = gtk::Box::builder().spacing(12).build();
    head.append(&tile(icon, color, 28));
    let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).valign(gtk::Align::Center).hexpand(true).build();
    texts.append(&gtk::Label::builder().label(title).xalign(0.0).wrap(true).css_classes(["title"]).build());
    if let Some(d) = detail {
        texts.append(&gtk::Label::builder().label(d).xalign(0.0).wrap(true).css_classes(["subtitle", "dim-label"]).build());
    }
    head.append(&texts);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_start(12)
        .margin_end(12)
        .margin_top(10)
        .margin_bottom(10)
        .build();
    body.append(&head);
    // Thẳng cột với tiêu đề: bỏ qua ô biểu tượng 28 + khoảng cách 12.
    control.set_margin_start(40);
    control.set_halign(gtk::Align::Start);
    body.append(control);
    gtk::ListBoxRow::builder().child(&body).activatable(false).selectable(false).build()
}

fn group(title: Option<&str>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    if let Some(t) = title {
        g.set_title(&glib::markup_escape_text(t));
    }
    g
}

fn switch(on: bool, changed: impl Fn(bool) + 'static) -> gtk::Widget {
    let s = gtk::Switch::builder().active(on).valign(gtk::Align::Center).build();
    s.connect_active_notify(move |s| changed(s.is_active()));
    s.upcast()
}

fn slider(min: f64, max: f64, v: f64, width: i32, changed: impl Fn(f64) + 'static) -> gtk::Widget {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 0.01);
    s.set_value(v);
    s.set_width_request(width);
    s.set_draw_value(false);
    s.connect_value_changed(move |s| changed(s.value()));
    s.upcast()
}

fn dropdown(items: &[String], selected: usize, changed: impl Fn(u32) + 'static) -> gtk::Widget {
    let d = gtk::DropDown::from_strings(&items.iter().map(String::as_str).collect::<Vec<_>>());
    d.set_selected(selected as u32);
    d.connect_selected_notify(move |d| changed(d.selected()));
    d.upcast()
}

fn button(label: &str, clicked: impl Fn() + 'static) -> gtk::Widget {
    let b = gtk::Button::with_label(label);
    b.connect_clicked(move |_| clicked());
    b.upcast()
}

/// Các nút chọn liền nhau (như Picker .segmented của bản macOS).
fn segmented(items: &[String], selected: usize, changed: impl Fn(usize) + 'static) -> gtk::Widget {
    let b = gtk::Box::builder().css_classes(["linked"]).build();
    let changed = Rc::new(changed);
    let mut first: Option<gtk::ToggleButton> = None;
    for (i, t) in items.iter().enumerate() {
        let tb = gtk::ToggleButton::with_label(t);
        if let Some(f) = &first {
            tb.set_group(Some(f));
        } else {
            first = Some(tb.clone());
        }
        tb.set_active(i == selected);
        let c = changed.clone();
        tb.connect_toggled(move |tb| {
            if tb.is_active() {
                c(i)
            }
        });
        b.append(&tb);
    }
    b.upcast()
}

// ---------- Mở khi đăng nhập (XDG autostart) ----------
fn autostart_file() -> std::path::PathBuf {
    glib::user_config_dir().join("autostart").join("dev.jarvis.JarvisTerminal.desktop")
}

fn set_autostart(on: bool) -> Result<(), String> {
    let f = autostart_file();
    if !on {
        return match std::fs::remove_file(&f) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=JarvisTerminal\nExec=\"{}\"\nIcon=dev.jarvis.JarvisTerminal\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    );
    std::fs::write(&f, body).map_err(|e| e.to_string())
}

fn home_tilde(p: &str) -> String {
    let home = glib::home_dir();
    let h = home.to_string_lossy();
    match p.strip_prefix(h.as_ref()) {
        Some(rest) => format!("~{rest}"),
        None => p.to_string(),
    }
}

/// Mở (hoặc đưa lên) cửa sổ Cài đặt ở mục `pane`.
pub fn show(ui: &Rc<Ui>, pane: Pane) {
    if let Some(w) = OPEN.with(|o| o.borrow().clone()) {
        w.select(pane);
        w.window.present();
        return;
    }
    let window = adw::Window::builder()
        .title(ui.tr("Cài đặt", "Settings"))
        .default_width(860)
        .default_height(600)
        .transient_for(&ui.window)
        .build();
    window.set_size_request(720, 440);

    let search = gtk::SearchEntry::builder().placeholder_text(ui.tr("Tìm kiếm", "Search")).margin_start(12).margin_end(12).margin_bottom(6).build();
    let sidebar = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::Single).build();
    let side_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side_box.append(&search);
    side_box.append(&gtk::ScrolledWindow::builder().child(&sidebar).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());
    let side_tv = adw::ToolbarView::new();
    side_tv.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());
    side_tv.set_content(Some(&side_box));
    let side_page = adw::NavigationPage::builder().title(ui.tr("Cài đặt", "Settings")).child(&side_tv).build();

    let content = adw::NavigationPage::builder().title("").build();
    let split = adw::NavigationSplitView::builder().sidebar(&side_page).content(&content).min_sidebar_width(250.0).max_sidebar_width(320.0).build();
    split.set_sidebar_width_fraction(0.3);
    window.set_content(Some(&split));

    let w = Rc::new(Win {
        ui: Rc::downgrade(ui),
        window: window.clone(),
        split,
        content,
        sidebar,
        search,
        pane: std::cell::Cell::new(pane),
        lang: RefCell::new(String::new()),
        back: RefCell::new(Vec::new()),
        forward: RefCell::new(Vec::new()),
        me: RefCell::new(Weak::new()),
    });
    *w.me.borrow_mut() = Rc::downgrade(&w);
    w.build_sidebar();

    let wk = Rc::downgrade(&w);
    w.sidebar.connect_row_selected(move |_, r| {
        let (Some(w), Some(r)) = (wk.upgrade(), r) else { return };
        let i = r.index();
        if let Some(p) = w.visible().get(i as usize).copied() {
            if p != w.pane.get() || w.content.child().is_none() {
                w.go(p);
                w.render();
            }
            w.split.set_show_content(true);
        }
    });
    let wk = Rc::downgrade(&w);
    w.search.connect_search_changed(move |_| {
        if let Some(w) = wk.upgrade() {
            w.build_sidebar();
        }
    });
    window.connect_close_request(|_| {
        OPEN.with(|o| o.borrow_mut().take());
        glib::Propagation::Proceed
    });
    // Ctrl+W / Esc đóng cửa sổ như hộp thoại cài đặt thường thấy; Alt+← / Alt+→ quay lại / tiếp.
    let keys = gtk::EventControllerKey::new();
    let win2 = window.clone();
    let wk = Rc::downgrade(&w);
    keys.connect_key_pressed(move |_, k, _, st| {
        if k == gtk::gdk::Key::Escape || (st.contains(gtk::gdk::ModifierType::CONTROL_MASK) && matches!(k, gtk::gdk::Key::w | gtk::gdk::Key::W)) {
            win2.close();
            return glib::Propagation::Stop;
        }
        if st.contains(gtk::gdk::ModifierType::ALT_MASK) && matches!(k, gtk::gdk::Key::Left | gtk::gdk::Key::Right) {
            if let Some(w) = wk.upgrade() {
                w.step(k == gtk::gdk::Key::Left);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);

    OPEN.with(|o| *o.borrow_mut() = Some(w.clone()));
    w.select(pane);
    window.present();
}

/// Gọi khi cài đặt đổi ở nơi khác (vd đổi ngôn ngữ bằng nút VI / EN): dựng lại cho đúng.
pub fn refresh_if_open() {
    if let Some(w) = OPEN.with(|o| o.borrow().clone()) {
        let lang = w.ui.upgrade().map(|ui| ui.engine.borrow().snapshot().settings.lang).unwrap_or_default();
        if *w.lang.borrow() != lang {
            w.build_sidebar();
            w.render();
        }
    }
}

impl Win {
    fn visible(&self) -> Vec<Pane> {
        let Some(ui) = self.ui.upgrade() else { return vec![] };
        let q = self.search.text().trim().to_lowercase();
        Pane::ALL.iter().copied().filter(|p| q.is_empty() || p.title(&ui).to_lowercase().contains(&q) || p.keywords().contains(&q)).collect()
    }

    fn build_sidebar(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        *self.lang.borrow_mut() = ui.engine.borrow().snapshot().settings.lang;
        self.window.set_title(Some(&ui.tr("Cài đặt", "Settings")));
        self.search.set_placeholder_text(Some(&ui.tr("Tìm kiếm", "Search")));
        while let Some(c) = self.sidebar.first_child() {
            self.sidebar.remove(&c);
        }
        let groups = [ui.tr("Ứng dụng", "App"), ui.tr("Tích hợp", "Integrations"), ui.tr("Khác", "Other")];
        let shown = self.visible();
        let mut selected = None;
        for (i, p) in shown.iter().enumerate() {
            let b = gtk::Box::builder().spacing(10).margin_top(2).margin_bottom(2).build();
            b.append(&tile(p.icon(), p.color(), 22));
            b.append(&gtk::Label::builder().label(p.title(&ui)).xalign(0.0).hexpand(true).build());
            let r = gtk::ListBoxRow::builder().child(&b).build();
            self.sidebar.append(&r);
            if *p == self.pane.get() {
                selected = Some(r);
            }
            let _ = i;
        }
        // Tiêu đề nhóm phía trên mục đầu tiên của mỗi nhóm.
        let shown2 = shown.clone();
        let titles = groups.clone();
        self.sidebar.set_header_func(move |row, _| {
            let i = row.index() as usize;
            let g = shown2.get(i).map(|p| p.group());
            let prev = if i == 0 { None } else { shown2.get(i - 1).map(|p| p.group()) };
            if g.is_some() && g != prev {
                let l = gtk::Label::builder().label(&titles[g.unwrap()]).xalign(0.0).css_classes(["caption-heading", "dim-label"]).margin_start(12).margin_top(if i == 0 { 4 } else { 14 }).margin_bottom(4).build();
                row.set_header(Some(&l));
            } else {
                row.set_header(None::<&gtk::Widget>);
            }
        });
        match selected {
            Some(r) => self.sidebar.select_row(Some(&r)),
            None => {
                if let Some(first) = self.sidebar.row_at_index(0) {
                    self.sidebar.select_row(Some(&first));
                }
            }
        }
    }

    /// Chuyển sang mục `p` và ghi vào lịch sử (xoá nhánh "tiếp").
    fn go(&self, p: Pane) {
        if p == self.pane.get() {
            return;
        }
        self.back.borrow_mut().push(self.pane.get());
        self.forward.borrow_mut().clear();
        self.pane.set(p);
    }

    /// Nút ‹ (back = true) hoặc ›.
    fn step(&self, back: bool) {
        let (from, to) = if back { (&self.back, &self.forward) } else { (&self.forward, &self.back) };
        let Some(p) = from.borrow_mut().pop() else { return };
        to.borrow_mut().push(self.pane.get());
        self.pane.set(p);
        if !self.search.text().is_empty() {
            self.search.set_text("");
        }
        self.build_sidebar();
        self.render();
    }

    fn select(&self, pane: Pane) {
        self.go(pane);
        if !self.search.text().is_empty() {
            self.search.set_text("");
        }
        self.build_sidebar();
        self.render();
    }

    fn render(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let pane = self.pane.get();
        let page = adw::PreferencesPage::new();
        // Chừa chỗ cho header kính: nội dung bắt đầu dưới header, cuộn lên thì trượt xuống dưới nó.
        let spacer = adw::PreferencesGroup::new();
        spacer.set_height_request(16);
        page.add(&spacer);
        match pane {
            Pane::General => general(&ui, &page, self),
            Pane::Voice => voice(&ui, &page),
            Pane::Microphone => microphone(&ui, &page),
            Pane::Agents => agents(&ui, &page),
            Pane::Offline => offline(&ui, &page),
            Pane::Advanced => advanced(&ui, &page),
            Pane::About => about(&ui, &page),
        }
        let hb = adw::HeaderBar::builder().css_classes(["glass-header"]).build();
        let nav = gtk::Box::builder().css_classes(["linked"]).build();
        for (back, icon, tip) in [(true, "jarvis-chevron-left-symbolic", ui.tr("Quay lại (Alt+←)", "Back (Alt+←)")), (false, "jarvis-chevron-right-symbolic", ui.tr("Tiếp (Alt+→)", "Forward (Alt+→)"))] {
            let b = gtk::Button::from_icon_name(icon);
            b.set_tooltip_text(Some(&tip));
            b.set_sensitive(!if back { self.back.borrow().is_empty() } else { self.forward.borrow().is_empty() });
            let wk = self.me.borrow().clone();
            // Để lúc rảnh mới dựng lại: render() thay luôn header đang chứa nút vừa bấm.
            b.connect_clicked(move |_| {
                let wk = wk.clone();
                glib::idle_add_local_once(move || {
                    if let Some(w) = wk.upgrade() {
                        w.step(back);
                    }
                });
            });
            nav.append(&b);
        }
        hb.pack_start(&nav);
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&hb);
        tv.set_extend_content_to_top_edge(true);
        tv.set_content(Some(&page));
        self.content.set_title(&pane.title(&ui));
        self.content.set_child(Some(&tv));
    }
}

// ---------- Chung ----------
fn general(ui: &Rc<Ui>, page: &adw::PreferencesPage, win: &Win) {
    let s = ui.engine.borrow().snapshot().settings;
    let g = group(None);
    let w = Rc::downgrade(ui);
    let lang = dropdown(&["Tiếng Việt".into(), "English".into()], if s.lang == "en" { 1 } else { 0 }, move |i| {
        if let Some(ui) = w.upgrade() {
            ui.engine.borrow_mut().set_lang(if i == 1 { "en" } else { "vi" });
            ui.refresh();
            glib::idle_add_local_once(refresh_if_open);
        }
    });
    g.add(&row("globe", "blue", &ui.tr("Ngôn ngữ", "Language"), Some(&ui.tr("Ngôn ngữ nhận lệnh, đọc trả lời và giao diện.", "Language for commands, spoken replies and the interface.")), Some(&lang)));
    let themes = ["system", "dark", "light"];
    let w = Rc::downgrade(ui);
    let theme = segmented(&[ui.tr("Theo hệ thống", "System"), ui.tr("Tối", "Dark"), ui.tr("Sáng", "Light")], themes.iter().position(|t| *t == s.theme).unwrap_or(0), move |i| {
        if let Some(ui) = w.upgrade() {
            ui.engine.borrow_mut().set_theme(themes[i]);
            ui.refresh();
        }
    });
    g.add(&row("contrast", "indigo", &ui.tr("Giao diện", "Appearance"), None, Some(&theme)));
    let picker: gtk::Widget = crate::dialogs::term_bg_picker(ui).upcast();
    g.add(&wide_row("contrast", "pink", &ui.tr("Màu nền terminal", "Terminal background"), Some(&ui.tr("Chữ tự đổi sáng / tối theo màu nền.", "Text switches light / dark to match.")), &picker));
    let w = Rc::downgrade(ui);
    let alpha = slider(0.1, 1.0, s.term_alpha as f64, 160, move |v| {
        if let Some(ui) = w.upgrade() {
            ui.engine.borrow_mut().set_term_alpha(v as f32);
            ui.refresh();
        }
    });
    g.add(&row("layers", "cyan", &ui.tr("Độ đậm nền terminal", "Terminal opacity"), Some(&ui.tr("Giảm để nhìn xuyên qua cửa sổ terminal.", "Lower it to see through the terminal window.")), Some(&alpha)));
    let login_detail = ui.tr("Tự mở JarvisTerminal khi bạn đăng nhập.", "Start JarvisTerminal when you log in.");
    let login_row = row("power", "green", &ui.tr("Mở khi đăng nhập", "Open at Login"), Some(&login_detail), None);
    let lr = login_row.clone();
    let err_vi = ui.tr("Không đổi được", "Couldn't change");
    let login = switch(autostart_file().exists(), move |on| match set_autostart(on) {
        Ok(()) => lr.set_subtitle(&glib::markup_escape_text(&login_detail)),
        Err(e) => lr.set_subtitle(&glib::markup_escape_text(&format!("{err_vi}: {e}"))),
    });
    login.set_valign(gtk::Align::Center);
    login_row.add_suffix(&login);
    g.add(&login_row);
    page.add(&g);

    let b = group(Some(&ui.tr("Hành vi", "Behavior")));
    let alert = switch(s.alert_prompts, {
        let w = Rc::downgrade(ui);
        move |on| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().set_alert_prompts(on);
                ui.refresh();
            }
        }
    });
    b.add(&row(
        "bell",
        "red",
        &ui.tr("Báo khi CLI hỏi hoặc làm xong", "Alert When the CLI Asks or Finishes"),
        Some(&ui.tr("Claude / Kiro hỏi quyền (y/n) hoặc xong việc dài: phát chuông và đọc các lựa chọn.", "When Claude / Kiro asks permission (y/n) or finishes a long task: chime and read the options.")),
        Some(&alert),
    ));
    let flash = switch(s.show_key_flash, {
        let w = Rc::downgrade(ui);
        move |on| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().set_show_key_flash(on);
                ui.refresh();
            }
        }
    });
    b.add(&row(
        "keyboard",
        "teal",
        &ui.tr("Hiệu ứng phím vừa nhấn", "Key Press Animation"),
        Some(&ui.tr("Hiện phím vừa nhấn (↑ ↓ ⏎ ⌃…) giữa ô terminal đang gõ.", "Show the key you just pressed (↑ ↓ ⏎ ⌃…) in the middle of the terminal pane you're typing in.")),
        Some(&flash),
    ));
    page.add(&b);

    let f = group(Some(&ui.tr("Thư mục làm việc", "Working Folder")));
    let window = win.window.clone();
    let choose = button(&ui.tr("Chọn…", "Choose…"), {
        let w = Rc::downgrade(ui);
        move || {
            let Some(ui) = w.upgrade() else { return };
            let d = gtk::FileDialog::builder().title(ui.tr("Chọn thư mục làm việc", "Choose working folder")).modal(true).build();
            let cur = ui.engine.borrow().snapshot().settings.work_dir;
            d.set_initial_folder(Some(&gtk::gio::File::for_path(&cur)));
            let w2 = Rc::downgrade(&ui);
            d.select_folder(Some(&window), None::<&gtk::gio::Cancellable>, move |r| {
                if let (Some(ui), Ok(f)) = (w2.upgrade(), r) {
                    if let Some(p) = f.path() {
                        ui.engine.borrow_mut().set_work_dir(&p.to_string_lossy());
                        ui.refresh();
                        if let Some(win) = OPEN.with(|o| o.borrow().clone()) {
                            win.render();
                        }
                    }
                }
            });
        }
    });
    f.add(&row("folder", "blue", &ui.tr("Thư mục", "Folder"), Some(&home_tilde(&s.work_dir)), Some(&choose)));
    page.add(&f);
}

// ---------- Giọng đọc ----------
fn voice(ui: &Rc<Ui>, page: &adw::PreferencesPage) {
    let s = ui.engine.borrow().snapshot().settings;
    let engine = ui.speech.borrow().engine.label();
    let g = group(None);
    g.add(&row(
        "speaker-2",
        "pink",
        &ui.tr("Bộ đọc", "Voice Engine"),
        Some(&if engine.is_empty() {
            ui.tr("Chưa có giọng đọc: cài speech-dispatcher (vd: sudo apt install speech-dispatcher) hoặc espeak-ng.", "No voice found: install speech-dispatcher (e.g. sudo apt install speech-dispatcher) or espeak-ng.")
        } else {
            ui.tr(&format!("Giọng có sẵn của hệ thống: {engine}."), &format!("Built-in system voice: {engine}."))
        }),
        None,
    ));
    let play = button(&ui.tr("Phát thử", "Play"), {
        let w = Rc::downgrade(ui);
        move || {
            if let Some(ui) = w.upgrade() {
                let s = ui.engine.borrow().snapshot().settings;
                let t = if s.lang == "vi" { "Xin chào, tôi là JarvisTerminal." } else { "Hello, I am JarvisTerminal." };
                ui.speech.borrow_mut().speak(t, &s.lang, s.rate, s.volume);
            }
        }
    });
    g.add(&row("play", "green", &ui.tr("Thử giọng đọc", "Test Voice"), None, Some(&play)));
    page.add(&g);

    let a = group(Some(&ui.tr("Âm thanh", "Sound")));
    let w = Rc::downgrade(ui);
    a.add(&row("gauge", "orange", &ui.tr("Tốc độ đọc", "Speech Rate"), None, Some(&slider(0.2, 0.9, s.rate as f64, 180, move |v| {
        if let Some(ui) = w.upgrade() {
            ui.engine.borrow_mut().set_rate(v as f32);
            ui.refresh();
        }
    }))));
    let w = Rc::downgrade(ui);
    a.add(&row("speaker", "gray", &ui.tr("Âm lượng", "Volume"), None, Some(&slider(0.0, 1.0, s.volume as f64, 180, move |v| {
        if let Some(ui) = w.upgrade() {
            ui.engine.borrow_mut().set_volume(v as f32);
            ui.refresh();
        }
    }))));
    let w = Rc::downgrade(ui);
    a.add(&row("speaker-slash", "red", &ui.tr("Tắt tiếng giọng đọc", "Mute Voice"), None, Some(&switch(s.muted, move |on| {
        if let Some(ui) = w.upgrade() {
            ui.engine.borrow_mut().set_muted(on);
            ui.refresh();
        }
    }))));
    page.add(&a);
}

// ---------- Micro ----------
fn microphone(ui: &Rc<Ui>, page: &adw::PreferencesPage) {
    let g = group(None);
    let off = gtk::Switch::builder().active(false).sensitive(false).build();
    g.add(&row(
        "mic",
        "orange",
        &ui.tr("Bật micro", "Microphone On"),
        Some(&ui.tr("Nhận dạng giọng nói trên Linux đang được phát triển. Hiện gõ lệnh ở ô dưới terminal.", "Voice input on Linux is in progress. Type commands in the box under the terminal for now.")),
        Some(off.upcast_ref()),
    ));
    page.add(&g);
}

// ---------- Trợ lý ----------
fn agents(ui: &Rc<Ui>, page: &adw::PreferencesPage) {
    let s = ui.engine.borrow().snapshot();
    let g = group(None);
    let ids: Vec<String> = s.agents.iter().map(|a| a.id.clone()).collect();
    let sel = ids.iter().position(|i| *i == s.settings.default_agent).unwrap_or(0);
    let w = Rc::downgrade(ui);
    let pick = dropdown(&s.agents.iter().map(|a| a.title.clone()).collect::<Vec<_>>(), sel, move |i| {
        if let (Some(ui), Some(id)) = (w.upgrade(), ids.get(i as usize)) {
            ui.engine.borrow_mut().set_default_agent(id);
            ui.refresh();
        }
    });
    g.add(&row("star", "yellow", &ui.tr("Trợ lý mặc định", "Default Agent"), Some(&ui.tr("Mở khi bạn gõ “mở” mà không nói tên trợ lý.", "Opened when you type “open” without an agent name.")), Some(&pick)));
    page.add(&g);

    let list = group(Some(&ui.tr("Danh sách trợ lý", "Agents")));
    for a in &s.agents {
        let detail = format!("“{}” → {}", a.voice, a.command);
        let ctl: Option<gtk::Widget> = if a.builtin {
            None
        } else {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let edit = gtk::Button::with_label(&ui.tr("Sửa", "Edit"));
            let (w, a2) = (Rc::downgrade(ui), a.clone());
            edit.connect_clicked(move |_| {
                if let Some(ui) = w.upgrade() {
                    dialogs::edit_agent(&ui, Some(&a2));
                }
            });
            let del = gtk::Button::from_icon_name("jarvis-trash-symbolic");
            del.add_css_class("destructive-action");
            let (w, id) = (Rc::downgrade(ui), a.id.clone());
            del.connect_clicked(move |_| {
                if let Some(ui) = w.upgrade() {
                    ui.engine.borrow_mut().delete_agent(&id);
                    ui.refresh();
                    if let Some(win) = OPEN.with(|o| o.borrow().clone()) {
                        win.render();
                    }
                }
            });
            b.append(&edit);
            b.append(&del);
            Some(b.upcast())
        };
        list.add(&row(if a.builtin { "wand" } else { "terminal" }, if a.builtin { "purple" } else { "gray" }, &a.title, Some(&detail), ctl.as_ref()));
    }
    let add = gtk::Button::builder().css_classes(["flat"]).halign(gtk::Align::Start).margin_top(8).build();
    let lb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    lb.append(&gtk::Image::from_icon_name("jarvis-plus-circle-symbolic"));
    lb.append(&gtk::Label::new(Some(&ui.tr("Thêm trợ lý…", "Add Agent…"))));
    add.set_child(Some(&lb));
    let w = Rc::downgrade(ui);
    add.connect_clicked(move |_| {
        if let Some(ui) = w.upgrade() {
            dialogs::edit_agent(&ui, None);
        }
    });
    list.add(&add);
    page.add(&list);
}

// ---------- Offline ----------
fn offline(ui: &Rc<Ui>, page: &adw::PreferencesPage) {
    let g = group(None);
    g.set_description(Some(&ui.tr("Trên Linux chưa dùng các thành phần này; sẽ có khi thêm nhận dạng giọng nói offline.", "Not used on Linux yet; they arrive with offline voice input.")));
    let soon = || gtk::Label::builder().label(ui.tr("Sắp có", "Coming soon")).css_classes(["dim-label"]).build().upcast::<gtk::Widget>();
    g.add(&row("mic", "blue", &ui.tr("Nhận dạng tiếng Việt", "Vietnamese Recognition"), Some("PhoWhisper-medium · ~1 GB"), Some(&soon())));
    g.add(&row("speaker-3", "purple", &ui.tr("Giọng đọc VieNeu (tuỳ chọn)", "VieNeu Voice (optional)"), Some("~1,5 GB"), Some(&soon())));
    page.add(&g);
}

// ---------- Nâng cao ----------
fn advanced(ui: &Rc<Ui>, page: &adw::PreferencesPage) {
    let s = ui.engine.borrow().snapshot();
    let keys = group(Some(&ui.tr("Phím tắt", "Keyboard Shortcuts")));
    for (k, what) in [
        ("Ctrl+,", ui.tr("Mở cài đặt", "Open settings")),
        ("Ctrl+Shift+C / V", ui.tr("Sao chép / dán trong terminal", "Copy / paste in the terminal")),
        ("Ctrl+T / W", ui.tr("Tab mới / đóng tab", "New tab / close tab")),
        ("Ctrl+Tab · Ctrl+1…9", ui.tr("Chuyển tab", "Switch tab")),
        ("Ctrl + / − / 0", ui.tr("Phóng to / thu nhỏ / cỡ chữ mặc định (cũng Ctrl+cuộn, chụm hai ngón)", "Bigger / smaller / actual text size (also Ctrl+scroll, pinch)")),
        ("Ctrl+Shift+E", ui.tr("Hiện / ẩn panel file", "Show / hide the file panel")),
        ("Ctrl+Shift+H", ui.tr("Ẩn / hiện header và footer", "Hide / show header and footer")),
        ("Ctrl+Shift+O", ui.tr("Chọn thư mục làm việc", "Choose working folder")),
        ("Ctrl+Shift+W", ui.tr("Đóng phiên", "Close session")),
        ("Ctrl+Alt+K / L", ui.tr("Mở Kiro / Claude", "Open Kiro / Claude")),
        ("Ctrl+Alt+A", ui.tr("Tự duyệt", "Auto approve")),
        ("Ctrl+Alt+M", ui.tr("Tắt tiếng giọng đọc", "Mute voice")),
        ("Ctrl+Alt+S", ui.tr("Vô lăng (tắt mic và loa)", "Steering wheel (mic and speaker off)")),
        ("F1", ui.tr("Danh sách lệnh", "Command list")),
        ("Shift+F1 · Ctrl+Shift+/", ui.tr("Trợ giúp JarvisTerminal", "JarvisTerminal Help")),
        ("F11", ui.tr("Toàn màn hình", "Full screen")),
        ("Ctrl+Q", ui.tr("Thoát", "Quit")),
    ] {
        let r = adw::ActionRow::builder().title(glib::markup_escape_text(&what)).build();
        r.add_prefix(&tile("keyboard", "gray", 28));
        r.add_suffix(&gtk::Label::builder().label(k).css_classes(["dim-label", "monospace"]).build());
        keys.add(&r);
    }
    page.add(&keys);
    let cmds = group(Some(&ui.tr("Lệnh", "Commands")));
    cmds.set_description(Some(&ui.tr("Gõ vào ô dưới terminal như khi nói với Jarvis.", "Type these in the box under the terminal, as you'd say them to Jarvis.")));
    for c in &s.commands {
        let r = adw::ActionRow::builder().title(glib::markup_escape_text(&c.say)).subtitle(glib::markup_escape_text(&c.what)).build();
        cmds.add(&r);
    }
    page.add(&cmds);
}

// ---------- Giới thiệu ----------
fn about(ui: &Rc<Ui>, page: &adw::PreferencesPage) {
    let g = group(None);
    let c = crate::about::content(ui, true);
    c.set_margin_top(6);
    c.set_margin_bottom(6);
    c.set_hexpand(true);
    g.add(&c);
    page.add(&g);
}
