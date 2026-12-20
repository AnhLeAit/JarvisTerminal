//! Cửa sổ Trợ giúp (menu ☰ › Trợ giúp, Shift+F1 hoặc Ctrl+Shift+/), cùng cấu trúc với HelpView.swift / HelpContent.swift của bản macOS:
//! thanh bên chia nhóm chủ đề có ô tìm kiếm, bên phải là trang chi tiết (tiêu đề, tóm tắt, các mục gồm đoạn văn / gạch đầu dòng /
//! các bước / bảng thuật ngữ / bảng phím). Nội dung hai thứ tiếng, theo ngôn ngữ của app; chỉ nói về tính năng có trên Linux
//! (không có nhận dạng giọng nói: lệnh gõ vào ô dưới terminal). Phím tắt ở đây phải khớp `Ui::attach_*_shortcuts`.

use crate::settings_window::tile;
use crate::ui::Ui;
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// Một đoạn chữ hai thứ tiếng. Hỗ trợ **đậm**, *nghiêng* và `mã`.
#[derive(Clone, Copy)]
struct Bi(&'static str, &'static str);

impl Bi {
    fn text(self, vi: bool) -> &'static str {
        if vi { self.0 } else { self.1 }
    }
}

fn b(vi: &'static str, en: &'static str) -> Bi {
    Bi(vi, en)
}

enum Block {
    Text(Bi),
    Bullets(Vec<Bi>),
    Steps(Vec<Bi>),
    /// Tên → giải thích.
    Terms(Vec<(Bi, Bi)>),
    /// Phím → tác dụng.
    Keys(Vec<(&'static str, Bi)>),
}

struct Section {
    title: Bi,
    blocks: Vec<Block>,
}

struct Topic {
    id: &'static str,
    group: usize,
    title: Bi,
    icon: &'static str,
    color: &'static str,
    summary: Bi,
    sections: Vec<Section>,
}

impl Topic {
    /// Mọi chữ của chủ đề (cả hai thứ tiếng) để tìm kiếm.
    fn search_text(&self) -> String {
        let mut s = vec![self.title.0, self.title.1, self.summary.0, self.summary.1];
        for sec in &self.sections {
            s.extend([sec.title.0, sec.title.1]);
            for blk in &sec.blocks {
                match blk {
                    Block::Text(t) => s.extend([t.0, t.1]),
                    Block::Bullets(l) | Block::Steps(l) => s.extend(l.iter().flat_map(|t| [t.0, t.1])),
                    Block::Terms(l) => s.extend(l.iter().flat_map(|(a, d)| [a.0, a.1, d.0, d.1])),
                    Block::Keys(l) => s.extend(l.iter().flat_map(|(k, d)| [*k, d.0, d.1])),
                }
            }
        }
        s.join("\n")
    }
}

const GROUPS: [Bi; 4] = [Bi("Bắt đầu", "Get Started"), Bi("Terminal", "Terminal"), Bi("Giao diện", "Interface"), Bi("Tham khảo", "Reference")];

/// Chủ đề hiện trong menu Trợ giúp: (id, tên tiếng Việt, tên tiếng Anh).
pub fn menu_topics() -> Vec<(&'static str, &'static str, &'static str)> {
    topics().iter().map(|t| (t.id, t.title.0, t.title.1)).collect()
}

fn topics() -> Vec<Topic> {
    vec![
        Topic {
            id: "start",
            group: 0,
            title: b("Bắt đầu", "Getting Started"),
            icon: "star",
            color: "yellow",
            summary: b(
                "JarvisTerminal bọc Kiro / Claude trong một terminal, có thêm tab, chia màn hình, panel file và tự duyệt quyền.",
                "JarvisTerminal wraps Kiro / Claude in a terminal and adds tabs, split panes, a file panel and auto-approval of permission prompts.",
            ),
            sections: vec![
                Section {
                    title: b("Ý tưởng", "The idea"),
                    blocks: vec![
                        Block::Text(b(
                            "Mở Kiro hoặc Claude trong một terminal có sẵn giao diện gọn, rồi làm việc bằng bàn phím như bình thường. Mọi lệnh của Jarvis được **gõ vào ô lệnh** ngay dưới terminal.",
                            "Open Kiro or Claude in a terminal with a tidy interface and work with the keyboard as usual. Every Jarvis command is **typed into the command box** right under the terminal.",
                        )),
                        Block::Text(b(
                            "**Lưu ý:** nhận dạng giọng nói chưa có trên Linux, nên các lệnh nói “Jarvis, …” của bản macOS được thay bằng gõ lệnh. Đọc to kết quả dùng giọng hệ thống (speech-dispatcher hoặc espeak-ng) nếu đã cài.",
                            "**Note:** speech recognition is not available on Linux yet, so the “Jarvis, …” spoken commands of the macOS app are typed instead. Reading results aloud uses the system voice (speech-dispatcher or espeak-ng) if installed.",
                        )),
                    ],
                },
                Section {
                    title: b("Mở trợ lý và chạy lệnh", "Open an agent and run commands"),
                    blocks: vec![
                        Block::Steps(vec![
                            b("Gõ `open kiro` hoặc `open claude` vào ô dưới terminal rồi Enter. Hoặc bấm nút **đũa phép** ở hàng nút dưới, hoặc Ctrl+Alt+K / Ctrl+Alt+L.", "Type `open kiro` or `open claude` in the box under the terminal and press Enter. Or click the **wand** button in the bottom row, or press Ctrl+Alt+K / Ctrl+Alt+L."),
                            b("Chưa có phiên mà gõ lệnh bất kỳ (ví dụ `git status`) thì app mở một terminal thường và chạy lệnh đó.", "With no session, any other command (for example `git status`) opens a plain terminal and runs it."),
                            b("Khi trợ lý đang chạy, gõ thẳng vào khung terminal như terminal bình thường. Ô lệnh dưới terminal nhận các lệnh của Jarvis (bấm **F1** để xem danh sách).", "While an agent runs, type straight into the terminal as usual. The command box takes Jarvis commands (press **F1** for the list)."),
                        ]),
                        Block::Text(b("Chọn thư mục làm việc bằng nút **thư mục** ở hàng nút dưới (Ctrl+Shift+O).", "Choose the working folder with the **folder** button in the bottom row (Ctrl+Shift+O).")),
                    ],
                },
            ],
        },
        Topic {
            id: "terminal",
            group: 1,
            title: b("Dùng terminal", "Using the Terminal"),
            icon: "terminal",
            color: "gray",
            summary: b(
                "Gõ như terminal bình thường, kèm vài tiện ích: bấm để đưa con trỏ tới đó, kéo file để chèn đường dẫn, gõ tiếng Việt có dấu.",
                "Type like a normal terminal, plus a few extras: click to move the cursor, drag files to insert paths, accented Vietnamese input.",
            ),
            sections: vec![
                Section {
                    title: b("Gõ phím", "Typing"),
                    blocks: vec![
                        Block::Text(b(
                            "Terminal nhận focus sẵn (bấm vào khung terminal để lấy lại). Hỗ trợ chữ, Enter, Backspace, Tab, Esc, mũi tên, Home / End, Page Up / Down, Ctrl+chữ cái và bộ gõ IBus / Fcitx (Telex, VNI).",
                            "The terminal has focus by default (click it to get focus back). It supports letters, Enter, Backspace, Tab, Esc, arrows, Home / End, Page Up / Down, Ctrl+letter and IBus / Fcitx input (Telex, VNI).",
                        )),
                        Block::Keys(vec![
                            ("Ctrl+Shift+C", b("Sao chép chữ đang chọn", "Copy the selected text")),
                            ("Ctrl+Shift+V", b("Dán (dán đường dẫn nếu clipboard đang giữ file)", "Paste (pastes paths if the clipboard holds files)")),
                        ]),
                    ],
                },
                Section {
                    title: b("Chuột", "Mouse"),
                    blocks: vec![Block::Bullets(vec![
                        b("**Bấm một lần** (không kéo) vào dòng đang soạn: con trỏ chuyển tới đó.", "**Single-click** (no drag) on the line being edited: the cursor moves there."),
                        b("**Kéo chuột** để chọn chữ rồi Ctrl+Shift+C.", "**Drag** to select text, then Ctrl+Shift+C."),
                        b("**Kéo file** từ trình quản lý file hoặc từ Panel file vào terminal để chèn đường dẫn.", "**Drag files** from your file manager or the File panel into the terminal to insert their paths."),
                    ])],
                },
                Section {
                    title: b("Cỡ chữ và độ trong", "Text size and transparency"),
                    blocks: vec![
                        Block::Keys(vec![
                            ("Ctrl + / Ctrl =", b("Phóng to chữ", "Bigger text")),
                            ("Ctrl -", b("Thu nhỏ chữ", "Smaller text")),
                            ("Ctrl 0", b("Cỡ chữ mặc định", "Actual size")),
                            ("Ctrl + cuộn / pinch", b("Phóng / thu chữ bằng con lăn hoặc chụm hai ngón", "Zoom text with the wheel or a two-finger pinch")),
                        ]),
                        Block::Text(b(
                            "Thanh trượt nhỏ ở góc dưới khung terminal (cạnh ô lệnh) chỉnh độ trong suốt. Chữ xám được làm sáng lên để dễ đọc. Chữ tự co để vừa 110 cột theo bề rộng của từng ô.",
                            "The small slider at the bottom of the terminal (next to the command box) sets transparency. Grey text is brightened for legibility. Text scales to fit 110 columns of each pane's width.",
                        )),
                    ],
                },
            ],
        },
        Topic {
            id: "tabs",
            group: 1,
            title: b("Tab và chia màn hình", "Tabs and Split Panes"),
            icon: "layers",
            color: "blue",
            summary: b(
                "Mỗi tab là một phiên riêng. Kéo tab xuống khung terminal hoặc bấm chuột phải để xem nhiều terminal cùng lúc, kiểu VS Code.",
                "Each tab is its own session. Drag a tab onto the terminal or right-click it to view several terminals at once, like VS Code.",
            ),
            sections: vec![
                Section {
                    title: b("Tab", "Tabs"),
                    blocks: vec![
                        Block::Keys(vec![
                            ("Ctrl+T", b("Tab mới (ở thư mục của tab đang mở), hoặc nút + trên thanh tab", "New tab (in the current tab's folder), or the + button on the tab strip")),
                            ("Ctrl+W", b("Đóng tab. Tab đang chạy trợ lý thì hỏi xác nhận trước.", "Close tab. Asks first if an agent is running.")),
                            ("Ctrl+Tab / Ctrl+Shift+Tab", b("Tab sau / trước (hoặc ô sau / trước khi chia màn hình)", "Next / previous tab (or pane when split)")),
                            ("Ctrl+1 … Ctrl+9", b("Chọn nhanh tab theo số", "Jump to a tab by number")),
                        ]),
                        Block::Bullets(vec![
                            b("Chấm xanh = đang chạy trợ lý, chấm cam = tab nền đang hỏi hoặc vừa xong việc, xám = chưa chạy.", "Green dot = agent running, orange = a background tab is asking or just finished, grey = idle."),
                            b("Kéo tab sang trái / phải trong thanh tab để đổi thứ tự.", "Drag a tab left / right inside the strip to reorder."),
                            b("Phím gõ, ô lệnh và Tự duyệt luôn điều khiển **tab đang mở**.", "Keys, the command box and Auto Approve always control the **active tab**."),
                        ]),
                    ],
                },
                Section {
                    title: b("Chia màn hình bằng kéo thả", "Splitting by drag and drop"),
                    blocks: vec![
                        Block::Steps(vec![
                            b("Nhấn giữ một tab rồi kéo **xuống** khung terminal. Một vùng màu nhấn trong mờ cho biết chỗ sẽ thả, nhãn tên tab đi theo con trỏ.", "Press and hold a tab, then drag it **down** onto the terminal. A translucent accent area shows where it will land and a tab label follows the pointer."),
                            b("Thả gần **cạnh trái / phải / trên / dưới** của một ô để chia theo hướng đó.", "Drop near the **left / right / top / bottom edge** of a pane to split that way."),
                            b("Thả vào **giữa** ô để đổi tab đang hiện trong ô đó.", "Drop in the **middle** of a pane to swap the tab shown in it."),
                            b("Thả ra ngoài mọi ô thì tab chỉ được chọn. Không thả tab lên chính ô của nó.", "Dropping outside every pane simply selects the tab. A tab cannot be dropped onto its own pane."),
                        ]),
                        Block::Text(b("Kéo ngang trong thanh tab vẫn là đổi thứ tự tab. Kéo lệch khỏi thanh tab khoảng 28 px thì chuyển sang chế độ thả vào khung terminal; kéo lại gần thì quay về đổi thứ tự.", "Dragging sideways inside the strip still reorders tabs. Moving about 28 px away from the strip switches to dropping onto the terminal; moving back returns to reordering.")),
                    ],
                },
                Section {
                    title: b("Menu chuột phải và các ô", "Right-click menu and panes"),
                    blocks: vec![Block::Bullets(vec![
                        b("Bấm chuột phải vào một tab › **Chia sang phải** / **Chia xuống dưới** (mờ với tab đang mở). **Bỏ chia màn hình** để gộp lại.", "Right-click a tab › **Split Right** / **Split Down** (disabled for the active tab). **Unsplit** puts everything back."),
                        b("Mỗi ô (khi đang chia) có tiêu đề nhỏ: chấm trạng thái, tên tab và nút **×** để bỏ ô khỏi màn hình chia (tab vẫn còn).", "Each pane (while split) has a small header: a status dot, the tab title and an **×** button that removes the pane from the split (the tab stays)."),
                        b("**Bấm hoặc gõ vào một ô** để ô đó thành tab đang mở (viền màu nhấn dày 2 px, ô khác viền xám mảnh). Ctrl+Tab chuyển giữa các ô.", "**Click or type in a pane** to make it the active tab (2 px accent border, thin grey border on the others). Ctrl+Tab cycles through panes."),
                        b("**Kéo thanh ngăn** (có ba chấm ở giữa) để đổi kích thước ô. Rê chuột vào thì thanh sáng màu nhấn và con trỏ đổi thành mũi tên hai chiều. Ô nhỏ nhất rộng 200 px, cao 90 px.", "**Drag the divider** (three dots in the middle) to resize. It lights up in the accent colour on hover and the pointer becomes a resize arrow. The smallest pane is 200 px wide, 90 px tall."),
                        b("Đang chia mà chọn một tab chưa hiện (bấm tab, Ctrl+1…9) thì tab đó thay tab ở ô đang mở. Đóng tab đang hiện thì ô của nó biến mất; còn một ô thì thôi chia.", "While split, choosing a tab that is not visible (clicking it, Ctrl+1…9) replaces the tab in the active pane. Closing a visible tab removes its pane; with one pane left the split ends."),
                        b("Một tab chỉ hiện ở một ô vì mỗi tab là một phiên. Bố cục chia không được lưu khi thoát app.", "A tab shows in one pane only, since each tab is one session. The split layout is not saved when you quit."),
                    ])],
                },
            ],
        },
        Topic {
            id: "approve",
            group: 1,
            title: b("Tự duyệt và thư mục tin tưởng", "Auto Approve and Trusted Folders"),
            icon: "shield-check",
            color: "green",
            summary: b("Để Kiro khỏi hỏi quyền lặp đi lặp lại mà bạn không phải canh nút.", "Stop Kiro's repeated permission prompts without watching for them."),
            sections: vec![
                Section {
                    title: b("Tự duyệt", "Auto Approve"),
                    blocks: vec![
                        Block::Text(b(
                            "Bật bằng nút **Tự duyệt** (khiên) cạnh các phím ở hàng dưới khung terminal, hoặc Ctrl+Alt+A, hoặc gõ “bật tự duyệt” / “tắt tự duyệt” vào ô lệnh. Khi Kiro hiện hộp “… requires approval”, app thao tác bằng phím:",
                            "Turn it on with the **Auto Approve** (shield) button next to the keys under the terminal, or Ctrl+Alt+A, or type “bật tự duyệt” / “tắt tự duyệt” in the command box. When Kiro shows a “… requires approval” box, the app drives it with keys:",
                        )),
                        Block::Steps(vec![
                            b("↓ tới **Create allow rule to approve future similar actions**, rồi Enter.", "↓ to **Create allow rule to approve future similar actions**, then Enter."),
                            b("↓ tới **Trust entire tool (…)**, rồi Enter. Quyền này được lưu nên lần sau không hỏi lại.", "↓ to **Trust entire tool (…)**, then Enter. The rule is saved, so it won't ask again."),
                        ]),
                        Block::Bullets(vec![
                            b("Subagent chờ duyệt (“N tool approval pending”): chọn **(a) Approve all pending**.", "Subagent approval waiting (“N tool approval pending”): picks **(a) Approve all pending**."),
                            b("Chạy cả ở tab nền và ô không được chọn.", "Works in background tabs and unfocused panes too."),
                            b("Chỉ dùng khi bạn tin tưởng việc trợ lý sẽ làm: nó cho phép cả công cụ.", "Use it only when you trust what the agent will do: it allows the whole tool."),
                        ]),
                    ],
                },
                Section {
                    title: b("Thư mục tin tưởng", "Trusted folders"),
                    blocks: vec![Block::Text(b(
                        "Bản Linux chưa có mục quản lý thư mục tin tưởng riêng: nếu Kiro hoặc Claude hỏi có tin tưởng thư mục làm việc không, hãy trả lời ngay trong terminal. Tự duyệt chỉ xử lý hộp hỏi quyền chạy công cụ, không trả lời câu hỏi tin tưởng thư mục.",
                        "The Linux app has no separate trusted-folder manager yet: if Kiro or Claude asks whether to trust the working folder, answer it in the terminal. Auto Approve only handles tool-permission prompts, not the folder-trust question.",
                    ))],
                },
            ],
        },
        Topic {
            id: "agents",
            group: 1,
            title: b("Trợ lý (Kiro, Claude, tuỳ chỉnh)", "Agents (Kiro, Claude, custom)"),
            icon: "wand",
            color: "purple",
            summary: b("Chọn, mở và thêm các CLI mà app điều khiển.", "Choose, open and add the CLIs the app drives."),
            sections: vec![
                Section {
                    title: b("Mở trợ lý", "Opening an agent"),
                    blocks: vec![Block::Bullets(vec![
                        b("Gõ `open kiro` / `open claude` vào ô lệnh, hoặc Ctrl+Alt+K (Kiro) / Ctrl+Alt+L (Claude).", "Type `open kiro` / `open claude` in the command box, or press Ctrl+Alt+K (Kiro) / Ctrl+Alt+L (Claude)."),
                        b("Nút **đũa phép** ở hàng nút dưới mở danh sách trợ lý; chọn một mục để mở nó. Dấu ● cạnh tên là trợ lý đang chạy.", "The **wand** button in the bottom row opens the agent list; pick one to open it. A ● next to a name means it is running."),
                        b("Nút **thư mục** chọn thư mục làm việc (Ctrl+Shift+O).", "The **folder** button chooses the working folder (Ctrl+Shift+O)."),
                        b("**Đóng phiên:** nút ✕ Thoát cạnh ô lệnh, hoặc Ctrl+Shift+W.", "**Close session:** the ✕ Quit button next to the command box, or Ctrl+Shift+W."),
                    ])],
                },
                Section {
                    title: b("Trợ lý tuỳ chỉnh", "Custom agents"),
                    blocks: vec![Block::Text(b(
                        "Trong danh sách trợ lý, **Tạo lệnh mở mới…** thêm một CLI khác (tên và lệnh chạy); bút chì sửa, thùng rác xoá. Cài đặt › Trợ lý AI › **Trợ lý mặc định** chọn trợ lý mở khi bạn gõ “open” mà không nêu tên.",
                        "In the agent list, **New launcher…** adds another CLI (name and command); the pencil edits, the trash deletes. Settings › AI Agents › **Default Agent** picks the one opened when you type “open” without a name.",
                    ))],
                },
            ],
        },
        Topic {
            id: "files",
            group: 1,
            title: b("Panel file", "File Panel"),
            icon: "sidebar-right",
            color: "cyan",
            summary: b("Duyệt thư mục làm việc ngay bên cạnh terminal.", "Browse the working folder right beside the terminal."),
            sections: vec![Section {
                title: b("Dùng panel", "Using the panel"),
                blocks: vec![
                    Block::Text(b(
                        "Bật bằng nút **sidebar phải** ở góc trên phải hoặc Ctrl+Shift+E. Thanh trên cùng hiện tên thư mục, nút lên thư mục cha, nút làm mới, nhánh git và số thay đổi.",
                        "Toggle it with the **right sidebar** button at the top right or Ctrl+Shift+E. The top bar shows the folder name, a parent-folder button, refresh, the git branch and the change count.",
                    )),
                    Block::Bullets(vec![
                        b("**Bấm đúp** thư mục để vào, file để mở bằng ứng dụng mặc định.", "**Double-click** a folder to enter it, a file to open it with the default app."),
                        b("**Kéo** một mục vào terminal để chèn đường dẫn.", "**Drag** an item into the terminal to insert its path."),
                        b("**Chuột phải:** chèn đường dẫn vào terminal, hiện trong trình quản lý file.", "**Right-click:** insert the path into the terminal, reveal in the file manager."),
                        b("Trạng thái git của từng file hiện bằng mã (M, A, ?…).", "Each file's git state shows as a code (M, A, ?…)."),
                        b("Panel không đi lên khỏi thư mục làm việc.", "The panel never goes above the working folder."),
                    ]),
                ],
            }],
        },
        Topic {
            id: "layout",
            group: 2,
            title: b("Giao diện và cửa sổ", "Interface and Window"),
            icon: "gears",
            color: "indigo",
            summary: b("Header, footer, ẩn / hiện, toàn màn hình, kéo cửa sổ, giao diện sáng / tối.", "Header, footer, hide / show, full screen, moving the window, light / dark appearance."),
            sections: vec![
                Section {
                    title: b("Header và footer", "Header and footer"),
                    blocks: vec![Block::Bullets(vec![
                        b("**Header:** quả cầu trạng thái, dòng trạng thái và dòng “nghe được gì”, sóng âm, menu ☰, nút ẩn header / footer và nút panel file.", "**Header:** the status orb, the status line and the “heard” line, sound bars, the ☰ menu, the hide header / footer button and the file panel button."),
                        b("**Footer:** vô lăng, thư mục, âm lượng, danh sách lệnh, trợ lý, ngôn ngữ (VI / EN), Coffee, Cài đặt.", "**Footer:** steering wheel, folder, volume, command list, agents, language (VI / EN), Coffee, Settings."),
                        b("**Ẩn header và footer** để terminal rộng tối đa: nút cạnh nút panel file, mục **Ẩn / hiện header và footer** trong menu ☰, hoặc **Ctrl+Shift+H**. Trạng thái được nhớ cho lần mở sau.", "**Hide header and footer** for the most terminal space: the button next to the file-panel button, **Hide / Show Header and Footer** in the ☰ menu, or **Ctrl+Shift+H**. The state is remembered for next time."),
                        b("Khi ẩn, hai nút nhỏ nằm ở góc trên phải: bên trái **hiện lại header và footer**, bên phải là **panel file**.", "While hidden, two small buttons sit at the top right: the left one **shows the header and footer**, the right one toggles the **file panel**."),
                    ])],
                },
                Section {
                    title: b("Kéo cửa sổ và toàn màn hình", "Moving the window and full screen"),
                    blocks: vec![Block::Bullets(vec![
                        b("**Kéo** chỗ trống của header, chỗ trống bên phải các tab, hoặc dải mỏng trên cùng khi header đang ẩn để di chuyển cửa sổ.", "**Drag** an empty part of the header, the empty area right of the tabs, or the thin strip at the top while the header is hidden to move the window."),
                        b("**Bấm đúp** vào cùng những chỗ đó để bật / tắt toàn màn hình. Phím **F11** hoặc mục Toàn màn hình trong menu ☰ cũng được.", "**Double-click** the same spots to toggle full screen. **F11** or Full Screen in the ☰ menu work too."),
                        b("Khi header đang ẩn thì không có nút đóng cửa sổ: thoát bằng Ctrl+Q hoặc hiện lại header.", "While the header is hidden there is no window close button: quit with Ctrl+Q or show the header again."),
                    ])],
                },
                Section {
                    title: b("Sáng / tối và hiệu ứng", "Appearance and effects"),
                    blocks: vec![Block::Bullets(vec![
                        b("**Cài đặt › Chung › Giao diện:** theo hệ thống, tối hoặc sáng.", "**Settings › General › Appearance:** system, dark or light."),
                        b("**Hiệu ứng phím vừa nhấn:** huy hiệu phím hiện ngắn giữa ô terminal đang gõ (bật / tắt ở Cài đặt › Chung).", "**Key Press Animation:** a key badge flashes in the middle of the terminal pane you're typing in (toggle in Settings › General)."),
                        b("Nền cực quang đổi màu theo trạng thái. **Vô lăng** (Ctrl+Alt+S) khi bật có màu cam: tắt cả mic lẫn loa để tự điều khiển.", "The aurora background changes colour with the state. The **steering wheel** (Ctrl+Alt+S) turns orange when on: it switches both mic and speaker off for manual control."),
                    ])],
                },
            ],
        },
        Topic {
            id: "settings",
            group: 2,
            title: b("Cài đặt", "Settings"),
            icon: "gear",
            color: "gray",
            summary: b("Mở bằng nút ⚙ (bảng nhanh), Ctrl+, hoặc mục Cài đặt trong menu ☰ (cửa sổ đầy đủ).", "Open with the ⚙ button (quick panel), Ctrl+, or Settings in the ☰ menu (full window)."),
            sections: vec![Section {
                title: b("Các mục (cột bên trái)", "Panes (left column)"),
                blocks: vec![Block::Terms(vec![
                    (b("Chung", "General"), b("Ngôn ngữ, giao diện sáng / tối, độ đậm nền terminal, mở khi đăng nhập; hành vi (báo khi CLI hỏi hoặc xong, hiệu ứng phím); thư mục làm việc.", "Language, light / dark appearance, terminal opacity, open at login; behavior (alert when the CLI asks or finishes, key animation); working folder.")),
                    (b("Giọng đọc", "Voice"), b("Bộ đọc của hệ thống, thử giọng, tốc độ, âm lượng, tắt tiếng.", "System voice engine, test voice, rate, volume, mute.")),
                    (b("Micro", "Microphone"), b("Nhận dạng giọng nói trên Linux đang được phát triển; hiện gõ lệnh vào ô dưới terminal.", "Voice input on Linux is in progress; type commands in the box under the terminal for now.")),
                    (b("Trợ lý AI", "AI Agents"), b("Trợ lý mặc định và danh sách trợ lý (thêm, sửa).", "Default agent and the agent list (add, edit).")),
                    (b("Thành phần offline", "Offline Components"), b("Dành cho nhận dạng giọng nói offline; chưa dùng trên Linux.", "For offline voice input; not used on Linux yet.")),
                    (b("Nâng cao", "Advanced"), b("Bảng phím tắt và danh sách lệnh gõ vào ô lệnh.", "The shortcut table and the list of commands you type in the command box.")),
                    (b("Giới thiệu", "About"), b("Phiên bản, tác giả, liên hệ.", "Version, author, contact.")),
                ])],
            }],
        },
        Topic {
            id: "shortcuts",
            group: 3,
            title: b("Phím tắt", "Keyboard Shortcuts"),
            icon: "keyboard",
            color: "teal",
            summary: b("Tất cả phím tắt của app. Tránh Ctrl+chữ trơn vì CLI dùng làm mã điều khiển.", "Every app shortcut. Plain Ctrl+letter is avoided because CLIs use it as control codes."),
            sections: vec![
                Section {
                    title: b("Tab và ô", "Tabs and panes"),
                    blocks: vec![Block::Keys(vec![
                        ("Ctrl+T", b("Tab mới", "New tab")),
                        ("Ctrl+W", b("Đóng tab", "Close tab")),
                        ("Ctrl+Tab / Ctrl+Shift+Tab", b("Tab sau / trước (hoặc ô sau / trước khi chia màn hình)", "Next / previous tab (or pane when split)")),
                        ("Ctrl+1 … Ctrl+9", b("Chọn tab theo số", "Select tab by number")),
                    ])],
                },
                Section {
                    title: b("Xem", "View"),
                    blocks: vec![Block::Keys(vec![
                        ("Ctrl+Shift+H", b("Ẩn / hiện header và footer", "Hide / show header and footer")),
                        ("Ctrl+Shift+E", b("Panel file", "File panel")),
                        ("F11", b("Toàn màn hình", "Full screen")),
                        ("Ctrl + / Ctrl - / Ctrl 0", b("Phóng to, thu nhỏ, mặc định cỡ chữ", "Bigger, smaller, actual text size")),
                    ])],
                },
                Section {
                    title: b("Phiên", "Session"),
                    blocks: vec![Block::Keys(vec![
                        ("Ctrl+Alt+K / Ctrl+Alt+L", b("Mở Kiro / Claude", "Open Kiro / Claude")),
                        ("Ctrl+Shift+W", b("Đóng phiên", "Close session")),
                        ("Ctrl+Shift+O", b("Chọn thư mục làm việc", "Choose working folder")),
                        ("Ctrl+Alt+A", b("Tự duyệt", "Auto Approve")),
                        ("Ctrl+Alt+M", b("Tắt tiếng giọng đọc", "Mute voice")),
                        ("Ctrl+Alt+S", b("Vô lăng (tắt mic và loa)", "Steering wheel (mic and speaker off)")),
                    ])],
                },
                Section {
                    title: b("Terminal", "Terminal"),
                    blocks: vec![Block::Keys(vec![
                        ("Ctrl+Shift+C", b("Sao chép", "Copy")),
                        ("Ctrl+Shift+V", b("Dán", "Paste")),
                    ])],
                },
                Section {
                    title: b("Ứng dụng", "App"),
                    blocks: vec![Block::Keys(vec![
                        ("F1", b("Danh sách lệnh gõ vào ô lệnh", "Command list for the command box")),
                        ("Shift+F1 / Ctrl+Shift+/", b("Trợ giúp JarvisTerminal", "JarvisTerminal Help")),
                        ("Ctrl+,", b("Cài đặt", "Settings")),
                        ("Ctrl+Q", b("Thoát", "Quit")),
                    ])],
                },
            ],
        },
        Topic {
            id: "troubleshooting",
            group: 3,
            title: b("Xử lý sự cố", "Troubleshooting"),
            icon: "info",
            color: "red",
            summary: b("Những vấn đề hay gặp và cách xử lý.", "Common problems and fixes."),
            sections: vec![
                Section {
                    title: b("Gõ lệnh mà không có gì xảy ra", "Typing a command does nothing"),
                    blocks: vec![Block::Bullets(vec![
                        b("Lệnh gõ ở **ô dưới terminal** (nhấn Enter để gửi), không phải trong khung terminal khi chưa có phiên.", "Commands go in the **box under the terminal** (press Enter to send), not into the terminal when there is no session."),
                        b("Bấm **F1** để xem các lệnh được hiểu. Câu không phải lệnh sẽ được dán vào CLI rồi Enter.", "Press **F1** to see the commands that are understood. Anything that isn't a command is pasted into the CLI with Enter."),
                        b("Chưa có phiên thì lệnh bất kỳ mở một terminal thường; muốn trợ lý thì gõ `open kiro` hoặc `open claude`.", "With no session any command opens a plain terminal; for an agent type `open kiro` or `open claude`."),
                    ])],
                },
                Section {
                    title: b("Không nghe thấy giọng đọc", "No spoken voice"),
                    blocks: vec![Block::Bullets(vec![
                        b("Cài **speech-dispatcher** (`sudo apt install speech-dispatcher`) hoặc **espeak-ng**, rồi thử ở Cài đặt › Giọng đọc › Phát thử.", "Install **speech-dispatcher** (`sudo apt install speech-dispatcher`) or **espeak-ng**, then try Settings › Voice › Play."),
                        b("Kiểm tra tắt tiếng (Ctrl+Alt+M), nút loa và chế độ **Vô lăng** (đang bật thì loa tắt).", "Check mute (Ctrl+Alt+M), the speaker button and **Steering wheel** mode (speaker is off while it is on)."),
                    ])],
                },
                Section {
                    title: b("Tự duyệt không chạy", "Auto Approve does nothing"),
                    blocks: vec![Block::Bullets(vec![
                        b("Đảm bảo nút **Tự duyệt** đang bật (xanh) và phiên đang chạy.", "Make sure **Auto Approve** is on (green) and a session is running."),
                        b("Chỉ nhận ra hộp hỏi quyền của Kiro (“Allow once / Deny once / Create allow rule…”) và subagent “approval pending”. Hộp hỏi khác vẫn cần bạn trả lời.", "It only recognises Kiro's permission box (“Allow once / Deny once / Create allow rule…”) and subagent “approval pending”. Other prompts still need you."),
                    ])],
                },
                Section {
                    title: b("Cửa sổ và bố cục", "Window and layout"),
                    blocks: vec![Block::Bullets(vec![
                        b("Mất header và footer: bấm nút nhỏ **hiện lại** ở góc trên phải hoặc Ctrl+Shift+H.", "Header and footer gone: click the small **show** button at the top right or press Ctrl+Shift+H."),
                        b("Không kéo thả được tab vào ô: kéo **xuống** vùng terminal (quá 28 px khỏi thanh tab) rồi mới thả.", "Cannot drop a tab onto a pane: drag **down** into the terminal area (more than 28 px off the strip) before releasing."),
                        b("Gõ tiếng Việt không ra dấu: kiểm tra IBus / Fcitx đang chạy và đang bật bộ gõ.", "Vietnamese tones missing: check that IBus / Fcitx is running with an input method enabled."),
                    ])],
                },
                Section {
                    title: b("Liên hệ", "Contact"),
                    blocks: vec![Block::Text(b("Tác giả: LÊ NGỌC ANH, `anhle.ait@gmail.com`. Cài đặt › Giới thiệu có nút chép và gửi mail.", "Author: LÊ NGỌC ANH, `anhle.ait@gmail.com`. Settings › About has copy and send-mail buttons."))],
                },
            ],
        },
    ]
}

// ---------- Hiển thị ----------

/// Bỏ dấu và đưa về chữ thường để tìm kiếm không phân biệt dấu (tiếng Việt).
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| {
            let c = c.to_lowercase().next().unwrap_or(c);
            const MAP: [(&str, char); 7] = [
                ("àáảãạâầấẩẫậăằắẳẵặ", 'a'),
                ("èéẻẽẹêềếểễệ", 'e'),
                ("ìíỉĩị", 'i'),
                ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
                ("ùúủũụưừứửữự", 'u'),
                ("ỳýỷỹỵ", 'y'),
                ("đ", 'd'),
            ];
            MAP.iter().find(|(set, _)| set.contains(c)).map_or(c, |(_, base)| *base)
        })
        .collect()
}

/// Markdown nội dòng (**đậm**, *nghiêng*, `mã`) sang Pango markup.
fn md(s: &str) -> String {
    let mut out = String::new();
    let (mut bold, mut ital, mut code) = (false, false, false);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '*' if !code && it.peek() == Some(&'*') => {
                it.next();
                out.push_str(if bold { "</b>" } else { "<b>" });
                bold = !bold;
            }
            '*' if !code => {
                out.push_str(if ital { "</i>" } else { "<i>" });
                ital = !ital;
            }
            '`' => {
                out.push_str(if code { "</tt>" } else { "<tt>" });
                code = !code;
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    for (close, on) in [("</b>", bold), ("</i>", ital), ("</tt>", code)] {
        if on {
            out.push_str(close);
        }
    }
    out
}

fn para(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().use_markup(true).label(md(text)).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).hexpand(true).selectable(true).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

fn card(rows: Vec<gtk::Widget>) -> gtk::Box {
    let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["help-card"]).build();
    for (n, r) in rows.into_iter().enumerate() {
        if n > 0 {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.set_opacity(0.5);
            card.append(&sep);
        }
        card.append(&r);
    }
    card
}

fn block_widget(blk: &Block, vi: bool) -> gtk::Widget {
    match blk {
        Block::Text(t) => para(t.text(vi), &[]).upcast(),
        Block::Bullets(items) => {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 7);
            for i in items {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                row.append(&gtk::Label::builder().label("•").valign(gtk::Align::Start).css_classes(["accent"]).build());
                row.append(&para(i.text(vi), &[]));
                col.append(&row);
            }
            col.upcast()
        }
        Block::Steps(items) => {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
            for (n, i) in items.iter().enumerate() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let num = gtk::Label::builder().label((n + 1).to_string()).valign(gtk::Align::Start).halign(gtk::Align::Center).css_classes(["help-step"]).build();
                row.append(&num);
                row.append(&para(i.text(vi), &[]));
                col.append(&row);
            }
            col.upcast()
        }
        Block::Terms(items) => card(
            items
                .iter()
                .map(|(name, desc)| {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                    let n = para(&format!("**{}**", name.text(vi)), &[]);
                    n.set_hexpand(false);
                    n.set_width_request(190);
                    n.set_max_width_chars(24);
                    n.set_valign(gtk::Align::Start);
                    row.append(&n);
                    row.append(&para(desc.text(vi), &["dim-label"]));
                    row.upcast()
                })
                .collect(),
        )
        .upcast(),
        Block::Keys(items) => card(
            items
                .iter()
                .map(|(k, desc)| {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                    let key = gtk::Label::builder().label(*k).xalign(0.0).wrap(true).css_classes(["help-key"]).valign(gtk::Align::Start).halign(gtk::Align::Start).selectable(true).build();
                    let holder = gtk::Box::builder().width_request(190).valign(gtk::Align::Start).build();
                    holder.append(&key);
                    row.append(&holder);
                    row.append(&para(desc.text(vi), &["dim-label"]));
                    row.upcast()
                })
                .collect(),
        )
        .upcast(),
    }
}

struct Win {
    ui: Weak<Ui>,
    window: adw::Window,
    split: adw::NavigationSplitView,
    content: adw::NavigationPage,
    sidebar: gtk::ListBox,
    search: gtk::SearchEntry,
    topic: RefCell<String>,
    /// Chủ đề đang hiện ở thanh bên (chỉ số trong `topics()`).
    shown: RefCell<Vec<usize>>,
    lang: RefCell<String>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Win>>> = const { RefCell::new(None) };
}

/// Mở cửa sổ Trợ giúp, ở chủ đề `topic` nếu có.
pub fn show(ui: &Rc<Ui>, topic: Option<&str>) {
    if let Some(w) = OPEN.with(|o| o.borrow().clone()) {
        if let Some(t) = topic {
            w.search.set_text("");
            *w.topic.borrow_mut() = t.to_string();
            w.build_sidebar();
        }
        w.window.present();
        return;
    }
    let window = adw::Window::builder().title(ui.tr("Trợ giúp JarvisTerminal", "JarvisTerminal Help")).default_width(920).default_height(660).transient_for(&ui.window).build();
    window.set_size_request(640, 440);

    let search = gtk::SearchEntry::builder().margin_start(12).margin_end(12).margin_bottom(6).build();
    let sidebar = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::Single).build();
    let side_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side_box.append(&search);
    side_box.append(&gtk::ScrolledWindow::builder().child(&sidebar).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());
    let side_tv = adw::ToolbarView::new();
    side_tv.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());
    side_tv.set_content(Some(&side_box));
    let side_page = adw::NavigationPage::builder().title(ui.tr("Trợ giúp", "Help")).child(&side_tv).build();
    let content = adw::NavigationPage::builder().title("").build();
    let split = adw::NavigationSplitView::builder().sidebar(&side_page).content(&content).min_sidebar_width(210.0).max_sidebar_width(300.0).build();
    split.set_sidebar_width_fraction(0.28);
    window.set_content(Some(&split));

    let w = Rc::new(Win {
        ui: Rc::downgrade(ui),
        window: window.clone(),
        split,
        content,
        sidebar,
        search,
        topic: RefCell::new(topic.unwrap_or("start").to_string()),
        shown: RefCell::new(vec![]),
        lang: RefCell::new(String::new()),
    });
    w.build_sidebar();

    let wk = Rc::downgrade(&w);
    w.sidebar.connect_row_selected(move |_, r| {
        let (Some(w), Some(r)) = (wk.upgrade(), r) else { return };
        let Some(i) = w.shown.borrow().get(r.index() as usize).copied() else { return };
        let id = topics()[i].id.to_string();
        if *w.topic.borrow() != id || w.content.child().is_none() {
            *w.topic.borrow_mut() = id;
            w.render();
        }
        w.split.set_show_content(true);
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
    let keys = gtk::EventControllerKey::new();
    let win2 = window.clone();
    keys.connect_key_pressed(move |_, k, _, st| {
        if k == gtk::gdk::Key::Escape || (st.contains(gtk::gdk::ModifierType::CONTROL_MASK) && matches!(k, gtk::gdk::Key::w | gtk::gdk::Key::W)) {
            win2.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);

    OPEN.with(|o| *o.borrow_mut() = Some(w.clone()));
    window.present();
}

/// Gọi khi ngôn ngữ đổi (nút VI / EN): dựng lại cho đúng.
pub fn refresh_if_open() {
    if let Some(w) = OPEN.with(|o| o.borrow().clone()) {
        let lang = w.ui.upgrade().map(|ui| ui.tr("vi", "en")).unwrap_or_default();
        if *w.lang.borrow() != lang {
            w.build_sidebar();
        }
    }
}

impl Win {
    fn vi(&self) -> bool {
        self.ui.upgrade().is_none_or(|ui| ui.tr("vi", "en") == "vi")
    }

    fn build_sidebar(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let vi = self.vi();
        *self.lang.borrow_mut() = ui.tr("vi", "en");
        self.window.set_title(Some(&ui.tr("Trợ giúp JarvisTerminal", "JarvisTerminal Help")));
        self.search.set_placeholder_text(Some(&ui.tr("Tìm trong Trợ giúp", "Search Help")));
        while let Some(c) = self.sidebar.first_child() {
            self.sidebar.remove(&c);
        }
        let all = topics();
        let q = fold(self.search.text().trim());
        let shown: Vec<usize> = (0..all.len()).filter(|i| q.is_empty() || fold(&all[*i].search_text()).contains(&q)).collect();
        let current = self.topic.borrow().clone();
        let mut selected = None;
        for i in &shown {
            let t = &all[*i];
            let row = gtk::Box::builder().spacing(10).margin_top(2).margin_bottom(2).build();
            row.append(&tile(t.icon, t.color, 22));
            row.append(&gtk::Label::builder().label(t.title.text(vi)).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build());
            let r = gtk::ListBoxRow::builder().child(&row).build();
            self.sidebar.append(&r);
            if t.id == current {
                selected = Some(r);
            }
        }
        let groups: Vec<usize> = shown.iter().map(|i| all[*i].group).collect();
        self.sidebar.set_header_func(move |row, _| {
            let i = row.index() as usize;
            let g = groups.get(i).copied();
            let prev = if i == 0 { None } else { groups.get(i - 1).copied() };
            if let (Some(g), true) = (g, g != prev) {
                let l = gtk::Label::builder().label(GROUPS[g].text(vi)).xalign(0.0).css_classes(["caption-heading", "dim-label"]).margin_start(12).margin_top(if i == 0 { 4 } else { 14 }).margin_bottom(4).build();
                row.set_header(Some(&l));
            } else {
                row.set_header(None::<&gtk::Widget>);
            }
        });
        *self.shown.borrow_mut() = shown;
        match selected.or_else(|| self.sidebar.row_at_index(0)) {
            Some(r) => {
                let idx = r.index() as usize;
                if let Some(t) = self.shown.borrow().get(idx) {
                    *self.topic.borrow_mut() = all[*t].id.to_string();
                }
                self.sidebar.select_row(Some(&r));
                self.render();
            }
            None => {
                self.content.set_title("");
                self.content.set_child(Some(&adw::StatusPage::builder().icon_name("system-search-symbolic").title(ui.tr("Không có kết quả", "No Results")).description(ui.tr("Thử từ khoá khác.", "Try another keyword.")).build()));
            }
        }
    }

    fn render(&self) {
        let vi = self.vi();
        let all = topics();
        let id = self.topic.borrow().clone();
        let Some(t) = all.iter().find(|t| t.id == id) else { return };

        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(22).margin_top(28).margin_bottom(28).margin_start(28).margin_end(28).build();
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        head.append(&tile(t.icon, t.color, 52));
        let titles = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(3).valign(gtk::Align::Center).hexpand(true).build();
        titles.append(&gtk::Label::builder().label(t.title.text(vi)).xalign(0.0).wrap(true).css_classes(["title-1"]).build());
        titles.append(&para(t.summary.text(vi), &["dim-label"]));
        head.append(&titles);
        col.append(&head);
        for sec in &t.sections {
            let s = gtk::Box::new(gtk::Orientation::Vertical, 10);
            s.append(&gtk::Label::builder().label(sec.title.text(vi)).xalign(0.0).wrap(true).css_classes(["title-3"]).build());
            for blk in &sec.blocks {
                s.append(&block_widget(blk, vi));
            }
            col.append(&s);
        }
        let clamp = adw::Clamp::builder().maximum_size(720).tightening_threshold(560).child(&col).build();
        let scroll = gtk::ScrolledWindow::builder().child(&clamp).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());
        tv.set_content(Some(&scroll));
        self.content.set_title(t.title.text(vi));
        self.content.set_child(Some(&tv));
    }
}
