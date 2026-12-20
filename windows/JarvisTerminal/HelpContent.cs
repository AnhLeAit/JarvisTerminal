namespace JarvisTerminal;

/// <summary>
/// Nội dung Trợ giúp (F1, Trợ giúp › JarvisTerminal Help), theo chủ đề, hai thứ tiếng: cùng cấu trúc với HelpContent.swift của bản macOS
/// nhưng chỉ nói về tính năng và phím tắt có thật trên Windows (không có nhận dạng giọng nói, phím ⌘, menu bar).
/// Nhãn và phím tắt ở đây phải khớp với app (MainWindow.Tabs.cs AppShortcut, MainWindow.xaml): đổi cùng lúc.
/// Đoạn chữ hỗ trợ **đậm**, *nghiêng* và `mã`.
/// </summary>
internal static class HelpContent
{
    internal sealed record Bi(string Vi, string En)
    {
        public string Text(bool vi) => vi ? Vi : En;
    }

    internal abstract record Block;
    internal sealed record TextBlockItem(Bi T) : Block;
    internal sealed record Bullets(Bi[] Items) : Block;
    internal sealed record Steps(Bi[] Items) : Block;
    internal sealed record Terms((Bi Name, Bi What)[] Items) : Block;
    internal sealed record Keys((string Key, Bi What)[] Items) : Block;

    internal sealed record Section(Bi Title, Block[] Blocks);

    internal sealed record Topic(string Id, Bi Group, Bi Title, string Icon, Bi Summary, Section[] Sections)
    {
        /// <summary>Mọi chữ của chủ đề (cả hai thứ tiếng) để tìm kiếm.</summary>
        public string SearchText
        {
            get
            {
                var s = new List<string> { Title.Vi, Title.En, Summary.Vi, Summary.En };
                foreach (var sec in Sections)
                {
                    s.Add(sec.Title.Vi);
                    s.Add(sec.Title.En);
                    foreach (var b in sec.Blocks)
                    {
                        switch (b)
                        {
                            case TextBlockItem t: s.Add(t.T.Vi); s.Add(t.T.En); break;
                            case Bullets l: foreach (var i in l.Items) { s.Add(i.Vi); s.Add(i.En); } break;
                            case Steps l: foreach (var i in l.Items) { s.Add(i.Vi); s.Add(i.En); } break;
                            case Terms l: foreach (var (n, w) in l.Items) { s.Add(n.Vi); s.Add(n.En); s.Add(w.Vi); s.Add(w.En); } break;
                            case Keys l: foreach (var (k, w) in l.Items) { s.Add(k); s.Add(w.Vi); s.Add(w.En); } break;
                        }
                    }
                }
                return string.Join("\n", s);
            }
        }
    }

    static Bi B(string vi, string en) => new(vi, en);

    static readonly Bi[] Groups = [B("Bắt đầu", "Get Started"), B("Terminal", "Terminal"), B("Giao diện", "Interface"), B("Tham khảo", "Reference")];

    public static IReadOnlyList<Bi> GroupList => Groups;

    public static readonly IReadOnlyList<Topic> All = [Start, Terminal, Tabs, Approve, Agents, Files, Layout, Settings, Shortcuts, Troubleshooting];

    public static Topic? Find(string id) => All.FirstOrDefault(t => t.Id == id);

    // ---------- Bắt đầu ----------
    static Topic Start => new(
        "start", Groups[0], B("Bắt đầu", "Getting Started"), "star",
        B("JarvisTerminal bọc Kiro / Claude trong một terminal và cho bạn ra lệnh bằng cách gõ vào ô dưới terminal.",
          "JarvisTerminal wraps Kiro / Claude in a terminal and lets you give commands by typing in the box under the terminal."),
        [
            new(B("Ý tưởng", "The idea"),
            [
                new TextBlockItem(B("Bạn gõ việc cần làm vào ô lệnh (tiếng Việt hoặc Anh). Jarvis chuyển lời bạn cho Kiro hoặc Claude, chờ trợ lý làm xong, và có thể đọc câu hỏi hoặc kết quả cho bạn nghe qua giọng đọc của Windows.",
                                    "You type what you need in the command box (Vietnamese or English). Jarvis passes your words to Kiro or Claude, waits for the agent to finish, and can read questions or results aloud with the Windows voice.")),
                new TextBlockItem(B("**Lưu ý:** nhận dạng giọng nói chưa có trên Windows. Mọi lệnh được gõ vào ô lệnh; giọng đọc kết quả vẫn dùng được.",
                                    "**Note:** voice recognition is not available on Windows yet. Every command is typed in the command box; reading results aloud still works.")),
            ]),
            new(B("Mở trợ lý và ra lệnh", "Open an agent and give commands"),
            [
                new Steps([
                    B("Gõ `open kiro` (hoặc `open claude`) vào ô dưới terminal rồi Enter. Hoặc bấm nút **đũa phép** ở hàng nút dưới, hoặc Ctrl+Alt+K / Ctrl+Alt+L.",
                      "Type `open kiro` (or `open claude`) in the box under the terminal, then Enter. Or click the **wand** button in the bottom row, or press Ctrl+Alt+K / Ctrl+Alt+L."),
                    B("Chưa có phiên thì gõ lệnh bất kỳ, ví dụ `git status`, sẽ mở một terminal thường (tab thường) và chạy lệnh đó.",
                      "With no session, any other command such as `git status` opens a plain terminal tab and runs it."),
                    B("Khi trợ lý đã chạy, gõ việc cần làm rồi Enter, hoặc bấm vào terminal và gõ trực tiếp như terminal bình thường.",
                      "Once an agent is running, type what you want and press Enter, or click the terminal and type directly like a normal terminal."),
                    B("Jarvis chờ trợ lý xong rồi có thể đọc lại vài dòng cuối. Bấm nút **Lệnh** ở hàng nút dưới để xem các lệnh gõ được.",
                      "Jarvis waits for the agent to finish and can read the last lines back. Click the **Commands** button in the bottom row to see what you can type."),
                ]),
            ]),
            new(B("Thư mục làm việc", "Working folder"),
            [
                new TextBlockItem(B("Bấm nút **thư mục** ở hàng nút dưới (hoặc Ctrl+Shift+O) để chọn thư mục mà trợ lý làm việc trong đó. Mỗi tab có thư mục riêng; tab mới mở ở thư mục của tab đang mở.",
                                    "Click the **folder** button in the bottom row (or press Ctrl+Shift+O) to choose the folder the agent works in. Each tab has its own folder; a new tab opens in the current tab's folder.")),
            ]),
        ]);

    // ---------- Terminal ----------
    static Topic Terminal => new(
        "terminal", Groups[1], B("Dùng terminal", "Using the Terminal"), "terminal",
        B("Gõ như terminal bình thường, kèm vài tiện ích: bấm để di con trỏ, kéo file để chèn đường dẫn, gõ tiếng Việt có dấu.",
          "Type like a normal terminal, plus a few extras: click to move the cursor, drag files to insert paths, accented Vietnamese input."),
        [
            new(B("Gõ phím", "Typing"),
            [
                new TextBlockItem(B("Terminal nhận focus sẵn (bấm vào vùng terminal để lấy lại). Hỗ trợ chữ, Enter, Backspace, Delete, Tab, Esc, mũi tên, Home / End, Page Up / Down và Ctrl+chữ cái. Bộ gõ Telex / VNI của Windows và Unikey hoạt động bình thường. Chưa có phiên thì chữ gõ trong terminal chuyển sang ô lệnh.",
                                    "The terminal has focus by default (click it to get focus back). Supports letters, Enter, Backspace, Delete, Tab, Esc, arrows, Home / End, Page Up / Down and Ctrl+letter. Windows Telex / VNI input and Unikey work. With no session, text typed in the terminal moves to the command box.")),
            ]),
            new(B("Chuột và clipboard", "Mouse and clipboard"),
            [
                new Bullets([
                    B("**Bấm một lần** (không kéo) vào dòng đang soạn: con trỏ chuyển đến đó.", "**Single-click** (no drag) on the line being edited: the cursor moves there."),
                    B("**Kéo chuột** để chọn chữ. **Ctrl+C** sao chép khi đang chọn chữ (không chọn thì gửi ^C vào CLI); **Ctrl+Shift+C** luôn sao chép. **Ctrl+V** dán.", "**Drag** to select text. **Ctrl+C** copies when text is selected (otherwise it sends ^C to the CLI); **Ctrl+Shift+C** always copies. **Ctrl+V** pastes."),
                    B("**Chuột phải** vào terminal: Sao chép / Dán.", "**Right-click** the terminal: Copy / Paste."),
                    B("**Kéo file** từ Explorer hoặc từ Panel file vào terminal để chèn đường dẫn. Copy file trong Explorer rồi **Ctrl+V** cũng dán đường dẫn.", "**Drag files** from Explorer or the File panel into the terminal to insert their paths. Copying files in Explorer and pressing **Ctrl+V** pastes the paths too."),
                    B("**Con lăn** cuộn lên xem lại nội dung cũ.", "The **mouse wheel** scrolls back through older output."),
                ]),
            ]),
            new(B("Cỡ chữ và độ trong", "Text size and transparency"),
            [
                new Keys([
                    ("Ctrl + / Ctrl =", B("Phóng to chữ", "Bigger text")),
                    ("Ctrl -", B("Thu nhỏ chữ", "Smaller text")),
                    ("Ctrl 0", B("Cỡ chữ mặc định", "Actual size")),
                    ("Ctrl + cuộn / scroll", B("Phóng thu chữ (cũng là cử chỉ chụm hai ngón trên touchpad)", "Zoom the text (also the two-finger pinch on a touchpad)")),
                ]),
                new TextBlockItem(B("Thanh trượt nhỏ ở góc dưới phải khung terminal chỉnh độ trong suốt của terminal. Chữ xám được làm sáng lên để dễ đọc.",
                                    "The small slider at the bottom right of the terminal sets its transparency. Grey text is brightened for legibility.")),
            ]),
            new(B("Ô lệnh", "The command box"),
            [
                new TextBlockItem(B("Ô dưới terminal nhận lệnh cho Jarvis (dừng, làm đi, trạng thái, gõ …, xuống 2 lần…). Câu không phải lệnh sẽ được dán vào CLI rồi Enter. Bấm nút **Lệnh** ở hàng nút dưới để xem danh sách; bấm một lệnh để điền vào ô.",
                                    "The box under the terminal takes commands for Jarvis (stop, do it, status, type …, down 2 times…). Anything that is not a command is pasted into the CLI followed by Enter. Click the **Commands** button in the bottom row for the list; click a command to fill the box.")),
            ]),
        ]);

    // ---------- Tab và chia màn hình ----------
    static Topic Tabs => new(
        "tabs", Groups[1], B("Tab và chia màn hình", "Tabs and Split Panes"), "layers",
        B("Mỗi tab là một phiên riêng. Kéo tab xuống khung terminal để xem nhiều terminal cùng lúc, kiểu VS Code.",
          "Each tab is its own session. Drag a tab onto the terminal to view several terminals at once, like VS Code."),
        [
            new(B("Tab", "Tabs"),
            [
                new Keys([
                    ("Ctrl+T", B("Tab mới (ở thư mục của tab đang mở). Nút + trên thanh tab cũng vậy.", "New tab (in the current tab's folder). The + button on the tab strip does the same.")),
                    ("Ctrl+W", B("Đóng tab. Tab đang chạy trợ lý thì hỏi xác nhận trước.", "Close tab. Asks first if an agent is running.")),
                    ("Ctrl+Tab / Ctrl+Shift+Tab", B("Tab sau / trước (hoặc ô sau / trước khi chia màn hình)", "Next / previous tab (or pane when split)")),
                    ("Ctrl+1 … Ctrl+9", B("Chọn nhanh tab theo số", "Jump to a tab by number")),
                ]),
                new Bullets([
                    B("Chấm xanh = đang chạy trợ lý, chấm cam = tab nền đang hỏi hoặc vừa xong, xám = chưa chạy.", "Green dot = agent running, orange = a background tab is asking or just finished, grey = idle."),
                    B("Kéo tab sang trái / phải trên thanh tab để đổi thứ tự.", "Drag a tab left / right along the tab strip to reorder."),
                    B("Tự duyệt và phím gõ luôn điều khiển **tab đang mở**.", "Auto Approve and typed keys always control the **active tab**."),
                ]),
            ]),
            new(B("Chia màn hình", "Splitting the screen"),
            [
                new Steps([
                    B("Kéo một tab **xuống** khung terminal. Vùng màu nhấn trong suốt cho biết chỗ sẽ thả, nhãn tên tab đi theo con trỏ.", "Drag a tab **down** onto the terminal. A translucent accent area shows where it will land and a tab label follows the pointer."),
                    B("Thả gần **cạnh trái / phải / trên / dưới** của một ô để chia theo hướng đó.", "Drop near the **left / right / top / bottom edge** of a pane to split that way."),
                    B("Thả vào **giữa** ô để thay tab trong ô đó.", "Drop in the **middle** of a pane to swap the tab in it."),
                    B("Thả ra ngoài mọi ô thì tab chỉ được chọn. Không thả được tab lên chính ô của nó.", "Dropping outside every pane just selects the tab. A tab cannot be dropped onto its own pane."),
                ]),
                new Bullets([
                    B("Cách khác: bấm chuột phải vào tab › **Chia sang phải** / **Chia xuống dưới** (không dùng được cho tab đang mở). **Bỏ chia màn hình** để gộp lại.", "Alternative: right-click a tab › **Split Right** / **Split Down** (disabled for the active tab). **Unsplit** puts everything back."),
                    B("**Bấm hoặc gõ vào một ô** để ô đó thành tab đang mở (viền màu nhấn dày 2 px). Ctrl+Tab chuyển giữa các ô.", "**Click or type in a pane** to make it the active tab (thicker 2 px accent border). Ctrl+Tab cycles through panes."),
                    B("**Kéo thanh ngăn** (có ba chấm ở giữa) để đổi kích thước ô. Rê chuột vào thì thanh sáng lên và con trỏ đổi thành mũi tên hai chiều. Mỗi ô rộng ít nhất khoảng 200 px, cao khoảng 90 px.", "**Drag the divider** (with three dots) to resize. It lights up on hover and the pointer becomes a resize arrow. Each pane stays at least about 200 px wide and 90 px tall."),
                    B("Nút **×** trên tiêu đề ô (chỉ hiện khi chia) bỏ ô khỏi màn hình chia, tab vẫn còn trong thanh tab.", "The **×** on a pane header (shown only while split) removes it from the split; the tab stays in the tab bar."),
                    B("Đang chia mà bấm một tab chưa hiện (hoặc Ctrl+1…9) thì tab đó thay tab ở ô đang mở. Đóng tab đang hiện thì ô của nó biến mất; còn một ô thì thôi chia.", "While split, choosing a tab that is not visible (or Ctrl+1…9) replaces the tab in the active pane. Closing a visible tab removes its pane; with one pane left the split ends."),
                    B("Một tab chỉ hiện ở một ô, vì mỗi tab là một phiên. Bố cục chia không được lưu khi thoát app.", "A tab shows in one pane only, since each tab is one session. The split layout is not saved when you quit."),
                ]),
            ]),
        ]);

    // ---------- Tự duyệt ----------
    static Topic Approve => new(
        "approve", Groups[1], B("Tự duyệt và quyền công cụ", "Auto Approve and Trusted Tools"), "shield-check",
        B("Để Kiro khỏi hỏi quyền lặp đi lặp lại mà bạn không phải canh nút.", "Stop Kiro's repeated permission prompts without watching for them."),
        [
            new(B("Tự duyệt", "Auto Approve"),
            [
                new TextBlockItem(B("Bật bằng nút **Tự duyệt** ở góc dưới phải khung terminal (hiện khi có phiên đang chạy), hoặc Ctrl+Alt+A. Khi Kiro hiện hộp “… requires approval”, Jarvis tự thao tác bằng phím:",
                                    "Turn it on with the **Auto Approve** button at the bottom right of the terminal (shown while a session runs), or Ctrl+Alt+A. When Kiro shows a “… requires approval” box, Jarvis drives it with keys:")),
                new Steps([
                    B("↓ tới **Create allow rule to approve future similar actions**, rồi Enter.", "↓ to **Create allow rule to approve future similar actions**, then Enter."),
                    B("↓ tới **Trust entire tool (…)**, rồi Enter. Quyền này được Kiro lưu nên lần sau không hỏi lại.", "↓ to **Trust entire tool (…)**, then Enter. Kiro saves the rule, so it won't ask again."),
                ]),
                new Bullets([
                    B("Subagent chờ duyệt (“N tool approval pending”): chọn **(a) Approve all pending**.", "Subagent approval waiting (“N tool approval pending”): picks **(a) Approve all pending**."),
                    B("Chạy cả ở tab nền và ô không được chọn.", "Works in background tabs and unfocused panes too."),
                    B("Chỉ dùng khi bạn tin tưởng việc trợ lý sẽ làm: nó cho phép cả công cụ.", "Use it only when you trust what the agent will do: it allows the whole tool."),
                ]),
            ]),
            new(B("Quyền đã lưu", "Saved permissions"),
            [
                new TextBlockItem(B("Quy tắc “Trust entire tool” do chính Kiro lưu và quản lý (xem lệnh `/tools` trong Kiro). Bản Windows của JarvisTerminal chưa có danh sách thư mục tin tưởng riêng.",
                                    "The “Trust entire tool” rule is stored and managed by Kiro itself (see the `/tools` command in Kiro). The Windows app does not have its own trusted-folders list yet.")),
            ]),
        ]);

    // ---------- Trợ lý ----------
    static Topic Agents => new(
        "agents", Groups[1], B("Trợ lý (Kiro, Claude, tuỳ chỉnh)", "Agents (Kiro, Claude, custom)"), "wand",
        B("Chọn, mở và thêm các CLI mà Jarvis điều khiển.", "Choose, open and add the CLIs Jarvis drives."),
        [
            new(B("Mở trợ lý", "Opening an agent"),
            [
                new Bullets([
                    B("Gõ `open kiro` / `open claude` vào ô lệnh, hoặc Ctrl+Alt+K mở Kiro, Ctrl+Alt+L mở Claude.", "Type `open kiro` / `open claude` in the command box, or press Ctrl+Alt+K for Kiro, Ctrl+Alt+L for Claude."),
                    B("Nút **đũa phép** ở hàng nút dưới mở danh sách trợ lý; chọn “Mở …” để chạy nó. Dấu ● cho biết trợ lý đang chạy.", "The **wand** button in the bottom row opens the agent list; pick “Open …” to run it. A ● marks a running agent."),
                    B("Nút **thư mục** chọn thư mục làm việc (Ctrl+Shift+O).", "The **folder** button chooses the working folder (Ctrl+Shift+O)."),
                    B("**Đóng phiên:** Ctrl+Shift+W, nút **✕ Thoát** cạnh terminal, hoặc “Đóng phiên” trong danh sách trợ lý. Tab vẫn còn, chỉ phiên bị dừng.", "**Close session:** Ctrl+Shift+W, the **✕ Quit** button next to the terminal, or “Close session” in the agent list. The tab stays; only the session stops."),
                ]),
            ]),
            new(B("Trợ lý tuỳ chỉnh", "Custom agents"),
            [
                new TextBlockItem(B("Trong danh sách trợ lý, **Tạo lệnh mở mới…** thêm một CLI khác (tên, câu gọi gợi ý và lệnh chạy). Trợ lý tự thêm có menu Mở / Sửa / Xoá. Cài đặt › Trợ lý AI › **Trợ lý mặc định** chọn trợ lý mở khi cần mà chưa có phiên. Danh sách trợ lý trong Cài đặt cũng cho sửa.",
                                    "In the agent list, **New launcher…** adds another CLI (name, a phrase hint and the command to run). Agents you add have an Open / Edit / Delete menu. Settings › AI Agents › **Default agent** picks the one opened when none is running. The agent list in Settings lets you edit too.")),
            ]),
        ]);

    // ---------- Panel file ----------
    static Topic Files => new(
        "files", Groups[1], B("Panel file", "File Panel"), "sidebar-right",
        B("Duyệt thư mục làm việc ngay bên cạnh terminal.", "Browse the working folder right beside the terminal."),
        [
            new(B("Dùng panel", "Using the panel"),
            [
                new TextBlockItem(B("Bật bằng nút **sidebar phải** ở góc trên phải header hoặc Ctrl+Shift+E. Thanh trên cùng hiện tên thư mục, nút lên thư mục cha, nút làm mới, nhánh git và số thay đổi.",
                                    "Toggle it with the **right sidebar** button at the top right of the header or Ctrl+Shift+E. The top bar shows the folder name, a parent-folder button, refresh, the git branch and the change count.")),
                new Bullets([
                    B("**Bấm đúp** thư mục để vào, file để mở bằng app mặc định của Windows.", "**Double-click** a folder to enter it, a file to open it with its default Windows app."),
                    B("**Kéo** một mục vào terminal để chèn đường dẫn.", "**Drag** an item into the terminal to insert its path."),
                    B("**Chuột phải:** chèn đường dẫn vào terminal, mở trong Explorer.", "**Right-click:** insert path into terminal, show in Explorer."),
                    B("Trạng thái git của từng file hiện bằng mã (M, A, D, ?…). Chân panel tóm tắt thư mục đang xem.", "Each file's git state shows as a code (M, A, D, ?…). The footer summarises the folder you are viewing."),
                    B("Khi header và footer đang ẩn, nút panel file nằm ở góc trên phải cửa sổ.", "While the header and footer are hidden, the file-panel button sits at the top right of the window."),
                ]),
            ]),
        ]);

    // ---------- Giao diện ----------
    static Topic Layout => new(
        "layout", Groups[2], B("Giao diện và cửa sổ", "Interface and Window"), "contrast",
        B("Header, footer, ẩn / hiện, kéo cửa sổ, toàn màn hình, giao diện sáng / tối.", "Header, footer, hide / show, moving the window, full screen, light / dark appearance."),
        [
            new(B("Header và footer", "Header and footer"),
            [
                new Bullets([
                    B("**Header:** quả cầu, trạng thái, dòng “nghe được gì”, sóng âm, nút ẩn header + footer và nút panel file.", "**Header:** orb, status, what-was-heard line, sound bars, the hide-header-and-footer button and the file-panel button."),
                    B("**Footer:** vô lăng, thư mục, âm lượng, lệnh, trợ lý, ngôn ngữ (VI / EN), Coffee, Cài đặt.", "**Footer:** steering wheel, folder, volume, commands, agents, language (VI / EN), Coffee, Settings."),
                    B("**Ẩn header và footer** để terminal rộng tối đa: nút nằm cạnh nút panel file, hoặc Ctrl+Shift+H. Khi ẩn, hai nút nhỏ ở góc trên phải (hiện lại và panel file) vẫn còn, ngay bên trái các nút thu nhỏ / phóng to / đóng. Trạng thái được nhớ cho lần mở sau.", "**Hide header and footer** for the most terminal space: the button next to the file-panel button, or Ctrl+Shift+H. While hidden, two small buttons stay at the top right (show again, file panel), just left of the minimize / maximize / close buttons. The state is remembered for next launch."),
                    B("Vô lăng bật có màu cam (cam đậm hơn ở giao diện sáng) và ẩn nút âm lượng.", "The steering wheel turns orange when on (a more vivid orange in light appearance) and hides the volume button."),
                ]),
            ]),
            new(B("Kéo cửa sổ và toàn màn hình", "Moving the window and full screen"),
            [
                new Bullets([
                    B("**Kéo** chỗ trống của header, chỗ trống bên phải các tab (cũng là dải trên cùng khi header ẩn) để dời cửa sổ. Nút và tab vẫn bấm được bình thường.", "**Drag** an empty spot of the header, or the empty area right of the tabs (also the top strip when the header is hidden), to move the window. Buttons and tabs stay clickable."),
                    B("**Bấm đúp** vào các chỗ trống đó để bật / tắt toàn màn hình.", "**Double-click** those empty spots to toggle full screen."),
                    B("Phím **F11** bật / tắt toàn màn hình.", "**F11** toggles full screen."),
                ]),
            ]),
            new(B("Giao diện sáng / tối và hiệu ứng", "Appearance and effects"),
            [
                new Bullets([
                    B("**Cài đặt › Chung › Giao diện:** Theo hệ thống, Tối, Sáng.", "**Settings › General › Appearance:** System, Dark, Light."),
                    B("**Hiệu ứng phím vừa nhấn:** huy hiệu phím hiện ngắn giữa ô terminal đang gõ khi Jarvis hoặc bạn nhấn phím (bật / tắt ở Cài đặt › Chung › Hành vi).", "**Key Press Animation:** a key badge flashes in the middle of the terminal pane you're typing in when Jarvis or you press a key (toggle in Settings › General › Behavior)."),
                    B("Nền cực quang đổi màu theo trạng thái của Jarvis.", "The aurora background changes colour with Jarvis's state."),
                ]),
            ]),
        ]);

    // ---------- Cài đặt ----------
    static Topic Settings => new(
        "settings", Groups[2], B("Cài đặt", "Settings"), "gear",
        B("Mở bằng nút ⚙ (bảng nhanh) hoặc Ctrl+, (cửa sổ đầy đủ, có ô tìm kiếm).", "Open with the ⚙ button (quick panel) or Ctrl+, (the full window with a search field)."),
        [
            new(B("Các mục (cột bên trái)", "Panes (left column)"),
            [
                new Terms([
                    (B("Chung", "General"), B("Ngôn ngữ, giao diện, độ đậm nền terminal, mở khi đăng nhập; hành vi (báo khi CLI hỏi hoặc xong, hiệu ứng phím); thư mục làm việc.",
                                              "Language, appearance, terminal opacity, open at login; behavior (alert when the CLI asks or finishes, key animation); working folder.")),
                    (B("Giọng đọc", "Voice"), B("Giọng của Windows dùng để đọc, tốc độ, âm lượng, tắt tiếng, thử giọng. Tiếng Việt cần cài gói giọng nói tiếng Việt trong Cài đặt Windows.",
                                                "The Windows voice used for reading aloud, rate, volume, mute, test voice. Vietnamese needs the Vietnamese speech pack from Windows Settings.")),
                    (B("Micro", "Microphone"), B("Cài đặt micro. Nhận dạng giọng nói chưa có trên Windows.", "Microphone settings. Voice recognition is not available on Windows yet.")),
                    (B("Trợ lý AI", "AI Agents"), B("Trợ lý mặc định và danh sách trợ lý (thêm, sửa).", "Default agent and the agent list (add, edit).")),
                    (B("Thành phần offline", "Offline Components"), B("Chưa dùng trên Windows; sẽ có khi thêm nhận dạng giọng nói offline.", "Not used on Windows yet; they arrive with offline voice input.")),
                    (B("Nâng cao", "Advanced"), B("Danh sách phím tắt và danh sách lệnh gõ được.", "The keyboard shortcut list and the list of commands you can type.")),
                    (B("Giới thiệu", "About"), B("Phiên bản, tác giả, liên hệ.", "Version, author, contact.")),
                ]),
            ]),
            new(B("Bảng nhanh ⚙", "The ⚙ quick panel"),
            [
                new TextBlockItem(B("Bảng nhỏ có mũi tên chỉ vào nút ⚙ giữ các cài đặt hay dùng (ngôn ngữ, trợ lý mặc định, giao diện, giọng đọc, độ trong suốt, thư mục), liên kết tới **Tất cả cài đặt…** và mục **Trợ giúp**.",
                                    "The small panel pointing at the ⚙ button holds the common settings (language, default agent, appearance, voice, opacity, folder), a link to **All Settings…** and a **Help** section.")),
            ]),
        ]);

    // ---------- Phím tắt ----------
    static Topic Shortcuts => new(
        "shortcuts", Groups[3], B("Phím tắt", "Keyboard Shortcuts"), "keyboard",
        B("Tất cả phím tắt của app. Phím Ctrl+chữ trơn dành cho CLI nên phím của app dùng Ctrl+Shift hoặc Ctrl+Alt.", "Every shortcut in the app. Plain Ctrl+letter is left to the CLI, so app shortcuts use Ctrl+Shift or Ctrl+Alt."),
        [
            new(B("Tab", "Tabs"), [new Keys([
                ("Ctrl+T", B("Tab mới", "New tab")),
                ("Ctrl+W", B("Đóng tab", "Close tab")),
                ("Ctrl+Tab / Ctrl+Shift+Tab", B("Tab sau / trước (hoặc ô sau / trước khi chia màn hình)", "Next / previous tab (or pane when split)")),
                ("Ctrl+1 … Ctrl+9", B("Chọn tab theo số", "Select tab by number")),
            ])]),
            new(B("Xem", "View"), [new Keys([
                ("Ctrl+Shift+H", B("Ẩn / hiện header và footer", "Hide / show header and footer")),
                ("Ctrl+Shift+E", B("Panel file", "File panel")),
                ("Ctrl + / Ctrl - / Ctrl 0", B("Phóng to, thu nhỏ, mặc định cỡ chữ", "Bigger, smaller, actual text size")),
                ("F11", B("Toàn màn hình", "Full screen")),
            ])]),
            new(B("Phiên", "Session"), [new Keys([
                ("Ctrl+Alt+K / Ctrl+Alt+L", B("Mở Kiro / Claude", "Open Kiro / Claude")),
                ("Ctrl+Shift+W", B("Đóng phiên", "Close session")),
                ("Ctrl+Shift+O", B("Chọn thư mục làm việc", "Choose working folder")),
                ("Ctrl+Alt+A", B("Tự duyệt", "Auto Approve")),
            ])]),
            new(B("Âm thanh", "Sound"), [new Keys([
                ("Ctrl+Alt+M", B("Tắt tiếng giọng đọc", "Mute voice")),
                ("Ctrl+Alt+S", B("Vô lăng (tắt mic và loa)", "Steering wheel (mic and speaker off)")),
            ])]),
            new(B("Terminal", "Terminal"), [new Keys([
                ("Ctrl+C", B("Sao chép khi đang chọn chữ, không thì gửi ^C", "Copy when text is selected, otherwise send ^C")),
                ("Ctrl+Shift+C", B("Sao chép", "Copy")),
                ("Ctrl+V", B("Dán (file trong clipboard dán thành đường dẫn)", "Paste (files on the clipboard paste as paths)")),
            ])]),
            new(B("Ứng dụng", "App"), [new Keys([
                ("Ctrl+,", B("Cài đặt", "Settings")),
                ("F1", B("Trợ giúp", "Help")),
                ("Esc", B("Đóng cửa sổ Cài đặt / Trợ giúp / Giới thiệu", "Close the Settings / Help / About window")),
            ])]),
        ]);

    // ---------- Xử lý sự cố ----------
    static Topic Troubleshooting => new(
        "troubleshooting", Groups[3], B("Xử lý sự cố", "Troubleshooting"), "info",
        B("Những vấn đề hay gặp và cách xử lý.", "Common problems and fixes."),
        [
            new(B("Jarvis không nói", "Jarvis does not speak"),
            [
                new Bullets([
                    B("Kiểm tra **Tắt tiếng giọng đọc** (Ctrl+Alt+M), âm lượng ở nút loa, và chế độ **Vô lăng** (Ctrl+Alt+S).", "Check **Mute Voice** (Ctrl+Alt+M), the volume under the speaker button, and **Steering wheel** mode (Ctrl+Alt+S)."),
                    B("Chưa có giọng tiếng Việt: Cài đặt Windows › Thời gian & ngôn ngữ › Ngôn ngữ › thêm Tiếng Việt kèm Giọng nói. Thử bằng **Thử giọng** trong Cài đặt › Giọng đọc.", "No Vietnamese voice: Windows Settings › Time & language › Language › add Vietnamese with Speech. Try **Test voice** in Settings › Voice."),
                ]),
            ]),
            new(B("Gõ nhưng không thấy gì", "Typing does nothing"),
            [
                new Bullets([
                    B("Bấm vào vùng terminal để lấy lại focus. Khi chưa có phiên, chữ gõ trong terminal chuyển sang ô lệnh: gõ `open kiro` hoặc một lệnh bất kỳ rồi Enter.", "Click the terminal to get focus back. With no session, text typed in the terminal moves to the command box: type `open kiro` or any command, then Enter."),
                    B("Đang chia màn hình: bấm vào ô muốn gõ, ô đang gõ có viền màu nhấn dày hơn.", "While split: click the pane you want to type in; the active pane has the thicker accent border."),
                    B("Ctrl+chữ trong terminal gửi mã điều khiển cho CLI (Ctrl+C = ngắt). Phím của app dùng Ctrl+Shift hoặc Ctrl+Alt.", "Ctrl+letter in the terminal sends control codes to the CLI (Ctrl+C = interrupt). App shortcuts use Ctrl+Shift or Ctrl+Alt."),
                ]),
            ]),
            new(B("Header và footer biến mất", "Header and footer are gone"),
            [
                new TextBlockItem(B("Bạn đã ẩn chúng: bấm nút nhỏ bên trái ở góc trên phải cửa sổ, hoặc Ctrl+Shift+H.", "You hid them: click the left small button at the top right of the window, or press Ctrl+Shift+H.")),
            ]),
            new(B("Tự duyệt không chạy", "Auto Approve does nothing"),
            [
                new Bullets([
                    B("Đảm bảo nút **Tự duyệt** đang bật (xanh) và phiên đang chạy.", "Make sure **Auto Approve** is on (green) and a session is running."),
                    B("Chỉ nhận ra hộp hỏi quyền của Kiro (“Allow once / Deny once / Create allow rule…”) và subagent “approval pending”. Hộp hỏi khác vẫn cần bạn trả lời.", "It only recognises Kiro's permission box (“Allow once / Deny once / Create allow rule…”) and subagent “approval pending”. Other prompts still need you."),
                ]),
            ]),
            new(B("Tab đóng nhầm hoặc ô biến mất", "A tab or pane went missing"),
            [
                new TextBlockItem(B("Nút × trên tiêu đề ô chỉ bỏ ô khỏi màn hình chia; tab vẫn còn trên thanh tab, bấm vào hoặc kéo lại xuống terminal. Bố cục chia không được lưu khi thoát app.",
                                    "The × on a pane header only removes the pane from the split; the tab is still on the tab strip, click it or drag it back onto the terminal. The split layout is not saved when you quit.")),
            ]),
            new(B("Liên hệ", "Contact"),
            [
                new TextBlockItem(B("Tác giả: LÊ NGỌC ANH, `anhle.ait@gmail.com`. Cài đặt › Giới thiệu có nút chép và gửi mail.", "Author: LÊ NGỌC ANH, `anhle.ait@gmail.com`. Settings › About has copy and send-mail buttons.")),
            ]),
        ]);
}
