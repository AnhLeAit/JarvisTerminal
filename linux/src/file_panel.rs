//! Panel file bên phải terminal (như FilePanel.swift của bản macOS): duyệt thư mục làm việc, hiện dung lượng,
//! ngày sửa và trạng thái git. Một lần bấm = chọn, bấm đúp = vào thư mục / mở file, kéo hàng sang terminal
//! hoặc bấm phải để chèn đường dẫn. Không bao giờ đi lên khỏi thư mục làm việc.
//!
//! Liệt kê thư mục chạy ở luồng riêng (có gọi `git`); hàng được dựng đúng một lần cho mỗi lần liệt kê,
//! còn hiệu ứng rê chuột do CSS `:hover` lo nên không có vẽ lại từng hàng.

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use jarvis_backend::files::{self, DirListing, FileItem};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

pub const PANEL_WIDTH: i32 = 270;

struct State {
    /// Thư mục làm việc (gốc, không đi lên khỏi đây).
    root: String,
    /// Thư mục đang xem.
    cur: String,
    vi: bool,
    /// Số thứ tự lần liệt kê mới nhất, để bỏ kết quả cũ về muộn.
    generation: u64,
    shown: bool,
    /// Cần liệt kê lại khi panel được mở.
    dirty: bool,
    selected: Option<gtk::Box>,
    menu_path: String,
}

pub struct FilePanel {
    pub widget: gtk::Box,
    back: gtk::Button,
    refresh: gtk::Button,
    title: gtk::Label,
    git_row: gtk::Box,
    git_label: gtk::Label,
    list: gtk::Box,
    scroller: gtk::ScrolledWindow,
    footer: gtk::Label,
    menu: gtk::Popover,
    menu_insert: gtk::Button,
    menu_reveal: gtk::Button,
    state: RefCell<State>,
    /// Chèn đường dẫn (mỗi dòng một đường dẫn) vào terminal.
    insert: Rc<dyn Fn(String)>,
}

fn norm(p: &str) -> &str {
    if p.len() > 1 { p.trim_end_matches('/') } else { p }
}

impl FilePanel {
    pub fn new(insert: impl Fn(String) + 'static) -> Rc<FilePanel> {
        let back = gtk::Button::builder().icon_name("jarvis-chevron-left-symbolic").css_classes(["fp-back"]).valign(gtk::Align::Center).build();
        back.set_size_request(34, 30);
        back.set_focusable(false);
        let title = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(pango::EllipsizeMode::Middle).css_classes(["fp-title"]).build();
        let refresh = gtk::Button::builder().icon_name("jarvis-refresh-symbolic").css_classes(["fp-refresh"]).valign(gtk::Align::Center).build();
        refresh.set_focusable(false);
        let head = gtk::Box::builder().spacing(4).css_classes(["fp-head"]).build();
        head.append(&back);
        head.append(&title);
        head.append(&refresh);

        let git_label = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(pango::EllipsizeMode::End).css_classes(["fp-git-label"]).build();
        let git_icon = gtk::Image::from_icon_name("jarvis-git-branch-symbolic");
        git_icon.set_pixel_size(13);
        let git_row = gtk::Box::builder().spacing(6).css_classes(["fp-git"]).visible(false).build();
        git_row.append(&git_icon);
        git_row.append(&git_label);

        let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).margin_start(6).margin_end(6).margin_top(4).margin_bottom(4).build();
        let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        let footer = gtk::Label::builder().xalign(0.0).ellipsize(pango::EllipsizeMode::End).css_classes(["fp-footer"]).build();

        let menu_insert = gtk::Button::builder().css_classes(["flat", "menu-row"]).build();
        let menu_reveal = gtk::Button::builder().css_classes(["flat", "menu-row"]).build();
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        menu_box.append(&menu_insert);
        menu_box.append(&menu_reveal);
        let menu = gtk::Popover::builder().child(&menu_box).has_arrow(false).halign(gtk::Align::Start).build();

        let widget = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["file-panel"]).width_request(PANEL_WIDTH).build();
        widget.set_overflow(gtk::Overflow::Hidden);
        widget.append(&head);
        widget.append(&git_row);
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.add_css_class("faint");
        widget.append(&sep);
        widget.append(&scroller);
        let sep2 = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep2.add_css_class("faint");
        widget.append(&sep2);
        widget.append(&footer);

        let p = Rc::new(FilePanel {
            widget,
            back,
            refresh,
            title,
            git_row,
            git_label,
            list,
            scroller,
            footer,
            menu,
            menu_insert,
            menu_reveal,
            state: RefCell::new(State { root: String::new(), cur: String::new(), vi: true, generation: 0, shown: false, dirty: true, selected: None, menu_path: String::new() }),
            insert: Rc::new(insert),
        });

        let w = Rc::downgrade(&p);
        p.back.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.go_up();
            }
        });
        let w = Rc::downgrade(&p);
        p.refresh.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                let cur = p.state.borrow().cur.clone();
                p.load(&cur);
            }
        });
        let w = Rc::downgrade(&p);
        p.menu_insert.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.menu.popdown();
                let path = p.state.borrow().menu_path.clone();
                (p.insert)(path);
            }
        });
        let w = Rc::downgrade(&p);
        p.menu_reveal.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.menu.popdown();
                let path = p.state.borrow().menu_path.clone();
                p.reveal(&path);
            }
        });
        p.back.set_sensitive(false);
        p
    }

    fn tr(&self, vi: &str, en: &str) -> String {
        if self.state.borrow().vi { vi } else { en }.to_string()
    }

    fn set_tips(&self) {
        self.back.set_tooltip_text(Some(&self.tr("Lên thư mục cha", "Parent folder")));
        self.refresh.set_tooltip_text(Some(&self.tr("Tải lại", "Reload")));
        self.menu_insert.set_label(&self.tr("Chèn đường dẫn vào terminal", "Insert path into terminal"));
        self.menu_reveal.set_label(&self.tr("Hiện trong trình quản lý file", "Show in file manager"));
    }

    /// Gọi mỗi nhịp: đổi thư mục làm việc thì về lại gốc và liệt kê lại; đổi ngôn ngữ thì liệt kê lại thư mục đang xem.
    pub fn sync(self: &Rc<Self>, work_dir: &str, vi: bool) {
        let (root_changed, lang_changed) = {
            let mut st = self.state.borrow_mut();
            let rc = norm(&st.root) != norm(work_dir);
            let lc = st.vi != vi;
            if rc {
                st.root = work_dir.to_string();
                st.cur = work_dir.to_string();
            }
            st.vi = vi;
            if rc || lc {
                st.dirty = true;
            }
            (rc, lc)
        };
        if root_changed || lang_changed {
            self.set_tips();
            self.back.set_sensitive(false);
            if self.state.borrow().shown {
                let cur = self.state.borrow().cur.clone();
                self.load(&cur);
            }
        }
    }

    /// Panel được mở / đóng. Mở thì liệt kê lại nếu dữ liệu đã cũ.
    pub fn set_shown(self: &Rc<Self>, shown: bool) {
        let reload = {
            let mut st = self.state.borrow_mut();
            st.shown = shown;
            shown && !st.root.is_empty()
        };
        if reload {
            let cur = self.state.borrow().cur.clone();
            self.load(&cur);
        }
    }

    fn go_up(self: &Rc<Self>) {
        let (root, cur) = {
            let st = self.state.borrow();
            (st.root.clone(), st.cur.clone())
        };
        if norm(&root) == norm(&cur) {
            return;
        }
        let parent = Path::new(&cur).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| root.clone());
        // Không bao giờ lên cao hơn thư mục làm việc.
        let target = if Path::new(&parent).starts_with(&root) { parent } else { root };
        self.load(&target);
    }

    /// Liệt kê `dir` ở luồng nền rồi dựng lại danh sách ở luồng giao diện.
    fn load(self: &Rc<Self>, dir: &str) {
        let (generation, vi) = {
            let mut st = self.state.borrow_mut();
            st.generation += 1;
            st.dirty = false;
            (st.generation, st.vi)
        };
        let dir = dir.to_string();
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let job = gio::spawn_blocking(move || files::list_dir(&dir, vi));
            let Ok(listing) = job.await else { return };
            if let Some(p) = w.upgrade() {
                if p.state.borrow().generation == generation {
                    p.apply(&listing);
                }
            }
        });
    }

    fn apply(self: &Rc<Self>, l: &DirListing) {
        let at_root = {
            let mut st = self.state.borrow_mut();
            st.cur = l.path.clone();
            st.selected = None;
            norm(&st.root) == norm(&l.path)
        };
        self.back.set_sensitive(!at_root);
        self.title.set_text(&l.title);
        self.title.set_tooltip_text(Some(&l.path));
        match &l.branch {
            Some(b) => {
                let changes = if l.changed == 0 { "clean".to_string() } else { self.tr(&format!("{} thay đổi", l.changed), &format!("{} changed", l.changed)) };
                self.git_label.set_text(&format!("{b} · {changes}"));
                if l.changed == 0 {
                    self.git_row.remove_css_class("dirty");
                } else {
                    self.git_row.add_css_class("dirty");
                }
                self.git_row.set_visible(true);
            }
            None => self.git_row.set_visible(false),
        }
        self.footer.set_text(&l.summary);

        // Popover đang gắn vào một hàng cũ: tháo ra trước khi huỷ hàng.
        if self.menu.parent().is_some() {
            self.menu.popdown();
            self.menu.unparent();
        }
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
        if l.items.is_empty() {
            let empty = gtk::Label::builder().label(self.tr("Thư mục trống", "Empty folder")).css_classes(["dim-label", "caption"]).margin_top(24).build();
            self.list.append(&empty);
        }
        for it in &l.items {
            let row = self.build_row(it);
            self.list.append(&row);
        }
        self.scroller.vadjustment().set_value(0.0);
    }

    fn build_row(self: &Rc<Self>, it: &FileItem) -> gtk::Box {
        let icon = gtk::Image::from_icon_name(if it.is_dir { "jarvis-folder-symbolic" } else { "jarvis-doc-symbolic" });
        icon.set_pixel_size(if it.is_dir { 24 } else { 20 });
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        // Ô icon cố định 28x26, canh trái: icon (24px thư mục, 20px file) nằm giữa ô nên mọi dòng thẳng hàng.
        let tile = gtk::Box::builder().width_request(28).height_request(26).hexpand(false).halign(gtk::Align::Start).valign(gtk::Align::Center).css_classes(["fp-icon", if it.is_dir { "dir" } else { "file" }]).build();
        icon.set_hexpand(true);   // chỉ giãn trong ô 28px, không làm ô giãn ra
        tile.append(&icon);

        let name = gtk::Label::builder().label(&it.name).xalign(0.0).ellipsize(pango::EllipsizeMode::Middle).css_classes(["fp-name"]).build();
        let sub = if it.is_dir { it.modified_text.clone() } else if it.modified_text.is_empty() { it.size_text.clone() } else { format!("{} · {}", it.size_text, it.modified_text) };
        let sub = gtk::Label::builder().label(&sub).xalign(0.0).ellipsize(pango::EllipsizeMode::End).css_classes(["fp-sub"]).build();
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
        col.append(&name);
        col.append(&sub);

        let row = gtk::Box::builder().spacing(9).css_classes(["fp-row"]).build();
        row.append(&tile);
        row.append(&col);
        if !it.git.is_empty() {
            let text = if it.is_dir && it.git_count > 0 { format!("{} {}", it.git, it.git_count) } else { it.git.clone() };
            let cls = match it.git.as_str() {
                "M" => "git-m",
                "A" => "git-a",
                "D" => "git-d",
                _ => "git-u",
            };
            let badge = gtk::Label::builder().label(&text).valign(gtk::Align::Center).css_classes(["fp-badge", cls]).build();
            row.append(&badge);
        }

        // Một lần bấm: chọn. Bấm đúp: vào thư mục / mở file.
        let click = gtk::GestureClick::builder().button(1).build();
        let (w, r, item) = (Rc::downgrade(self), row.clone(), it.clone());
        click.connect_pressed(move |_, n, _, _| {
            let Some(p) = w.upgrade() else { return };
            if n == 1 {
                p.select(&r);
            } else if n == 2 {
                p.open(&item, &r);
            }
        });
        row.add_controller(click);

        // Bấm phải: menu.
        let rclick = gtk::GestureClick::builder().button(3).build();
        let (w, r, path) = (Rc::downgrade(self), row.clone(), it.path.clone());
        rclick.connect_pressed(move |_, _, x, y| {
            let Some(p) = w.upgrade() else { return };
            p.select(&r);
            p.state.borrow_mut().menu_path = path.clone();
            if p.menu.parent().is_some() {
                p.menu.unparent();
            }
            p.menu.set_parent(&r);
            p.menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            p.menu.popup();
        });
        row.add_controller(rclick);

        // Kéo hàng ra terminal: đưa file đi dạng FileList.
        let drag = gtk::DragSource::builder().actions(gdk::DragAction::COPY).build();
        let path = it.path.clone();
        drag.connect_prepare(move |_, _, _| {
            let list = gdk::FileList::from_array(&[gio::File::for_path(&path)]);
            Some(gdk::ContentProvider::for_value(&list.to_value()))
        });
        let r = row.clone();
        drag.connect_drag_begin(move |src, _| {
            let paintable = gtk::WidgetPaintable::new(Some(&r));
            src.set_icon(Some(&paintable), 12, 12);
        });
        row.add_controller(drag);
        row
    }

    fn select(&self, row: &gtk::Box) {
        let mut st = self.state.borrow_mut();
        if let Some(old) = st.selected.take() {
            old.remove_css_class("selected");
        }
        row.add_css_class("selected");
        st.selected = Some(row.clone());
    }

    fn open(self: &Rc<Self>, it: &FileItem, row: &gtk::Box) {
        if it.is_dir {
            self.load(&it.path);
            return;
        }
        let file = gio::File::for_path(&it.path);
        let parent = row.root().and_downcast::<gtk::Window>();
        gtk::FileLauncher::new(Some(&file)).launch(parent.as_ref(), None::<&gio::Cancellable>, |r| {
            if let Err(e) = r {
                eprintln!("không mở được file: {e}");
            }
        });
    }

    fn reveal(&self, path: &str) {
        let file = gio::File::for_path(path);
        let parent = self.widget.root().and_downcast::<gtk::Window>();
        gtk::FileLauncher::new(Some(&file)).open_containing_folder(parent.as_ref(), None::<&gio::Cancellable>, |r| {
            if let Err(e) = r {
                eprintln!("không hiện được trong trình quản lý file: {e}");
            }
        });
    }
}
