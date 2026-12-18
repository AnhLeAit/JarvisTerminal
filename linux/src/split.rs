//! Chia màn hình kiểu VS Code (cùng thiết kế với SplitLayout.swift của bản macOS): kéo một tab từ thanh tab xuống khung terminal,
//! thả vào cạnh (trái / phải / trên / dưới) của một ô để chia, hoặc vào giữa ô để đổi tab của ô đó. Mỗi ô là một tab (một phiên PTY);
//! ô đang gõ là tab đang mở của động cơ. Lá của cây bố cục là chỉ số tab, nên khi tab bị đóng / đổi chỗ phải gọi `on_closed` / `on_swapped`.

use crate::terminal::Terminal;
use adw::prelude::*;
use gtk::glib;
use jarvis_backend::engine::TabView;
use jarvis_backend::Snapshot;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Bề rộng vùng bấm của thanh ngăn.
const GAP: f64 = 10.0;
const MIN_W: f64 = 200.0;
const MIN_H: f64 = 90.0;
/// Lùi vào 4: viền ô (bo 8) đồng tâm với góc ngoài của khung terminal nên không bị cắt.
const INSET: f64 = 4.0;

type Rect = [f64; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    /// Hai ô cạnh nhau.
    Horizontal,
    /// Hai ô chồng lên nhau.
    Vertical,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

/// Cây bố cục các ô. Lá = chỉ số tab; nút chia có hai nhánh và tỉ lệ của nhánh đầu.
#[derive(Clone, PartialEq, Debug)]
pub enum PaneNode {
    Leaf(usize),
    Split { id: u64, axis: Axis, ratio: f64, a: Box<PaneNode>, b: Box<PaneNode> },
}

impl PaneNode {
    pub fn leaves(&self) -> Vec<usize> {
        match self {
            PaneNode::Leaf(t) => vec![*t],
            PaneNode::Split { a, b, .. } => {
                let mut v = a.leaves();
                v.extend(b.leaves());
                v
            }
        }
    }

    pub fn contains(&self, tab: usize) -> bool {
        self.leaves().contains(&tab)
    }

    /// Bỏ lá `tab` rồi gộp nhánh còn lại; None nếu cây hết lá.
    fn removing(&self, tab: usize) -> Option<PaneNode> {
        match self {
            PaneNode::Leaf(t) => (*t != tab).then(|| self.clone()),
            PaneNode::Split { id, axis, ratio, a, b } => match (a.removing(tab), b.removing(tab)) {
                (Some(na), Some(nb)) => Some(PaneNode::Split { id: *id, axis: *axis, ratio: *ratio, a: Box::new(na), b: Box::new(nb) }),
                (na, nb) => na.or(nb),
            },
        }
    }

    fn replacing(&self, tab: usize, with: &PaneNode) -> PaneNode {
        match self {
            PaneNode::Leaf(t) => {
                if *t == tab {
                    with.clone()
                } else {
                    self.clone()
                }
            }
            PaneNode::Split { id, axis, ratio, a, b } => PaneNode::Split { id: *id, axis: *axis, ratio: *ratio, a: Box::new(a.replacing(tab, with)), b: Box::new(b.replacing(tab, with)) },
        }
    }

    fn set_ratio(&mut self, sid: u64, r: f64) {
        if let PaneNode::Split { id, ratio, a, b, .. } = self {
            if *id == sid {
                *ratio = r;
            }
            a.set_ratio(sid, r);
            b.set_ratio(sid, r);
        }
    }

    fn map_tabs(&self, f: &dyn Fn(usize) -> usize) -> PaneNode {
        match self {
            PaneNode::Leaf(t) => PaneNode::Leaf(f(*t)),
            PaneNode::Split { id, axis, ratio, a, b } => PaneNode::Split { id: *id, axis: *axis, ratio: *ratio, a: Box::new(a.map_tabs(f)), b: Box::new(b.map_tabs(f)) },
        }
    }

    /// Đặt tab `tab` vào cạnh `edge` của ô `target` (tab đang ở ô khác thì được chuyển đi). `new_id` là id của nút chia mới.
    fn docking(&self, tab: usize, target: usize, edge: Edge, new_id: u64) -> PaneNode {
        let Some(base) = self.removing(tab).filter(|b| b.contains(target)).filter(|_| tab != target) else { return self.clone() };
        let (t, g) = (Box::new(PaneNode::Leaf(tab)), Box::new(PaneNode::Leaf(target)));
        let split = |axis, a, b| PaneNode::Split { id: new_id, axis, ratio: 0.5, a, b };
        let node = match edge {
            Edge::Center => PaneNode::Leaf(tab),
            Edge::Left => split(Axis::Horizontal, t, g),
            Edge::Right => split(Axis::Horizontal, g, t),
            Edge::Top => split(Axis::Vertical, t, g),
            Edge::Bottom => split(Axis::Vertical, g, t),
        };
        base.replacing(target, &node)
    }

    /// Chữ ký cấu trúc (không gồm tỉ lệ): đổi thì phải dựng lại các widget.
    fn sig(&self) -> String {
        match self {
            PaneNode::Leaf(t) => t.to_string(),
            PaneNode::Split { id, axis, a, b, .. } => format!("({id}{}{} {})", if *axis == Axis::Horizontal { "h" } else { "v" }, a.sig(), b.sig()),
        }
    }
}

/// Việc vùng chia màn hình báo lên cửa sổ chính.
pub enum SplitEvent {
    /// Người dùng bấm / gõ vào ô của tab này.
    Focus(usize),
    /// Người dùng bấm × trên tiêu đề ô của tab này (bỏ ô khỏi màn hình chia, tab vẫn còn).
    Remove(usize),
}

struct PaneW {
    tab: usize,
    root: gtk::Overlay,
    content: gtk::Box,
    border: gtk::Box,
    header: gtk::Box,
    dot: gtk::Box,
    title: gtk::Label,
    term: Rc<Terminal>,
}

struct DivW {
    root: gtk::Overlay,
    sid: u64,
    axis: Axis,
    /// Tổng chiều dài chia cho hai ô (không tính thanh ngăn) và tỉ lệ lúc bắt đầu kéo.
    total: Cell<f64>,
    start: Cell<f64>,
    rect: Cell<Rect>,
}

/// Ô và cạnh dưới con trỏ khi đang kéo tab, kèm vùng xem trước.
#[derive(Clone, Copy)]
struct DockHit {
    target: usize,
    edge: Edge,
    rect: Rect,
}

struct DockDrag {
    x: f64,
    y: f64,
    title: String,
    hit: Option<DockHit>,
}

pub struct SplitView {
    /// Vùng terminal: một ô (chưa chia) hoặc cây các ô, cộng lớp gợi ý vùng thả.
    pub widget: gtk::Overlay,
    single: gtk::Widget,
    holder: gtk::Box,
    fixed: gtk::Fixed,
    drop: gtk::DrawingArea,
    split_mode: Cell<bool>,
    tree: RefCell<Option<PaneNode>>,
    next_id: Cell<u64>,
    prev_active: Cell<usize>,
    active: Cell<usize>,
    pool: RefCell<HashMap<usize, Rc<Terminal>>>,
    panes: RefCell<Vec<PaneW>>,
    divs: RefCell<Vec<DivW>>,
    built: RefCell<String>,
    laid: Cell<(i32, i32)>,
    frames: RefCell<Vec<(usize, Rect)>>,
    drag_div: Cell<Option<usize>>,
    dock: RefCell<Option<DockDrag>>,
    new_term: Box<dyn Fn(usize) -> Rc<Terminal>>,
    on_event: Rc<dyn Fn(SplitEvent)>,
    tr: RefCell<(String, String)>,
}

impl SplitView {
    /// `single` = khung terminal của tab đang mở khi chưa chia; `new_term(i)` tạo terminal cho ô của tab `i`.
    pub fn new(single: &impl IsA<gtk::Widget>, new_term: impl Fn(usize) -> Rc<Terminal> + 'static, on_event: impl Fn(SplitEvent) + 'static) -> Rc<SplitView> {
        let widget = gtk::Overlay::builder().hexpand(true).vexpand(true).build();
        widget.set_child(Some(single));
        let holder = gtk::Box::builder().hexpand(true).vexpand(true).build();
        let fixed = gtk::Fixed::builder().visible(false).build();
        fixed.set_overflow(gtk::Overflow::Hidden);
        widget.add_overlay(&fixed);
        let drop = gtk::DrawingArea::builder().can_target(false).css_classes(["dock-accent"]).build();
        widget.add_overlay(&drop);

        let sv = Rc::new(SplitView {
            widget,
            single: single.clone().upcast(),
            holder,
            fixed,
            drop,
            split_mode: Cell::new(false),
            tree: RefCell::new(None),
            next_id: Cell::new(1),
            prev_active: Cell::new(0),
            active: Cell::new(0),
            pool: RefCell::new(HashMap::new()),
            panes: RefCell::new(vec![]),
            divs: RefCell::new(vec![]),
            built: RefCell::new(String::new()),
            laid: Cell::new((-1, -1)),
            frames: RefCell::new(vec![]),
            drag_div: Cell::new(None),
            dock: RefCell::new(None),
            new_term: Box::new(new_term),
            on_event: Rc::new(on_event),
            tr: RefCell::new((String::new(), String::new())),
        });

        // Xếp lại các ô khi vùng đổi cỡ.
        let w = Rc::downgrade(&sv);
        sv.fixed.add_tick_callback(move |f, _| {
            if let Some(sv) = w.upgrade() {
                if sv.split_mode.get() && (f.width(), f.height()) != sv.laid.get() {
                    sv.relayout();
                }
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });

        // Kéo thanh ngăn: cử chỉ đặt trên khung cố định (không dời theo thanh) để độ lệch không bị giật.
        let drag = gtk::GestureDrag::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
        let w = Rc::downgrade(&sv);
        drag.connect_drag_begin(move |g, x, y| {
            let Some(sv) = w.upgrade() else { return };
            let hit = sv.divs.borrow().iter().position(|d| {
                let r = d.rect.get();
                x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
            });
            match hit {
                Some(i) => {
                    let d = &sv.divs.borrow()[i];
                    d.start.set(sv.ratio_of(d.sid));
                    d.root.add_css_class("dragging");
                    sv.drag_div.set(Some(i));
                    g.set_state(gtk::EventSequenceState::Claimed);
                }
                None => {
                    g.set_state(gtk::EventSequenceState::Denied);
                }
            }
        });
        let w = Rc::downgrade(&sv);
        drag.connect_drag_update(move |_, dx, dy| {
            let Some(sv) = w.upgrade() else { return };
            let Some(i) = sv.drag_div.get() else { return };
            let (sid, start, total, axis) = {
                let divs = sv.divs.borrow();
                let d = &divs[i];
                (d.sid, d.start.get(), d.total.get(), d.axis)
            };
            let delta = if axis == Axis::Horizontal { dx } else { dy };
            if let Some(t) = sv.tree.borrow_mut().as_mut() {
                t.set_ratio(sid, (start + delta / total).clamp(0.1, 0.9));
            }
            sv.relayout();
        });
        let w = Rc::downgrade(&sv);
        drag.connect_drag_end(move |_, _, _| {
            let Some(sv) = w.upgrade() else { return };
            if let Some(i) = sv.drag_div.take() {
                if let Some(d) = sv.divs.borrow().get(i) {
                    d.root.remove_css_class("dragging");
                }
            }
        });
        sv.fixed.add_controller(drag);

        // Gợi ý vùng thả + nhãn tab đi theo con trỏ.
        let w = Rc::downgrade(&sv);
        sv.drop.set_draw_func(move |a, cr, _, _| {
            let Some(sv) = w.upgrade() else { return };
            let dock = sv.dock.borrow();
            let Some(d) = dock.as_ref() else { return };
            let c = a.color();
            let (r, g, b) = (c.red() as f64, c.green() as f64, c.blue() as f64);
            if let Some(h) = d.hit {
                let [x, y, w, hh] = h.rect;
                rounded(cr, x, y, w, hh, 6.0);
                cr.set_source_rgba(r, g, b, 0.22);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(r, g, b, 0.8);
                cr.set_line_width(2.0);
                let _ = cr.stroke();
            }
            let layout = a.create_pango_layout(Some(&d.title));
            let (tw, th) = layout.pixel_size();
            let (px, py, pw, ph) = (d.x + 12.0, d.y + 12.0, tw as f64 + 20.0, th as f64 + 10.0);
            let dark = adw::StyleManager::default().is_dark();
            let (bg, fg) = if dark { (0.17, 0.95) } else { (0.97, 0.1) };
            rounded(cr, px, py, pw, ph, ph / 2.0);
            cr.set_source_rgba(bg, bg, bg, 0.94);
            let _ = cr.fill();
            cr.set_source_rgba(fg, fg, fg, 1.0);
            cr.move_to(px + 10.0, py + 5.0);
            pangocairo::functions::show_layout(cr, &layout);
        });
        sv
    }

    /// Chữ trên tooltip của thanh ngăn / nút × (theo ngôn ngữ).
    pub fn set_texts(&self, resize: &str, remove: &str) {
        *self.tr.borrow_mut() = (resize.to_string(), remove.to_string());
    }

    // ---------- Mô hình bố cục ----------

    pub fn is_split(&self) -> bool {
        self.tree.borrow().is_some()
    }

    /// Số cột vừa khung của từng ô đang hiện: (chỉ số tab, số cột).
    pub fn pane_cols(&self) -> Vec<(usize, u16)> {
        self.panes.borrow().iter().map(|p| (p.tab, p.term.cols())).collect()
    }

    /// Chỉ số các tab đang hiện trong ô (rỗng khi chưa chia).
    pub fn leaves(&self) -> Vec<usize> {
        self.tree.borrow().as_ref().map(PaneNode::leaves).unwrap_or_default()
    }

    fn ratio_of(&self, sid: u64) -> f64 {
        fn find(n: &PaneNode, sid: u64) -> Option<f64> {
            match n {
                PaneNode::Leaf(_) => None,
                PaneNode::Split { id, ratio, a, b, .. } => (*id == sid).then_some(*ratio).or_else(|| find(a, sid)).or_else(|| find(b, sid)),
            }
        }
        self.tree.borrow().as_ref().and_then(|t| find(t, sid)).unwrap_or(0.5)
    }

    /// Thả tab `tab` vào cạnh `edge` của ô `target` (giữa = thay tab của ô đó). true nếu bố cục đã đổi.
    pub fn dock(&self, tab: usize, target: usize, edge: Edge, count: usize) -> bool {
        if tab == target || tab >= count || target >= count {
            return false;
        }
        let root = self.tree.borrow().clone().unwrap_or(PaneNode::Leaf(target));
        if !root.contains(target) {
            return false;
        }
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        *self.tree.borrow_mut() = Some(root.docking(tab, target, edge, id));
        self.normalize(count);
        true
    }

    /// Bỏ ô của tab `tab` khỏi màn hình chia (tab vẫn còn).
    pub fn remove_pane(&self, tab: usize, count: usize) {
        let n = self.tree.borrow().as_ref().and_then(|t| t.removing(tab));
        *self.tree.borrow_mut() = n;
        self.normalize(count);
    }

    pub fn unsplit(&self) {
        *self.tree.borrow_mut() = None;
    }

    /// Tab `i` vừa bị đóng: bỏ ô của nó, các chỉ số sau nó lùi một.
    pub fn on_closed(&self, i: usize) {
        let n = self.tree.borrow().as_ref().and_then(|t| t.removing(i)).map(|t| t.map_tabs(&|x| if x > i { x - 1 } else { x }));
        *self.tree.borrow_mut() = n;
        let p = self.prev_active.get();
        self.prev_active.set(match p {
            p if p == i => usize::MAX,
            p if p > i && p != usize::MAX => p - 1,
            p => p,
        });
    }

    /// Hai tab kề nhau vừa đổi chỗ.
    pub fn on_swapped(&self, a: usize, b: usize) {
        let swap = move |x: usize| {
            if x == a {
                b
            } else if x == b {
                a
            } else {
                x
            }
        };
        let n = self.tree.borrow().as_ref().map(|t| t.map_tabs(&swap));
        *self.tree.borrow_mut() = n;
        self.prev_active.set(swap(self.prev_active.get()));
    }

    /// Giữ bố cục hợp lệ: bỏ ô của tab không còn, còn một ô thì thôi chia.
    fn normalize(&self, count: usize) {
        let mut t = self.tree.borrow().clone();
        if let Some(mut r) = t.take() {
            for l in r.leaves().into_iter().filter(|l| *l >= count) {
                match r.removing(l) {
                    Some(n) => r = n,
                    None => return *self.tree.borrow_mut() = None,
                }
            }
            t = (r.leaves().len() >= 2).then_some(r);
        }
        *self.tree.borrow_mut() = t;
    }

    /// Gọi mỗi lần snapshot đổi: tab đang mở chưa hiện thì thay tab ở ô đã mở trước đó; tab đang mở nằm ngoài mọi ô (vd ô của nó vừa bị bỏ)
    /// thì trả về tab của ô đầu tiên để chọn.
    pub fn sync(&self, count: usize, active: usize) -> Option<usize> {
        self.normalize(count);
        let prev = self.prev_active.get();
        let mut select = None;
        let mut tree = self.tree.borrow_mut();
        if let Some(t) = tree.as_ref() {
            if !t.contains(active) {
                if t.contains(prev) {
                    *tree = Some(t.replacing(prev, &PaneNode::Leaf(active)));
                } else {
                    select = t.leaves().first().copied();
                }
            }
        }
        self.prev_active.set(select.unwrap_or(active));
        self.active.set(select.unwrap_or(active));
        select
    }

    /// Ctrl+Tab khi đang chia: ô kế tiếp / trước đó (vòng tròn).
    pub fn cycle(&self, active: usize, step: i32) -> Option<usize> {
        let ls = self.leaves();
        let k = ls.iter().position(|t| *t == active)?;
        (ls.len() > 1).then(|| ls[((k as i32 + step).rem_euclid(ls.len() as i32)) as usize])
    }

    // ---------- Kéo tab từ thanh tab ----------

    fn frames(&self) -> Vec<(usize, Rect)> {
        if self.is_split() {
            self.frames.borrow().clone()
        } else {
            vec![(self.active.get(), [0.0, 0.0, self.widget.width() as f64, self.widget.height() as f64])]
        }
    }

    /// Ô và cạnh dưới con trỏ; None nếu con trỏ ngoài mọi ô hoặc ô đó chính là tab đang kéo.
    fn dock_hit(&self, tab: usize, x: f64, y: f64) -> Option<DockHit> {
        let (id, r) = self.frames().into_iter().find(|(_, r)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])?;
        if id == tab || r[2] <= 0.0 || r[3] <= 0.0 {
            return None;
        }
        let (fx, fy) = ((x - r[0]) / r[2], (y - r[1]) / r[3]);
        let m = fx.min(1.0 - fx).min(fy).min(1.0 - fy);
        // Thả lên thanh tiêu đề của ô (28 px trên cùng) = thay tab của ô đó, như thả vào giữa.
        let edge = if m > 0.3 || (self.is_split() && y - r[1] < 28.0) {
            Edge::Center
        } else if m == fx {
            Edge::Left
        } else if m == 1.0 - fx {
            Edge::Right
        } else if m == fy {
            Edge::Top
        } else {
            Edge::Bottom
        };
        let [rx, ry, rw, rh] = r;
        let rect = match edge {
            Edge::Center => r,
            Edge::Left => [rx, ry, rw / 2.0, rh],
            Edge::Right => [rx + rw / 2.0, ry, rw / 2.0, rh],
            Edge::Top => [rx, ry, rw, rh / 2.0],
            Edge::Bottom => [rx, ry + rh / 2.0, rw, rh / 2.0],
        };
        Some(DockHit { target: id, edge, rect })
    }

    /// Đang kéo tab `tab` ra khỏi thanh tab, con trỏ ở (x, y) theo toạ độ của `widget`; None = thôi kéo.
    pub fn set_drag(&self, d: Option<(usize, f64, f64)>, tabs: &[TabView]) {
        *self.dock.borrow_mut() = d.map(|(tab, x, y)| DockDrag { x, y, title: tabs.get(tab).map(|t| t.title.clone()).unwrap_or_default(), hit: self.dock_hit(tab, x, y) });
        self.drop.queue_draw();
    }

    /// Thả tab đang kéo: trả về tab cần chọn nếu đã thả vào một ô (bố cục đã đổi), None nếu thả ra ngoài mọi ô.
    pub fn finish_drag(&self, tab: usize, x: f64, y: f64, count: usize) -> Option<usize> {
        *self.dock.borrow_mut() = None;
        self.drop.queue_draw();
        let hit = self.dock_hit(tab, x, y)?;
        self.dock(tab, hit.target, hit.edge, count).then_some(tab)
    }

    // ---------- Vẽ ----------

    fn set_mode(&self, split: bool) {
        if self.split_mode.replace(split) == split {
            return;
        }
        if split {
            self.widget.set_child(Some(&self.holder));
            self.fixed.set_visible(true);
            self.laid.set((-1, -1));
        } else {
            self.teardown();
            self.fixed.set_visible(false);
            self.widget.set_child(Some(&self.single));
        }
    }

    fn teardown(&self) {
        for p in self.panes.borrow_mut().drain(..) {
            self.fixed.remove(&p.root);
            p.content.remove(&p.term.scroller);
        }
        for d in self.divs.borrow_mut().drain(..) {
            self.fixed.remove(&d.root);
        }
        self.built.borrow_mut().clear();
        self.frames.borrow_mut().clear();
    }

    /// Cập nhật các ô theo snapshot: tab đang mở lấy màn hình ở `Snapshot.rows`, các tab khác ở `Snapshot.panes`.
    /// Trả về true nếu đang chia (khi đó khung terminal đơn không cần vẽ).
    pub fn render(self: &Rc<Self>, s: &Snapshot, accent: (f64, f64, f64)) -> bool {
        self.active.set(s.active_tab);
        self.pool.borrow_mut().retain(|k, _| *k < s.tabs.len());
        let Some(tree) = self.tree.borrow().clone() else {
            self.set_mode(false);
            return false;
        };
        self.set_mode(true);
        let sig = tree.sig();
        if *self.built.borrow() != sig {
            self.teardown();
            self.build(&tree);
            *self.built.borrow_mut() = sig;
            self.laid.set((-1, -1));
        }
        for p in self.panes.borrow().iter() {
            let Some(t) = s.tabs.get(p.tab) else { continue };
            let active = p.tab == s.active_tab;
            p.title.set_text(&t.title);
            p.dot.remove_css_class("on");
            p.dot.remove_css_class("attn");
            p.dot.set_opacity(if t.attention || t.running { 1.0 } else { 0.25 });
            if t.attention {
                p.dot.add_css_class("attn");
            } else if t.running {
                p.dot.add_css_class("on");
            }
            if active {
                p.root.add_css_class("active");
                p.border.add_css_class("active");
                p.header.add_css_class("active");
                p.title.add_css_class("active");
            } else {
                p.root.remove_css_class("active");
                p.border.remove_css_class("active");
                p.header.remove_css_class("active");
                p.title.remove_css_class("active");
            }
            if active {
                p.term.update_view(&s.rows, s.cursor, &s.hint, s.dark, s.settings.term_zoom, accent);
            } else if let Some(v) = s.panes.iter().find(|v| v.tab == p.tab) {
                p.term.update_view(&v.rows, v.cursor, "", s.dark, s.settings.term_zoom, accent);
            }
        }
        true
    }

    /// Terminal của ô đang mở (để đưa focus bàn phím vào).
    pub fn focus_active(&self) {
        let a = self.active.get();
        if let Some(p) = self.panes.borrow().iter().find(|p| p.tab == a) {
            p.term.view.grab_focus();
        }
    }

    fn build(self: &Rc<Self>, node: &PaneNode) {
        match node {
            PaneNode::Leaf(tab) => {
                let p = self.make_pane(*tab);
                self.fixed.put(&p.root, 0.0, 0.0);
                self.panes.borrow_mut().push(p);
            }
            PaneNode::Split { id, axis, a, b, .. } => {
                let d = self.make_divider(*id, *axis);
                self.fixed.put(&d.root, 0.0, 0.0);
                self.divs.borrow_mut().push(d);
                self.build(a);
                self.build(b);
            }
        }
    }

    fn make_pane(self: &Rc<Self>, tab: usize) -> PaneW {
        let term = self.pool.borrow_mut().entry(tab).or_insert_with(|| (self.new_term)(tab)).clone();
        if let Some(b) = term.scroller.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) {
            b.remove(&term.scroller);
        }
        let dot = gtk::Box::builder().css_classes(["dot"]).valign(gtk::Align::Center).build();
        let title = gtk::Label::builder().css_classes(["pane-title"]).xalign(0.0).max_width_chars(24).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        let close = gtk::Button::from_icon_name("jarvis-xmark-symbolic");
        close.add_css_class("flat");
        close.add_css_class("pane-close");
        close.set_focusable(false);
        close.set_valign(gtk::Align::Center);
        close.set_tooltip_text(Some(&self.tr.borrow().1));
        // Tab của ô nằm ở góc trên trái của chính ô đó (kiểu tab Chrome, bo hai góc trên).
        let chip = gtk::Box::builder().spacing(6).css_classes(["pane-tab"]).halign(gtk::Align::Start).valign(gtk::Align::Fill).build();
        chip.append(&dot);
        chip.append(&title);
        chip.append(&close);
        let header = gtk::Box::builder().css_classes(["pane-header"]).height_request(28).build();
        header.append(&chip);
        header.append(&gtk::Box::builder().css_classes(["pane-fill"]).hexpand(true).build());
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&header);
        content.append(&term.scroller);
        let border = gtk::Box::builder().css_classes(["pane-border"]).can_target(false).build();
        let root = gtk::Overlay::builder().child(&content).css_classes(["split-pane"]).build();
        root.set_overflow(gtk::Overflow::Hidden);
        root.add_overlay(&border);

        // Bấm vào ô (kể cả tiêu đề) thì ô đó thành tab đang mở; không giành cú bấm của con.
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(self);
        click.connect_pressed(move |_, _, _, _| {
            if let Some(sv) = w.upgrade() {
                (sv.on_event)(SplitEvent::Focus(tab));
            }
        });
        root.add_controller(click);
        let w = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(sv) = w.upgrade() {
                (sv.on_event)(SplitEvent::Remove(tab));
            }
        });
        PaneW { tab, root, content, border, header, dot, title, term }
    }

    fn make_divider(&self, sid: u64, axis: Axis) -> DivW {
        let hor = axis == Axis::Horizontal;
        let o = if hor { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
        let bar = gtk::Box::builder().css_classes(["split-bar"]).build();
        let grip = gtk::Box::builder().orientation(o).spacing(3).css_classes(["split-grip"]).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
        for _ in 0..3 {
            grip.append(&gtk::Box::builder().css_classes(["grip-dot"]).build());
        }
        if hor {
            bar.set_halign(gtk::Align::Center);
        } else {
            bar.set_valign(gtk::Align::Center);
        }
        let root = gtk::Overlay::builder().child(&bar).css_classes(["split-div"]).build();
        root.add_overlay(&grip);
        root.set_cursor_from_name(Some(if hor { "col-resize" } else { "row-resize" }));
        root.set_tooltip_text(Some(&self.tr.borrow().0));
        DivW { root, sid, axis, total: Cell::new(1.0), start: Cell::new(0.5), rect: Cell::new([0.0; 4]) }
    }

    fn relayout(&self) {
        let (w, h) = (self.fixed.width(), self.fixed.height());
        self.laid.set((w, h));
        if w <= 0 || h <= 0 {
            return;
        }
        let tree = self.tree.borrow();
        let Some(t) = tree.as_ref() else { return };
        let mut frames = vec![];
        let (mut pi, mut di) = (0, 0);
        self.place(t, [INSET, INSET, w as f64 - 2.0 * INSET, h as f64 - 2.0 * INSET], &mut pi, &mut di, &mut frames);
        *self.frames.borrow_mut() = frames;
    }

    fn place(&self, n: &PaneNode, r: Rect, pi: &mut usize, di: &mut usize, frames: &mut Vec<(usize, Rect)>) {
        match n {
            PaneNode::Leaf(tab) => {
                if let Some(p) = self.panes.borrow().get(*pi) {
                    let r = [r[0], r[1], r[2].max(1.0), r[3].max(1.0)];
                    p.root.set_size_request(r[2] as i32, r[3] as i32);
                    self.fixed.move_(&p.root, r[0], r[1]);
                    frames.push((*tab, r));
                }
                *pi += 1;
            }
            PaneNode::Split { axis, ratio, a, b, .. } => {
                let di0 = *di;
                *di += 1;
                let hor = *axis == Axis::Horizontal;
                let len = if hor { r[2] } else { r[3] };
                let total = (len - GAP).max(1.0);
                let min = if hor { MIN_W } else { MIN_H };
                let first = (total * ratio).max(min).min((total - min).max(min));
                let (ra, rd, rb) = if hor {
                    ([r[0], r[1], first, r[3]], [r[0] + first, r[1], GAP, r[3]], [r[0] + first + GAP, r[1], (r[2] - first - GAP).max(1.0), r[3]])
                } else {
                    ([r[0], r[1], r[2], first], [r[0], r[1] + first, r[2], GAP], [r[0], r[1] + first + GAP, r[2], (r[3] - first - GAP).max(1.0)])
                };
                if let Some(d) = self.divs.borrow().get(di0) {
                    d.total.set(total);
                    d.rect.set(rd);
                    d.root.set_size_request(rd[2] as i32, rd[3] as i32);
                    self.fixed.move_(&d.root, rd[0], rd[1]);
                }
                self.place(a, ra, pi, di, frames);
                self.place(b, rb, pi, di, frames);
            }
        }
    }
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let pi = std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -pi / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi / 2.0);
    cr.arc(x + r, y + h - r, r, pi / 2.0, pi);
    cr.arc(x + r, y + r, r, pi, 3.0 * pi / 2.0);
    cr.close_path();
}
