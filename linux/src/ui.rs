//! Cửa sổ chính, cùng bố cục với ContentView.swift: hàng trên (quả cầu, trạng thái, sóng âm, phiên),
//! khung terminal, hàng nút dưới (mic, thư mục, âm lượng, lệnh, trợ lý, ngôn ngữ, cà phê, cài đặt),
//! huy hiệu phím giữa màn hình và nền cực quang chuyển động. Giữa hàng trên và terminal có thanh tab.

use crate::chrome;
use crate::dialogs;
use crate::file_panel::FilePanel;
use crate::speech::{self, Speech};
use crate::split::{Edge, SplitEvent, SplitView};
use crate::tabs::{TabAction, TabBar};
use crate::terminal::{Input, Terminal};
use crate::visuals::{self, Tint};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use jarvis_backend::engine::FlashView;
use jarvis_backend::{Engine, HostAction, Phase, Snapshot};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MIN_WIDTH: i32 = 620;
const MIN_HEIGHT: i32 = 480;

pub struct Ui {
    pub engine: RefCell<Engine>,
    pub window: adw::ApplicationWindow,
    tint: Rc<RefCell<Tint>>,
    status: gtk::Label,
    heard: gtk::Label,
    pub term: Rc<Terminal>,
    cmd_entry: gtk::Entry,
    /// Dấu › và khoảng trống của hàng nút dưới: ô lệnh cho Jarvis chỉ hiện khi có phiên; lúc chưa có phiên ô nhập nằm trong khung terminal của từng tab.
    prompt: gtk::Label,
    bottom_spacer: gtk::Box,
    quit_btn: gtk::Button,
    keys_box: gtk::Box,
    alpha_scale: gtk::Scale,
    panel_css: gtk::CssProvider,
    folder_label: gtk::Label,
    folder_btn: gtk::Button,
    volume_btn: gtk::MenuButton,
    volume_scale: gtk::Scale,
    volume_pct: gtk::Label,
    help_box: gtk::Box,
    help_title: gtk::Label,
    agents_box: gtk::Box,
    tabs: Rc<TabBar>,
    tabs_sig: RefCell<String>,
    vi_btn: gtk::ToggleButton,
    en_btn: gtk::ToggleButton,
    coffee_btn: gtk::MenuButton,
    pub speech: RefCell<Speech>,
    /// Huy hiệu phím, lúc hiện, và vùng ô terminal của tab nhận phím (None: giữa cả vùng terminal).
    flashes: Rc<RefCell<Vec<(FlashView, Instant, Option<(f64, f64, f64, f64)>)>>>,
    badges: gtk::DrawingArea,
    updating: Cell<bool>,
    last: RefCell<Option<Snapshot>>,
    agents_sig: RefCell<String>,
    help_sig: RefCell<String>,
    theme: RefCell<String>,
    panel_sig: RefCell<String>,
    files: Rc<FilePanel>,
    files_btn: gtk::ToggleButton,
    help_btn: gtk::MenuButton,
    auto_btn: gtk::ToggleButton,
    auto_label: gtk::Label,
    manual_btn: gtk::ToggleButton,
    /// Vùng terminal: một ô hoặc nhiều ô chia màn hình (split.rs).
    split: Rc<SplitView>,
    toolbar: adw::ToolbarView,
    controls: gtk::Box,
    content: gtk::Box,
    /// Hai nút nhỏ ở góc trên phải + dải kéo cửa sổ, chỉ hiện khi header / footer đang ẩn.
    float_box: gtk::Box,
    strip: gtk::Box,
    files_btn2: gtk::ToggleButton,
    hide_chrome: Cell<bool>,
    menu_btn: gtk::MenuButton,
    menu_sig: RefCell<String>,
}

fn icon_button(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("glass");
    b.set_tooltip_text(Some(tip));
    b.set_valign(gtk::Align::Center);
    b
}

fn menu_button(icon: &str, tip: &str, popover: &gtk::Popover) -> gtk::MenuButton {
    let b = gtk::MenuButton::builder().icon_name(icon).tooltip_text(tip).popover(popover).valign(gtk::Align::Center).build();
    b.add_css_class("glass");
    b
}

fn popover(child: &impl IsA<gtk::Widget>) -> gtk::Popover {
    let p = gtk::Popover::builder().child(child).has_arrow(true).build();
    p.set_position(gtk::PositionType::Top);
    p
}

/// Nối ô nhập lệnh nằm trong khung terminal của một tab (lúc chưa có phiên): chữ lưu theo tab trong động cơ,
/// Enter chạy lệnh ở tab đó, Tab / Shift+Tab gợi ý file / thư mục / lệnh. `fixed` = tab cố định của ô; None = tab đang mở (khung đơn).
fn wire_manual(ui_cell: &Rc<RefCell<Option<std::rc::Weak<Ui>>>>, term: &Rc<Terminal>, fixed: Option<usize>) {
    let tab_of = move |ui: &Rc<Ui>| fixed.unwrap_or_else(|| ui.active_tab());
    let uc = ui_cell.clone();
    term.entry.connect_changed(move |e| {
        let Some(ui) = uc.borrow().as_ref().and_then(|w| w.upgrade()) else { return };
        if !ui.updating.get() {
            ui.engine.borrow_mut().set_manual_input(tab_of(&ui), &e.text());
        }
    });
    let uc = ui_cell.clone();
    term.entry.connect_activate(move |e| {
        let Some(ui) = uc.borrow().as_ref().and_then(|w| w.upgrade()) else { return };
        let tab = tab_of(&ui);
        let t = e.text().to_string();
        e.set_text("");
        if ui.active_tab() != tab {
            ui.engine.borrow_mut().select_tab(tab);
        }
        ui.engine.borrow_mut().submit(&t);
        ui.refresh();
    });
    let uc = ui_cell.clone();
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |k, key, _, state| {
        if !matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab) || state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
            return glib::Propagation::Proceed;
        }
        let Some(ui) = uc.borrow().as_ref().and_then(|w| w.upgrade()) else { return glib::Propagation::Proceed };
        let Some(e) = k.widget().and_downcast::<gtk::Entry>() else { return glib::Propagation::Proceed };
        let tab = tab_of(&ui);
        if ui.active_tab() != tab {
            ui.engine.borrow_mut().select_tab(tab);
        }
        let back = key == gdk::Key::ISO_Left_Tab || state.contains(gdk::ModifierType::SHIFT_MASK);
        let text = e.text().to_string();
        let cursor = e.position().max(0) as usize;
        let r = ui.engine.borrow_mut().complete_input(&text, cursor, back);
        match r {
            Some((t, end)) => {
                e.set_text(&t);
                e.set_position(end as i32);
            }
            None => e.error_bell(),
        }
        glib::Propagation::Stop
    });
    term.entry.add_controller(keys);
}

fn animated(area: &gtk::DrawingArea) {
    area.add_tick_callback(|w, _| {
        w.queue_draw();
        glib::ControlFlow::Continue
    });
}

impl Ui {
    /// Phím / chuột / dán từ một khung terminal gửi vào tab đang mở của động cơ.
    fn term_input(ui: &Rc<Ui>, input: Input) -> bool {
        let handled = {
            let mut e = ui.engine.borrow_mut();
            match &input {
                Input::Named(k, shift) => e.key_named(*k, *shift),
                Input::Text(t, ctrl, alt) => e.key_text(t, *ctrl, *alt),
                Input::Paste(t) => {
                    e.paste(t);
                    true
                }
                Input::PasteFiles(p) => {
                    e.paste_files(p);
                    true
                }
                Input::Click(r, c) => {
                    e.terminal_click(*r, *c);
                    true
                }
                Input::Cut(r, f, t) => {
                    e.terminal_cut(*r, *f, *t);
                    true
                }
                Input::CutRange(r1, c1, r2, c2) => {
                    e.terminal_cut_range(*r1, *c1, *r2, *c2);
                    true
                }
                Input::ZoomBy(k) => {
                    e.zoom_by(*k as f32);
                    true
                }
                Input::ZoomReset => {
                    e.set_term_zoom(1.0);
                    true
                }
                Input::Compose(old, new) => e.compose(old, new),
                Input::Wheel(n) => e.wheel(*n),
            }
        };
        let is_key = matches!(input, Input::Named(..) | Input::Text(..) | Input::Compose(..) | Input::Wheel(..));
        // Chưa có phiên: chữ gõ trong khung terminal chuyển sang ô lệnh.
        let handled = match input {
            Input::Text(t, false, false) if !handled => {
                let entry = ui.active_entry();
                entry.grab_focus();
                let mut pos = entry.text_length() as i32;
                entry.insert_text(&t, &mut pos);
                entry.set_position(pos);
                true
            }
            _ => handled,
        };
        // Phím gõ / mũi tên: để vòng lặp 33 ms vẽ lại (đồng bộ ở đây chỉ tốn thêm khi giữ phím lặp).
        if !is_key {
            ui.refresh();
        }
        handled
    }

    /// Đưa focus bàn phím vào terminal của ô đang mở.
    pub fn focus_term(&self) {
        self.active_term().focus();
    }

    /// Terminal của ô đang mở (khung đơn khi chưa chia màn hình).
    fn active_term(&self) -> Rc<Terminal> {
        if self.split.is_split() {
            if let Some(t) = self.split.active_term() {
                return t;
            }
        }
        self.term.clone()
    }

    /// Ô nhập đang dùng: ô lệnh cho Jarvis ở hàng dưới khi có phiên, không thì ô nhập trong khung terminal của tab đang mở.
    fn active_entry(&self) -> gtk::Entry {
        if self.engine.borrow().session_running() {
            self.cmd_entry.clone()
        } else {
            self.active_term().entry.clone()
        }
    }

    pub fn toggle_fullscreen(&self) {
        if self.window.is_fullscreen() {
            self.window.unfullscreen();
        } else {
            self.window.fullscreen();
        }
    }

    /// Ẩn / hiện cả header lẫn footer để terminal rộng tối đa (lưu lại lần sau). Khi ẩn, terminal lùi xuống 10 px và lề hai bên còn 8.
    pub fn set_hide_chrome(&self, on: bool) {
        self.hide_chrome.set(on);
        chrome::save_hide_chrome(on);
        self.toolbar.set_reveal_top_bars(!on);
        self.controls.set_visible(!on);
        self.float_box.set_visible(on);
        self.strip.set_visible(on);
        self.content.set_margin_start(if on { 8 } else { 16 });
        self.content.set_margin_end(if on { 8 } else { 16 });
        self.content.set_margin_top(if on { 10 } else { 4 });
        self.content.set_margin_bottom(if on { 8 } else { 10 });
        self.focus_term();
    }

    /// Tab đang mở theo snapshot gần nhất.
    fn active_tab(&self) -> usize {
        self.last.borrow().as_ref().map_or(0, |s| s.active_tab)
    }

    /// Chọn tab `i` (bấm vào ô trong màn hình chia, v.v.); nếu tab chưa hiện thì `SplitView::sync` đổi tab của ô đang mở.
    pub fn select_tab(self: &Rc<Self>, i: usize) {
        if self.active_tab() != i {
            self.engine.borrow_mut().select_tab(i);
        }
        self.refresh_force();
    }

    /// Nút + của một ô (và Ctrl+T khi đang chia): tab mới vào nhóm của ô đang hiện tab `beside` và hiện trong chính ô đó.
    pub fn new_tab_beside(self: &Rc<Self>, beside: usize) {
        self.engine.borrow_mut().new_tab();
        let count = self.engine.borrow().snapshot().tabs.len();
        self.split.add_beside(beside, count.saturating_sub(1));
        self.refresh_force();
    }

    /// Tab `i` sắp bị động cơ đóng: bỏ ô của nó khỏi màn hình chia (gọi trước `Engine::close_tab`).
    pub fn tab_closing(&self, i: usize) {
        self.split.on_closed(i);
    }

    pub fn tr(&self, vi: &str, en: &str) -> String {
        let vi_lang = self.last.borrow().as_ref().map_or(true, |s| s.settings.lang == "vi");
        if vi_lang { vi } else { en }.to_string()
    }

    pub fn build(app: &adw::Application) -> Rc<Ui> {
        let engine = Engine::new();
        let tint = Rc::new(RefCell::new(Tint::new()));

        let window = adw::ApplicationWindow::builder().application(app).title("JarvisTerminal").default_width(1000.max(MIN_WIDTH)).default_height(800.max(MIN_HEIGHT)).build();
        // Bề rộng tối thiểu để hàng nút dưới (Coffee là nút tròn) không bị cắt:
        // 6 nút tròn 32 (vô lăng, âm lượng, lệnh, trợ lý, Coffee, cài đặt) = 192
        // + thư mục (12+12 đệm, icon 14, cách 8, nhãn tối thiểu ≈ 8 ký tự ≈ 60) ≈ 106
        // + VI/EN 2×36 + 6 = 78 + 8 khoảng cách × 8 = 64 + lề 2×16 = 32  → ≈ 472; chừa chỗ cho nhãn thư mục và Coffee: 620.
        window.set_size_request(MIN_WIDTH, MIN_HEIGHT);
        window.add_css_class("jarvis");

        // ---------- Nền cực quang ----------
        let aurora = gtk::DrawingArea::builder().hexpand(true).vexpand(true).build();
        {
            let tint = tint.clone();
            aurora.set_draw_func(move |a, cr, w, h| {
                let (t, colors) = tint.borrow_mut().step();
                let dark = adw::StyleManager::default().is_dark();
                let _ = a;
                visuals::draw_aurora(cr, w as f64, h as f64, dark, colors, t);
            });
        }
        animated(&aurora);

        // ---------- Hàng trên ----------
        let orb = gtk::DrawingArea::builder().content_width(56).content_height(56).build();
        orb.set_cursor_from_name(Some("pointer"));
        let bars = gtk::DrawingArea::builder().content_width(166).content_height(8).halign(gtk::Align::Start).build();
        let status = gtk::Label::builder().xalign(0.0).css_classes(["status-title"]).build();
        let heard = gtk::Label::builder().xalign(0.0).css_classes(["heard"]).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(70).build();
        let ear = gtk::Image::from_icon_name("jarvis-ear-symbolic");
        ear.add_css_class("dim-label");
        ear.set_pixel_size(10);
        let heard_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        heard_row.append(&ear);
        heard_row.append(&heard);
        let status_col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(1).valign(gtk::Align::Center).build();
        status_col.append(&status);
        status_col.append(&heard_row);
        status_col.append(&bars);

        let header = adw::HeaderBar::builder().show_title(false).build();
        let top_left = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        top_left.append(&orb);
        top_left.append(&status_col);
        header.pack_start(&top_left);
        // Nút mở / đóng panel file: góc trên bên phải.
        let files_btn = gtk::ToggleButton::builder().icon_name("jarvis-sidebar-right-symbolic").css_classes(["files-toggle"]).valign(gtk::Align::Center).focusable(false).build();
        header.pack_end(&files_btn);
        // Ẩn cả header lẫn footer (Ctrl+Shift+H): nằm ngay cạnh nút panel file.
        let hide_btn = gtk::Button::builder().icon_name("jarvis-chrome-hide-symbolic").css_classes(["files-toggle"]).valign(gtk::Align::Center).focusable(false).build();
        header.pack_end(&hide_btn);
        // Menu chính: Xem + Trợ giúp.
        let menu_btn = gtk::MenuButton::builder().icon_name("jarvis-menu-symbolic").css_classes(["files-toggle"]).valign(gtk::Align::Center).focusable(false).build();
        header.pack_end(&menu_btn);

        // ---------- Terminal ----------
        let ui_cell: Rc<RefCell<Option<std::rc::Weak<Ui>>>> = Rc::new(RefCell::new(None));
        let term = {
            let ui_cell = ui_cell.clone();
            Terminal::new(move |input| {
                let Some(ui) = ui_cell.borrow().as_ref().and_then(|w| w.upgrade()) else { return false };
                Ui::term_input(&ui, input)
            })
        };
        wire_manual(&ui_cell, &term, None);
        let prompt = gtk::Label::builder().label("›").css_classes(["prompt"]).build();
        let cmd_entry = gtk::Entry::builder().hexpand(true).css_classes(["cmd-entry"]).build();
        let alpha_icon = gtk::Image::from_icon_name("jarvis-contrast-symbolic");
        alpha_icon.add_css_class("dim-label");
        let alpha_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.1, 1.0, 0.05);
        alpha_scale.set_width_request(76);
        alpha_scale.set_draw_value(false);
        let keys_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        // Tự duyệt: nằm cùng hàng với các phím, sáng màu xanh khi bật.
        let auto_label = gtk::Label::new(None);
        let auto_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let auto_icon = gtk::Image::from_icon_name("jarvis-shield-check-symbolic");
        auto_icon.set_pixel_size(13);
        auto_inner.append(&auto_icon);
        auto_inner.append(&auto_label);
        let auto_btn = gtk::ToggleButton::builder().child(&auto_inner).css_classes(["key-btn", "auto-btn"]).focusable(false).build();
        let quit_btn = gtk::Button::with_label("✕");
        quit_btn.add_css_class("quit-btn");
        let bottom = gtk::Box::builder().spacing(8).margin_start(14).margin_end(14).margin_top(9).margin_bottom(9).build();
        bottom.append(&prompt);
        bottom.append(&cmd_entry);
        let bottom_spacer = gtk::Box::builder().hexpand(true).visible(false).build();
        bottom.append(&bottom_spacer);
        bottom.append(&alpha_icon);
        bottom.append(&alpha_scale);
        bottom.append(&keys_box);
        bottom.append(&quit_btn);
        let panel = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["term-panel"]).vexpand(true).build();
        panel.set_overflow(gtk::Overflow::Hidden);
        // Vùng terminal: một ô, hoặc nhiều ô khi chia màn hình. Gõ / bấm vào ô nào thì ô đó thành tab đang mở.
        let split = {
            let (uc1, uc2) = (ui_cell.clone(), ui_cell.clone());
            SplitView::new(
                &term.root,
                move |tab| {
                    let uc = uc1.clone();
                    let t = Terminal::new(move |input| {
                        let Some(ui) = uc.borrow().as_ref().and_then(|w| w.upgrade()) else { return false };
                        if ui.active_tab() != tab {
                            ui.engine.borrow_mut().select_tab(tab);
                        }
                        Ui::term_input(&ui, input)
                    });
                    wire_manual(&uc1, &t, Some(tab));
                    t
                },
                move |ev| {
                    let Some(ui) = uc2.borrow().as_ref().and_then(|w| w.upgrade()) else { return };
                    match ev {
                        SplitEvent::Focus(tab) => ui.select_tab(tab),
                        SplitEvent::Close(tab) => crate::dialogs::confirm_close_tab(&ui, tab),
                        SplitEvent::NewTab(beside) => ui.new_tab_beside(beside),
                        SplitEvent::Refresh => ui.refresh_force(),
                    }
                },
            )
        };
        panel.append(&split.widget);
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.add_css_class("faint");
        panel.append(&sep);
        panel.append(&bottom);
        let panel_css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &panel_css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);

        // ---------- Hàng nút dưới ----------
        // Vô lăng: tự điều khiển, tắt cả mic lẫn loa. Bật thì cam, ẩn nút âm lượng.
        let manual_btn = gtk::ToggleButton::builder().icon_name("jarvis-steering-wheel-symbolic").css_classes(["glass", "manual-btn"]).valign(gtk::Align::Center).focusable(false).build();
        let folder_label = gtk::Label::builder().width_chars(8).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(22).build();
        let folder_inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let folder_icon = gtk::Image::from_icon_name("jarvis-folder-symbolic");
        folder_icon.set_pixel_size(14);
        folder_inner.append(&folder_icon);
        folder_inner.append(&folder_label);
        let folder_btn = gtk::Button::builder().child(&folder_inner).css_classes(["glass", "pill"]).valign(gtk::Align::Center).build();

        let volume_pct = gtk::Label::builder().css_classes(["numeric", "caption-heading"]).build();
        let volume_scale = gtk::Scale::with_range(gtk::Orientation::Vertical, 0.0, 1.0, 0.05);
        volume_scale.set_inverted(true);
        volume_scale.set_height_request(150);
        volume_scale.set_draw_value(false);
        let mute_btn = gtk::Button::from_icon_name("jarvis-speaker-slash-symbolic");
        mute_btn.add_css_class("circular");
        let vol_note = gtk::Label::builder().css_classes(["caption", "dim-label"]).build();
        let vol_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
        vol_box.append(&volume_pct);
        vol_box.append(&volume_scale);
        vol_box.append(&mute_btn);
        vol_box.append(&vol_note);
        let volume_btn = menu_button("jarvis-speaker-3-symbolic", "", &popover(&vol_box));

        let help_title = gtk::Label::builder().xalign(0.0).css_classes(["heading"]).build();
        let help_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let help_scroll = gtk::ScrolledWindow::builder().child(&help_box).min_content_height(380).max_content_height(380).min_content_width(380).hscrollbar_policy(gtk::PolicyType::Never).build();
        let help_outer = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
        help_outer.append(&help_title);
        help_outer.append(&help_scroll);
        let help_pop = popover(&help_outer);
        let help_btn = menu_button("jarvis-commands-symbolic", "", &help_pop);

        let agents_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).width_request(240).margin_top(4).margin_bottom(4).build();
        let agents_pop = popover(&agents_box);
        let agents_btn = menu_button("jarvis-wand-symbolic", "", &agents_pop);

        let vi_btn = gtk::ToggleButton::with_label("VI");
        let en_btn = gtk::ToggleButton::with_label("EN");
        en_btn.set_group(Some(&vi_btn));
        let lang_box = gtk::Box::builder().css_classes(["lang-seg"]).valign(gtk::Align::Center).build();
        lang_box.set_overflow(gtk::Overflow::Hidden);
        lang_box.append(&vi_btn);
        lang_box.append(&en_btn);

        let coffee_btn = gtk::MenuButton::builder().valign(gtk::Align::Center).css_classes(["glass", "circular-coffee"]).build();
        let settings_btn = icon_button("jarvis-gear-symbolic", "");

        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        controls.append(&manual_btn);
        controls.append(&folder_btn);
        controls.append(&volume_btn);
        controls.append(&help_btn);
        controls.append(&agents_btn);
        controls.append(&gtk::Box::builder().hexpand(true).build());
        controls.append(&lang_box);
        controls.append(&coffee_btn);
        controls.append(&settings_btn);

        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_start(16).margin_end(16).margin_bottom(10).margin_top(4).build();
        // Panel file bên phải terminal (trượt ra / vào), bo nhỏ hơn khung terminal.
        let files = {
            let uc = ui_cell.clone();
            FilePanel::new(move |paths| {
                if let Some(ui) = uc.borrow().as_ref().and_then(|w| w.upgrade()) {
                    ui.engine.borrow_mut().paste_files(&paths);
                    ui.refresh();
                }
            })
        };
        files.widget.set_margin_start(10);
        let files_rev = gtk::Revealer::builder().transition_type(gtk::RevealerTransitionType::SlideLeft).transition_duration(180).child(&files.widget).build();
        // Con của panel có widget hexpand nên Revealer cũng hexpand theo: tắt, không thì nó chia đôi chỗ trống với terminal.
        files.widget.set_hexpand(false);
        files_rev.set_hexpand(false);
        // Khung terminal chiếm hết chỗ còn lại; panel file đóng thì không chiếm chỗ.
        panel.set_hexpand(true);
        let main_row = gtk::Box::builder().vexpand(true).hexpand(true).build();
        // Cột trái: thanh tab rồi khung terminal, liền nhau; panel file thấp xuống bằng chiều cao thanh tab để ngang với khung terminal.
        let left = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
        files_rev.set_margin_top(36);
        main_row.append(&left);
        main_row.append(&files_rev);
        // Thanh tab kiểu Chrome nằm sát mép trên khung terminal (cùng cột, không có khoảng hở).
        let tabs = {
            let uc = ui_cell.clone();
            TabBar::new(move |action| {
                let Some(ui) = uc.borrow().as_ref().and_then(|w| w.upgrade()) else { return };
                match action {
                    TabAction::Close(i) => {
                        crate::dialogs::confirm_close_tab(&ui, i);
                        return;
                    }
                    TabAction::Select(i) => ui.engine.borrow_mut().select_tab(i),
                    TabAction::New => {
                        if ui.split.is_split() {
                            let active = ui.active_tab();
                            ui.new_tab_beside(active);
                            return;
                        }
                        ui.engine.borrow_mut().new_tab()
                    }
                    TabAction::Move(from, to) => {
                        ui.engine.borrow_mut().move_tab(from, to);
                        ui.split.on_swapped(from, to);
                    }
                    // Đang kéo tab ra khỏi thanh tab: vẽ vùng thả + nhãn tab đi theo con trỏ trên khung terminal.
                    TabAction::DockMove(d) => {
                        let tabs = ui.last.borrow().as_ref().map(|s| s.tabs.clone()).unwrap_or_default();
                        let p = d.and_then(|(t, x, y)| ui.tabs.point_in(&ui.split.widget, x, y).map(|(x, y)| (t, x, y)));
                        ui.split.set_drag(p, &tabs);
                        return;
                    }
                    TabAction::DockDrop(tab, x, y) => {
                        let count = ui.engine.borrow().snapshot().tabs.len();
                        let p = ui.tabs.point_in(&ui.split.widget, x, y);
                        // Không thả vào ô nào: như Chrome, tab vừa kéo thành tab đang mở.
                        let focus = p.and_then(|(x, y)| ui.split.finish_drag(tab, x, y, count)).unwrap_or(tab);
                        ui.split.set_drag(None, &[]);
                        ui.engine.borrow_mut().select_tab(focus);
                    }
                    TabAction::SplitRight(i) | TabAction::SplitDown(i) => {
                        let (active, count) = {
                            let s = ui.engine.borrow().snapshot();
                            (s.active_tab, s.tabs.len())
                        };
                        let edge = if matches!(action, TabAction::SplitRight(_)) { Edge::Right } else { Edge::Bottom };
                        if ui.split.dock(i, active, edge, count) {
                            ui.engine.borrow_mut().select_tab(i);
                        }
                    }
                    TabAction::Unsplit => ui.split.unsplit(),
                    TabAction::ToggleFullscreen => {
                        ui.toggle_fullscreen();
                        return;
                    }
                }
                ui.refresh_force();
            })
        };
        left.append(&tabs.widget);
        left.append(&panel);
        content.append(&main_row);
        content.append(&controls);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&content));

        // Huy hiệu phím: lớp vẽ trên vùng terminal, không nhận chuột.
        let badges = gtk::DrawingArea::builder().can_target(false).hexpand(true).vexpand(true).build();
        let flashes: Rc<RefCell<Vec<(FlashView, Instant, Option<(f64, f64, f64, f64)>)>>> = Rc::new(RefCell::new(vec![]));
        {
            let flashes = flashes.clone();
            badges.set_draw_func(move |a, cr, w, h| {
                let list = flashes.borrow();
                if list.is_empty() {
                    return;
                }
                let dark = adw::StyleManager::default().is_dark();
                let layout = a.create_pango_layout(None);
                for (f, born, rect) in list.iter() {
                    // Chia màn hình: giữa ô của tab nhận phím; chưa chia: giữa cả vùng terminal.
                    let (x, y, rw, rh) = rect.unwrap_or((0.0, 0.0, w as f64, h as f64));
                    cr.save().ok();
                    cr.translate(x, y);
                    visuals::draw_badge(cr, rw, rh, &f.label, f.wide, born.elapsed().as_secs_f64(), dark, &layout);
                    cr.restore().ok();
                }
            });
        }
        animated(&badges);

        // Khi ẩn header / footer: hai nút nhỏ 28 px ở góc trên phải (hiện lại, panel file), lề phải 8 = lề phải của terminal,
        // cách mép trên 6; dải mỏng phía trên kéo được cửa sổ, bấm đúp bật / tắt toàn màn hình.
        let strip = gtk::Box::builder().halign(gtk::Align::Fill).valign(gtk::Align::Start).height_request(30).visible(false).build();
        let float_box = gtk::Box::builder().spacing(8).halign(gtk::Align::End).valign(gtk::Align::Start).margin_end(8).margin_top(6).visible(false).build();
        let show_btn = gtk::Button::builder().icon_name("jarvis-chrome-show-symbolic").css_classes(["glass", "glass-small"]).focusable(false).build();
        let files_btn2 = gtk::ToggleButton::builder().icon_name("jarvis-sidebar-right-symbolic").css_classes(["glass", "glass-small"]).focusable(false).build();
        float_box.append(&show_btn);
        float_box.append(&files_btn2);

        let root = gtk::Overlay::new();
        root.set_child(Some(&aurora));
        root.add_overlay(&toolbar);
        root.set_measure_overlay(&toolbar, true);
        root.add_overlay(&strip);
        root.add_overlay(&float_box);
        // Huy hiệu phím chỉ hiện giữa vùng terminal.
        split.widget.add_overlay(&badges);
        window.set_content(Some(&root));

        {
            let tint = tint.clone();
            orb.set_draw_func(move |_, cr, w, h| {
                let t = tint.borrow();
                let time = t.start.elapsed().as_secs_f64();
                visuals::draw_orb(cr, w as f64, h as f64, 44.0, t.phase, t.colors(), time);
            });
        }
        animated(&orb);
        {
            let tint = tint.clone();
            bars.set_draw_func(move |_, cr, w, h| {
                let t = tint.borrow();
                let time = t.start.elapsed().as_secs_f64();
                visuals::draw_bars(cr, w as f64, h as f64, t.phase, t.colors(), time);
            });
        }
        animated(&bars);

        let ui = Rc::new(Ui {
            engine: RefCell::new(engine),
            window,
            tint,
            status,
            heard,
            term,
            cmd_entry,
            prompt,
            bottom_spacer,
            quit_btn,
            keys_box,
            alpha_scale,
            panel_css,
            folder_label,
            folder_btn,
            volume_btn,
            volume_scale,
            volume_pct,
            help_box,
            help_title,
            agents_box,
            tabs,
            tabs_sig: RefCell::new(String::new()),
            vi_btn,
            en_btn,
            coffee_btn,
            speech: RefCell::new(Speech::new()),
            flashes,
            badges,
            updating: Cell::new(false),
            last: RefCell::new(None),
            agents_sig: RefCell::new(String::new()),
            help_sig: RefCell::new(String::new()),
            theme: RefCell::new(String::new()),
            panel_sig: RefCell::new(String::new()),
            files,
            files_btn,
            help_btn: help_btn.clone(),
            auto_btn,
            auto_label,
            manual_btn,
            split,
            toolbar,
            controls,
            content,
            float_box,
            strip,
            files_btn2: files_btn2.clone(),
            hide_chrome: Cell::new(false),
            menu_btn,
            menu_sig: RefCell::new(String::new()),
        });
        *ui_cell.borrow_mut() = Some(Rc::downgrade(&ui));
        Self::attach_tab_shortcuts(&ui);
        Self::attach_app_shortcuts(&ui);

        // ---------- Ẩn / hiện header và footer, kéo cửa sổ, toàn màn hình ----------
        let w = Rc::downgrade(&ui);
        hide_btn.connect_clicked(move |_| {
            if let Some(ui) = w.upgrade() {
                ui.set_hide_chrome(true);
            }
        });
        let w = Rc::downgrade(&ui);
        show_btn.connect_clicked(move |_| {
            if let Some(ui) = w.upgrade() {
                ui.set_hide_chrome(false);
            }
        });
        let w = Rc::downgrade(&ui);
        ui.files_btn2.connect_toggled(move |b| {
            if let Some(ui) = w.upgrade() {
                ui.files_btn.set_active(b.is_active());
            }
        });
        let w = Rc::downgrade(&ui);
        chrome::make_draggable(&ui.strip, move || {
            if let Some(ui) = w.upgrade() {
                ui.toggle_fullscreen();
            }
        });
        // Bấm đúp vào chỗ trống của header: bật / tắt toàn màn hình (bấm vào nút hoặc quả cầu thì thôi). Kéo vẫn do HeaderBar lo.
        {
            let dbl = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
            let (w, hdr, orb2) = (Rc::downgrade(&ui), header.clone(), orb.clone());
            dbl.connect_pressed(move |g, n, x, y| {
                if n != 2 {
                    return;
                }
                let mut cur = hdr.pick(x, y, gtk::PickFlags::DEFAULT);
                while let Some(c) = cur {
                    if c == hdr.clone().upcast::<gtk::Widget>() {
                        break;
                    }
                    if c.is::<gtk::Button>() || c.is::<gtk::MenuButton>() || c == orb2.clone().upcast::<gtk::Widget>() {
                        return;
                    }
                    cur = c.parent();
                }
                if let Some(ui) = w.upgrade() {
                    ui.toggle_fullscreen();
                    g.set_state(gtk::EventSequenceState::Claimed);
                }
            });
            header.add_controller(dbl);
        }
        ui.set_hide_chrome(chrome::load_hide_chrome());

        // ---------- Nối dây ----------
        let click = gtk::GestureClick::new();
        let w = Rc::downgrade(&ui);
        click.connect_released(move |_, _, _, _| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().orb_tapped();
                ui.refresh();
            }
        });
        orb.add_controller(click);

        // Tab / Shift+Tab ở ô gõ lệnh (chưa mở terminal): gợi ý file / thư mục / lệnh như trong terminal.
        let w = Rc::downgrade(&ui);
        let tab_keys = gtk::EventControllerKey::new();
        tab_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        tab_keys.connect_key_pressed(move |_, key, _, state| {
            if !matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab)
                || state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)
            {
                return glib::Propagation::Proceed;
            }
            let Some(ui) = w.upgrade() else { return glib::Propagation::Proceed };
            if ui.engine.borrow().session_running() {
                return glib::Propagation::Proceed;
            }
            let back = key == gdk::Key::ISO_Left_Tab || state.contains(gdk::ModifierType::SHIFT_MASK);
            let e = &ui.cmd_entry;
            let text = e.text().to_string();
            let cursor = e.position().max(0) as usize;
            let r = ui.engine.borrow_mut().complete_input(&text, cursor, back);
            match r {
                Some((t, end)) => {
                    e.set_text(&t);
                    e.set_position(end as i32);
                }
                None => e.error_bell(),
            }
            glib::Propagation::Stop
        });
        ui.cmd_entry.add_controller(tab_keys);

        let w = Rc::downgrade(&ui);
        ui.cmd_entry.connect_activate(move |e| {
            let Some(ui) = w.upgrade() else { return };
            let t = e.text().to_string();
            e.set_text("");
            ui.engine.borrow_mut().submit(&t);
            ui.refresh();
        });

        let w = Rc::downgrade(&ui);
        ui.quit_btn.connect_clicked(move |_| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().close();
                ui.refresh();
            }
        });

        ui.keys_box.append(&ui.auto_btn);

        let w = Rc::downgrade(&ui);
        ui.alpha_scale.connect_value_changed(move |s| {
            let Some(ui) = w.upgrade() else { return };
            if !ui.updating.get() {
                ui.engine.borrow_mut().set_term_alpha(s.value() as f32);
                ui.refresh();
            }
        });

        let w = Rc::downgrade(&ui);
        ui.auto_btn.connect_toggled(move |b| {
            let Some(ui) = w.upgrade() else { return };
            if !ui.updating.get() {
                ui.engine.borrow_mut().set_auto_approve(b.is_active());
                ui.refresh();
            }
        });
        let w = Rc::downgrade(&ui);
        ui.manual_btn.connect_toggled(move |b| {
            let Some(ui) = w.upgrade() else { return };
            if !ui.updating.get() {
                ui.engine.borrow_mut().set_manual_mode(b.is_active());
                ui.refresh();
            }
        });
        let w = Rc::downgrade(&ui);
        ui.files_btn.connect_toggled(move |b| {
            files_rev.set_reveal_child(b.is_active());
            if let Some(ui) = w.upgrade() {
                ui.files_btn2.set_active(b.is_active());
                ui.files.set_shown(b.is_active());
                ui.focus_term();
            }
        });

        let w = Rc::downgrade(&ui);
        ui.folder_btn.connect_clicked(move |_| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().request_pick_folder();
                ui.refresh();
            }
        });

        let w = Rc::downgrade(&ui);
        ui.volume_scale.connect_value_changed(move |s| {
            let Some(ui) = w.upgrade() else { return };
            if ui.updating.get() {
                return;
            }
            {
                let mut e = ui.engine.borrow_mut();
                let v = s.value() as f32;
                e.set_volume(v);
                // Kéo thanh trượt lên lại là tự bật tiếng.
                e.set_muted(v <= 0.001);
            }
            ui.refresh();
        });
        let w = Rc::downgrade(&ui);
        mute_btn.connect_clicked(move |_| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().set_muted(true);
                ui.refresh();
            }
        });
        let w = Rc::downgrade(&ui);
        let note = vol_note.clone();
        let mute_btn2 = mute_btn.clone();
        ui.volume_btn.popover().unwrap().connect_show(move |_| {
            if let Some(ui) = w.upgrade() {
                note.set_text(&ui.tr("Chỉ giọng đọc của app", "App voice only"));
                mute_btn2.set_tooltip_text(Some(&ui.tr("Tắt tiếng", "Mute")));
            }
        });

        for (btn, lang) in [(ui.vi_btn.clone(), "vi"), (ui.en_btn.clone(), "en")] {
            let w = Rc::downgrade(&ui);
            btn.connect_toggled(move |b| {
                let Some(ui) = w.upgrade() else { return };
                if b.is_active() && !ui.updating.get() {
                    ui.engine.borrow_mut().set_lang(lang);
                    ui.refresh();
                }
            });
        }

        dialogs::build_coffee(&ui, &ui.coffee_btn);

        // Menu ứng dụng / phím tắt: Ctrl+, (⌘, khi chạy trên Mac) mở cài đặt như bản macOS.
        if let Some(app) = ui.window.application() {
            let pref = gio::SimpleAction::new("preferences", None);
            let w = Rc::downgrade(&ui);
            pref.connect_activate(move |_, _| {
                if let Some(ui) = w.upgrade() {
                    crate::settings_window::show(&ui, crate::settings_window::Pane::General);
                }
            });
            app.add_action(&pref);
            app.set_accels_for_action("app.preferences", &["<Primary>comma"]);
            let about = gio::SimpleAction::new("about", None);
            let w = Rc::downgrade(&ui);
            about.connect_activate(move |_, _| {
                if let Some(ui) = w.upgrade() {
                    dialogs::show_about(&ui);
                }
            });
            app.add_action(&about);
            let quit = gio::SimpleAction::new("quit", None);
            let a = app.clone();
            quit.connect_activate(move |_, _| a.quit());
            app.add_action(&quit);
            app.set_accels_for_action("app.quit", &["<Primary>q"]);
            // Menu chính (Xem / Trợ giúp). Phím tắt thật do bộ bắt phím của cửa sổ lo (attach_app_shortcuts).
            let simple = |name: &str, f: Box<dyn Fn(&Rc<Ui>)>| {
                let a = gio::SimpleAction::new(name, None);
                let w = Rc::downgrade(&ui);
                a.connect_activate(move |_, _| {
                    if let Some(ui) = w.upgrade() {
                        f(&ui);
                    }
                });
                app.add_action(&a);
            };
            simple("toggle-chrome", Box::new(|ui| ui.set_hide_chrome(!ui.hide_chrome.get())));
            simple("toggle-files", Box::new(|ui| ui.files_btn.set_active(!ui.files_btn.is_active())));
            simple("fullscreen", Box::new(|ui| ui.toggle_fullscreen()));
            simple("help", Box::new(|ui| crate::help::show(ui, None)));
            let topic = gio::SimpleAction::new("help-topic", Some(glib::VariantTy::STRING));
            let w = Rc::downgrade(&ui);
            topic.connect_activate(move |_, v| {
                if let (Some(ui), Some(id)) = (w.upgrade(), v.and_then(|v| v.str().map(str::to_string))) {
                    crate::help::show(&ui, Some(&id));
                }
            });
            app.add_action(&topic);
        }

        let w = Rc::downgrade(&ui);
        settings_btn.connect_clicked(move |b| {
            if let Some(ui) = w.upgrade() {
                dialogs::show_settings(&ui, b);
            }
        });

        // Tooltip theo ngôn ngữ.
        let w = Rc::downgrade(&ui);
        let (hb, ab, sb) = (help_btn.clone(), agents_btn.clone(), settings_btn.clone());
        let (hide_tip, show_tip) = (hide_btn.clone(), show_btn.clone());
        ui.vi_btn.connect_notify_local(Some("active"), move |_, _| {
            if let Some(ui) = w.upgrade() {
                hb.set_tooltip_text(Some(&ui.tr("Các lệnh", "Commands")));
                ab.set_tooltip_text(Some(&ui.tr("Trợ lý AI", "AI agents")));
                sb.set_tooltip_text(Some(&ui.tr("Cài đặt", "Settings")));
                hide_tip.set_tooltip_text(Some(&ui.tr("Ẩn header và footer để có thêm chỗ làm việc (Ctrl+Shift+H)", "Hide header and footer for more room (Ctrl+Shift+H)")));
                show_tip.set_tooltip_text(Some(&ui.tr("Hiện header và footer (Ctrl+Shift+H)", "Show header and footer (Ctrl+Shift+H)")));
            }
        });

        // Theme hệ thống.
        let sm = adw::StyleManager::default();
        ui.engine.borrow_mut().set_system_dark(sm.is_dark());
        let w = Rc::downgrade(&ui);
        sm.connect_dark_notify(move |sm| {
            if let Some(ui) = w.upgrade() {
                ui.engine.borrow_mut().set_system_dark(sm.is_dark());
                ui.refresh();
            }
        });

        // Mở lại đúng bố cục chia màn hình lúc tắt app; mỗi giây lưu tab / thư mục / bố cục (session.json).
        {
            let (saved, active) = { let e = ui.engine.borrow(); (e.saved_layout(), e.snapshot().active_tab) };
            ui.split.restore(&saved, active);
        }
        let w = Rc::downgrade(&ui);
        glib::timeout_add_local(Duration::from_secs(1), move || match w.upgrade() {
            Some(ui) => {
                let l = ui.split.saved();
                ui.engine.borrow_mut().save_session(l);
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });

        // Vòng lặp ~30 lần/giây.
        let w = Rc::downgrade(&ui);
        glib::timeout_add_local(Duration::from_millis(33), move || match w.upgrade() {
            Some(ui) => {
                ui.refresh();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });

        let w = Rc::downgrade(&ui);
        ui.window.connect_close_request(move |_| {
            if let Some(ui) = w.upgrade() {
                ui.speech.borrow_mut().stop();
                let l = ui.split.saved();
                ui.engine.borrow_mut().save_session(l);
                ui.engine.borrow_mut().close();
            }
            glib::Propagation::Proceed
        });

        // Chỉ để kiểm thử: JARVIS_RUN="open shell;;echo hi;;@settings" chạy lần lượt các lệnh cách nhau 1,5 giây
        // ("@settings" mở bảng cài đặt).
        if let Ok(list) = std::env::var("JARVIS_RUN") {
            for (i, c) in list.split(";;").map(str::to_string).enumerate() {
                let w = Rc::downgrade(&ui);
                let sb = settings_btn.clone();
                glib::timeout_add_local_once(Duration::from_millis(1500 * (i as u64 + 1)), move || {
                    if let Some(ui) = w.upgrade() {
                        if c == "@settings" {
                            dialogs::show_settings(&ui, &sb);
                            return;
                        }
                        if c == "@coffee" {
                            ui.coffee_btn.popup();
                            return;
                        }
                        if let Some(t) = c.strip_prefix("@help") {
                            crate::help::show(&ui, Some(t.trim_start_matches(':')).filter(|t| !t.is_empty()));
                            return;
                        }
                        if c == "@hide" || c == "@show" {
                            ui.set_hide_chrome(c == "@hide");
                            return;
                        }
                        if c == "@files" {
                            ui.files_btn.set_active(!ui.files_btn.is_active());
                            return;
                        }
                        if let Some(edge) = c.strip_prefix("@dock") {
                            // @dock:<tab>:<right|down|left|up|swap> đặt tab đó vào cạnh của tab đang mở (thử nghiệm chia màn hình).
                            let mut it = edge.trim_start_matches(':').split(':');
                            let tab = it.next().and_then(|t| t.parse::<usize>().ok()).unwrap_or(0);
                            let e = match it.next() {
                                Some("left") => Edge::Left,
                                Some("up") => Edge::Top,
                                Some("down") => Edge::Bottom,
                                Some("swap") => Edge::Center,
                                _ => Edge::Right,
                            };
                            let s = ui.engine.borrow().snapshot();
                            if ui.split.dock(tab, s.active_tab, e, s.tabs.len()) {
                                ui.engine.borrow_mut().select_tab(tab);
                                ui.refresh_force();
                            }
                            return;
                        }
                        if c == "@tab" {
                            ui.engine.borrow_mut().new_tab();
                            ui.refresh_force();
                            return;
                        }
                        if c == "@about" {
                            dialogs::show_about(&ui);
                            return;
                        }
                        if c == "@settings-about" {
                            crate::settings_window::show(&ui, crate::settings_window::Pane::About);
                            return;
                        }
                        if c == "@settings-window" {
                            crate::settings_window::show(&ui, crate::settings_window::Pane::General);
                            return;
                        }
                        ui.engine.borrow_mut().submit(&c);
                        ui.refresh();
                    }
                });
            }
        }

        ui.refresh_force();
        ui.vi_btn.notify("active");
        ui.window.present();
        ui.focus_term();
        ui
    }

    /// Chạy một nhịp của động cơ: việc cần làm hộ, rồi vẽ lại nếu có gì đổi.
    pub fn refresh(self: &Rc<Self>) {
        if self.speech.borrow_mut().poll_ended() {
            self.engine.borrow_mut().speech_ended();
        }
        let changed = self.engine.borrow_mut().tick();
        let actions = self.engine.borrow_mut().take_actions();
        for a in actions {
            self.handle(a);
        }
        if changed {
            self.update();
        }
    }

    pub fn refresh_force(self: &Rc<Self>) {
        self.engine.borrow_mut().tick();
        self.update();
    }

    fn handle(self: &Rc<Self>, a: HostAction) {
        match a {
            HostAction::Speak { text, lang, rate, volume } => {
                if !self.speech.borrow_mut().speak(&text, &lang, rate, volume) {
                    self.engine.borrow_mut().speech_ended();
                }
            }
            HostAction::StopSpeaking => self.speech.borrow_mut().stop(),
            HostAction::Minimize { on } => {
                if on {
                    self.window.minimize();
                } else {
                    // "Lại đây / on top": cửa sổ đang ở workspace khác (hoặc thu nhỏ) thì ẩn rồi hiện lại, để nó xuất hiện
                    // ở workspace người dùng đang đứng thay vì kéo người dùng sang workspace cũ. Toàn màn hình thì giữ nguyên.
                    if !self.window.is_active() && !self.window.is_fullscreen() {
                        self.window.set_visible(false);
                    }
                    self.window.present();
                }
            }
            HostAction::Fullscreen { on } => {
                if on {
                    self.window.fullscreen()
                } else {
                    self.window.unfullscreen()
                }
            }
            HostAction::PickFolder { initial } => {
                let d = gtk::FileDialog::builder().title(self.tr("Chọn thư mục làm việc", "Choose working folder")).modal(true).build();
                d.set_initial_folder(Some(&gio::File::for_path(&initial)));
                let w = Rc::downgrade(self);
                d.select_folder(Some(&self.window), None::<&gio::Cancellable>, move |r| {
                    if let (Some(ui), Ok(f)) = (w.upgrade(), r) {
                        if let Some(p) = f.path() {
                            ui.engine.borrow_mut().set_work_dir(&p.to_string_lossy());
                            ui.refresh();
                        }
                    }
                });
            }
            HostAction::Sound { name } => speech::play_sound(&name, &WidgetExt::display(&self.window)),
        }
    }

    fn update(self: &Rc<Self>) {
        let mut s = self.engine.borrow().snapshot();
        // Bố cục chia màn hình theo tab đang mở; báo cho động cơ biết các tab đang hiện để nó gửi màn hình của từng ô.
        if let Some(first) = self.split.sync(s.tabs.len(), s.active_tab) {
            self.engine.borrow_mut().select_tab(first);
            s = self.engine.borrow().snapshot();
        }
        self.engine.borrow_mut().set_visible_tabs(self.split.leaves());
        let first = self.last.borrow().is_none();
        let prev_focus = self.last.borrow().as_ref().map(|p| p.focus_tick);
        let prev_lang = self.last.borrow().as_ref().map(|p| p.settings.lang.clone());
        *self.last.borrow_mut() = Some(s.clone());
        self.updating.set(true);

        self.tint.borrow_mut().phase = s.phase;
        self.status.set_text(&s.status);
        self.heard.set_text(&s.heard);

        let accent = visuals::phase_colors(if s.phase == Phase::Off { Phase::Ready } else { s.phase })[0];
        let idle_hint = self.tr("Enter để mở terminal, gõ lệnh bất kỳ rồi Enter để chạy, hoặc “open claude” / “open kiro”…", "Press Enter to open a terminal, type any command and Enter to run it, or “open claude” / “open kiro”…");
        if !self.split.render(&s, (accent.0, accent.1, accent.2), &idle_hint) {
            self.term.update(&s, (accent.0, accent.1, accent.2));
            let manual = s.tabs.get(s.active_tab).map_or("", |t| t.manual.as_str());
            self.term.set_manual(s.active_tab, !s.session_running, manual, &idle_hint);
        }
        // Báo số cột vừa khung cho engine để PTY đổi cỡ theo cỡ chữ / cỡ cửa sổ.
        let sizes = self.split.pane_sizes();
        let mut e = self.engine.borrow_mut();
        if sizes.is_empty() {
            e.set_tab_size(s.active_tab, self.term.cols(), self.term.rows());
        } else {
            for (tab, c, r) in sizes {
                e.set_tab_size(tab, c, r);
            }
        }
        drop(e);

        self.cmd_entry.set_placeholder_text(Some(&self.tr("Lệnh cho Jarvis: dừng, làm đi, trạng thái, gõ …, xuống 2 lần…", "Jarvis command: stop, do it, status, type …, down 2 times…")));
        self.prompt.set_visible(s.session_running);
        self.cmd_entry.set_visible(s.session_running);
        self.bottom_spacer.set_visible(!s.session_running);
        self.quit_btn.set_visible(s.session_running);
        // Nút Tự duyệt luôn hiện (như bản macOS): bật sẵn trước khi mở Kiro / Claude.
        self.quit_btn.set_label(&self.tr("✕ Thoát", "✕ Quit"));
        self.quit_btn.set_tooltip_text(Some(&self.tr(&format!("Đóng phiên {} và xoá terminal", s.agent_title), &format!("Close the {} session and clear the terminal", s.agent_title))));

        // Độ trong suốt + màu nền của khung terminal.
        self.alpha_scale.set_value(s.settings.term_alpha as f64);
        self.alpha_scale.set_tooltip_text(Some(&self.tr("Độ trong suốt của terminal", "Terminal opacity")));
        let rgb = |v: u32| ((v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff);
        let (br, bgc, bb) = rgb(s.term_bg);
        let base = format!("{br},{bgc},{bb}");
        // Nền tự chọn có thể ngược sáng / tối với giao diện: chữ trong khung terminal theo màu chữ của nền.
        let text = if s.settings.term_bg.is_empty() {
            String::new()
        } else {
            let (fr, fg, fb) = rgb(s.term_fg);
            format!(" .term-panel, .tab-item.active .tab-title {{ color: rgb({fr},{fg},{fb}); }}")
        };
        // Chữ tab không mở nằm trên nền cực quang: đổ bóng màu nền để chữ nổi lên.
        let halo = if s.dark { "rgba(0,0,0,0.45)" } else { "rgba(255,255,255,0.6)" };
        // Đỏ / xanh của nút đóng tab: bản sáng / tối như màu hệ thống của macOS.
        let (red, blue) = if s.dark { ("#ff453a", "#0a84ff") } else { ("#ff3b30", "#007aff") };
        let panel = format!(
            ".term-panel {{ background-color: rgba({base},{:.2}); }} .tab-title, .tab-hint {{ text-shadow: 0 0 2px {halo}; }} .tab-item.active .tab-title {{ text-shadow: none; }} \
             .tab-item.active button.tab-close {{ color: {red}; background: alpha({red}, 0.14); }} \
             .tab-item.active button.tab-close:hover {{ color: white; background: alpha({red}, 0.9); }} \
             .tab-item:not(.active) button.tab-close {{ color: {blue}; background: alpha({blue}, 0.14); }} \
             .tab-item:not(.active) button.tab-close:hover {{ color: white; background: alpha({blue}, 0.9); }}{text}",
            s.settings.term_alpha
        );
        self.tabs.set_fill([br as f64 / 255.0, bgc as f64 / 255.0, bb as f64 / 255.0, s.settings.term_alpha as f64]);
        if *self.panel_sig.borrow() != panel {
            self.panel_css.load_from_string(&panel);
            *self.panel_sig.borrow_mut() = panel;
        }

        self.folder_label.set_text(&s.work_dir_label);
        self.folder_btn.set_tooltip_text(Some(&format!("{}\n{}", s.settings.work_dir, self.tr("Chọn thư mục làm việc", "Choose working folder"))));

        let vol = if s.settings.muted { 0.0 } else { s.settings.volume };
        self.volume_scale.set_value(vol as f64);
        self.volume_pct.set_text(&format!("{}%", (vol * 100.0).round() as i32));
        self.volume_btn.set_icon_name(match vol {
            v if v <= 0.001 => "jarvis-speaker-slash-symbolic",
            v if v < 0.34 => "jarvis-speaker-1-symbolic",
            v if v < 0.67 => "jarvis-speaker-2-symbolic",
            _ => "jarvis-speaker-3-symbolic",
        });
        self.volume_btn.set_tooltip_text(Some(&self.tr("Bấm: chỉnh âm lượng", "Click: volume")));

        // Tự duyệt + vô lăng.
        self.auto_btn.set_active(s.settings.auto_approve);
        self.auto_label.set_text(&self.tr("Tự duyệt", "Auto Approve"));
        self.auto_btn.set_tooltip_text(Some(&self.tr(
            "Tự duyệt: khi Kiro hỏi quyền thì tự chọn “Create allow rule” rồi “Trust entire tool”. Nói hoặc gõ “bật tự duyệt” / “tắt tự duyệt”.",
            "Auto Approve: when Kiro asks for permission, pick “Create allow rule”, then “Trust entire tool” automatically. You can also say or type “bật tự duyệt” / “tắt tự duyệt”.",
        )));
        self.manual_btn.set_active(s.settings.manual_mode);
        self.manual_btn.set_tooltip_text(Some(&self.tr(
            "Vô lăng: tự điều khiển, tắt cả mic lẫn loa",
            "Steering wheel: drive it yourself, mutes both mic and speaker",
        )));
        // Chế độ vô lăng đã tắt loa: ẩn nút âm lượng .
        self.volume_btn.set_visible(!s.settings.manual_mode);
        self.files.sync(&s.settings.work_dir, s.settings.lang == "vi");
        self.files_btn.set_tooltip_text(Some(&self.tr("Hiện / ẩn danh sách file của thư mục làm việc", "Show / hide the working folder's files")));
        self.files_btn2.set_tooltip_text(self.files_btn.tooltip_text().as_deref());

        self.vi_btn.set_active(s.settings.lang == "vi");
        self.en_btn.set_active(s.settings.lang == "en");
        if prev_lang.as_deref() != Some(s.settings.lang.as_str()) {
            self.vi_btn.notify("active");
            dialogs::build_coffee(self, &self.coffee_btn);
            crate::settings_window::refresh_if_open();
            crate::help::refresh_if_open();
        }

        // Giao diện sáng: CSS dùng lớp này (vd vô lăng cam tươi hơn).
        if s.dark {
            self.window.remove_css_class("light-ui");
        } else {
            self.window.add_css_class("light-ui");
        }

        // Theme
        if *self.theme.borrow() != s.settings.theme {
            let sm = adw::StyleManager::default();
            sm.set_color_scheme(match s.settings.theme.as_str() {
                "dark" => adw::ColorScheme::ForceDark,
                "light" => adw::ColorScheme::ForceLight,
                _ => adw::ColorScheme::Default,
            });
            *self.theme.borrow_mut() = s.settings.theme.clone();
        }

        // Huy hiệu phím
        {
            let mut list = self.flashes.borrow_mut();
            let now = Instant::now();
            let mut births: HashMap<i32, Instant> = list.iter().map(|(f, b, _)| (f.id, *b)).collect();
            list.clear();
            for f in &s.flashes {
                let b = *births.entry(f.id).or_insert(now);
                list.push((f.clone(), b, self.split.pane_rect(f.tab)));
            }
            // Chỉ vẽ huy hiệu mới nhất cho dễ đọc khi phím đến liên tục (như ZStack của macOS, cái sau đè cái trước).
            if list.len() > 1 {
                let last = list.pop().unwrap();
                list.retain(|(_, b, _)| b.elapsed().as_secs_f64() > 0.3);
                list.push(last);
            }
        }
        self.badges.queue_draw();

        self.rebuild_tabs(&s);
        self.rebuild_agents(&s);
        self.rebuild_help(&s);
        self.rebuild_menu(&s);

        self.updating.set(false);
        if first || prev_focus != Some(s.focus_tick) {
            self.focus_term();
        }
    }

    /// Phím tắt tab, bắt ở pha capture của cửa sổ để chạy trước terminal (Ctrl+T / Ctrl+W nếu không sẽ thành mã điều khiển gửi vào CLI):
    /// Ctrl+T tab mới, Ctrl+W đóng tab, Ctrl+1..9 chọn tab, Ctrl+Tab / Ctrl+Shift+Tab tab (hoặc ô khi chia màn hình) sau / trước.
    fn attach_tab_shortcuts(ui: &Rc<Ui>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(ui);
        keys.connect_key_pressed(move |_, key, _, state| {
            let mods = state & (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let rest = mods - gdk::ModifierType::SHIFT_MASK;
            if rest != gdk::ModifierType::CONTROL_MASK {
                return glib::Propagation::Proceed;
            }
            let Some(ui) = w.upgrade() else { return glib::Propagation::Proceed };
            let (count, active) = {
                let e = ui.engine.borrow();
                let s = e.snapshot();
                (s.tabs.len(), s.active_tab)
            };
            let digit = key.to_unicode().and_then(|c| c.to_digit(10)).filter(|d| (1..=9).contains(d));
            let mut e = ui.engine.borrow_mut();
            match key {
                gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                    let back = shift || key == gdk::Key::ISO_Left_Tab;
                    // Đang chia màn hình: chuyển giữa các ô.
                    let next = ui.split.cycle(active, if back { -1 } else { 1 });
                    e.select_tab(next.unwrap_or(if back { (active + count - 1) % count } else { (active + 1) % count }));
                }
                _ if shift => return glib::Propagation::Proceed,
                gdk::Key::t | gdk::Key::T => {
                    // Đang chia màn hình: tab mới vào nhóm của ô đang mở.
                    if ui.split.is_split() {
                        drop(e);
                        ui.new_tab_beside(active);
                        return glib::Propagation::Stop;
                    }
                    e.new_tab()
                }
                gdk::Key::w | gdk::Key::W => {
                    drop(e);
                    crate::dialogs::confirm_close_tab(&ui, active);
                    return glib::Propagation::Stop;
                }
                _ => match digit {
                    Some(d) => e.select_tab(d as usize - 1),
                    None => return glib::Propagation::Proceed,
                },
            }
            drop(e);
            ui.refresh();
            glib::Propagation::Stop
        });
        ui.window.add_controller(keys);
    }

    /// Phím tắt của app (tương ứng menu Xem / Phiên / Giọng nói của bản macOS), bắt ở pha capture như phím tắt tab.
    /// Tránh Ctrl+chữ trơn vì CLI dùng làm mã điều khiển:
    /// F11 toàn màn hình, F1 danh sách lệnh, Shift+F1 / Ctrl+Shift+/ cửa sổ Trợ giúp, Ctrl+Shift+H ẩn / hiện header và footer, Ctrl+Shift+E panel file, Ctrl+Shift+O chọn thư mục, Ctrl+Shift+W đóng phiên,
    /// Ctrl+Alt+K / L mở Kiro / Claude, Ctrl+Alt+A tự duyệt, Ctrl+Alt+M tắt tiếng, Ctrl+Alt+S chế độ vô lăng.
    fn attach_app_shortcuts(ui: &Rc<Ui>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(ui);
        keys.connect_key_pressed(move |_, key, _, state| {
            let mods = state & (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK);
            let Some(ui) = w.upgrade() else { return glib::Propagation::Proceed };
            let ctrl_shift = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
            let ctrl_alt = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK;
            let letter = key.to_unicode().map(|c| c.to_ascii_lowercase());
            if mods.is_empty() && key == gdk::Key::F11 {
                if ui.window.is_fullscreen() {
                    ui.window.unfullscreen();
                } else {
                    ui.window.fullscreen();
                }
            } else if mods.is_empty() && key == gdk::Key::F1 {
                ui.help_btn.popup();
            } else if mods == ctrl_shift && letter == Some('h') {
                let on = !ui.hide_chrome.get();
                ui.set_hide_chrome(on);
            } else if (mods == ctrl_shift && matches!(letter, Some('/' | '?'))) || (mods == gdk::ModifierType::SHIFT_MASK && key == gdk::Key::F1) {
                crate::help::show(&ui, None);
            } else if mods == ctrl_shift && letter == Some('e') {
                ui.files_btn.set_active(!ui.files_btn.is_active());
            } else if mods == ctrl_shift && letter == Some('o') {
                ui.engine.borrow_mut().request_pick_folder();
            } else if mods == ctrl_shift && letter == Some('w') {
                ui.engine.borrow_mut().close();
            } else if mods == ctrl_alt && matches!(letter, Some('k' | 'l')) {
                let id = if letter == Some('k') { "kiro" } else { "claude" };
                ui.engine.borrow_mut().open_agent(id);
            } else if mods == ctrl_alt && matches!(letter, Some('a' | 'm' | 's')) {
                let s = ui.engine.borrow().snapshot().settings;
                let mut e = ui.engine.borrow_mut();
                match letter {
                    Some('a') => e.set_auto_approve(!s.auto_approve),
                    Some('m') => e.set_muted(!s.muted),
                    _ => e.set_manual_mode(!s.manual_mode),
                }
            } else {
                return glib::Propagation::Proceed;
            }
            ui.refresh();
            glib::Propagation::Stop
        });
        ui.window.add_controller(keys);
    }

    /// Thanh tab: chấm xanh khi đang chạy, chấm cam khi cần chú ý, tên, gợi ý Ctrl+số / nút ×; nút + ở cuối tạo tab mới.
    fn rebuild_tabs(self: &Rc<Self>, s: &Snapshot) {
        let split = self.split.is_split();
        let leaves = self.split.leaves();
        let sig = format!("{}|{}|{split}|{leaves:?}|{:?}", s.settings.lang, s.active_tab, s.tabs.iter().map(|t| (&t.title, t.running, t.attention)).collect::<Vec<_>>());
        if *self.tabs_sig.borrow() == sig {
            return;
        }
        *self.tabs_sig.borrow_mut() = sig;
        self.tabs.set_menu([self.tr("Chia sang phải", "Split Right"), self.tr("Chia xuống dưới", "Split Down"), self.tr("Bỏ chia màn hình", "Unsplit")], split);
        self.split.set_texts(&self.tr("Kéo để đổi kích thước", "Drag to resize"), &self.tr("Tab mới trong ô này", "New tab in this pane"), &self.tr("Đóng tab (Ctrl+W)", "Close tab (Ctrl+W)"));
        // Từ 2 ô trở lên không còn thanh tab phía trên: mỗi ô có thanh tab riêng (như macOS).
        self.tabs.widget.set_visible(!split);
        self.tabs.update(&s.tabs, s.active_tab, &self.tr("Đóng tab (Ctrl+W)", "Close tab (Ctrl+W)"), &self.tr("Tab mới (Ctrl+T)", "New tab (Ctrl+T)"));
    }

    /// Menu chính ☰: Xem, Cài đặt / Giới thiệu, và menu con Trợ giúp (mở cửa sổ Trợ giúp ở đúng chủ đề).
    fn rebuild_menu(&self, s: &Snapshot) {
        if *self.menu_sig.borrow() == s.settings.lang {
            return;
        }
        *self.menu_sig.borrow_mut() = s.settings.lang.clone();
        let m = gio::Menu::new();
        let view = gio::Menu::new();
        view.append(Some(&self.tr("Ẩn / hiện header và footer", "Hide / Show Header and Footer")), Some("app.toggle-chrome"));
        view.append(Some(&self.tr("Panel file", "File Panel")), Some("app.toggle-files"));
        view.append(Some(&self.tr("Toàn màn hình", "Full Screen")), Some("app.fullscreen"));
        m.append_section(Some(&self.tr("Xem", "View")), &view);
        let app = gio::Menu::new();
        app.append(Some(&self.tr("Cài đặt…", "Settings…")), Some("app.preferences"));
        app.append(Some(&self.tr("Giới thiệu JarvisTerminal", "About JarvisTerminal")), Some("app.about"));
        m.append_section(None, &app);
        let help = gio::Menu::new();
        let main = gio::Menu::new();
        main.append(Some(&self.tr("Trợ giúp JarvisTerminal", "JarvisTerminal Help")), Some("app.help"));
        help.append_section(None, &main);
        let topics = gio::Menu::new();
        for (id, vi, en) in crate::help::menu_topics() {
            topics.append(Some(&self.tr(vi, en)), Some(&format!("app.help-topic::{id}")));
        }
        help.append_section(None, &topics);
        m.append_submenu(Some(&self.tr("Trợ giúp", "Help")), &help);
        self.menu_btn.set_menu_model(Some(&m));
        self.menu_btn.set_tooltip_text(Some(&self.tr("Menu: Xem, Cài đặt, Trợ giúp", "Menu: View, Settings, Help")));
    }

    fn rebuild_agents(self: &Rc<Self>, s: &Snapshot) {
        let sig = format!("{}|{}|{:?}", s.settings.lang, s.session_running, s.agents.iter().map(|a| (&a.id, &a.title, a.running)).collect::<Vec<_>>());
        if *self.agents_sig.borrow() == sig {
            return;
        }
        *self.agents_sig.borrow_mut() = sig;
        while let Some(c) = self.agents_box.first_child() {
            self.agents_box.remove(&c);
        }
        let pop = self.agents_box.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>();
        let row = |icon: &str, title: &str| {
            let b = gtk::Button::new();
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            bx.append(&gtk::Image::from_icon_name(icon));
            let l = gtk::Label::builder().label(title).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
            bx.append(&l);
            b.set_child(Some(&bx));
            b.add_css_class("flat");
            b.add_css_class("menu-row");
            b.set_hexpand(true);
            b
        };
        for a in &s.agents {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let title = if a.running { format!("{} ●", self.tr(&format!("Mở {}", a.title), &format!("Open {}", a.title))) } else { self.tr(&format!("Mở {}", a.title), &format!("Open {}", a.title)) };
            let b = row("jarvis-terminal-symbolic", &title);
            b.set_tooltip_text(Some(&a.command));
            let (w, id, p) = (Rc::downgrade(self), a.id.clone(), pop.clone());
            b.connect_clicked(move |_| {
                if let Some(p) = &p {
                    p.popdown();
                }
                if let Some(ui) = w.upgrade() {
                    ui.engine.borrow_mut().open_agent(&id);
                    ui.refresh();
                }
            });
            line.append(&b);
            if !a.builtin {
                let edit = gtk::Button::from_icon_name("jarvis-pencil-symbolic");
                edit.add_css_class("flat");
                let (w, a2, p) = (Rc::downgrade(self), a.clone(), pop.clone());
                edit.connect_clicked(move |_| {
                    if let Some(p) = &p {
                        p.popdown();
                    }
                    if let Some(ui) = w.upgrade() {
                        dialogs::edit_agent(&ui, Some(&a2));
                    }
                });
                let del = gtk::Button::from_icon_name("jarvis-trash-symbolic");
                del.add_css_class("flat");
                let (w, id) = (Rc::downgrade(self), a.id.clone());
                del.connect_clicked(move |_| {
                    if let Some(ui) = w.upgrade() {
                        ui.engine.borrow_mut().delete_agent(&id);
                        ui.refresh();
                    }
                });
                line.append(&edit);
                line.append(&del);
            }
            self.agents_box.append(&line);
        }
        self.agents_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let add = row("jarvis-plus-circle-symbolic", &self.tr("Tạo lệnh mở mới…", "New launcher…"));
        let (w, p) = (Rc::downgrade(self), pop.clone());
        add.connect_clicked(move |_| {
            if let Some(p) = &p {
                p.popdown();
            }
            if let Some(ui) = w.upgrade() {
                dialogs::edit_agent(&ui, None);
            }
        });
        self.agents_box.append(&add);
        if s.session_running {
            let close = row("jarvis-xmark-circle-symbolic", &self.tr("Đóng phiên", "Close session"));
            let (w, p) = (Rc::downgrade(self), pop);
            close.connect_clicked(move |_| {
                if let Some(p) = &p {
                    p.popdown();
                }
                if let Some(ui) = w.upgrade() {
                    ui.engine.borrow_mut().close();
                    ui.refresh();
                }
            });
            self.agents_box.append(&close);
        }
    }

    fn rebuild_help(self: &Rc<Self>, s: &Snapshot) {
        let sig = s.settings.lang.clone();
        if *self.help_sig.borrow() == sig {
            return;
        }
        *self.help_sig.borrow_mut() = sig;
        self.help_title.set_text(&self.tr("Lệnh (gõ ở ô dưới terminal)", "Commands (type in the box under the terminal)"));
        while let Some(c) = self.help_box.first_child() {
            self.help_box.remove(&c);
        }
        let note = gtk::Label::builder()
            .label(self.tr(
                "Gõ như khi nói với Jarvis. Câu không phải lệnh sẽ được dán vào CLI và Enter. Bấm một lệnh để điền vào ô.",
                "Type as you'd talk to Jarvis. Anything that isn't a command is pasted into the CLI with Enter. Click a command to fill the box.",
            ))
            .wrap(true)
            .xalign(0.0)
            .max_width_chars(48)
            .css_classes(["caption", "dim-label"])
            .build();
        self.help_box.append(&note);
        for c in &s.commands {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("menu-row");
            let col = gtk::Box::new(gtk::Orientation::Vertical, 1);
            col.append(&gtk::Label::builder().label(&c.say).xalign(0.0).css_classes(["cmd-say"]).wrap(true).build());
            col.append(&gtk::Label::builder().label(&c.what).xalign(0.0).wrap(true).max_width_chars(48).css_classes(["caption", "dim-label"]).build());
            b.set_child(Some(&col));
            let say = c.say.split(" / ").next().unwrap_or("").replace(['<', '>'], "").to_string();
            let (w, box_) = (Rc::downgrade(self), self.help_box.clone());
            b.connect_clicked(move |_| {
                if let Some(ui) = w.upgrade() {
                    if let Some(p) = box_.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
                        p.popdown();
                    }
                    let entry = ui.active_entry();
                    entry.set_text(&say);
                    entry.grab_focus();
                    entry.set_position(-1);
                }
            });
            self.help_box.append(&b);
        }
    }
}
