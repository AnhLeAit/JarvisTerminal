//! Thanh tab kiểu Chrome ngay trên khung terminal (cùng thiết kế với `TabStrip` / `ChromeTabShape` của macOS):
//! tab đang mở cùng màu nền với terminal và liền với nó (bo góc trên, hai chân loe ở đáy), các tab khác không có nền
//! (chỉ hiện nền nhạt khi rê chuột), ngăn nhau bằng vạch mảnh. Tab chia đều chiều ngang, kéo để đổi chỗ (chỉ theo chiều ngang).

use adw::prelude::*;
use gtk::cairo::Context;
use gtk::{gdk, glib, graphene};
use jarvis_backend::engine::TabView;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const HEIGHT: f64 = 36.0;
const TOP_PAD: f64 = 4.0; // khoảng trống phía trên nội dung tab
const RADIUS: f64 = 9.0; // bo góc trên
const FLARE: f64 = 8.0; // chân loe ở đáy (nằm ngoài thân tab)
const MIN_W: f64 = 110.0;
const MAX_W: f64 = 230.0;
const PLUS: f64 = 28.0; // nút +
const SWAP_AT: f64 = 0.75; // phải kéo qua 75% bề rộng tab bên cạnh thì mới đổi chỗ
const DRAG_START: f64 = 6.0;
/// Kéo lệch khỏi thanh tab quá 28 px (theo chiều dọc) thì chuyển sang thả vào khung terminal; kéo lại gần 14 px thì quay về đổi chỗ tab.
const DOCK_AWAY: f64 = 28.0;
const DOCK_BACK: f64 = 14.0;
const SLIDE: Duration = Duration::from_millis(180);

/// Việc người dùng yêu cầu trên thanh tab; `ui.rs` thực hiện bằng động cơ rồi vẽ lại.
pub enum TabAction {
    Select(usize),
    Close(usize),
    New,
    /// Chuyển tab `from` sang vị trí `to` (luôn là hai vị trí kề nhau).
    Move(usize, usize),
    /// Đang kéo tab ra khỏi thanh tab để thả vào khung terminal: (tab, x, y) theo toạ độ của `TabBar::point_in`; None = thôi kéo.
    DockMove(Option<(usize, f64, f64)>),
    /// Thả tab đang kéo (cùng toạ độ như `DockMove`).
    DockDrop(usize, f64, f64),
    /// Menu chuột phải: chia tab này sang phải / xuống dưới ô đang mở, bỏ chia màn hình.
    SplitRight(usize),
    SplitDown(usize),
    Unsplit,
    /// Bấm đúp vào chỗ trống bên phải các tab.
    ToggleFullscreen,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    active: bool,
    hover: bool,
    /// Vạch ngăn bên phải.
    divider: bool,
}

struct Item {
    root: gtk::Overlay,
    bg: gtk::DrawingArea,
    look: Rc<Cell<Look>>,
    dot: gtk::Box,
    title: gtk::Label,
    hint: gtk::Label,
    stack: gtk::Stack,
    close: gtk::Button,
    /// Vị trí ngang đang hiển thị, và hiệu ứng trượt tới vị trí đích.
    x: f64,
    from: f64,
    to: f64,
    t0: Instant,
    anim: bool,
}

struct Drag {
    /// Tab nằm dưới con trỏ lúc nhấn chuột.
    pressed: usize,
    started: bool,
    /// Vị trí hiện tại của tab đang kéo.
    index: usize,
    /// Phần độ lệch đã "tiêu" khi đổi chỗ, và độ lệch còn lại so với ô của tab.
    base: f64,
    off: f64,
    /// Điểm nhấn chuột và vị trí con trỏ hiện tại (toạ độ của `fixed`), và đang ở chế độ thả vào khung terminal.
    sx: f64,
    sy: f64,
    px: f64,
    py: f64,
    docking: bool,
}

pub struct TabBar {
    pub widget: gtk::ScrolledWindow,
    fixed: gtk::Fixed,
    add: gtk::Button,
    items: RefCell<Vec<Item>>,
    fill: Rc<Cell<[f64; 4]>>,
    active: Cell<usize>,
    hover: RefCell<Option<gtk::Overlay>>,
    drag: RefCell<Option<Drag>>,
    tab_w: Cell<f64>,
    ticking: Cell<bool>,
    on_action: Rc<dyn Fn(TabAction)>,
    /// Nhãn menu chuột phải (chia phải, chia xuống, bỏ chia) và đang chia màn hình hay không.
    menu: RefCell<([String; 3], bool)>,
    /// Tab đã nằm trong một ô của màn hình chia: hiện ở góc trên trái của ô, không lặp lại trên thanh này.
    hidden: RefCell<Vec<bool>>,
}

/// Cung bậc hai → bậc ba (cairo chỉ có Bézier bậc ba).
fn quad(cr: &Context, cx: f64, cy: f64, x: f64, y: f64) {
    let (x0, y0) = cr.current_point().unwrap_or((0.0, 0.0));
    cr.curve_to(x0 + 2.0 / 3.0 * (cx - x0), y0 + 2.0 / 3.0 * (cy - y0), x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y), x, y);
}

/// Hình tab kiểu Chrome: bo góc trên, hai chân loe ra ở đáy để liền với khung terminal bên dưới.
fn chrome_path(cr: &Context, w: f64, h: f64) {
    let (f, r) = (FLARE, RADIUS);
    cr.new_path();
    cr.move_to(0.0, h);
    quad(cr, f, h, f, h - f);
    cr.line_to(f, r);
    quad(cr, f, 0.0, f + r, 0.0);
    cr.line_to(w - f - r, 0.0);
    quad(cr, w - f, 0.0, w - f, r);
    cr.line_to(w - f, h - f);
    quad(cr, w - f, h, w, h);
    cr.close_path();
}

fn draw_tab(cr: &Context, w: f64, h: f64, look: Look, fill: [f64; 4], fg: &gdk::RGBA) {
    let (fr, fgc, fb) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
    if look.active {
        chrome_path(cr, w, h);
        cr.set_source_rgba(fill[0], fill[1], fill[2], fill[3]);
        let _ = cr.fill();
    } else if look.hover {
        // Nền nhạt khi rê chuột: bo 8, thụt vào hai bên.
        let (x, y, rw, rh, r) = (FLARE + 2.0, 4.0, w - 2.0 * (FLARE + 2.0), h - 8.0, 8.0);
        cr.new_sub_path();
        cr.arc(x + rw - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        cr.arc(x + rw - r, y + rh - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        cr.arc(x + r, y + rh - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
        cr.close_path();
        cr.set_source_rgba(fr, fgc, fb, 0.1);
        let _ = cr.fill();
    }
    if look.divider {
        // Vạch dọc 1 x 16 px, canh giữa phần dưới vùng đệm phía trên.
        cr.set_source_rgba(fr, fgc, fb, 0.3);
        cr.rectangle(w - FLARE / 2.0 - 1.0, TOP_PAD + (h - TOP_PAD - 16.0) / 2.0, 1.0, 16.0);
        let _ = cr.fill();
    }
}

impl TabBar {
    pub fn new(on_action: impl Fn(TabAction) + 'static) -> Rc<Self> {
        let fixed = gtk::Fixed::new();
        fixed.set_size_request(-1, HEIGHT as i32);
        let widget = gtk::ScrolledWindow::builder().child(&fixed).vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::External).build();
        // Hai bên thụt 6 px so với khung terminal để chân loe của tab đầu / cuối không đè lên góc bo của khung.
        widget.set_margin_start(6);
        widget.set_margin_end(6);
        let add = gtk::Button::from_icon_name("jarvis-plus-symbolic");
        add.add_css_class("tab-add");
        add.set_focusable(false);
        add.set_size_request(PLUS as i32, PLUS as i32);
        fixed.put(&add, 0.0, TOP_PAD);

        let bar = Rc::new(Self {
            widget,
            fixed,
            add,
            items: RefCell::new(vec![]),
            fill: Rc::new(Cell::new([0.0, 0.0, 0.0, 1.0])),
            active: Cell::new(0),
            hover: RefCell::new(None),
            drag: RefCell::new(None),
            tab_w: Cell::new(MIN_W),
            ticking: Cell::new(false),
            on_action: Rc::new(on_action),
            menu: RefCell::new(([String::new(), String::new(), String::new()], false)),
            hidden: RefCell::new(vec![]),
        });

        let w = Rc::downgrade(&bar);
        bar.add.connect_clicked(move |_| {
            if let Some(b) = w.upgrade() {
                (b.on_action)(TabAction::New);
            }
        });
        // Bề rộng khung nhìn đổi (đổi cỡ cửa sổ) thì xếp lại tab, không hiệu ứng.
        let w = Rc::downgrade(&bar);
        bar.widget.hadjustment().connect_page_size_notify(move |_| {
            if let Some(b) = w.upgrade() {
                b.layout(false);
            }
        });

        // Kéo đổi chỗ: cử chỉ đặt trên khung cố định `fixed` (không dời theo tab đang kéo),
        // nên độ lệch đo trong toạ độ không đổi. Đặt trên chính tab thì toạ độ cục bộ dời theo tab và độ lệch bị giật.
        let drag = gtk::GestureDrag::builder().button(1).build();
        let w = Rc::downgrade(&bar);
        drag.connect_drag_begin(move |_, x, y| {
            if let Some(b) = w.upgrade() {
                b.press(x, y);
            }
        });
        let w = Rc::downgrade(&bar);
        drag.connect_drag_update(move |_, dx, dy| {
            if let Some(b) = w.upgrade() {
                b.drag_to(dx, dy);
            }
        });
        let w = Rc::downgrade(&bar);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(b) = w.upgrade() {
                b.release();
            }
        });
        bar.fixed.add_controller(drag);

        // Chuột phải: menu chia màn hình.
        let menu = gtk::GestureClick::builder().button(3).build();
        let w = Rc::downgrade(&bar);
        menu.connect_pressed(move |_, _, x, y| {
            if let Some(b) = w.upgrade() {
                b.context_menu(x, y);
            }
        });
        bar.fixed.add_controller(menu);

        // Chỗ trống bên phải các tab: kéo để di chuyển cửa sổ, bấm đúp để bật / tắt toàn màn hình.
        let empty = gtk::GestureClick::builder().button(1).build();
        let w = Rc::downgrade(&bar);
        empty.connect_pressed(move |g, n, x, y| {
            let Some(b) = w.upgrade() else { return };
            if b.tab_at(x, y).is_some() || b.fixed.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|p| p.ancestor(gtk::Button::static_type()).is_some()) {
                return;
            }
            if n == 2 {
                (b.on_action)(TabAction::ToggleFullscreen);
                g.set_state(gtk::EventSequenceState::Claimed);
            } else {
                crate::chrome::begin_move(g);
            }
        });
        bar.fixed.add_controller(empty);
        bar
    }

    /// Đổi toạ độ (x, y) của thanh tab sang toạ độ của widget `target`.
    pub fn point_in(&self, target: &impl IsA<gtk::Widget>, x: f64, y: f64) -> Option<(f64, f64)> {
        self.fixed.compute_point(target, &graphene::Point::new(x as f32, y as f32)).map(|p| (p.x() as f64, p.y() as f64))
    }

    /// Nhãn menu chuột phải: [Chia sang phải, Chia xuống dưới, Bỏ chia màn hình], và đang chia hay không.
    pub fn set_menu(&self, labels: [String; 3], split: bool) {
        *self.menu.borrow_mut() = (labels, split);
    }

    /// Đặt các tab ẩn khỏi thanh (đã nằm trong ô chia). Gọi trước `update`.
    pub fn set_hidden(&self, hidden: Vec<bool>) {
        *self.hidden.borrow_mut() = hidden;
    }

    fn is_hidden(hidden: &[bool], i: usize) -> bool {
        hidden.get(i).copied().unwrap_or(false)
    }

    /// Tab hiện kế bên `i` theo chiều `dir` (+1 / -1), bỏ qua tab ẩn.
    fn visible_neighbor(hidden: &[bool], n: usize, i: usize, dir: isize) -> Option<usize> {
        let mut j = i as isize + dir;
        while j >= 0 && (j as usize) < n {
            if !Self::is_hidden(hidden, j as usize) {
                return Some(j as usize);
            }
            j += dir;
        }
        None
    }

    /// Đưa tab đang kéo từ `d.index` tới `to` bằng các bước đổi chỗ liền kề (ghi vào `moves`, cập nhật `hid` theo).
    fn step_move(hid: &mut [bool], d: &mut Drag, to: usize, moves: &mut Vec<(usize, usize)>) {
        let dir: isize = if to > d.index { 1 } else { -1 };
        let mut i = d.index;
        while i != to {
            let j = (i as isize + dir) as usize;
            moves.push((i, j));
            if i < hid.len() && j < hid.len() {
                hid.swap(i, j);
            }
            i = j;
        }
        d.index = to;
    }

    /// Tab dưới con trỏ (None nếu trúng nút + hoặc khoảng trống).
    fn tab_at(&self, x: f64, y: f64) -> Option<usize> {
        let mut w = self.fixed.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(cur) = w {
            if cur.parent().as_ref() == Some(self.fixed.upcast_ref::<gtk::Widget>()) {
                return self.items.borrow().iter().position(|it| it.root.upcast_ref::<gtk::Widget>() == &cur);
            }
            w = cur.parent();
        }
        None
    }

    fn context_menu(self: &Rc<Self>, x: f64, y: f64) {
        let Some(i) = self.tab_at(x, y) else { return };
        let (labels, split) = self.menu.borrow().clone();
        let Some(anchor) = self.items.borrow().get(i).map(|it| it.root.clone()) else { return };
        let pop = gtk::Popover::builder().has_arrow(false).position(gtk::PositionType::Bottom).build();
        pop.set_parent(&anchor);
        if let Some((px, py)) = self.fixed.compute_point(&anchor, &graphene::Point::new(x as f32, y as f32)).map(|p| (p.x() as i32, p.y() as i32)) {
            pop.set_pointing_to(Some(&gdk::Rectangle::new(px, py, 1, 1)));
        }
        let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let item = |label: &str, enabled: bool, make: fn(usize) -> TabAction| {
            let b = gtk::Button::builder().label(label).css_classes(["flat", "menu-row"]).sensitive(enabled).build();
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
            }
            let (w, p) = (Rc::downgrade(self), pop.clone());
            b.connect_clicked(move |_| {
                p.popdown();
                if let Some(b) = w.upgrade() {
                    (b.on_action)(make(i));
                }
            });
            col.append(&b);
        };
        // Tab đang mở không chia được với chính nó.
        let not_active = i != self.active.get();
        item(&labels[0], not_active, TabAction::SplitRight);
        item(&labels[1], not_active, TabAction::SplitDown);
        if split {
            col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            item(&labels[2], true, |_| TabAction::Unsplit);
        }
        pop.set_child(Some(&col));
        let p = pop.clone();
        pop.connect_closed(move |_| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    /// Màu nền của tab đang mở = màu nền khung terminal (RGBA 0..1).
    pub fn set_fill(&self, rgba: [f64; 4]) {
        if self.fill.get() != rgba {
            self.fill.set(rgba);
            for it in self.items.borrow().iter() {
                it.bg.queue_draw();
            }
        }
    }

    fn make_item(self: &Rc<Self>) -> Item {
        let look = Rc::new(Cell::new(Look::default()));
        let bg = gtk::DrawingArea::new();
        {
            let (look, fill) = (look.clone(), self.fill.clone());
            bg.set_draw_func(move |a, cr, w, h| draw_tab(cr, w as f64, h as f64, look.get(), fill.get(), &a.color()));
        }
        let dot = gtk::Box::builder().css_classes(["dot"]).valign(gtk::Align::Center).build();
        let title = gtk::Label::builder().css_classes(["tab-title"]).xalign(0.0).hexpand(true).width_chars(1).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        let hint = gtk::Label::builder().css_classes(["tab-hint"]).build();
        let close = gtk::Button::from_icon_name("jarvis-xmark-symbolic");
        close.add_css_class("flat");
        close.add_css_class("tab-close");
        close.set_focusable(false);
        close.set_valign(gtk::Align::Center);
        // Gợi ý Ctrl+1…9; tab đang mở hoặc đang rê chuột thì thay bằng nút đóng.
        let stack = gtk::Stack::builder().hhomogeneous(true).valign(gtk::Align::Center).build();
        stack.add_named(&hint, Some("hint"));
        stack.add_named(&close, Some("close"));
        stack.set_size_request(24, -1);
        let content = gtk::Box::builder().spacing(7).margin_top(TOP_PAD as i32).margin_start(FLARE as i32 + 12).margin_end(FLARE as i32 + 7).build();
        content.append(&dot);
        content.append(&title);
        content.append(&stack);
        let root = gtk::Overlay::builder().child(&bg).css_classes(["tab-item"]).build();
        root.add_overlay(&content);
        root.set_size_request(self.tab_w.get() as i32, HEIGHT as i32);

        let motion = gtk::EventControllerMotion::new();
        let (w, r) = (Rc::downgrade(self), root.downgrade());
        motion.connect_enter(move |_, _, _| {
            if let (Some(b), Some(r)) = (w.upgrade(), r.upgrade()) {
                *b.hover.borrow_mut() = Some(r);
                b.restyle();
            }
        });
        let (w, r) = (Rc::downgrade(self), root.downgrade());
        motion.connect_leave(move |_| {
            if let (Some(b), Some(r)) = (w.upgrade(), r.upgrade()) {
                if b.hover.borrow().as_ref() == Some(&r) {
                    *b.hover.borrow_mut() = None;
                    b.restyle();
                }
            }
        });
        root.add_controller(motion);

        let (w, r) = (Rc::downgrade(self), root.downgrade());
        close.connect_clicked(move |_| {
            if let (Some(b), Some(r)) = (w.upgrade(), r.upgrade()) {
                if let Some(i) = b.index_of(&r) {
                    (b.on_action)(TabAction::Close(i));
                }
            }
        });
        Item { root, bg, look, dot, title, hint, stack, close, x: 0.0, from: 0.0, to: 0.0, t0: Instant::now(), anim: false }
    }

    fn index_of(&self, root: &gtk::Overlay) -> Option<usize> {
        self.items.borrow().iter().position(|it| &it.root == root)
    }

    /// Đồng bộ theo snapshot của động cơ (tab thứ i của giao diện luôn là tab thứ i của động cơ).
    pub fn update(self: &Rc<Self>, tabs: &[TabView], active: usize, close_tip: &str, new_tip: &str) {
        let count_changed = self.items.borrow().len() != tabs.len();
        if count_changed {
            *self.drag.borrow_mut() = None;
            while self.items.borrow().len() < tabs.len() {
                let it = self.make_item();
                self.fixed.put(&it.root, 0.0, 0.0);
                self.items.borrow_mut().push(it);
            }
            while self.items.borrow().len() > tabs.len() {
                if let Some(it) = self.items.borrow_mut().pop() {
                    self.fixed.remove(&it.root);
                }
            }
        }
        self.active.set(active);
        self.add.set_tooltip_text(Some(new_tip));
        for (i, (it, t)) in self.items.borrow().iter().zip(tabs).enumerate() {
            it.title.set_text(&t.title);
            it.root.set_tooltip_text(Some(&format!("{}\nCtrl+{}", t.dir_label, i + 1)));
            it.hint.set_text(&if i < 9 { format!("Ctrl+{}", i + 1) } else { String::new() });
            it.close.set_tooltip_text(Some(close_tip));
            // Chấm: xanh = đang chạy, cam = cần chú ý, không thì xám nhạt.
            it.dot.remove_css_class("on");
            it.dot.remove_css_class("attn");
            it.dot.set_opacity(if t.attention || t.running { 1.0 } else { 0.25 });
            if t.attention {
                it.dot.add_css_class("attn");
            } else if t.running {
                it.dot.add_css_class("on");
            }
        }
        {
            let hidden = self.hidden.borrow();
            for (i, it) in self.items.borrow().iter().enumerate() {
                it.root.set_visible(!Self::is_hidden(&hidden, i));
            }
        }
        self.restyle();
        self.layout(!count_changed);
    }

    /// Tính lại trạng thái hiển thị của từng tab (đang mở / rê chuột / vạch ngăn).
    fn restyle(&self) {
        let items = self.items.borrow();
        let active = self.active.get();
        let hover = self.hover.borrow().as_ref().and_then(|h| items.iter().position(|it| &it.root == h));
        let hidden = self.hidden.borrow();
        for (k, it) in items.iter().enumerate() {
            if Self::is_hidden(&hidden, k) {
                continue;
            }
            let (is_active, hovered) = (k == active, hover == Some(k));
            // Vạch ngăn ẩn khi tab này hoặc tab kế bên đang mở / đang rê chuột / không còn tab kế bên.
            let next = Self::visible_neighbor(&hidden, items.len(), k, 1);
            let divider = !is_active && !hovered && next.is_some_and(|nx| nx != active && hover != Some(nx));
            let look = Look { active: is_active, hover: hovered, divider };
            if it.look.get() != look {
                it.look.set(look);
                it.bg.queue_draw();
            }
            if is_active {
                it.root.add_css_class("active");
            } else {
                it.root.remove_css_class("active");
            }
            it.stack.set_visible_child_name(if is_active || hovered { "close" } else { "hint" });
        }
    }

    /// Khoảng cách giữa hai tab liền nhau (hai tab chồng lên nhau đúng phần chân loe).
    fn pitch(&self) -> f64 {
        self.tab_w.get() - FLARE
    }

    /// Xếp tab: chia đều chiều ngang (110…230 px), nút + ngay sau tab cuối. `animate` = tab đổi chỗ thì trượt 180 ms.
    fn layout(self: &Rc<Self>, animate: bool) {
        let page = self.widget.hadjustment().page_size();
        let n = self.items.borrow().len();
        let hidden = self.hidden.borrow().clone();
        let nv = (0..n).filter(|i| !Self::is_hidden(&hidden, *i)).count();
        if page <= 0.0 || n == 0 {
            return;
        }
        let nf = nv.max(1) as f64;
        let w = ((page - PLUS - 4.0 + (nf - 1.0) * FLARE) / nf).clamp(MIN_W, MAX_W).floor();
        let resized = (w - self.tab_w.get()).abs() > 0.5;
        self.tab_w.set(w);
        let p = w - FLARE;
        let dragging = self.drag.borrow().as_ref().filter(|d| d.started).map(|d| (d.index, d.off));
        let now = Instant::now();
        let mut start_tick = false;
        let mut slot = 0usize;
        for (k, it) in self.items.borrow_mut().iter_mut().enumerate() {
            if resized {
                it.root.set_size_request(w as i32, HEIGHT as i32);
            }
            if Self::is_hidden(&hidden, k) {
                continue;
            }
            let target = slot as f64 * p;
            slot += 1;
            match dragging {
                // Tab đang kéo đi theo chuột, không hiệu ứng.
                Some((d, off)) if d == k => {
                    it.x = target + off;
                    it.to = target;
                    it.anim = false;
                }
                _ if !animate || resized => {
                    it.x = target;
                    it.from = target;
                    it.to = target;
                    it.anim = false;
                }
                _ => {
                    if (it.to - target).abs() > 0.01 || (!it.anim && (it.x - target).abs() > 0.5) {
                        it.from = it.x;
                        it.to = target;
                        it.t0 = now;
                        it.anim = true;
                        start_tick = true;
                    }
                }
            }
            self.fixed.move_(&it.root, it.x, 0.0);
        }
        let add_x = if nv > 0 { nv as f64 * p + FLARE + 4.0 } else { 4.0 };
        self.fixed.move_(&self.add, add_x, TOP_PAD);
        if start_tick {
            self.ensure_tick();
        }
    }

    fn ensure_tick(self: &Rc<Self>) {
        if self.ticking.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        self.fixed.add_tick_callback(move |_, _| match w.upgrade() {
            Some(b) if b.step() => glib::ControlFlow::Continue,
            Some(b) => {
                b.ticking.set(false);
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Break,
        });
    }

    /// Một khung hình của hiệu ứng trượt; trả về true nếu còn tab đang trượt.
    fn step(&self) -> bool {
        let now = Instant::now();
        let mut busy = false;
        for it in self.items.borrow_mut().iter_mut().filter(|it| it.anim) {
            let t = (now.duration_since(it.t0).as_secs_f64() / SLIDE.as_secs_f64()).min(1.0);
            let e = t * t * (3.0 - 2.0 * t); // ease in-out
            it.x = it.from + (it.to - it.from) * e;
            if t >= 1.0 {
                it.anim = false;
                it.x = it.to;
            } else {
                busy = true;
            }
            self.fixed.move_(&it.root, it.x, 0.0);
        }
        busy
    }

    /// Nhấn chuột: tìm tab dưới con trỏ (bỏ qua nếu nhấn vào nút đóng / nút +).
    fn press(&self, x: f64, y: f64) {
        *self.drag.borrow_mut() = None;
        let mut w = self.fixed.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(cur) = w {
            if cur.is::<gtk::Button>() {
                return;
            }
            if cur.parent().as_ref() == Some(self.fixed.upcast_ref::<gtk::Widget>()) {
                let items = self.items.borrow();
                if let Some(i) = items.iter().position(|it| it.root.upcast_ref::<gtk::Widget>() == &cur) {
                    *self.drag.borrow_mut() = Some(Drag { pressed: i, started: false, index: i, base: 0.0, off: 0.0, sx: x, sy: y, px: x, py: y, docking: false });
                }
                return;
            }
            w = cur.parent();
        }
    }

    /// Kéo tab theo chiều ngang: kéo qua 75% tab bên cạnh thì tab đó mới trượt sang chỗ cũ; không kéo ra ngoài hai đầu.
    /// Ngưỡng > 50% tạo khoảng đệm: vừa đổi chỗ xong thì phải kéo ngược lại khá xa mới đổi lại, nên không nhấp nháy qua lại.
    fn drag_to(self: &Rc<Self>, dx: f64, dy: f64) {
        let mut moves: Vec<(usize, usize)> = vec![];
        let mut dock: Option<Option<(usize, f64, f64)>> = None;
        {
            let mut guard = self.drag.borrow_mut();
            let Some(d) = guard.as_mut() else { return };
            if !d.started {
                if dx.hypot(dy) < DRAG_START {
                    return;
                }
                d.started = true;
                d.base = 0.0;
                // Đưa tab đang kéo lên trên các tab khác.
                if let Some(it) = self.items.borrow().get(d.index) {
                    it.root.insert_before(&self.fixed, None::<&gtk::Widget>);
                }
            }
            d.px = d.sx + dx;
            d.py = d.sy + dy;
            let away = dy.abs();
            if away > DOCK_AWAY || (d.docking && away > DOCK_BACK) {
                // Kéo xuống khỏi thanh tab: tab về chỗ cũ, con trỏ mang theo nhãn tab để thả vào khung terminal.
                d.docking = true;
                d.off = 0.0;
                dock = Some(Some((d.index, d.px, d.py)));
            } else {
                if d.docking {
                    d.docking = false;
                    dock = Some(None);
                }
                let (n, pitch) = (self.items.borrow().len(), self.pitch());
                // Chỉ đổi chỗ với tab đang hiện kế bên (tab ẩn trong ô chia bị bỏ qua: đi qua chúng bằng các bước đổi chỗ liền kề).
                let mut hid = self.hidden.borrow().clone();
                let mut off = dx - d.base;
                while off > pitch * SWAP_AT {
                    let Some(to) = Self::visible_neighbor(&hid, n, d.index, 1) else { break };
                    Self::step_move(&mut hid, d, to, &mut moves);
                    d.base += pitch;
                    off -= pitch;
                }
                while off < -pitch * SWAP_AT {
                    let Some(to) = Self::visible_neighbor(&hid, n, d.index, -1) else { break };
                    Self::step_move(&mut hid, d, to, &mut moves);
                    d.base -= pitch;
                    off += pitch;
                }
                if Self::visible_neighbor(&hid, n, d.index, -1).is_none() {
                    off = off.max(0.0);
                }
                if Self::visible_neighbor(&hid, n, d.index, 1).is_none() {
                    off = off.min(0.0);
                }
                d.off = off;
            }
        }
        for (a, b) in moves {
            self.items.borrow_mut().swap(a, b);
            {
                let mut h = self.hidden.borrow_mut();
                if a < h.len() && b < h.len() {
                    h.swap(a, b);
                }
            }
            (self.on_action)(TabAction::Move(a, b));
        }
        if let Some(d) = dock {
            (self.on_action)(TabAction::DockMove(d));
        }
        self.layout(true);
    }

    /// Thả chuột: bấm / kéo đổi chỗ thì chọn tab, kéo vào khung terminal thì thả vào ô; tab trượt vào ô của nó.
    fn release(self: &Rc<Self>) {
        let Some(d) = self.drag.borrow_mut().take() else { return };
        if d.docking {
            (self.on_action)(TabAction::DockDrop(d.index, d.px, d.py));
        } else {
            // Như Chrome: tab vừa nhấn / kéo thành tab đang mở.
            (self.on_action)(TabAction::Select(if d.started { d.index } else { d.pressed }));
        }
        self.layout(true);
    }
}
