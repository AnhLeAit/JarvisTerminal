//! Chia màn hình kiểu VS Code (cùng thiết kế với SplitLayout.swift của bản macOS): kéo một tab từ thanh tab xuống khung terminal,
//! thả vào cạnh (trái / phải / trên / dưới) của một ô để chia, hoặc vào giữa ô để đưa tab vào nhóm của ô đó. Mỗi ô là một nhóm tab
//! có thanh tab riêng (`Layout::groups`, như `paneGroups` của macOS); lá của cây bố cục là tab đang hiện trong ô. Ô đang gõ là tab
//! đang mở của động cơ. Lá và nhóm đều là chỉ số tab, nên khi tab bị đóng / đổi chỗ phải gọi `on_closed` / `on_swapped`.

use crate::terminal::Terminal;
use adw::prelude::*;
use gtk::glib;
use jarvis_backend::engine::TabView;
use jarvis_backend::session::{LayoutNode, SavedLayout};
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

/// Mô hình bố cục thuần (không có widget): cây ô + nhóm tab của từng ô, cùng logic với `paneRoot` / `paneGroups` của Brain.swift.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    pub tree: Option<PaneNode>,
    /// Mỗi ô một nhóm: các tab của ô đó theo thứ tự trên thanh tab của ô.
    pub groups: Vec<Vec<usize>>,
    next_id: u64,
}

impl Layout {
    /// Dạng lưu được (session.json của backend, chung với bản Windows).
    pub fn to_saved(&self) -> SavedLayout {
        fn node(n: &PaneNode) -> LayoutNode {
            match n {
                PaneNode::Leaf(t) => LayoutNode::Leaf { leaf: *t },
                PaneNode::Split { axis, ratio, a, b, .. } => LayoutNode::Split { h: *axis == Axis::Horizontal, ratio: *ratio, a: Box::new(node(a)), b: Box::new(node(b)) },
            }
        }
        SavedLayout { tree: self.tree.as_ref().map(node), groups: self.groups.clone() }
    }

    /// Dựng lại từ bố cục đã lưu (đã kiểm tra hợp lệ với số tab hiện có, xem `SavedLayout::validated`).
    pub fn from_saved(s: &SavedLayout) -> Layout {
        fn node(n: &LayoutNode, next: &mut u64) -> PaneNode {
            match n {
                LayoutNode::Leaf { leaf } => PaneNode::Leaf(*leaf),
                LayoutNode::Split { h, ratio, a, b } => {
                    let id = *next;
                    *next += 1;
                    let (a, b) = (node(a, next), node(b, next));
                    PaneNode::Split { id, axis: if *h { Axis::Horizontal } else { Axis::Vertical }, ratio: ratio.clamp(0.1, 0.9), a: Box::new(a), b: Box::new(b) }
                }
            }
        }
        let mut next_id = 0;
        let tree = s.tree.as_ref().map(|t| node(t, &mut next_id));
        Layout { groups: if tree.is_some() { s.groups.clone() } else { vec![] }, tree, next_id }
    }

    fn group_index(&self, tab: usize) -> Option<usize> {
        self.groups.iter().position(|g| g.contains(&tab))
    }

    /// Các tab cùng ô với `tab` (theo thứ tự trên thanh tab của ô).
    pub fn group_of(&self, tab: usize) -> Vec<usize> {
        self.group_index(tab).map(|g| self.groups[g].clone()).unwrap_or_else(|| vec![tab])
    }

    /// Tab ở lại khi kéo chính tab đang hiện ra một cạnh: tab bên trái nó trong nhóm, không có thì bên phải (nhóm chỉ có nó thì None).
    pub fn split_partner(&self, tab: usize) -> Option<usize> {
        let members = self.group_of(tab);
        let k = members.iter().position(|t| *t == tab)?;
        (members.len() > 1).then(|| members[if k > 0 { k - 1 } else { k + 1 }])
    }

    /// Đưa tab `id` ra khỏi nhóm của nó. Ô đang hiện nó mà nhóm còn tab khác thì hiện tab kế bên (trả về tab đó).
    fn leave_group(&mut self, id: usize) -> Option<usize> {
        let g = self.group_index(id)?;
        let members = self.groups[g].clone();
        let mut next = None;
        if let (Some(r), Some(k)) = (self.tree.as_ref(), members.iter().position(|t| *t == id)) {
            if r.contains(id) && members.len() > 1 {
                let n = members[if k > 0 { k - 1 } else { k + 1 }];
                self.tree = Some(r.replacing(id, &PaneNode::Leaf(n)));
                next = Some(n);
            }
        }
        self.groups[g].retain(|t| *t != id);
        self.groups.retain(|g| !g.is_empty());
        next
    }

    /// Thả tab `id` vào cạnh `edge` của ô đang hiện tab `target` (giữa = vào nhóm của ô đó và hiện ra). true nếu bố cục đã đổi.
    pub fn dock(&mut self, id: usize, target: usize, edge: Edge, count: usize) -> bool {
        if id == target || id >= count || target >= count {
            return false;
        }
        let mut m = self.clone();
        if m.tree.is_none() {
            // Chia lần đầu: tab kéo ra thành ô riêng, các tab còn lại chung một nhóm ở ô kia.
            m.groups = vec![(0..count).filter(|t| *t != id).collect()];
            m.tree = Some(PaneNode::Leaf(target));
        } else {
            m.leave_group(id);
        }
        let Some(mut root) = m.tree.clone().filter(|r| r.contains(target)) else { return false };
        if edge == Edge::Center {
            // Tab đang là ô riêng (nhóm của nó chỉ có nó, đã bị xoá ở trên): bỏ luôn ô đó, không để lá trùng.
            if root.contains(id) {
                match root.removing(id) {
                    Some(rest) if rest.contains(target) => root = rest,
                    _ => return false,
                }
            }
            match m.group_index(target) {
                Some(g) => m.groups[g].push(id),
                None => m.groups.push(vec![target, id]),
            }
            m.tree = Some(root.replacing(target, &PaneNode::Leaf(id)));
        } else {
            m.groups.push(vec![id]);
            let nid = m.next_id;
            m.next_id += 1;
            m.tree = Some(root.docking(id, target, edge, nid));
        }
        m.normalize(count, id);
        *self = m;
        true
    }

    /// Giữ bố cục hợp lệ: bỏ ô của tab không còn, còn một ô thì thôi chia; nhóm chỉ giữ tab còn mở, mỗi ô có nhóm,
    /// tab chưa thuộc nhóm nào vào nhóm của ô `home` (không phải ô nào thì ô đầu).
    pub fn normalize(&mut self, count: usize, home: usize) {
        let Some(mut r) = self.tree.take() else { return };
        for l in r.leaves().into_iter().filter(|l| *l >= count) {
            match r.removing(l) {
                Some(n) => r = n,
                None => return self.groups.clear(),
            }
        }
        let ls = r.leaves();
        if ls.len() < 2 {
            return self.groups.clear();
        }
        self.groups = self.groups.iter().map(|g| g.iter().copied().filter(|t| *t < count).collect::<Vec<_>>()).filter(|g| !g.is_empty()).collect();
        for l in &ls {
            if self.group_index(*l).is_none() {
                self.groups.push(vec![*l]);
            }
        }
        let home = if ls.contains(&home) { home } else { ls[0] };
        for t in 0..count {
            if self.group_index(t).is_none() {
                if let Some(g) = self.group_index(home) {
                    self.groups[g].push(t);
                }
            }
        }
        self.tree = Some(r);
    }

    /// Tab `i` bị đóng: ô đang hiện nó chuyển sang tab kế bên trong nhóm (trả về tab đó, theo chỉ số mới), nhóm hết tab thì bỏ ô;
    /// các chỉ số sau `i` lùi một.
    pub fn on_closed(&mut self, i: usize) -> Option<usize> {
        let next = self.leave_group(i);
        let shift = |x: usize| if x > i { x - 1 } else { x };
        self.tree = self.tree.take().and_then(|t| t.removing(i)).map(|t| t.map_tabs(&shift));
        for g in &mut self.groups {
            g.retain(|t| *t != i);
            g.iter_mut().for_each(|t| *t = shift(*t));
        }
        self.groups.retain(|g| !g.is_empty());
        if self.tree.as_ref().map_or(true, |t| t.leaves().len() < 2) {
            self.tree = None;
            self.groups.clear();
        }
        next.map(shift)
    }

    /// Hai tab đổi chỗ trong danh sách tab.
    pub fn on_swapped(&mut self, a: usize, b: usize) {
        let swap = move |x: usize| if x == a { b } else if x == b { a } else { x };
        self.tree = self.tree.as_ref().map(|t| t.map_tabs(&swap));
        for g in &mut self.groups {
            g.iter_mut().for_each(|t| *t = swap(*t));
        }
    }

    /// Kéo tab `id` trên thanh tab của ô tới chỗ tab `other` (cùng nhóm): đổi thứ tự trong nhóm.
    pub fn move_in_group(&mut self, id: usize, other: usize) -> bool {
        if id == other {
            return false;
        }
        let Some(g) = self.groups.iter().position(|g| g.contains(&id) && g.contains(&other)) else { return false };
        let k = self.groups[g].iter().position(|t| *t == other).unwrap_or(0);
        self.groups[g].retain(|t| *t != id);
        self.groups[g].insert(k, id);
        true
    }

    /// Nút + của ô đang hiện `beside`: tab mới `new` vào nhóm của ô đó (ngay sau `beside`) và hiện trong chính ô đó.
    pub fn add_beside(&mut self, beside: usize, new: usize) {
        let Some(r) = self.tree.as_ref().filter(|r| r.contains(beside)) else { return };
        let r = r.replacing(beside, &PaneNode::Leaf(new));
        match self.group_index(beside) {
            Some(g) => {
                let k = self.groups[g].iter().position(|t| *t == beside).unwrap_or(0);
                self.groups[g].insert(k + 1, new);
            }
            None => self.groups.push(vec![beside, new]),
        }
        self.tree = Some(r);
    }

    /// Tab đang mở `active` chưa hiện trong ô nào (vừa chọn / vừa tạo): nó thay tab đang hiện trong ô của nhóm nó; không thuộc nhóm nào
    /// thì thay tab `prev` (tab đang mở trước đó) và vào nhóm của `prev`. Không xử lý được thì trả về tab của ô đầu tiên để chọn.
    pub fn show(&mut self, active: usize, prev: usize) -> Option<usize> {
        let r = self.tree.as_ref()?;
        if r.contains(active) {
            return None;
        }
        if let Some(g) = self.group_index(active) {
            if let Some(shown) = self.groups[g].iter().copied().find(|t| r.contains(*t)) {
                self.tree = Some(r.replacing(shown, &PaneNode::Leaf(active)));
                return None;
            }
        } else if r.contains(prev) {
            self.tree = Some(r.replacing(prev, &PaneNode::Leaf(active)));
            match self.group_index(prev) {
                Some(g) => self.groups[g].push(active),
                None => self.groups.push(vec![prev, active]),
            }
            return None;
        }
        r.leaves().first().copied()
    }
}

/// Việc vùng chia màn hình báo lên cửa sổ chính.
pub enum SplitEvent {
    /// Người dùng bấm / gõ vào ô của tab này, hoặc bấm tab này trên thanh tab của ô (chọn nó và đưa vào ô).
    Focus(usize),
    /// Bấm × trên tab này của thanh tab của ô: đóng tab (có hỏi xác nhận nếu đang chạy trợ lý).
    Close(usize),
    /// Bấm nút + của ô đang hiện tab này: tab mới vào nhóm của ô đó.
    NewTab(usize),
    /// Bố cục vừa đổi (đổi thứ tự tab trong ô): cần vẽ lại.
    Refresh,
}

struct PaneW {
    /// Tab đang hiện trong ô.
    tab: usize,
    root: gtk::Overlay,
    content: gtk::Box,
    border: gtk::Box,
    /// Hộp chứa các tab của nhóm (thanh tab của ô) và danh sách (chỉ số tab, widget) để dò tab dưới con trỏ.
    bar: gtk::Box,
    chips: RefCell<Vec<(usize, gtk::Widget)>>,
    bar_sig: RefCell<String>,
    plus: gtk::Button,
    term: Rc<Terminal>,
}

/// Đang kéo một tab trên thanh tab của ô.
struct ChipDrag {
    tab: usize,
    /// Tab đang hiện của ô xuất phát (khoá của khung ô).
    pane: usize,
    started: bool,
    sx: f64,
    sy: f64,
    /// Con trỏ đã ra khỏi thanh tab của ô: đang thả vào ô khác (không còn đổi thứ tự).
    docking: bool,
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
    model: RefCell<Layout>,
    /// Số tab của động cơ và tên từng tab theo snapshot gần nhất.
    count: Cell<usize>,
    titles: RefCell<Vec<String>>,
    chip_drag: RefCell<Option<ChipDrag>>,
    /// Tab đang mở được đóng: tab kế bên trong nhóm cần được chọn (xem `on_closed`).
    pending: Cell<Option<usize>>,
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
    /// Chữ tooltip: thanh ngăn, nút + của ô, nút × của tab.
    tr: RefCell<(String, String, String)>,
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
            model: RefCell::new(Layout::default()),
            count: Cell::new(0),
            titles: RefCell::new(vec![]),
            chip_drag: RefCell::new(None),
            pending: Cell::new(None),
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
            tr: RefCell::new((String::new(), String::new(), String::new())),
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
            if let Some(t) = sv.model.borrow_mut().tree.as_mut() {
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

        // Kéo tab trên thanh tab của ô: đổi thứ tự trong ô, hoặc kéo ra khỏi thanh để thả vào ô khác.
        let cd = gtk::GestureDrag::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
        let w = Rc::downgrade(&sv);
        cd.connect_drag_begin(move |g, x, y| {
            let Some(sv) = w.upgrade() else { return };
            match sv.chip_at(x, y) {
                Some((pane, tab)) => *sv.chip_drag.borrow_mut() = Some(ChipDrag { tab, pane, started: false, sx: x, sy: y, docking: false }),
                None => {
                    g.set_state(gtk::EventSequenceState::Denied);
                }
            }
        });
        let w = Rc::downgrade(&sv);
        cd.connect_drag_update(move |g, dx, dy| {
            if let Some(sv) = w.upgrade() {
                sv.chip_drag_to(g, dx, dy);
            }
        });
        let w = Rc::downgrade(&sv);
        cd.connect_drag_end(move |_, _, _| {
            if let Some(sv) = w.upgrade() {
                sv.chip_release();
            }
        });
        sv.fixed.add_controller(cd);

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
    pub fn set_texts(&self, resize: &str, new_tab: &str, close: &str) {
        *self.tr.borrow_mut() = (resize.to_string(), new_tab.to_string(), close.to_string());
    }

    // ---------- Mô hình bố cục ----------

    pub fn is_split(&self) -> bool {
        self.model.borrow().tree.is_some()
    }

    /// Số cột, số hàng vừa khung của từng ô (tab, cột, hàng).
    pub fn pane_sizes(&self) -> Vec<(usize, u16, u16)> {
        self.panes.borrow().iter().map(|p| (p.tab, p.term.cols(), p.term.rows())).collect()
    }

    /// Vùng terminal của ô đang hiện tab `tab` (toạ độ trong `widget`): (x, y, rộng, cao). None khi chưa chia / không có ô đó.
    pub fn pane_rect(&self, tab: usize) -> Option<(f64, f64, f64, f64)> {
        let panes = self.panes.borrow();
        let p = panes.iter().find(|p| p.tab == tab)?;
        let b = p.term.scroller.compute_bounds(&self.widget)?;
        Some((b.x() as f64, b.y() as f64, b.width() as f64, b.height() as f64))
    }

    /// Chỉ số các tab đang hiện trong ô (rỗng khi chưa chia).
    pub fn leaves(&self) -> Vec<usize> {
        self.model.borrow().tree.as_ref().map(PaneNode::leaves).unwrap_or_default()
    }

    fn ratio_of(&self, sid: u64) -> f64 {
        fn find(n: &PaneNode, sid: u64) -> Option<f64> {
            match n {
                PaneNode::Leaf(_) => None,
                PaneNode::Split { id, ratio, a, b, .. } => (*id == sid).then_some(*ratio).or_else(|| find(a, sid)).or_else(|| find(b, sid)),
            }
        }
        self.model.borrow().tree.as_ref().and_then(|t| find(t, sid)).unwrap_or(0.5)
    }

    /// Thả tab `tab` vào cạnh `edge` của ô đang hiện tab `target` (giữa = vào nhóm của ô đó và hiện ra). true nếu bố cục đã đổi.
    pub fn dock(&self, tab: usize, target: usize, edge: Edge, count: usize) -> bool {
        self.model.borrow_mut().dock(tab, target, edge, count)
    }

    /// Bố cục hiện tại để lưu lại (mở lại app thì dựng lại như cũ).
    pub fn saved(&self) -> SavedLayout {
        self.model.borrow().to_saved()
    }

    /// Lúc mở app: dựng lại bố cục đã lưu, `active` là tab đang mở.
    pub fn restore(&self, s: &SavedLayout, active: usize) {
        *self.model.borrow_mut() = Layout::from_saved(s);
        self.prev_active.set(active);
        self.active.set(active);
    }

    pub fn unsplit(&self) {
        *self.model.borrow_mut() = Layout::default();
    }

    /// Nút + của ô đang hiện tab `beside`: tab mới `new` vào nhóm của ô đó và hiện trong chính ô đó.
    pub fn add_beside(&self, beside: usize, new: usize) {
        self.model.borrow_mut().add_beside(beside, new);
    }

    /// Tab `i` sắp bị đóng: ô đang hiện nó chuyển sang tab kế bên trong nhóm (hoặc bỏ ô nếu nhóm hết tab), các chỉ số sau nó lùi một.
    /// Tab đang mở bị đóng thì tab kế bên được chọn ở lần `sync` sau.
    pub fn on_closed(&self, i: usize) {
        let was_active = self.active.get() == i;
        let next = self.model.borrow_mut().on_closed(i);
        self.pending.set(if was_active { next } else { None });
        let p = self.prev_active.get();
        self.prev_active.set(match p {
            p if p == i => usize::MAX,
            p if p > i && p != usize::MAX => p - 1,
            p => p,
        });
    }

    /// Hai tab kề nhau vừa đổi chỗ.
    pub fn on_swapped(&self, a: usize, b: usize) {
        self.model.borrow_mut().on_swapped(a, b);
        let swap = |x: usize| if x == a { b } else if x == b { a } else { x };
        self.prev_active.set(swap(self.prev_active.get()));
    }

    /// Gọi mỗi lần snapshot đổi: giữ bố cục hợp lệ; tab đang mở chưa hiện thì thay tab đang hiện trong ô của nhóm nó (hoặc ô đã mở trước đó);
    /// trả về tab cần chọn nếu tab đang mở nằm ngoài mọi ô (vd ô của nó vừa bị bỏ) hoặc vừa đóng tab đang mở.
    pub fn sync(&self, count: usize, active: usize) -> Option<usize> {
        self.count.set(count);
        let prev = self.prev_active.get();
        let mut m = self.model.borrow_mut();
        m.normalize(count, prev);
        let mut select = None;
        if let Some(n) = self.pending.take() {
            if n != active && n < count && m.tree.as_ref().is_some_and(|t| t.contains(n)) {
                select = Some(n);
            }
        }
        if select.is_none() {
            select = m.show(active, prev);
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

    /// Ô và cạnh dưới con trỏ; None nếu con trỏ ngoài mọi ô, hoặc là ô đang hiện chính tab đang kéo mà không thả vào cạnh được
    /// (thả vào giữa, hoặc nhóm của ô chỉ có tab đó). Thả tab đang hiện của một ô vào cạnh của chính ô đó: tab kế bên ở lại (`split_partner`).
    fn dock_hit(&self, tab: usize, x: f64, y: f64) -> Option<DockHit> {
        let (id, r) = self.frames().into_iter().find(|(_, r)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])?;
        if r[2] <= 0.0 || r[3] <= 0.0 {
            return None;
        }
        let (fx, fy) = ((x - r[0]) / r[2], (y - r[1]) / r[3]);
        let m = fx.min(1.0 - fx).min(fy).min(1.0 - fy);
        // Thả lên thanh tab của ô (28 px trên cùng) = vào nhóm của ô đó, như thả vào giữa.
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
        if id == tab && (edge == Edge::Center || self.split_partner(tab).is_none()) {
            return None;
        }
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

    /// Tab ở lại khi kéo chính tab đang hiện ra một cạnh: đang chia thì tab kế bên trong nhóm của ô; chưa chia thì tab kế bên trên thanh tab.
    fn split_partner(&self, tab: usize) -> Option<usize> {
        if self.is_split() {
            return self.model.borrow().split_partner(tab);
        }
        let n = self.count.get();
        (tab < n && n > 1).then(|| if tab > 0 { tab - 1 } else { tab + 1 })
    }

    /// Đang kéo tab `tab` ra khỏi thanh tab, con trỏ ở (x, y) theo toạ độ của `widget`; None = thôi kéo.
    pub fn set_drag(&self, d: Option<(usize, f64, f64)>, tabs: &[TabView]) {
        self.set_drag_title(d.map(|(tab, x, y)| (tab, x, y, tabs.get(tab).map(|t| t.title.clone()).unwrap_or_default())));
    }

    fn set_drag_title(&self, d: Option<(usize, f64, f64, String)>) {
        *self.dock.borrow_mut() = d.map(|(tab, x, y, title)| DockDrag { x, y, title, hit: self.dock_hit(tab, x, y) });
        self.drop.queue_draw();
    }

    /// Thả tab đang kéo: trả về tab cần chọn nếu đã thả vào một ô (bố cục đã đổi), None nếu thả ra ngoài mọi ô.
    pub fn finish_drag(&self, tab: usize, x: f64, y: f64, count: usize) -> Option<usize> {
        *self.dock.borrow_mut() = None;
        self.drop.queue_draw();
        let hit = self.dock_hit(tab, x, y)?;
        let target = if hit.target == tab { self.split_partner(tab)? } else { hit.target };
        self.dock(tab, target, hit.edge, count).then_some(tab)
    }

    // ---------- Kéo tab trên thanh tab của ô ----------

    /// Tab (và tab đang hiện của ô chứa nó) dưới con trỏ (x, y) theo toạ độ của `fixed`; None nếu trúng nút (×, +) hoặc ngoài các tab.
    fn chip_at(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let mut w = self.fixed.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(cur) = w {
            if cur.is::<gtk::Button>() {
                return None;
            }
            for p in self.panes.borrow().iter() {
                if let Some((t, _)) = p.chips.borrow().iter().find(|(_, c)| *c == cur) {
                    return Some((p.tab, *t));
                }
            }
            w = cur.parent();
        }
        None
    }

    /// Tab của ô `pane` có hoành độ chứa `x` (toạ độ của `fixed`).
    fn chip_under(&self, pane: usize, x: f64) -> Option<usize> {
        let panes = self.panes.borrow();
        let p = panes.iter().find(|p| p.tab == pane)?;
        let hit = p.chips.borrow().iter().find_map(|(t, c)| {
            let b = c.compute_bounds(&self.fixed)?;
            (x >= b.x() as f64 && x < (b.x() + b.width()) as f64).then_some(*t)
        });
        hit
    }

    fn chip_drag_to(&self, g: &gtk::GestureDrag, dx: f64, dy: f64) {
        let (tab, pane, sx, sy) = {
            let mut d = self.chip_drag.borrow_mut();
            let Some(d) = d.as_mut() else { return };
            if !d.started {
                if dx.hypot(dy) < 6.0 {
                    return;
                }
                d.started = true;
                g.set_state(gtk::EventSequenceState::Claimed);
            }
            (d.tab, d.pane, d.sx, d.sy)
        };
        let (px, py) = (sx + dx, sy + dy);
        // Còn trên thanh tab của chính ô (dư 8 px): kéo ngang để đổi thứ tự; ra khỏi đó thì thả vào ô khác.
        let own = self.frames.borrow().iter().find(|(t, _)| *t == pane).map(|(_, r)| *r);
        let on_bar = own.is_some_and(|r| px >= r[0] && px < r[0] + r[2] && py >= r[1] - INSET && py - r[1] < 36.0);
        if let Some(d) = self.chip_drag.borrow_mut().as_mut() {
            d.docking = !on_bar;
        }
        if on_bar {
            self.set_drag_title(None);
            let Some(over) = self.chip_under(pane, px) else { return };
            if over != tab && self.model.borrow_mut().move_in_group(tab, over) {
                (self.on_event)(SplitEvent::Refresh);
            }
        } else {
            let title = self.titles.borrow().get(tab).cloned().unwrap_or_default();
            self.set_drag_title(Some((tab, px, py, title)));
        }
    }

    fn chip_release(&self) {
        let Some(d) = self.chip_drag.borrow_mut().take() else { return };
        if d.docking {
            let dock = self.dock.borrow().as_ref().map(|k| (k.x, k.y));
            if let Some((x, y)) = dock {
                self.finish_drag(d.tab, x, y, self.count.get());
            }
            self.set_drag_title(None);
        }
        // Bấm (hoặc kéo xong): tab đó thành tab đang mở, hiện trong ô của nó.
        (self.on_event)(SplitEvent::Focus(d.tab));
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
            p.content.remove(&p.term.root);
        }
        for d in self.divs.borrow_mut().drain(..) {
            self.fixed.remove(&d.root);
        }
        self.built.borrow_mut().clear();
        self.frames.borrow_mut().clear();
    }

    /// Cập nhật các ô theo snapshot: tab đang mở lấy màn hình ở `Snapshot.rows`, các tab khác ở `Snapshot.panes`.
    /// Trả về true nếu đang chia (khi đó khung terminal đơn không cần vẽ).
    pub fn render(self: &Rc<Self>, s: &Snapshot, accent: (f64, f64, f64), idle_hint: &str) -> bool {
        self.active.set(s.active_tab);
        self.count.set(s.tabs.len());
        *self.titles.borrow_mut() = s.tabs.iter().map(|t| t.title.clone()).collect();
        self.pool.borrow_mut().retain(|k, _| *k < s.tabs.len());
        let Some(tree) = self.model.borrow().tree.clone() else {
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
            if s.tabs.get(p.tab).is_none() {
                continue;
            }
            let active = p.tab == s.active_tab;
            let t = &s.tabs[p.tab];
            p.term.set_manual(p.tab, !t.running, &t.manual, idle_hint);
            self.update_bar(p, s, active);
            if active {
                p.root.add_css_class("active");
                p.border.add_css_class("active");
            } else {
                p.root.remove_css_class("active");
                p.border.remove_css_class("active");
            }
            if active {
                p.term.update_view(&s.rows, s.cursor, &s.hint, s.term_dark, s.settings.term_zoom, accent);
            } else if let Some(v) = s.panes.iter().find(|v| v.tab == p.tab) {
                p.term.update_view(&v.rows, v.cursor, "", s.term_dark, s.settings.term_zoom, accent);
            }
        }
        true
    }

    /// Terminal của ô đang mở.
    pub fn active_term(&self) -> Option<Rc<Terminal>> {
        let a = self.active.get();
        self.panes.borrow().iter().find(|p| p.tab == a).map(|p| p.term.clone())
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
        if let Some(b) = term.root.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) {
            b.remove(&term.root);
        }
        // Thanh tab của ô: các tab của nhóm (kiểu tab Chrome, bo hai góc trên), nút + thêm tab vào ô, phần còn lại của thanh hơi đậm hơn.
        let bar = gtk::Box::builder().valign(gtk::Align::Fill).build();
        let scroller = gtk::ScrolledWindow::builder().child(&bar).hscrollbar_policy(gtk::PolicyType::External).vscrollbar_policy(gtk::PolicyType::Never).propagate_natural_width(true).build();
        let plus = gtk::Button::from_icon_name("jarvis-plus-symbolic");
        plus.add_css_class("flat");
        plus.add_css_class("pane-plus");
        plus.set_focusable(false);
        plus.set_valign(gtk::Align::Center);
        plus.set_tooltip_text(Some(&self.tr.borrow().1));
        let plus_box = gtk::Box::builder().css_classes(["pane-fill"]).margin_start(1).build();
        plus_box.append(&plus);
        let header = gtk::Box::builder().css_classes(["pane-header"]).height_request(28).build();
        header.append(&scroller);
        header.append(&plus_box);
        header.append(&gtk::Box::builder().css_classes(["pane-fill"]).hexpand(true).build());
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&header);
        content.append(&term.root);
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
        plus.connect_clicked(move |_| {
            if let Some(sv) = w.upgrade() {
                (sv.on_event)(SplitEvent::NewTab(tab));
            }
        });
        PaneW { tab, root, content, border, bar, chips: RefCell::new(vec![]), bar_sig: RefCell::new(String::new()), plus, term }
    }

    /// Dựng lại các tab trên thanh tab của ô khi nhóm / tên / trạng thái / tab đang hiện đổi.
    fn update_bar(self: &Rc<Self>, p: &PaneW, s: &Snapshot, pane_active: bool) {
        let group: Vec<usize> = self.model.borrow().group_of(p.tab).into_iter().filter(|t| *t < s.tabs.len()).collect();
        let tr = self.tr.borrow().clone();
        let sig = format!("{}|{group:?}|{pane_active}|{}|{}|{:?}", p.tab, tr.1, tr.2, group.iter().map(|t| (&s.tabs[*t].title, s.tabs[*t].running, s.tabs[*t].attention)).collect::<Vec<_>>());
        if *p.bar_sig.borrow() == sig {
            return;
        }
        *p.bar_sig.borrow_mut() = sig;
        p.plus.set_tooltip_text(Some(&tr.1));
        while let Some(c) = p.bar.first_child() {
            p.bar.remove(&c);
        }
        let mut chips = vec![];
        for t in group {
            let chip = self.make_chip(t, &s.tabs[t], t == p.tab, pane_active, &tr.2);
            p.bar.append(&chip);
            chips.push((t, chip.upcast::<gtk::Widget>()));
        }
        *p.chips.borrow_mut() = chips;
    }

    /// Một tab trên thanh tab của ô: chấm trạng thái, tên, gợi ý Ctrl+số (đổi thành nút × khi là tab đang hiện hoặc rê chuột).
    fn make_chip(self: &Rc<Self>, tab: usize, t: &TabView, shown: bool, pane_active: bool, close_tip: &str) -> gtk::Box {
        let dot = gtk::Box::builder().css_classes(["dot"]).valign(gtk::Align::Center).build();
        dot.set_opacity(if t.attention || t.running { 1.0 } else { 0.25 });
        if t.attention {
            dot.add_css_class("attn");
        } else if t.running {
            dot.add_css_class("on");
        }
        let title = gtk::Label::builder().css_classes(["pane-title"]).xalign(0.0).width_chars(1).max_width_chars(18).ellipsize(gtk::pango::EllipsizeMode::Middle).label(&t.title).build();
        if shown && pane_active {
            title.add_css_class("active");
        }
        let hint = gtk::Label::builder().css_classes(["tab-hint"]).label(if tab < 9 { format!("Ctrl+{}", tab + 1) } else { String::new() }).build();
        let close = gtk::Button::from_icon_name("jarvis-xmark-symbolic");
        close.add_css_class("flat");
        close.add_css_class("pane-close");
        close.set_focusable(false);
        close.set_valign(gtk::Align::Center);
        close.set_tooltip_text(Some(close_tip));
        let stack = gtk::Stack::builder().hhomogeneous(true).valign(gtk::Align::Center).build();
        stack.add_named(&hint, Some("hint"));
        stack.add_named(&close, Some("close"));
        stack.set_visible_child_name(if shown { "close" } else { "hint" });
        let chip = gtk::Box::builder().spacing(6).css_classes(["pane-tab"]).valign(gtk::Align::Fill).margin_end(1).build();
        if !shown {
            chip.add_css_class("idle");
        }
        chip.set_tooltip_text(Some(&format!("{}\nCtrl+{}", t.dir_label, tab + 1)));
        chip.append(&dot);
        chip.append(&title);
        chip.append(&stack);
        if !shown {
            let motion = gtk::EventControllerMotion::new();
            let st = stack.downgrade();
            motion.connect_enter(move |_, _, _| {
                if let Some(st) = st.upgrade() {
                    st.set_visible_child_name("close");
                }
            });
            let st = stack.downgrade();
            motion.connect_leave(move |_| {
                if let Some(st) = st.upgrade() {
                    st.set_visible_child_name("hint");
                }
            });
            chip.add_controller(motion);
        }
        let w = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(sv) = w.upgrade() {
                (sv.on_event)(SplitEvent::Close(tab));
            }
        });
        chip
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
        let model = self.model.borrow();
        let Some(t) = model.tree.as_ref() else { return };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves(m: &Layout) -> Vec<usize> {
        m.tree.as_ref().map(PaneNode::leaves).unwrap_or_default()
    }

    /// Chia lần đầu: tab kéo ra thành ô riêng, các tab còn lại chung một nhóm.
    #[test]
    fn saved_layout_round_trip() {
        let mut m = Layout::default();
        assert!(m.dock(2, 0, Edge::Right, 3));
        assert!(m.dock(1, 0, Edge::Bottom, 3));
        let back = Layout::from_saved(&m.to_saved());
        assert_eq!(back.to_saved(), m.to_saved());
        assert_eq!(leaves(&back), leaves(&m));
        assert_eq!(back.groups, m.groups);
        let mut back = back;
        assert!(back.dock(1, 2, Edge::Left, 3));
    }

    #[test]
    fn first_split_groups_the_rest() {
        let mut m = Layout::default();
        assert!(m.dock(2, 0, Edge::Right, 4));
        assert_eq!(leaves(&m), vec![0, 2]);
        assert_eq!(m.group_of(0), vec![0, 1, 3]);
        assert_eq!(m.group_of(2), vec![2]);
    }

    #[test]
    fn dock_center_moves_into_group_and_removes_lone_pane() {
        let mut m = Layout::default();
        m.dock(2, 0, Edge::Right, 4);
        // Tab 2 là ô riêng: thả vào giữa ô của tab 0 thì ô của nó biến mất, hết chia.
        assert!(m.dock(2, 0, Edge::Center, 4));
        assert!(m.tree.is_none() && m.groups.is_empty());
        // Ba ô, chuyển tab 3 từ nhóm có tab khác sang ô của tab 2: ô cũ hiện tab kế bên.
        let mut m = Layout::default();
        m.dock(2, 0, Edge::Right, 4); // [0 1 3] | [2]
        assert!(m.dock(3, 2, Edge::Center, 4));
        assert_eq!(leaves(&m), vec![0, 3]);
        assert_eq!(m.group_of(3), vec![2, 3]);
        assert_eq!(m.group_of(0), vec![0, 1]);
    }

    #[test]
    fn leave_group_shows_neighbour() {
        let mut m = Layout::default();
        m.dock(2, 0, Edge::Right, 4); // [0 1 3] | [2], hiện 0 và 2
        assert_eq!(m.leave_group(0), Some(1));
        assert_eq!(leaves(&m), vec![1, 2]);
        assert_eq!(m.group_of(1), vec![1, 3]);
        // Tab không hiện thì ô giữ nguyên.
        assert_eq!(m.leave_group(3), None);
        assert_eq!(leaves(&m), vec![1, 2]);
    }

    #[test]
    fn on_closed_shifts_and_ends_split() {
        let mut m = Layout::default();
        m.dock(2, 0, Edge::Right, 4); // [0 1 3] | [2]
        // Đóng tab 0 (đang hiện): ô hiện tab 1, các chỉ số sau lùi một.
        assert_eq!(m.on_closed(0), Some(0));
        assert_eq!(leaves(&m), vec![0, 1]);
        assert_eq!(m.group_of(0), vec![0, 2]);
        assert_eq!(m.group_of(1), vec![1]);
        // Đóng tab cuối của ô: ô biến mất, còn một ô thì hết chia.
        assert_eq!(m.on_closed(1), None);
        assert!(m.tree.is_none() && m.groups.is_empty());
    }

    #[test]
    fn on_swapped_updates_leaves_and_groups() {
        let mut m = Layout::default();
        m.dock(2, 0, Edge::Right, 4);
        m.on_swapped(0, 1);
        assert_eq!(leaves(&m), vec![1, 2]);
        assert_eq!(m.group_of(1), vec![1, 0, 3]);
    }

    #[test]
    fn show_replaces_in_group_pane_or_previous_pane() {
        let mut m = Layout::default();
        m.dock(2, 0, Edge::Right, 5); // [0 1 3 4] | [2]
        assert_eq!(m.show(3, 0), None);
        assert_eq!(leaves(&m), vec![3, 2]);
        // Tab mới (chưa thuộc nhóm nào) vào nhóm của ô đang mở trước đó.
        m.groups[0].retain(|t| *t != 4);
        assert_eq!(m.show(4, 2), None);
        assert_eq!(leaves(&m), vec![3, 4]);
        assert_eq!(m.group_of(4), vec![2, 4]);
    }

    #[test]
    fn move_in_group_and_add_beside() {
        let mut m = Layout::default();
        m.dock(3, 0, Edge::Right, 4); // [0 1 2] | [3]
        assert!(m.move_in_group(2, 0));
        assert_eq!(m.group_of(0), vec![2, 0, 1]);
        assert!(!m.move_in_group(3, 0), "khác nhóm thì không đổi");
        m.add_beside(0, 4);
        assert_eq!(leaves(&m), vec![4, 3]);
        assert_eq!(m.group_of(4), vec![2, 0, 4, 1]);
    }

    #[test]
    fn split_partner_prefers_left_neighbour() {
        let mut m = Layout::default();
        m.dock(3, 0, Edge::Right, 4);
        assert_eq!(m.split_partner(0), Some(1));
        assert_eq!(m.split_partner(1), Some(0));
        assert_eq!(m.split_partner(3), None);
    }
}
