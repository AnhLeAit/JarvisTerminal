//! Khung terminal: GtkTextView chỉ đọc (chọn / sao chép được), phím gõ và bộ gõ (IBus / Fcitx, gồm tiếng Việt)
//! được chuyển thẳng vào PTY. Bấm chuột một lần = đưa con trỏ soạn thảo tới đó (như bản macOS).

use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene, pango};
use jarvis_backend::engine::{CursorView, RunView};
use jarvis_backend::{NamedKey, Snapshot};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Đường dẫn của các file (bỏ file không có đường dẫn cục bộ), mỗi dòng một đường dẫn.
fn file_paths(files: &[gio::File]) -> String {
    files.iter().filter_map(|f| f.path()).map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n")
}

type TagKey = (u32, Option<u32>, bool, bool, bool);

/// Việc terminal báo lên cửa sổ chính.
pub enum Input {
    Named(NamedKey, bool),
    Text(String, bool, bool),
    Paste(String),
    /// Dán / thả file: mỗi dòng một đường dẫn.
    PasteFiles(String),
    Click(usize, usize),
    /// Ctrl+X: xoá phần chọn (dòng, cột ô đầu, cột ô cuối) khỏi dòng lệnh; chữ đã được copy.
    Cut(usize, usize, usize),
    /// Như `Cut` cho vùng chọn nhiều dòng: (dòng, cột ô) đầu và (dòng, cột ô) cuối (không gồm).
    CutRange(usize, usize, usize, usize),
    /// Phóng / thu chữ theo hệ số (Ctrl +/-, Ctrl+cuộn, chụm hai ngón).
    ZoomBy(f64),
    /// Về cỡ chữ mặc định (Ctrl+0).
    ZoomReset,
    /// Lăn chuột n nấc (dương = lên); xử lý được khi chương trình trong terminal đang bắt chuột. 0 = chỉ hỏi.
    Wheel(i32),
    /// Bộ gõ đổi chữ đang soạn từ (cũ, mới): gửi thẳng vào terminal (xem `Engine::compose`).
    Compose(String, String),
}

pub struct Terminal {
    /// Khung của ô: vùng chữ (`scroller`) và, lúc chưa có phiên, ô nhập lệnh của tab ngay bên dưới.
    pub root: gtk::Box,
    pub scroller: gtk::ScrolledWindow,
    /// Ô nhập lệnh của tab (lúc chưa có phiên) và hàng chứa nó.
    pub entry: gtk::Entry,
    manual_row: gtk::Box,
    /// Tab mà ô nhập đang hiện chữ của nó (khung đơn đổi tab thì nạp chữ của tab mới).
    manual_tab: Cell<usize>,
    pub view: gtk::TextView,
    buffer: gtk::TextBuffer,
    tags: RefCell<HashMap<TagKey, gtk::TextTag>>,
    cursor_tag: gtk::TextTag,
    hint_tag: gtk::TextTag,
    last_rows: RefCell<Vec<Vec<RunView>>>,
    last_cursor: Cell<Option<CursorView>>,
    last_hint: RefCell<String>,
    last_dark: Cell<Option<bool>>,
    /// Mỗi dòng: cột ô bắt đầu của từng ký tự (để đổi vị trí bấm chuột sang cột ô).
    cells: RefCell<Vec<Vec<usize>>>,
    font_css: gtk::CssProvider,
    font_px: Cell<i32>,
    /// Số cột vừa khung ở cỡ chữ hiện tại.
    cols: Cell<u16>,
    /// Hệ số phóng chữ lấy từ cài đặt (backend), nhân với cỡ chữ tự co theo bề ngang.
    zoom: Cell<f64>,
    /// Ô con trỏ trước đó là ô trống chèn thêm (sau chữ cuối), không phải chữ có sẵn.
    cursor_padded: Cell<bool>,
    /// Sau ↑/↓ (duyệt lịch sử lệnh): cuộn xuống cuối khi nội dung đổi, để thấy dòng lệnh đang soạn.
    force_bottom_until: Cell<Option<Instant>>,
    /// Shift + ←/→/Home/End: ô (dòng, cột) con trỏ lúc bắt đầu chọn; vùng chọn là từ đó tới con trỏ thật.
    kb_anchor: Cell<Option<(usize, usize)>>,
}

impl Terminal {
    pub fn new(on_input: impl Fn(Input) -> bool + 'static) -> Rc<Terminal> {
        let buffer = gtk::TextBuffer::new(None);
        let view = gtk::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::None)
            .left_margin(14)
            .right_margin(14)
            .top_margin(14)
            .bottom_margin(14)
            .focusable(true)
            .css_classes(["jarvis-term"])
            .build();
        let scroller = gtk::ScrolledWindow::builder().child(&view).vexpand(true).hexpand(true).build();
        let cursor_tag = gtk::TextTag::builder().name("cursor").build();
        let hint_tag = gtk::TextTag::builder().name("hint").foreground_rgba(&gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)).build();
        buffer.tag_table().add(&hint_tag);
        buffer.tag_table().add(&cursor_tag);
        let font_css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &font_css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);

        let entry = gtk::Entry::builder().hexpand(true).css_classes(["cmd-entry"]).build();
        let prompt = gtk::Label::builder().label("›").css_classes(["prompt"]).build();
        let inner = gtk::Box::builder().spacing(8).margin_start(14).margin_end(14).margin_top(9).margin_bottom(9).build();
        inner.append(&prompt);
        inner.append(&entry);
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.add_css_class("faint");
        let manual_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        manual_row.append(&sep);
        manual_row.append(&inner);
        manual_row.set_visible(false);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.append(&scroller);
        root.append(&manual_row);

        let t = Rc::new(Terminal {
            root,
            entry,
            manual_row,
            manual_tab: Cell::new(usize::MAX),
            scroller,
            view,
            buffer,
            tags: RefCell::new(HashMap::new()),
            cursor_tag,
            hint_tag,
            last_rows: RefCell::new(vec![]),
            last_cursor: Cell::new(None),
            last_hint: RefCell::new(String::new()),
            last_dark: Cell::new(None),
            cells: RefCell::new(vec![]),
            font_css,
            font_px: Cell::new(0),
            cols: Cell::new(110),
            zoom: Cell::new(1.0),
            cursor_padded: Cell::new(false),
            force_bottom_until: Cell::new(None),
            kb_anchor: Cell::new(None),
        });
        t.attach_input(Rc::new(on_input));
        t
    }

    /// Ô nhập lệnh của tab `tab` trong khung này: hiện khi chưa có phiên (`show`), chữ lấy từ động cơ.
    /// Đang gõ trong ô thì giữ nguyên chữ, trừ khi khung vừa chuyển sang tab khác.
    pub fn set_manual(&self, tab: usize, show: bool, text: &str, placeholder: &str) {
        self.manual_row.set_visible(show);
        self.entry.set_placeholder_text(Some(placeholder));
        let switched = self.manual_tab.replace(tab) != tab;
        let typing = self.entry.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
        if (switched || !typing) && self.entry.text() != text {
            self.entry.set_text(text);
            self.entry.set_position(-1);
        }
    }

    /// Đưa focus bàn phím vào ô nhập (đang hiện) hoặc vào vùng chữ.
    pub fn focus(&self) {
        if self.manual_row.is_visible() {
            self.entry.grab_focus();
        } else {
            self.view.grab_focus();
        }
    }

    fn attach_input(self: &Rc<Self>, on_input: Rc<dyn Fn(Input) -> bool>) {
        let on_input_drop = on_input.clone();
        // Bộ gõ: chữ thường và chữ có dấu đến qua "commit".
        let im = gtk::IMMulticontext::new();
        im.set_client_widget(Some(&self.view));
        // Chữ đang soạn (preedit, vd ibus-bamboo / ibus-unikey) được gửi thẳng vào terminal khi gõ, không đợi chốt chữ:
        // `sent` là phần đã gửi, bộ gõ đổi gì thì chỉ sửa phần khác.
        let sent: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let cb = on_input.clone();
        let sent_c = sent.clone();
        let me_commit = Rc::downgrade(self);
        im.connect_commit(move |_, s| {
            let old = std::mem::take(&mut *sent_c.borrow_mut());
            if old.is_empty() {
                Self::replace_kb_selection(&me_commit, &*cb);
            }
            if old.is_empty() || !cb(Input::Compose(old, s.to_string())) {
                cb(Input::Text(s.to_string(), false, false));
            }
        });
        let cb = on_input.clone();
        let me_preedit = Rc::downgrade(self);
        im.connect_preedit_changed(move |im| {
            let (p, _, _) = im.preedit_string();
            let old = sent.borrow().clone();
            if old.is_empty() && !p.is_empty() {
                Self::replace_kb_selection(&me_preedit, &*cb);
            }
            if p.as_str() != old && cb(Input::Compose(old, p.to_string())) {
                *sent.borrow_mut() = p.to_string();
            }
        });

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.set_im_context(Some(&im));
        let cb = on_input.clone();
        let view = self.view.clone();
        let me_keys = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            let alt = state.contains(gdk::ModifierType::ALT_MASK);
            let named = match key {
                gdk::Key::Up | gdk::Key::KP_Up => Some(NamedKey::Up),
                gdk::Key::Down | gdk::Key::KP_Down => Some(NamedKey::Down),
                gdk::Key::Left | gdk::Key::KP_Left => Some(NamedKey::Left),
                gdk::Key::Right | gdk::Key::KP_Right => Some(NamedKey::Right),
                gdk::Key::Home | gdk::Key::KP_Home => Some(NamedKey::Home),
                gdk::Key::End | gdk::Key::KP_End => Some(NamedKey::End),
                gdk::Key::Page_Up => Some(NamedKey::PageUp),
                gdk::Key::Page_Down => Some(NamedKey::PageDown),
                gdk::Key::Delete | gdk::Key::KP_Delete => Some(NamedKey::Delete),
                gdk::Key::Escape => Some(NamedKey::Escape),
                gdk::Key::BackSpace => Some(NamedKey::Backspace),
                gdk::Key::Return | gdk::Key::KP_Enter => Some(NamedKey::Enter),
                gdk::Key::Tab => Some(NamedKey::Tab),
                gdk::Key::ISO_Left_Tab => Some(NamedKey::BackTab),
                _ => None,
            };
            // Ctrl+←/→ về đầu / cuối dòng đang soạn (như ⌘←/→ trên macOS); thêm Shift thì chọn tới đó.
            let line_jump = ctrl && !alt && matches!(named, Some(NamedKey::Left | NamedKey::Right));
            let named = if line_jump {
                Some(if matches!(named, Some(NamedKey::Left)) { NamedKey::Home } else { NamedKey::End })
            } else {
                named
            };
            // Ctrl+↑/↓ về đầu / cuối toàn bộ nội dung đang soạn (như ⌘↑/↓ trên macOS); thêm Shift thì chọn tới đó.
            let doc_jump = ctrl && !alt && !line_jump && matches!(named, Some(NamedKey::Up | NamedKey::Down));
            let named = if doc_jump {
                Some(if matches!(named, Some(NamedKey::Up)) { NamedKey::DocStart } else { NamedKey::DocEnd })
            } else {
                named
            };
            let ctrl = ctrl && !line_jump && !doc_jump;
            // Alt+←/→: nhảy theo từ (ESC b / ESC f như readline); thêm Shift thì chọn từng từ.
            let word_jump = alt && !ctrl && matches!(named, Some(NamedKey::Left | NamedKey::Right));
            if matches!(named, Some(NamedKey::Up | NamedKey::Down)) {
                if let Some(t) = me_keys.upgrade() {
                    t.force_bottom_until.set(Some(Instant::now() + Duration::from_secs(1)));
                }
            }
            if let Some(t) = me_keys.upgrade() {
                let plain = !shift && !ctrl && !alt;
                if shift && !ctrl && (!alt || word_jump) && matches!(named, Some(NamedKey::Left | NamedKey::Right | NamedKey::Up | NamedKey::Down | NamedKey::Home | NamedKey::End | NamedKey::DocStart | NamedKey::DocEnd)) {
                    t.begin_kb_selection();
                } else if plain && matches!(named, Some(NamedKey::Left | NamedKey::Right)) && t.kb_anchor.get().is_some() && t.selection_cells().is_some() {
                    // ← / → khi đang chọn: bỏ chọn, con trỏ về đầu / cuối vùng chọn (không đi thêm một bước).
                    let left = matches!(named, Some(NamedKey::Left));
                    let steps = t.collapse_steps(left);
                    t.clear_kb_selection();
                    for _ in 0..steps {
                        cb(Input::Named(if left { NamedKey::Left } else { NamedKey::Right }, false));
                    }
                    return glib::Propagation::Stop;
                } else if plain && matches!(named, Some(NamedKey::Delete | NamedKey::Backspace)) && t.kb_anchor.get().is_some() {
                    // Đang chọn bằng Shift + mũi tên: Delete / Backspace xoá đúng vùng chọn (như Ctrl+X nhưng không copy).
                    if let Some(cut) = t.selection_cut() {
                        t.kb_anchor.set(None);
                        cb(cut);
                        return glib::Propagation::Stop;
                    }
                    t.clear_kb_selection();
                } else if named.is_none() && !ctrl && !alt && key.to_unicode().is_some_and(|c| !c.is_control()) && t.kb_anchor.get().is_some() {
                    // Gõ chữ khi đang chọn: xoá vùng chọn trước, chữ mới thay vào chỗ đó.
                    Self::replace_kb_selection(&me_keys, &*cb);
                } else if ctrl && matches!(key, gdk::Key::X | gdk::Key::x) {
                    t.kb_anchor.set(None);
                } else if (named.is_some() || key.to_unicode().is_some()) && !(ctrl && matches!(key, gdk::Key::C | gdk::Key::c)) {
                    t.clear_kb_selection();
                }
            }
            if word_jump {
                let c = if matches!(named, Some(NamedKey::Left)) { "b" } else { "f" };
                return if cb(Input::Text(c.to_string(), false, true)) { glib::Propagation::Stop } else { glib::Propagation::Proceed };
            }
            // Phím terminal không dùng (vd Tab khi chưa có phiên) trả lại cho GTK để chuyển focus.
            if let Some(k) = named {
                return if cb(Input::Named(k, shift)) { glib::Propagation::Stop } else { glib::Propagation::Proceed };
            }
            // Ctrl+X khi đang chọn chữ trên dòng lệnh: copy rồi xoá khỏi dòng lệnh (không chọn gì thì vẫn là mã ^X).
            if ctrl && !shift && !alt && matches!(key, gdk::Key::X | gdk::Key::x) {
                if let Some(cut) = me_keys.upgrade().and_then(|t| t.selection_cut()) {
                    view.emit_copy_clipboard();
                    cb(cut);
                    return glib::Propagation::Stop;
                }
            }
            // Như terminal trên Linux: Ctrl+Shift+C / V để sao chép / dán, Ctrl+chữ là mã điều khiển.
            if ctrl && shift && matches!(key, gdk::Key::C | gdk::Key::c) {
                view.emit_copy_clipboard();
                return glib::Propagation::Stop;
            }
            if ctrl && shift && matches!(key, gdk::Key::V | gdk::Key::v) {
                Self::replace_kb_selection(&me_keys, &*cb);
                let cb = cb.clone();
                let clip = view.clipboard();
                // Clipboard đang giữ file (sao chép trong trình quản lý file): dán đường dẫn, không thì dán chữ.
                if clip.formats().contains_type(gdk::FileList::static_type()) {
                    let clip2 = clip.clone();
                    clip.read_value_async(gdk::FileList::static_type(), glib::Priority::DEFAULT, None::<&gio::Cancellable>, move |r| {
                        let paths = r.ok().and_then(|v| v.get::<gdk::FileList>().ok()).map(|l| file_paths(&l.files())).unwrap_or_default();
                        if !paths.is_empty() {
                            cb(Input::PasteFiles(paths));
                        } else {
                            clip2.read_text_async(None::<&gio::Cancellable>, move |r| {
                                if let Ok(Some(t)) = r {
                                    cb(Input::Paste(t.to_string()));
                                }
                            });
                        }
                    });
                } else {
                    clip.read_text_async(None::<&gio::Cancellable>, move |r| {
                        if let Ok(Some(t)) = r {
                            cb(Input::Paste(t.to_string()));
                        }
                    });
                }
                return glib::Propagation::Stop;
            }
            // Ctrl + / Ctrl - / Ctrl 0: cỡ chữ (như ⌘+ ⌘- ⌘0 trên macOS). Không đụng Alt để AltGr vẫn gõ được.
            if ctrl && !alt {
                match key {
                    gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => {
                        cb(Input::ZoomBy(1.1));
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::minus | gdk::Key::underscore | gdk::Key::KP_Subtract => {
                        cb(Input::ZoomBy(1.0 / 1.1));
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::_0 | gdk::Key::KP_0 => {
                        cb(Input::ZoomReset);
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            if let Some(c) = key.to_unicode() {
                if (ctrl || alt) && !c.is_control() {
                    let c = if ctrl { c.to_ascii_lowercase() } else { c };
                    return if cb(Input::Text(c.to_string(), ctrl, alt)) { glib::Propagation::Stop } else { glib::Propagation::Proceed };
                }
                if !c.is_control() {
                    return if cb(Input::Text(c.to_string(), false, false)) { glib::Propagation::Stop } else { glib::Propagation::Proceed };
                }
            }
            glib::Propagation::Proceed
        });
        self.view.add_controller(keys);

        // Ctrl + cuộn chuột / touchpad: phóng thu chữ. Chương trình đang bắt chuột (Claude Code ở màn hình phụ, vim, less…):
        // lăn chuột được gửi vào nó để nó tự cuộn nội dung. Còn lại (hoặc giữ Shift) thì cuộn lịch sử của terminal.
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let cb = on_input.clone();
        let accum = Cell::new(0.0_f64);
        wheel.connect_scroll(move |c, _, dy| {
            let state = c.current_event_state();
            if state.contains(gdk::ModifierType::CONTROL_MASK) {
                cb(Input::ZoomBy((1.0 - dy * 0.05).clamp(0.8, 1.25)));
                return glib::Propagation::Stop;
            }
            if state.contains(gdk::ModifierType::SHIFT_MASK) || !cb(Input::Wheel(0)) {
                accum.set(0.0);
                return glib::Propagation::Proceed;
            }
            // Touchpad: delta tính bằng điểm ảnh (~16 một nấc); chuột: tính bằng nấc. dy > 0 là cuộn xuống.
            let step = if c.unit() == gdk::ScrollUnit::Surface { dy / 16.0 } else { dy };
            accum.set(accum.get() - step);
            let n = accum.get().trunc() as i32;
            if n != 0 && cb(Input::Wheel(n)) {
                accum.set(accum.get() - n as f64);
            }
            glib::Propagation::Stop
        });
        self.view.add_controller(wheel);

        // Chụm hai ngón trên touchpad: phóng thu chữ (như pinch trên macOS). Mỗi lần đổi tỉ lệ, áp phần chênh so với lần trước.
        let pinch = gtk::GestureZoom::new();
        pinch.set_propagation_phase(gtk::PropagationPhase::Capture);
        let last = Rc::new(Cell::new(1.0_f64));
        let l = last.clone();
        pinch.connect_begin(move |_, _| l.set(1.0));
        let cb = on_input.clone();
        pinch.connect_scale_changed(move |_, scale| {
            let k = scale / last.get();
            last.set(scale);
            if (k - 1.0).abs() > 0.001 {
                cb(Input::ZoomBy(k));
            }
        });
        self.view.add_controller(pinch);

        let focus = gtk::EventControllerFocus::new();
        let (a, b) = (im.clone(), im.clone());
        focus.connect_enter(move |_| a.focus_in());
        focus.connect_leave(move |_| b.focus_out());
        self.view.add_controller(focus);

        // Bấm một lần (không kéo chọn chữ): báo vị trí. Dùng bộ nhận sự kiện thô vì GtkTextView tự nhận cú bấm.
        let legacy = gtk::EventControllerLegacy::new();
        legacy.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = Rc::downgrade(self);
        let press: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
        legacy.connect_event(move |_, ev| {
            let Some(t) = me.upgrade() else { return glib::Propagation::Proceed };
            let is_left = ev.downcast_ref::<gdk::ButtonEvent>().is_some_and(|b| b.button() == 1);
            if !is_left {
                return glib::Propagation::Proceed;
            }
            let Some(pos) = t.widget_pos(ev) else { return glib::Propagation::Proceed };
            match ev.event_type() {
                gdk::EventType::ButtonPress => {
                    t.kb_anchor.set(None);
                    press.set(Some(pos))
                }
                gdk::EventType::ButtonRelease => {
                    if let Some(p) = press.take() {
                        let moved = (p.0 - pos.0).abs() > 4.0 || (p.1 - pos.1).abs() > 4.0;
                        let plain = !ev.modifier_state().intersects(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::CONTROL_MASK);
                        if !moved && plain {
                            let t2 = t.clone();
                            let cb = on_input.clone();
                            // Chờ TextView xử lý xong cú bấm (bỏ vùng chọn cũ) rồi mới xét.
                            glib::idle_add_local_once(move || {
                                if !t2.buffer.has_selection() {
                                    if let Some((row, col)) = t2.cell_at(pos) {
                                        let _ = cb(Input::Click(row, col));
                                    }
                                }
                            });
                        }
                    }
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
        self.view.add_controller(legacy);

        // Thả file vào terminal: chèn đường dẫn (có dấu nháy đơn, không Enter). Chạy ở pha Capture để TextView không giành.
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.set_types(&[gdk::FileList::static_type(), gio::File::static_type()]);
        drop.set_propagation_phase(gtk::PropagationPhase::Capture);
        let cb = on_input_drop;
        let view = self.view.clone();
        drop.connect_drop(move |_, value, _, _| {
            view.remove_css_class("drop-hover");
            let paths = if let Ok(l) = value.get::<gdk::FileList>() {
                file_paths(&l.files())
            } else if let Ok(f) = value.get::<gio::File>() {
                file_paths(&[f])
            } else {
                String::new()
            };
            if paths.is_empty() {
                return false;
            }
            cb(Input::PasteFiles(paths));
            view.grab_focus();
            true
        });
        let v = self.view.clone();
        drop.connect_enter(move |_, _, _| {
            v.add_css_class("drop-hover");
            gdk::DragAction::COPY
        });
        let v = self.view.clone();
        drop.connect_leave(move |_| v.remove_css_class("drop-hover"));
        self.view.add_controller(drop);
    }

    /// Toạ độ sự kiện (theo bề mặt cửa sổ) -> toạ độ trong TextView.
    fn widget_pos(&self, ev: &gdk::Event) -> Option<(f64, f64)> {
        let (x, y) = ev.position()?;
        let native = self.view.native()?;
        let (nx, ny) = native.surface_transform();
        let p = native.upcast_ref::<gtk::Widget>().compute_point(&self.view, &graphene::Point::new((x - nx) as f32, (y - ny) as f32))?;
        Some((p.x() as f64, p.y() as f64))
    }

    /// Bắt đầu chọn bằng bàn phím tại con trỏ thật (nếu chưa chọn).
    fn begin_kb_selection(&self) {
        if self.kb_anchor.get().is_none() {
            if let Some(c) = self.last_cursor.get() {
                self.kb_anchor.set(Some((c.row, c.col)));
            }
        }
    }

    /// Số lần ←/→ để con trỏ thật tới đầu (`left`) hoặc cuối vùng chọn; 0 nếu đã ở đó.
    fn collapse_steps(&self, left: bool) -> usize {
        let (Some((row, from, to)), Some(c)) = (self.selection_cells(), self.last_cursor.get()) else { return 0 };
        let at_lo = c.col <= from;
        if at_lo == left {
            return 0;
        }
        let cells = self.cells.borrow();
        cells.get(row).map_or(0, |line| line.iter().filter(|x| **x >= from && **x < to).count())
    }

    /// Đang chọn bằng Shift trên một dòng: xoá vùng chọn khỏi dòng lệnh (gõ chữ / dán sẽ thay vào chỗ đó).
    fn replace_kb_selection(me: &std::rc::Weak<Terminal>, cb: &dyn Fn(Input) -> bool) {
        let Some(t) = me.upgrade() else { return };
        if t.kb_anchor.get().is_none() {
            return;
        }
        let sel = t.selection_cut();
        t.clear_kb_selection();
        if let Some(cut) = sel {
            cb(cut);
        }
    }

    fn clear_kb_selection(&self) {
        if self.kb_anchor.take().is_some() {
            let it = self.buffer.iter_at_mark(&self.buffer.get_insert());
            self.buffer.place_cursor(&it);
        }
    }

    /// Tô vùng từ điểm bắt đầu tới con trỏ thật (gọi sau mỗi lần vẽ lại).
    fn sync_kb_selection(&self) {
        let (Some((ar, ac)), Some(c)) = (self.kb_anchor.get(), self.last_cursor.get()) else { return };
        let iter_at = |row: usize, col: usize| {
            let cells = self.cells.borrow();
            let line = cells.get(row)?;
            let off = line.iter().position(|x| *x >= col).unwrap_or(line.len());
            self.buffer.iter_at_line_offset(row as i32, off as i32)
        };
        if let (Some(a), Some(b)) = (iter_at(ar, ac), iter_at(c.row, c.col)) {
            self.buffer.select_range(&b, &a);
        }
    }

    /// Phần chọn trên một dòng: (dòng, cột ô đầu, cột ô cuối). None nếu không chọn gì hoặc chọn nhiều dòng.
    /// Việc xoá phần đang chọn khỏi dòng lệnh: một dòng (`Cut`) hoặc nhiều dòng (`CutRange`).
    fn selection_cut(&self) -> Option<Input> {
        if let Some((row, from, to)) = self.selection_cells() {
            return Some(Input::Cut(row, from, to));
        }
        let (a, b) = self.buffer.selection_bounds()?;
        if a.line() == b.line() {
            return None;
        }
        let cells = self.cells.borrow();
        let col = |it: &gtk::TextIter| {
            let line = cells.get(it.line() as usize)?;
            Some(line.get(it.line_offset() as usize).copied().unwrap_or_else(|| line.last().map_or(0, |c| c + 1)))
        };
        Some(Input::CutRange(a.line() as usize, col(&a)?, b.line() as usize, col(&b)?))
    }

    fn selection_cells(&self) -> Option<(usize, usize, usize)> {
        let (a, b) = self.buffer.selection_bounds()?;
        if a.line() != b.line() {
            return None;
        }
        let row = a.line() as usize;
        let cells = self.cells.borrow();
        let line = cells.get(row)?;
        let col = |o: i32| line.get(o as usize).copied().unwrap_or_else(|| line.last().map_or(0, |c| c + 1));
        let (from, to) = (col(a.line_offset()), col(b.line_offset()));
        (to > from).then_some((row, from, to))
    }

    fn cell_at(&self, pos: (f64, f64)) -> Option<(usize, usize)> {
        let (bx, by) = self.view.window_to_buffer_coords(gtk::TextWindowType::Widget, pos.0 as i32, pos.1 as i32);
        let it = self.view.iter_at_location(bx, by)?;
        let row = it.line() as usize;
        let off = it.line_offset() as usize;
        let cells = self.cells.borrow();
        let line = cells.get(row)?;
        let col = match line.get(off) {
            Some(c) => *c,
            None => line.last().map_or(0, |c| c + 1) + off.saturating_sub(line.len()),
        };
        // Bấm quá cuối dòng: tính thêm theo bề rộng ô.
        let (end_rect, _) = self.view.cursor_locations(Some(&it));
        let extra = if off >= line.len() && self.font_px.get() > 0 {
            let cw = self.font_px.get() as f64 * 0.602;
            ((bx - end_rect.x() - end_rect.width()) as f64 / cw).max(0.0) as usize
        } else {
            0
        };
        Some((row, col + extra))
    }

    /// Số cột vừa khung ở cỡ chữ hiện tại (đổi cỡ chữ thì số ký tự mỗi dòng đổi theo).
    pub fn cols(&self) -> u16 {
        self.cols.get()
    }

    /// Số hàng vừa chiều cao khung ở cỡ chữ hiện tại (trừ lề trên / dưới), để chương trình dùng cả màn hình
    /// (Claude Code ở màn hình phụ, vim…) vẽ vừa khung.
    pub fn rows(&self) -> u16 {
        let h = self.scroller.height() as f64;
        let lh = self.view.create_pango_layout(Some("X")).pixel_size().1 as f64;
        if h <= 0.0 || lh <= 0.0 {
            return 50;
        }
        (((h - 28.0) / lh).floor().max(8.0) as u16).min(300)
    }

    /// Co chữ để vừa 110 cột (như bản macOS), trong khoảng 8–15 px.
    pub fn fit_font(&self) {
        let w = self.scroller.width() as f64;
        if w <= 0.0 {
            return;
        }
        let px = ((15.0_f64).min((8.0_f64).max((w - 28.0) / (110.0 * 0.602))) * self.zoom.get()).round().max(4.0) as i32;
        if px != self.font_px.get() {
            self.font_px.set(px);
            self.font_css.load_from_string(&format!("textview.jarvis-term {{ font-size: {px}px; }}"));
        }
        self.cols.set((((w - 28.0) / (px as f64 * 0.602)).floor().max(20.0) as u16).min(500));
    }

    fn tag(&self, r: &RunView) -> gtk::TextTag {
        let key: TagKey = (r.fg, r.bg, r.bold, r.italic, r.underline);
        if let Some(t) = self.tags.borrow().get(&key) {
            return t.clone();
        }
        let hex = |v: u32| format!("#{v:06x}");
        let t = gtk::TextTag::new(None);
        t.set_foreground(Some(&hex(r.fg)));
        if let Some(bg) = r.bg {
            t.set_background(Some(&hex(bg)));
        }
        if r.bold {
            t.set_weight(700);
        }
        if r.italic {
            t.set_style(pango::Style::Italic);
        }
        if r.underline {
            t.set_underline(pango::Underline::Single);
        }
        self.buffer.tag_table().add(&t);
        // Ô con trỏ luôn nằm trên cùng.
        self.cursor_tag.set_priority(self.buffer.tag_table().size() - 1);
        self.tags.borrow_mut().insert(key, t.clone());
        t
    }

    /// Dời ô con trỏ trong bộ đệm hiện có. false nếu phải dựng lại (con trỏ nằm ngoài chữ, hoặc đang ở ô trống chèn thêm).
    fn move_cursor(&self, cursor: Option<CursorView>) -> bool {
        if self.cursor_padded.get() {
            return false;
        }
        let target = match cursor {
            Some(c) => {
                let cells = self.cells.borrow();
                let Some(line) = cells.get(c.row) else { return false };
                let Some(off) = line.iter().position(|x| *x == c.col) else { return false };
                Some((c.row, off))
            }
            None => None,
        };
        let (start, end) = (self.buffer.start_iter(), self.buffer.end_iter());
        self.buffer.remove_tag(&self.cursor_tag, &start, &end);
        if let Some((row, off)) = target {
            let Some(a) = self.buffer.iter_at_line_offset(row as i32, off as i32) else { return false };
            let mut b = a;
            b.forward_char();
            self.buffer.apply_tag(&self.cursor_tag, &a, &b);
        }
        self.last_cursor.set(cursor);
        true
    }

    /// Đang trong thời gian chờ sau ↑/↓ thì cuộn xuống cuối (một lần).
    fn take_forced_bottom(&self) -> bool {
        let forced = self.force_bottom_until.get().is_some_and(|t| t > Instant::now());
        if forced {
            self.force_bottom_until.set(None);
        }
        forced
    }

    fn scroll_to_bottom_soon(&self) {
        let sc = self.scroller.clone();
        glib::idle_add_local_once(move || {
            let adj = sc.vadjustment();
            adj.set_value(adj.upper() - adj.page_size());
        });
    }

    /// Chữ của một dòng (kèm ô đệm cho con trỏ nằm sau chữ cuối). Trả về (cột ô từng ký tự, có ô đệm con trỏ).
    fn insert_line(&self, end: &mut gtk::TextIter, ri: usize, row: &[RunView], cursor: Option<CursorView>) -> (Vec<usize>, bool) {
        let mut line_cells = vec![];
        let mut padded = false;
        let mut w = 0usize;
        let cursor_col = cursor.filter(|c| c.row == ri).map(|c| c.col);
        for r in row {
            if r.col > w {
                let pad = " ".repeat(r.col - w);
                line_cells.extend(w..r.col);
                self.buffer.insert(end, &pad);
                w = r.col;
            }
            for ch in r.text.chars() {
                line_cells.push(w);
                w += jarvis_backend::ansi::char_width(ch).max(1);
            }
            self.buffer.insert_with_tags(end, &r.text, &[&self.tag(r)]);
        }
        // Con trỏ nằm sau chữ cuối: thêm ô trống để vẽ được.
        if let Some(c) = cursor_col {
            if c >= w {
                padded = true;
                let pad = " ".repeat(c - w);
                line_cells.extend(w..c);
                self.buffer.insert(end, &pad);
                line_cells.push(c);
                self.buffer.insert_with_tags(end, " ", &[&self.cursor_tag]);
            }
        }
        (line_cells, padded)
    }

    /// Cột con trỏ nếu con trỏ nằm trên dòng `i` (để so sánh dòng cũ / mới).
    fn cursor_key(cursor: Option<CursorView>, i: usize) -> Option<usize> {
        cursor.filter(|c| c.row == i).map(|c| c.col)
    }

    /// Chỉ thay các dòng khác nhau (giữ nguyên phần đầu và phần cuối) để gõ phím không làm cả khung nhấp nháy.
    /// false nếu không áp dụng được (khi đó phải dựng lại toàn bộ).
    fn patch_rows(&self, rows: &[Vec<RunView>], cursor: Option<CursorView>) -> bool {
        let old_cursor = self.last_cursor.get();
        let old_rows = self.last_rows.borrow();
        let (on, nn) = (old_rows.len(), rows.len());
        if on == 0 || nn == 0 || self.cells.borrow().len() != on {
            return false;
        }
        let same = |o: usize, n: usize| old_rows[o] == rows[n] && Self::cursor_key(old_cursor, o) == Self::cursor_key(cursor, n);
        let mut p = 0;
        while p < on.min(nn) && same(p, p) {
            p += 1;
        }
        let mut sfx = 0;
        while sfx < on.min(nn) - p && same(on - 1 - sfx, nn - 1 - sfx) {
            sfx += 1;
        }
        let (old_end, new_end) = (on - sfx, nn - sfx); // dòng cũ [p, old_end) được thay bằng dòng mới [p, new_end)
        let line_start = |l: usize| self.buffer.iter_at_line(l as i32);
        let line_end = |l: usize| {
            let mut it = self.buffer.iter_at_line(l as i32)?;
            if !it.ends_line() {
                it.forward_to_line_end();
            }
            Some(it)
        };
        // GtkTextBuffer làm vùng chọn co về một điểm khi đoạn chứa nó bị xoá: ghi lại (dòng, cột) để đặt lại sau khi sửa.
        let sel = self.buffer.selection_bounds().map(|(a, b)| ((a.line(), a.line_offset()), (b.line(), b.line_offset())));
        // Trước khi sửa: bỏ tô ô con trỏ cũ (sẽ tô lại sau).
        let (a, b) = (self.buffer.start_iter(), self.buffer.end_iter());
        self.buffer.remove_tag(&self.cursor_tag, &a, &b);

        let mut new_cells: Vec<Vec<usize>> = Vec::with_capacity(new_end.saturating_sub(p));
        let mut built_padded = false;
        let mut cursor_built = false;
        if p == old_end && p == new_end {
            // Chỉ con trỏ đổi mà không dòng nào đổi: không có gì để thay.
        } else if p < old_end && p < new_end {
            // Thay các dòng [p, old_end) bằng [p, new_end).
            let (Some(mut from), Some(mut to)) = (line_start(p), line_end(old_end - 1)) else { return false };
            self.buffer.delete(&mut from, &mut to);
            let Some(mut at) = line_start(p) else { return false };
            for i in p..new_end {
                if i > p {
                    self.buffer.insert(&mut at, "\n");
                }
                let (c, pad) = self.insert_line(&mut at, i, &rows[i], cursor);
                if Self::cursor_key(cursor, i).is_some() {
                    built_padded = pad;
                    cursor_built = true;
                }
                new_cells.push(c);
            }
        } else if p == old_end && p > 0 && p < new_end {
            // Thêm dòng mới sau dòng p-1.
            let Some(mut at) = line_end(p - 1) else { return false };
            for i in p..new_end {
                self.buffer.insert(&mut at, "\n");
                let (c, pad) = self.insert_line(&mut at, i, &rows[i], cursor);
                if Self::cursor_key(cursor, i).is_some() {
                    built_padded = pad;
                    cursor_built = true;
                }
                new_cells.push(c);
            }
        } else if p == new_end && p > 0 && p < old_end {
            // Bỏ các dòng cuối đoạn: xoá từ cuối dòng p-1 tới cuối dòng old_end-1.
            let (Some(mut from), Some(mut to)) = (line_end(p - 1), line_end(old_end - 1)) else { return false };
            self.buffer.delete(&mut from, &mut to);
        } else {
            return false;
        }
        drop(old_rows);
        self.cells.borrow_mut().splice(p..old_end, new_cells);
        let padded = if cursor_built { built_padded } else { cursor.is_some() && self.cursor_padded.get() };
        self.cursor_padded.set(padded);
        // Tô ô con trỏ.
        if let Some(c) = cursor {
            let cells = self.cells.borrow();
            if let Some(line) = cells.get(c.row) {
                if let Some(off) = line.iter().position(|x| *x == c.col) {
                    if let Some(a) = self.buffer.iter_at_line_offset(c.row as i32, off as i32) {
                        let mut b = a;
                        b.forward_char();
                        self.buffer.apply_tag(&self.cursor_tag, &a, &b);
                    }
                }
            }
        }
        if let Some((from, to)) = sel {
            // Dòng trước đoạn đổi giữ nguyên, dòng sau dời theo số dòng thêm / bớt; dòng bị vẽ lại giữ vị trí cũ nếu còn dòng đó.
            let map = |(l, c): (i32, i32), is_end: bool| -> Option<(i32, i32)> {
                let (pi, oe, ne) = (p as i32, old_end as i32, new_end as i32);
                if l < pi {
                    Some((l, c))
                } else if l >= oe {
                    Some((l + ne - oe, c))
                } else if l < ne {
                    Some((l, c))
                } else if is_end && ne > pi {
                    Some((ne - 1, i32::MAX))
                } else {
                    None
                }
            };
            if let (Some(f), Some(t)) = (map(from, false), map(to, true)) {
                let at = |(l, c): (i32, i32)| {
                    let mut it = self.buffer.iter_at_line(l)?;
                    it.set_line_offset(c.min(it.chars_in_line()).max(0));
                    Some(it)
                };
                if let (Some(ia), Some(ib)) = (at(f), at(t)) {
                    if ia.offset() < ib.offset() {
                        self.buffer.select_range(&ia, &ib);
                    }
                }
            }
        }
        true
    }

    pub fn update(&self, s: &Snapshot, accent: (f64, f64, f64)) {
        self.update_view(&s.rows, s.cursor, &s.hint, s.term_dark, s.settings.term_zoom, accent);
    }

    /// Vẽ một màn hình (của tab đang mở: từ `Snapshot.rows`, của ô khác: từ `PaneView.rows`).
    pub fn update_view(&self, rows: &[Vec<RunView>], cursor: Option<CursorView>, hint: &str, dark: bool, zoom: f32, accent: (f64, f64, f64)) {
        self.render_view(rows, cursor, hint, dark, zoom, accent);
        self.sync_kb_selection();
    }

    fn render_view(&self, rows: &[Vec<RunView>], cursor: Option<CursorView>, hint: &str, dark: bool, zoom: f32, accent: (f64, f64, f64)) {
        self.zoom.set((zoom as f64).clamp(0.5, 4.0));
        self.fit_font();
        let same = *self.last_rows.borrow() == rows
            && self.last_cursor.get() == cursor
            && *self.last_hint.borrow() == hint
            && self.last_dark.get() == Some(dark);
        if same {
            return;
        }
        // Chỉ con trỏ đổi chỗ (giữ phím mũi tên): đổi thẻ tô thay vì dựng lại cả bộ đệm chữ.
        if *self.last_rows.borrow() == rows && *self.last_hint.borrow() == hint && self.last_dark.get() == Some(dark) && self.move_cursor(cursor) {
            return;
        }
        let theme_changed = self.last_dark.get() != Some(dark);
        let hint_changed = *self.last_hint.borrow() != hint;
        if theme_changed {
            // Đổi theme: bảng màu khác, dựng lại các tag.
            let table = self.buffer.tag_table();
            for t in self.tags.borrow_mut().drain().map(|(_, t)| t) {
                table.remove(&t);
            }
        }
        let bg = if dark { "#000000" } else { "#ffffff" };
        self.cursor_tag.set_background_rgba(Some(&gdk::RGBA::new(accent.0 as f32, accent.1 as f32, accent.2 as f32, 0.9)));
        self.cursor_tag.set_foreground(Some(bg));

        let adj = self.scroller.vadjustment();
        let forced = self.take_forced_bottom();
        let at_bottom = forced || adj.value() + adj.page_size() >= adj.upper() - 24.0;
        if !theme_changed && !hint_changed && self.patch_rows(rows, cursor) {
            if at_bottom {
                self.scroll_to_bottom_soon();
            }
            *self.last_rows.borrow_mut() = rows.to_vec();
            self.last_cursor.set(cursor);
            *self.last_hint.borrow_mut() = hint.to_string();
            self.last_dark.set(Some(dark));
            return;
        }
        let sel = self.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));

        self.buffer.set_text("");
        let mut end = self.buffer.end_iter();
        let mut cells = Vec::with_capacity(rows.len());
        let mut padded = false;
        if rows.is_empty() && !hint.is_empty() {
            self.buffer.insert_with_tags(&mut end, hint, &[&self.hint_tag]);
        }
        for (ri, row) in rows.iter().enumerate() {
            if ri > 0 {
                self.buffer.insert(&mut end, "\n");
            }
            let (line_cells, pad) = self.insert_line(&mut end, ri, row, cursor);
            padded |= pad;
            cells.push(line_cells);
        }
        // Tô ô con trỏ (khi nằm trong chữ).
        if let Some(c) = cursor {
            if let Some(line) = cells.get(c.row) {
                if let Some(off) = line.iter().position(|x| *x >= c.col) {
                    if line[off] == c.col {
                        if let Some(mut a) = self.buffer.iter_at_line_offset(c.row as i32, off as i32) {
                            let mut b = a;
                            b.forward_char();
                            self.buffer.apply_tag(&self.cursor_tag, &a, &b);
                            a.forward_char();
                        }
                    }
                }
            }
        }
        if let Some((a, b)) = sel {
            let (ia, ib) = (self.buffer.iter_at_offset(a), self.buffer.iter_at_offset(b));
            self.buffer.select_range(&ia, &ib);
        }
        if at_bottom {
            self.scroll_to_bottom_soon();
        }
        self.cursor_padded.set(padded);
        *self.cells.borrow_mut() = cells;
        *self.last_rows.borrow_mut() = rows.to_vec();
        self.last_cursor.set(cursor);
        *self.last_hint.borrow_mut() = hint.to_string();
        self.last_dark.set(Some(dark));
    }
}
