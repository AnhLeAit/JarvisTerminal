import SwiftUI

/// Nội dung trợ giúp (Trợ giúp › JarvisTerminal Help), theo chủ đề, hai thứ tiếng.
/// Nhãn và phím tắt ở đây phải khớp với app (`AppMenus`, `ContentView`): đổi cùng lúc.

/// Một đoạn chữ hai thứ tiếng. Hỗ trợ **đậm**, *nghiêng* và `mã`.
struct Bi {
    let vi: String
    let en: String
    func text(_ lang: Lang) -> String { lang == .vi ? vi : en }
}

private func B(_ vi: String, _ en: String) -> Bi { Bi(vi: vi, en: en) }

enum HelpBlock {
    case text(Bi)
    case bullets([Bi])
    case steps([Bi])
    case terms([(Bi, Bi)])              // tên → giải thích
    case keys([(String, Bi)])           // phím → tác dụng
    case liveCommands                   // bảng lệnh giọng nói lấy trực tiếp từ app
}

struct HelpSection {
    let title: Bi
    let blocks: [HelpBlock]
}

struct HelpTopic: Identifiable {
    let id: String
    let group: Bi
    let title: Bi
    let symbol: String
    /// Màu ô biểu tượng (kiểu System Settings).
    let tint: Color
    let summary: Bi
    let sections: [HelpSection]

    /// Mọi chữ của chủ đề (cả hai thứ tiếng) để tìm kiếm.
    var searchText: String {
        var s = [title.vi, title.en, summary.vi, summary.en]
        for sec in sections {
            s += [sec.title.vi, sec.title.en]
            for b in sec.blocks {
                switch b {
                case .text(let t): s += [t.vi, t.en]
                case .bullets(let l), .steps(let l): s += l.flatMap { [$0.vi, $0.en] }
                case .terms(let l): s += l.flatMap { [$0.0.vi, $0.0.en, $0.1.vi, $0.1.en] }
                case .keys(let l): s += l.flatMap { [$0.0, $0.1.vi, $0.1.en] }
                case .liveCommands: s += ["voice commands lệnh giọng nói"]
                }
            }
        }
        return s.joined(separator: "\n")
    }
}

enum HelpContent {
    static let groups: [Bi] = [B("Bắt đầu", "Get Started"), B("Giọng nói", "Voice"), B("Terminal", "Terminal"),
                               B("Giao diện", "Interface"), B("Tham khảo", "Reference")]

    static let all: [HelpTopic] = [start, voice, commands, reading, terminal, tabs, approve, agents, files, layout, settings, menuBar, shortcuts, troubleshooting]

    // MARK: Bắt đầu
    static let start = HelpTopic(
        id: "start", group: groups[0], title: B("Bắt đầu", "Getting Started"), symbol: "sparkles", tint: .yellow,
        summary: B("JarvisTerminal bọc Kiro / Claude trong một terminal và cho bạn điều khiển bằng giọng nói, không cần chạm vào máy.",
                   "JarvisTerminal wraps Kiro / Claude in a terminal you can control by voice, without touching the computer."),
        sections: [
            HelpSection(title: B("Ý tưởng", "The idea"), blocks: [
                .text(B("Nói “Jarvis”, rồi nói việc cần làm (tiếng Việt hoặc Anh). Jarvis chuyển lời bạn cho Kiro hoặc Claude, chờ trợ lý làm xong rồi đọc kết quả cho bạn nghe. Dùng được khi tay bận: nấu ăn, chăm con, lái xe.",
                        "Say “Jarvis”, then say what you need (Vietnamese or English). Jarvis passes your words to Kiro or Claude, waits for the agent to finish, and reads the result back. Handy when your hands are busy: cooking, parenting, driving.")),
                .text(B("**Riêng tư:** nhận dạng giọng nói luôn chạy offline trên máy bạn, giọng nói không bị gửi ra ngoài.",
                        "**Privacy:** speech recognition always runs offline on your Mac. Your voice is never sent out.")),
            ]),
            HelpSection(title: B("Lần đầu mở app", "First launch"), blocks: [
                .steps([
                    B("Màn hình **Cài đặt một lần** hiện ra. Bấm **Cài đặt tất cả**.", "The **One-time setup** screen appears. Click **Install All**."),
                    B("Cho phép **Microphone** và **Speech Recognition** khi macOS hỏi.", "Allow **Microphone** and **Speech Recognition** when macOS asks."),
                    B("App tải nhận dạng tiếng Việt offline PhoWhisper (khoảng 1 GB sau khi cài). Giọng đọc VieNeu là tuỳ chọn.", "The app downloads offline Vietnamese recognition, PhoWhisper (about 1 GB once installed). The VieNeu voice is optional."),
                    B("Mở lại màn hình này ở Cài đặt (⚙) › Thành phần offline.", "Reopen this screen in Settings (⚙) › Offline Components."),
                ]),
                .text(B("App mặc định tiếng Anh. Nút **VI** chỉ sáng khi đã cài nhận dạng tiếng Việt.", "The app starts in English. The **VI** button lights up only after Vietnamese recognition is installed.")),
            ]),
            HelpSection(title: B("Mở trợ lý và ra lệnh", "Open an agent and give commands"), blocks: [
                .steps([
                    B("Nói “**Jarvis, mở Kiro**” (hoặc “Jarvis, open Claude”). Hoặc gõ `open kiro` vào ô dưới terminal (chưa có phiên thì gõ lệnh bất kỳ, ví dụ `git status`, sẽ mở terminal thường và chạy lệnh đó), hoặc dùng menu **Phiên**.",
                      "Say “**Jarvis, open Kiro**” (or “Jarvis, mở Claude”). Or type `open kiro` in the box under the terminal (with no session, any other command such as `git status` opens a plain terminal and runs it), or use the **Session** menu."),
                    B("Nói “**Jarvis, gõ** <việc cần làm>”. Câu được dán vào trợ lý rồi Enter.", "Say “**Jarvis, type** <what you want>”. The sentence is pasted into the agent, then Enter."),
                    B("Jarvis chờ trợ lý trả lời xong rồi đọc vài dòng cuối.", "Jarvis waits for the agent to finish, then reads the last lines."),
                ]),
                .text(B("Chạm vào **quả cầu** để nói ngay mà không cần “Jarvis”.", "Tap the **orb** to talk right away, no “Jarvis” needed.")),
            ]),
        ])

    // MARK: Giọng nói
    static let voice = HelpTopic(
        id: "voice", group: groups[1], title: B("Giọng nói và phím ⌘", "Voice and the ⌘ key"), symbol: "waveform", tint: .pink,
        summary: B("Bốn cách bắt đầu nói: gọi “Jarvis”, chạm quả cầu, nhấn ⌘, giữ ⌘.", "Four ways to start talking: say “Jarvis”, tap the orb, press ⌘, hold ⌘."),
        sections: [
            HelpSection(title: B("Quả cầu và trạng thái", "The orb and its status"), blocks: [
                .terms([
                    (B("Đang chờ “Jarvis”", "Waiting for “Jarvis”"), B("Mic mở, chờ từ đánh thức.", "Mic is on, waiting for the wake word.")),
                    (B("Đang nghe lệnh", "Listening"), B("Đang ghi câu lệnh. Im lặng khoảng 1,7 giây là chốt.", "Recording your command. About 1.7 s of silence ends it.")),
                    (B("Đang xử lý", "Working"), B("Trợ lý đang làm việc.", "The agent is working.")),
                    (B("Đang nói", "Speaking"), B("Jarvis đang đọc kết quả.", "Jarvis is reading the result.")),
                    (B("Mic đang tắt", "Mic is off"), B("Bật lại bằng ⌘⇧M hoặc menu Giọng nói.", "Turn it back on with ⌘⇧M or the Voice menu.")),
                ]),
                .text(B("Chạm quả cầu để nói ngay, chạm lần nữa để chốt lệnh, chạm khi đang đọc để dừng. Màu nền đổi theo trạng thái.", "Tap the orb to talk, tap again to finish, tap while it speaks to stop. The background colour follows the state.")),
            ]),
            HelpSection(title: B("Phím ⌘ (Command)", "The ⌘ (Command) key"), blocks: [
                .keys([
                    ("⌘ ×1", B("Nhấn rồi thả riêng ⌘: huỷ lệnh Jarvis đang xử lý và nghe lệnh mới ngay, không cần “Jarvis”. Im lặng 1,7 giây hoặc nhấn Enter để gửi. Phiên Kiro / Claude không bị ảnh hưởng.",
                                "Press and release ⌘ alone: cancels Jarvis's current command and listens for a new one, no “Jarvis” needed. Stay silent for 1.7 s or press Enter to send. Kiro / Claude sessions are not affected.")),
                    ("⌘ ×2", B("Đọc 6 dòng cuối.", "Read the last 6 lines.")),
                    ("⌘ ×3", B("Đọc 3 dòng cuối (thường là các lựa chọn; dòng đang chọn được đọc là “Đang chọn: …”).", "Read the last 3 lines (usually the options; the selected line is read as “Selected: …”).")),
                    ("⌘ (giữ / hold)", B("Giữ quá 0,5 giây để nói, thả ra để gửi. Cần bật mic.", "Hold longer than 0.5 s to talk, release to send. The mic must be on.")),
                ]),
                .text(B("Phím tắt có ⌘ (⌘C, ⌘V, ⌘Tab, ⌘-click…) không bị tính là nhấn ⌘ riêng.", "Shortcuts that include ⌘ (⌘C, ⌘V, ⌘Tab, ⌘-click…) do not count as a lone ⌘ press.")),
            ]),
            HelpSection(title: B("Câu nói nào được gửi cho trợ lý?", "Which sentences reach the agent?"), blocks: [
                .bullets([
                    B("Chỉ câu mở đầu bằng **“gõ”** hoặc **“type”** mới được chuyển vào terminal. Câu khác không khớp lệnh nào thì **không gửi**, để tiếng nói chuyện bên cạnh không lọt vào trợ lý.",
                      "Only a sentence starting with **“type”** (or **“gõ”**) is sent to the terminal. Anything else that matches no command is **not sent**, so background talk never reaches the agent."),
                    B("**Chế độ gõ:** sau một câu “gõ …”, các câu tiếp theo không cần “gõ” nữa. Nói “thôi gõ” / “stop typing” để tắt. Chế độ cũng tự tắt khi mở trợ lý khác, đổi thư mục, đóng phiên, hoặc 5 phút không gửi gì.",
                      "**Typing mode:** after one “type …” sentence, the next ones need no “type”. Say “stop typing” to end it. It also ends when you open another agent, change folder, close the session, or send nothing for 5 minutes."),
                    B("Lệnh Jarvis chỉ nhận khi **cả câu** là lệnh. “Dừng” là lệnh, “dùng Redis đi” thì chuyển cho trợ lý. Dấu thanh được bỏ qua, nhưng ư / ơ / ô / â / ă / ê / đ được giữ.",
                      "A Jarvis command only matches when the **whole sentence** is the command. “Stop” is a command, “use Redis” goes to the agent. Tone marks are ignored, but ư / ơ / ô / â / ă / ê / đ are kept."),
                    B("Việc làm mất phiên thì Jarvis **hỏi trước** (nói có hoặc không): đóng phiên, mở trợ lý khác, đổi thư mục, Ctrl+C lần hai, Ctrl+D.",
                      "Anything that could lose the session is **confirmed first** (say yes or no): closing the session, opening another agent, changing folder, a second Ctrl+C, Ctrl+D."),
                ]),
            ]),
            HelpSection(title: B("Ngắt lời khi đang đọc", "Interrupting while it speaks"), blocks: [
                .text(B("Bật sẵn (tắt ở Cài đặt › Chung › Ngắt lời bằng giọng nói). Mic vẫn mở khi app đang đọc. Nói “Jarvis” là giọng đọc **tạm dừng** để nghe bạn, rồi:",
                        "On by default (turn off in Settings › General › Interrupt by Voice). The mic stays open while the app speaks. Say “Jarvis” and the voice **pauses** to listen, then:")),
                .terms([
                    (B("dừng, thôi, im lặng, stop, enough", "stop, enough, quiet"), B("Dừng đọc hẳn.", "Stop reading for good.")),
                    (B("tạm dừng, chờ chút, pause, wait", "pause, wait"), B("Giữ tạm dừng. “Jarvis, tiếp” để đọc tiếp.", "Stay paused. “Jarvis, continue” resumes.")),
                    (B("tiếp, đọc tiếp, continue (hoặc im lặng)", "continue (or stay silent)"), B("Đọc tiếp.", "Resume reading.")),
                    (B("bỏ qua, tiếp theo, next, skip", "skip, next"), B("Bỏ dòng đang đọc, đọc dòng kế.", "Skip this line, read the next.")),
                    (B("lệnh khác", "any other command"), B("Dừng đọc rồi chạy lệnh đó.", "Stop reading and run that command.")),
                ]),
            ]),
            HelpSection(title: B("Dạy Jarvis cách gọi của bạn", "Teach Jarvis your own phrasing"), blocks: [
                .text(B("Bấm nút **Lệnh giọng nói** ở hàng nút dưới (hoặc ⌘/), bấm vào một lệnh rồi nói theo cách bạn muốn gọi. Jarvis nhớ giọng và cách nói của bạn; bấm ✕ trên nhãn để xoá cách gọi đã dạy.",
                        "Click the **Voice commands** button in the bottom row (or ⌘/), click a command and say it your way. Jarvis remembers your voice and phrasing; click ✕ on a chip to remove a taught phrase.")),
            ]),
        ])

    // MARK: Lệnh
    static let commands = HelpTopic(
        id: "commands", group: groups[1], title: B("Danh sách lệnh giọng nói", "Voice command list"), symbol: "text.bubble", tint: .purple,
        summary: B("Mọi lệnh Jarvis tự làm (nói sau “Jarvis”). Danh sách này lấy trực tiếp từ app nên luôn đầy đủ.",
                   "Every command Jarvis handles itself (say it after “Jarvis”). The list comes straight from the app, so it is always complete."),
        sections: [
            HelpSection(title: B("Ví dụ hay dùng", "Common examples"), blocks: [
                .terms([
                    (B("Jarvis, mở Kiro / open Claude", "Jarvis, open Kiro / mở Claude"), B("Mở terminal và chạy trợ lý.", "Open a terminal and run the agent.")),
                    (B("Jarvis, gõ <câu>", "Jarvis, type <sentence>"), B("Gửi câu cho trợ lý rồi Enter.", "Send the sentence to the agent, then Enter.")),
                    (B("lên / xuống / trái / phải", "up / down / left / right"), B("Phím mũi tên. “xuống 2 lần” = hai lần.", "Arrow keys. “down 2 times” = twice.")),
                    (B("gõ enter", "type enter"), B("Enter. Cần “gõ / nhấn / bấm” phía trước để tránh nghe nhầm.", "Enter. Needs “type / press” in front to avoid mishearing.")),
                    (B("có / không", "yes / no"), B("Trả lời khi trợ lý đang hỏi xác nhận.", "Answer when the agent asks for confirmation.")),
                    (B("đọc trạng thái, sao rồi", "read status, how is it going"), B("Đọc 5 dòng cuối.", "Read the last 5 lines.")),
                    (B("đọc hết", "read all"), B("Đọc cả câu trả lời gần nhất (tối đa 60 dòng).", "Read the whole latest answer (up to 60 lines).")),
                    (B("đọc nhanh lên / chậm lại, nói to lên / nhỏ lại", "faster / slower, louder / quieter"), B("Chỉnh tốc độ và âm lượng giọng đọc.", "Adjust speech rate and volume.")),
                    (B("lại đây, nổi lên", "come here, on top"), B("Đưa cửa sổ app sang màn hình bạn đang dùng.", "Bring the app window to the desktop you are on.")),
                    (B("phóng to / thu nhỏ lại", "full screen / exit full screen"), B("Bật hoặc tắt toàn màn hình.", "Enter or leave full screen.")),
                ]),
            ]),
            HelpSection(title: B("Toàn bộ lệnh (trực tiếp từ app)", "All commands (live from the app)"), blocks: [.liveCommands]),
        ])

    // MARK: Đọc kết quả
    static let reading = HelpTopic(
        id: "reading", group: groups[1], title: B("Đọc kết quả và thông báo", "Reading results and alerts"), symbol: "speaker.wave.2", tint: .blue,
        summary: B("Khi nào Jarvis đọc, đọc gì, và tự báo khi trợ lý cần bạn.", "When Jarvis reads, what it reads, and how it alerts you when the agent needs you."),
        sections: [
            HelpSection(title: B("Sau khi gửi lệnh", "After you send a command"), blocks: [
                .bullets([
                    B("Jarvis chờ trợ lý xong (im khoảng 2,5 giây và không còn “esc to interrupt”) rồi đọc tối đa 5 dòng mới.", "Jarvis waits for the agent to finish (about 2.5 s quiet and no more “esc to interrupt”) then reads up to 5 new lines."),
                    B("Nhấn ⌘, nói “dừng” hoặc Esc / Ctrl+C là thôi chờ.", "Press ⌘, say “stop”, or press Esc / Ctrl+C to stop waiting."),
                    B("Muốn nghe lại bất cứ lúc nào: “đọc trạng thái”, hoặc ⌘ ×2 (6 dòng cuối), ⌘ ×3 (3 dòng cuối), hoặc **Giọng nói › Đọc vài dòng cuối** (⌘⌥R). **Đọc lại câu vừa rồi**: ⌘⌥⇧R.", "To hear it again any time: “read status”, or ⌘ ×2 (last 6 lines), ⌘ ×3 (last 3 lines), or **Voice › Read Last Lines** (⌘⌥R). **Repeat Last**: ⌘⌥⇧R."),
                    B("Claude ở auto mode: Jarvis đọc phần ngay sau dòng “Allowed by auto mode” gần nhất, không đọc chính dòng đó.", "Claude in auto mode: Jarvis reads what follows the latest “Allowed by auto mode” line, never the line itself."),
                ]),
            ]),
            HelpSection(title: B("Tự báo khi trợ lý cần bạn", "Automatic alerts"), blocks: [
                .text(B("Bật sẵn (tắt ở Cài đặt › Chung › Báo khi CLI hỏi hoặc làm xong, hoặc menu Phiên).", "On by default (turn off in Settings › General › Alert When the CLI Asks or Finishes, or the Session menu).")),
                .bullets([
                    B("Trợ lý hỏi quyền (“Do you want to proceed?”, menu `1. Yes / 2. No`, `[y/n]`): phát tiếng *Ping* và đọc câu hỏi kèm các lựa chọn. Trả lời bằng “Jarvis, số 1” hoặc “Jarvis, gõ enter”.", "The agent asks permission (“Do you want to proceed?”, a `1. Yes / 2. No` menu, `[y/n]`): a *Ping* sounds and Jarvis reads the question with its options. Answer “Jarvis, number 1” or “Jarvis, type enter”."),
                    B("Việc dài hơn 5 phút: Jarvis đọc tạm tình hình, rồi khi xong phát tiếng *Hero* và báo kèm 5 dòng cuối.", "Work longer than 5 minutes: Jarvis reads a quick update, then on completion plays *Hero* and reads the last 5 lines."),
                    B("Tab nền cũng báo: tab có chấm cam là tab đang hỏi hoặc vừa xong.", "Background tabs alert too: an orange dot on a tab means it is asking or just finished."),
                ]),
            ]),
            HelpSection(title: B("Giọng đọc và âm thanh", "Voice and sound"), blocks: [
                .bullets([
                    B("**Âm lượng:** bấm nút loa ở hàng nút dưới để mở thanh trượt; nút tắt tiếng nằm dưới thanh trượt (⌘⌥M).", "**Volume:** click the speaker button in the bottom row for a slider; the mute button sits under it (⌘⌥M)."),
                    B("**Bộ đọc** (Cài đặt › Giọng đọc): giọng macOS hoặc VieNeu (tải về, tự nhiên hơn). Có nút **Thử giọng đọc**.", "**Voice engine** (Settings › Voice): macOS voices or VieNeu (downloadable, more natural). There is a **Test Voice** button."),
                    B("**Tốc độ đọc**, **độ trầm giọng nam** chỉnh ở Cài đặt.", "**Speech rate** and **male voice depth** are in Settings."),
                    B("**Vô lăng** (⌘⌥S): tắt cả mic lẫn loa để tự điều khiển bằng tay. Bấm lần nữa để bật lại.", "**Steering wheel** (⌘⌥S): turns both mic and speaker off for manual control. Click again to restore."),
                ]),
            ]),
        ])

    // MARK: Terminal
    static let terminal = HelpTopic(
        id: "terminal", group: groups[2], title: B("Dùng terminal", "Using the Terminal"), symbol: "terminal", tint: .gray,
        summary: B("Gõ như terminal bình thường, kèm vài tiện ích: bấm để di con trỏ, kéo file để chèn đường dẫn, gõ tiếng Việt có dấu.",
                   "Type like a normal terminal, plus a few extras: click to move the cursor, drag files to insert paths, accented Vietnamese input."),
        sections: [
            HelpSection(title: B("Gõ phím", "Typing"), blocks: [
                .text(B("Terminal nhận focus sẵn (bấm vào vùng terminal để lấy lại). Hỗ trợ chữ, Enter, Backspace, Tab, Esc, mũi tên, Home / End, Ctrl+chữ cái, ⌘V để dán, ⌘← / ⌘→ về đầu / cuối dòng. Bộ gõ Telex / VNI hoạt động bình thường, chữ hiện ngay trong terminal khi đang gõ. Giữ phím mũi tên để con trỏ chạy nhanh dần.",
                        "The terminal has focus by default (click it to get focus back). Supports letters, Enter, Backspace, Tab, Esc, arrows, Home / End, Ctrl+letter, ⌘V to paste, ⌘← / ⌘→ for start / end of line. Telex / VNI input works, and text appears in the terminal as you type. Hold an arrow key and the cursor speeds up.")),
            ]),
            HelpSection(title: B("Chuột", "Mouse"), blocks: [
                .bullets([
                    B("**Bấm một lần** (không kéo) vào dòng đang soạn: con trỏ chuyển đến đó. Ô nhập nhiều dòng (Claude) thì bấm sang dòng khác cũng được.", "**Single-click** (no drag) on the line being edited: the cursor moves there. In multi-line inputs (Claude) you can click another line too."),
                    B("**Kéo chuột** để chọn chữ, ⌘C để copy, ⌘A chọn hết.", "**Drag** to select text, ⌘C to copy, ⌘A to select all."),
                    B("**Kéo file** từ Finder hoặc từ Panel file vào terminal để chèn đường dẫn.", "**Drag files** from Finder or the File panel into the terminal to insert their paths."),
                    B("**Cử chỉ phóng to** (pinch) trên trackpad đổi cỡ chữ.", "**Pinch** on the trackpad to change the text size."),
                ]),
            ]),
            HelpSection(title: B("Cỡ chữ và độ trong", "Text size and transparency"), blocks: [
                .keys([
                    ("⌘=", B("Phóng to chữ", "Bigger text")),
                    ("⌘-", B("Thu nhỏ chữ", "Smaller text")),
                    ("⌘0", B("Cỡ chữ mặc định", "Actual size")),
                    ("⌘⌥]", B("Terminal đậm hơn (bớt trong suốt)", "Less transparent")),
                    ("⌘⌥[", B("Terminal trong hơn", "More transparent")),
                ]),
                .text(B("Thanh trượt nhỏ ở góc dưới phải khung terminal cũng chỉnh độ trong suốt. Chữ xám được làm sáng lên để dễ đọc.", "The small slider at the bottom right of the terminal also sets transparency. Grey text is brightened for legibility.")),
            ]),
        ])

    // MARK: Tab & chia màn hình
    static let tabs = HelpTopic(
        id: "tabs", group: groups[2], title: B("Tab và chia màn hình", "Tabs and Split Panes"), symbol: "rectangle.split.2x1", tint: .blue,
        summary: B("Mỗi tab là một phiên riêng. Kéo tab xuống khung terminal để xem nhiều terminal cùng lúc, kiểu VS Code.",
                   "Each tab is its own session. Drag a tab onto the terminal to view several terminals at once, like VS Code."),
        sections: [
            HelpSection(title: B("Tab", "Tabs"), blocks: [
                .keys([
                    ("⌘T / ⌘N", B("Tab mới (ở thư mục của tab đang mở)", "New tab (in the current tab's folder)")),
                    ("⌘W", B("Đóng tab. Tab đang chạy trợ lý thì hỏi xác nhận trước.", "Close tab. Asks first if an agent is running.")),
                    ("⌃Tab / ⌃⇧Tab", B("Tab sau / trước", "Next / previous tab")),
                    ("⌘1 … ⌘9", B("Chọn nhanh tab theo số", "Jump to a tab by number")),
                ]),
                .bullets([
                    B("Chấm xanh = đang chạy trợ lý, chấm cam = tab nền đang hỏi hoặc vừa xong, xám = chưa chạy.", "Green dot = agent running, orange = a background tab is asking or just finished, grey = idle."),
                    B("Kéo tab sang trái / phải để đổi thứ tự.", "Drag a tab left / right to reorder."),
                    B("Giọng nói, Tự duyệt và phím luôn điều khiển **tab đang mở**.", "Voice, Auto Approve and keys always control the **active tab**."),
                ]),
            ]),
            HelpSection(title: B("Chia màn hình", "Splitting the screen"), blocks: [
                .steps([
                    B("Kéo một tab **xuống** khung terminal. Vùng xanh cho biết chỗ sẽ thả, nhãn tên tab đi theo con trỏ.", "Drag a tab **down** onto the terminal. A blue area shows where it will land and a tab label follows the pointer."),
                    B("Thả gần **cạnh trái / phải / trên / dưới** của một ô để chia theo hướng đó.", "Drop near the **left / right / top / bottom edge** of a pane to split that way."),
                    B("Thả vào **giữa** ô để thay tab trong ô đó.", "Drop in the **middle** of a pane to swap the tab in it."),
                ]),
                .bullets([
                    B("Cách khác: bấm chuột phải vào tab › **Chia sang phải** / **Chia xuống dưới**. **Bỏ chia màn hình** để gộp lại.", "Alternative: right-click a tab › **Split Right** / **Split Down**. **Unsplit** puts everything back."),
                    B("**Bấm hoặc gõ vào một ô** để ô đó thành tab đang mở (viền màu nhấn dày hơn). ⌃Tab chuyển giữa các ô.", "**Click or type in a pane** to make it the active tab (thicker accent border). ⌃Tab cycles through panes."),
                    B("**Kéo thanh ngăn** (có ba chấm ở giữa) để đổi kích thước ô. Rê chuột vào thì thanh sáng lên và con trỏ đổi thành mũi tên hai chiều.", "**Drag the divider** (with three dots) to resize. It lights up on hover and the pointer becomes a resize arrow."),
                    B("Nút **×** trên tiêu đề ô bỏ ô khỏi màn hình chia, tab vẫn còn trong thanh tab.", "The **×** on a pane header removes it from the split; the tab stays in the tab bar."),
                    B("Đang chia mà bấm một tab chưa hiện (hoặc ⌘1…⌘9) thì tab đó thay tab ở ô đang mở. Đóng tab đang hiện thì ô của nó biến mất; còn một ô thì thôi chia.", "While split, choosing a tab that is not visible (or ⌘1…⌘9) replaces the tab in the active pane. Closing a visible tab removes its pane; with one pane left the split ends."),
                    B("Một tab chỉ hiện ở một ô, vì mỗi tab là một phiên. Bố cục chia không được lưu khi thoát app.", "A tab shows in one pane only, since each tab is one session. The split layout is not saved when you quit."),
                ]),
            ]),
        ])

    // MARK: Tự duyệt
    static let approve = HelpTopic(
        id: "approve", group: groups[2], title: B("Tự duyệt và thư mục tin tưởng", "Auto Approve and Trusted Folders"), symbol: "checkmark.shield", tint: .green,
        summary: B("Để Kiro khỏi hỏi quyền lặp đi lặp lại mà bạn không phải canh nút.", "Stop Kiro's repeated permission prompts without watching for them."),
        sections: [
            HelpSection(title: B("Tự duyệt", "Auto Approve"), blocks: [
                .text(B("Bật bằng nút **Tự duyệt** ở góc dưới phải khung terminal, hoặc menu Phiên (⌘⌥A). Khi Kiro hiện hộp “… requires approval”, Jarvis tự thao tác bằng phím:",
                        "Turn it on with the **Auto Approve** button at the bottom right of the terminal, or the Session menu (⌘⌥A). When Kiro shows a “… requires approval” box, Jarvis drives it with keys:")),
                .steps([
                    B("↓ tới **Create allow rule to approve future similar actions**, rồi Enter.", "↓ to **Create allow rule to approve future similar actions**, then Enter."),
                    B("↓ tới **Trust entire tool (…)**, rồi Enter. Quyền này được lưu nên lần sau không hỏi lại.", "↓ to **Trust entire tool (…)**, then Enter. The rule is saved, so it won't ask again."),
                ]),
                .bullets([
                    B("Subagent chờ duyệt (“N tool approval pending”): chọn **(a) Approve all pending**.", "Subagent approval waiting (“N tool approval pending”): picks **(a) Approve all pending**."),
                    B("Chạy cả ở tab nền và ô không được chọn.", "Works in background tabs and unfocused panes too."),
                    B("Chỉ dùng khi bạn tin tưởng việc trợ lý sẽ làm: nó cho phép cả công cụ.", "Use it only when you trust what the agent will do: it allows the whole tool."),
                ]),
            ]),
            HelpSection(title: B("Thư mục tin tưởng", "Trusted folders"), blocks: [
                .text(B("Thư mục đã tin tưởng sẽ mở Kiro với `--trust-workspace` và đánh dấu tin tưởng cho Claude, để không hiện hộp hỏi tin tưởng. Bỏ tin tưởng ở **Cài đặt › Chung** (nút **Bỏ tin tưởng**) hoặc xoá hẳn ở **Cài đặt › Nâng cao** (Thư mục đã tin tưởng).",
                        "A trusted folder opens Kiro with `--trust-workspace` and marks it trusted for Claude, so no trust prompt appears. Stop trusting in **Settings › General** (**Stop Trusting**) or remove it in **Settings › Advanced** (Trusted Folders).")),
            ]),
        ])

    // MARK: Trợ lý
    static let agents = HelpTopic(
        id: "agents", group: groups[2], title: B("Trợ lý (Kiro, Claude, tuỳ chỉnh)", "Agents (Kiro, Claude, custom)"), symbol: "wand.and.sparkles", tint: .purple,
        summary: B("Chọn, mở và thêm các CLI mà Jarvis điều khiển.", "Choose, open and add the CLIs Jarvis drives."),
        sections: [
            HelpSection(title: B("Mở trợ lý", "Opening an agent"), blocks: [
                .bullets([
                    B("Nói “Jarvis, mở Kiro / mở Claude”, hoặc menu **Phiên** (⌘⌥K mở Kiro, ⌘⌥L mở Claude).", "Say “Jarvis, open Kiro / open Claude”, or use the **Session** menu (⌘⌥K opens Kiro, ⌘⌥L opens Claude)."),
                    B("Nút **đũa phép** ở hàng nút dưới mở danh sách trợ lý; chọn một mục để mở nó.", "The **wand** button in the bottom row opens the agent list; pick one to open it."),
                    B("Nút **thư mục** chọn thư mục làm việc (⌘O). Tên thư mục chạy chữ khi dài.", "The **folder** button chooses the working folder (⌘O). A long name scrolls."),
                    B("**Đóng phiên:** ⌘⇧W (hoặc nói “đóng phiên”, Jarvis hỏi xác nhận).", "**Close session:** ⌘⇧W (or say “close session”; Jarvis asks to confirm)."),
                ]),
            ]),
            HelpSection(title: B("Trợ lý tuỳ chỉnh", "Custom agents"), blocks: [
                .text(B("Ở danh sách trợ lý bạn sửa hoặc thêm một CLI khác (tên và lệnh chạy). Cài đặt › Trợ lý AI › **Trợ lý mặc định** chọn trợ lý mở khi nói “gõ …” lúc chưa có phiên. Danh sách trợ lý trong Cài đặt cũng cho sửa.",
                        "In the agent list you can edit or add another CLI (name and command). Settings › AI Agents › **Default Agent** picks the one opened when you say “type …” with no session. The agent list in Settings lets you edit too.")),
            ]),
        ])

    // MARK: Panel file
    static let files = HelpTopic(
        id: "files", group: groups[2], title: B("Panel file", "File Panel"), symbol: "sidebar.right", tint: .cyan,
        summary: B("Duyệt thư mục làm việc ngay bên cạnh terminal.", "Browse the working folder right beside the terminal."),
        sections: [
            HelpSection(title: B("Dùng panel", "Using the panel"), blocks: [
                .text(B("Bật bằng nút **sidebar phải** ở góc trên phải hoặc ⌘⇧E. Thanh trên cùng hiện tên thư mục, nút lên thư mục cha, nút làm mới, nhánh git và số thay đổi.",
                        "Toggle it with the **right sidebar** button at the top right or ⌘⇧E. The top bar shows the folder name, a parent-folder button, refresh, the git branch and the change count.")),
                .bullets([
                    B("**Bấm đúp** thư mục để vào, file để mở (như Finder).", "**Double-click** a folder to enter it, a file to open it (like Finder)."),
                    B("**Kéo** một mục vào terminal để chèn đường dẫn.", "**Drag** an item into the terminal to insert its path."),
                    B("**Chuột phải:** chèn đường dẫn vào terminal, Xem nhanh (Quick Look), hiện trong Finder.", "**Right-click:** insert path into terminal, Quick Look, reveal in Finder."),
                    B("Trạng thái git của từng file hiện bằng mã (M, A, ?…).", "Each file's git state shows as a code (M, A, ?…)."),
                ]),
            ]),
        ])

    // MARK: Giao diện
    static let layout = HelpTopic(
        id: "layout", group: groups[3], title: B("Giao diện và cửa sổ", "Interface and Window"), symbol: "macwindow", tint: .indigo,
        summary: B("Header, footer, toàn màn hình, giao diện sáng / tối.", "Header, footer, full screen, light / dark appearance."),
        sections: [
            HelpSection(title: B("Header và footer", "Header and footer"), blocks: [
                .bullets([
                    B("**Header:** quả cầu, trạng thái, dòng “nghe được gì”, sóng âm, nút ẩn và nút panel file.", "**Header:** orb, status, what-was-heard line, sound bars, the hide button and the file-panel button."),
                    B("**Footer:** vô lăng, thư mục, âm lượng, lệnh giọng nói, trợ lý, ngôn ngữ (VI / EN), Coffee, Cài đặt.", "**Footer:** steering wheel, folder, volume, voice commands, agents, language (VI / EN), Coffee, Settings."),
                    B("**Ẩn header và footer** để terminal rộng tối đa: nút `rectangle.compress.vertical` cạnh nút panel file, hoặc **Xem › Ẩn header & footer** (⌘⇧H). Khi ẩn, hai nút ở góc trên phải (hiện lại và panel file) vẫn còn. Trạng thái được nhớ.", "**Hide header and footer** for the most terminal space: the compress button next to the file-panel button, or **View › Hide Header & Footer** (⌘⇧H). While hidden, two buttons stay at the top right (show again, file panel). The state is remembered."),
                ]),
            ]),
            HelpSection(title: B("Toàn màn hình", "Full screen"), blocks: [
                .bullets([
                    B("**Bấm đúp** vào chỗ trống của header (kể cả dải thanh tiêu đề).", "**Double-click** an empty spot of the header (including the title-bar strip)."),
                    B("Phím ⌘⌃F, hoặc nói “toàn màn hình” / “thu nhỏ lại”.", "⌘⌃F, or say “full screen” / “exit full screen”."),
                ]),
            ]),
            HelpSection(title: B("Giao diện sáng / tối và hiệu ứng", "Appearance and effects"), blocks: [
                .bullets([
                    B("**Xem › Giao diện:** Theo hệ thống, Tối, Sáng (cũng ở Cài đặt).", "**View › Appearance:** System, Dark, Light (also in Settings)."),
                    B("**Hiệu ứng phím vừa nhấn:** huy hiệu phím hiện ngắn giữa ô terminal đang gõ khi Jarvis hoặc bạn nhấn phím (bật / tắt ở Cài đặt › Chung › Hành vi).", "**Key Press Animation:** a key badge flashes in the middle of the terminal pane you're typing in when Jarvis or you press a key (toggle in Settings › General › Behavior)."),
                    B("Nền cực quang đổi màu theo trạng thái giọng nói. Vô lăng bật có màu cam.", "The aurora background changes colour with the voice state. The steering wheel turns orange when on."),
                ]),
            ]),
        ])

    // MARK: Cài đặt
    static let settings = HelpTopic(
        id: "settings", group: groups[3], title: B("Cài đặt", "Settings"), symbol: "gearshape", tint: .gray,
        summary: B("Mở bằng nút ⚙ hoặc ⌘, . Có ô tìm kiếm ở đầu cửa sổ.", "Open with the ⚙ button or ⌘, . There is a search field at the top."),
        sections: [
            HelpSection(title: B("Các mục (cột bên trái)", "Panes (left column)"), blocks: [
                .terms([
                    (B("Chung", "General"), B("Ngôn ngữ, giao diện, độ đậm nền terminal, mở khi đăng nhập; hành vi (ngắt lời bằng giọng nói, báo khi CLI hỏi hoặc xong, hiệu ứng phím); thư mục làm việc và tin tưởng thư mục.",
                                              "Language, appearance, terminal opacity, open at login; behavior (interrupt by voice, alert when the CLI asks or finishes, key animation); working folder and trusting it.")),
                    (B("Giọng đọc", "Voice"), B("Bộ đọc, tải giọng VieNeu, giọng tiếng Việt, thử giọng; tốc độ, âm lượng, tắt tiếng; độ trầm giọng nam của macOS.",
                                                "Voice engine, VieNeu download, Vietnamese voice, test voice; rate, volume, mute; macOS male voice depth.")),
                    (B("Micro", "Microphone"), B("Bật micro, thiết bị đang dùng, chọn micro (tự động theo macOS hoặc cố định); quyền micro và nhận dạng giọng nói.",
                                                 "Mic on, device in use, microphone choice (automatic or fixed); mic and speech recognition permissions.")),
                    (B("Trợ lý AI", "AI Agents"), B("Trợ lý mặc định và danh sách trợ lý (thêm, sửa).", "Default agent and the agent list (add, edit).")),
                    (B("Thành phần offline", "Offline Components"), B("Tải và cài nhận dạng tiếng Việt PhoWhisper, giọng VieNeu; đọc chính tả của macOS.", "Download and install PhoWhisper Vietnamese recognition, the VieNeu voice; macOS Dictation.")),
                    (B("Nâng cao", "Advanced"), B("Thư mục đã tin tưởng (nút Gỡ) và danh sách lệnh giọng nói để dạy cách gọi riêng.", "Trusted folders (Remove button) and the voice-command list for teaching your own phrasing.")),
                    (B("Giới thiệu", "About"), B("Phiên bản, tác giả, liên hệ.", "Version, author, contact.")),
                ]),
            ]),
        ])

    // MARK: Menu bar
    static let menuBar = HelpTopic(
        id: "menubar", group: groups[3], title: B("Biểu tượng thanh menu", "Menu Bar Icon"), symbol: "menubar.rectangle", tint: .teal,
        summary: B("Điều khiển nhanh từ thanh menu của macOS, ở mọi Desktop.", "Quick control from the macOS menu bar, on every Desktop."),
        sections: [
            HelpSection(title: B("Có gì trong đó", "What's inside"), blocks: [
                .bullets([
                    B("Trạng thái hiện tại (chờ “Jarvis”, đang nghe, đang nói, mic tắt) và trợ lý đang dùng.", "The current state (waiting for “Jarvis”, listening, speaking, mic off) and the agent in use."),
                    B("**Hiện JarvisTerminal**, **Tab mới**.", "**Show JarvisTerminal**, **New Tab**."),
                    B("**Bật micro**, **Tắt tiếng giọng đọc**, **Dừng đọc**.", "**Microphone On**, **Mute Voice**, **Stop Speaking**."),
                    B("**Ngôn ngữ**, **Micro** (tự động hoặc chọn thiết bị).", "**Language**, **Microphone** (automatic or pick a device)."),
                    B("**Cài đặt…** và **Thoát JarvisTerminal**.", "**Settings…** and **Quit JarvisTerminal**."),
                ]),
                .text(B("Đóng cửa sổ hoặc ⌘Q là thoát hẳn: app không chạy nền.", "Closing the window or ⌘Q quits the app completely: nothing keeps running in the background.")),
            ]),
        ])

    // MARK: Phím tắt
    static let shortcuts = HelpTopic(
        id: "shortcuts", group: groups[4], title: B("Phím tắt", "Keyboard Shortcuts"), symbol: "command", tint: .teal,
        summary: B("Tất cả phím tắt trong menu của app.", "Every shortcut in the app's menus."),
        sections: [
            HelpSection(title: B("Tab", "Tab"), blocks: [.keys([
                ("⌘T / ⌘N", B("Tab mới", "New tab")), ("⌘W", B("Đóng tab", "Close tab")),
                ("⌃Tab / ⌃⇧Tab", B("Tab sau / trước (hoặc ô sau / trước khi chia màn hình)", "Next / previous tab (or pane when split)")),
                ("⌘1 … ⌘9", B("Chọn tab theo số", "Select tab by number")),
            ])]),
            HelpSection(title: B("Xem", "View"), blocks: [.keys([
                ("⌘⇧H", B("Ẩn / hiện header và footer", "Hide / show header and footer")),
                ("⌘⇧E", B("Panel file", "File panel")),
                ("⌘=  ⌘-  ⌘0", B("Phóng to, thu nhỏ, mặc định cỡ chữ", "Bigger, smaller, actual text size")),
                ("⌘⌥]  ⌘⌥[", B("Terminal đậm hơn / trong hơn", "Less / more transparent terminal")),
                ("⌘⌃F", B("Toàn màn hình", "Full screen")),
            ])]),
            HelpSection(title: B("Phiên", "Session"), blocks: [.keys([
                ("⌘⌥K / ⌘⌥L", B("Mở Kiro / Claude", "Open Kiro / Claude")),
                ("⌘⇧W", B("Đóng phiên", "Close session")),
                ("⌘O", B("Chọn thư mục làm việc", "Choose working folder")),
                ("⌘⌥A", B("Tự duyệt", "Auto Approve")),
            ])]),
            HelpSection(title: B("Giọng nói", "Voice"), blocks: [.keys([
                ("⌘⇧M", B("Bật / tắt micro", "Microphone on / off")),
                ("⌘⌥M", B("Tắt tiếng giọng đọc", "Mute voice")),
                ("⌘⌥S", B("Vô lăng (tắt mic và loa)", "Steering wheel (mic and speaker off)")),
                ("⌘⌥R", B("Đọc vài dòng cuối", "Read last lines")),
                ("⌘⌥⇧R", B("Đọc lại câu vừa rồi", "Repeat last")),
                ("⌘.", B("Ngừng đọc", "Stop speaking")),
                ("⌘/", B("Bảng lệnh giọng nói và phím tắt", "Voice commands and shortcuts panel")),
                ("⌘ ×1 / ×2 / ×3", B("Nghe lệnh / đọc 6 dòng cuối / đọc 3 dòng cuối", "Listen / read last 6 lines / read last 3 lines")),
                ("⌘ (giữ / hold)", B("Nói, thả ra để gửi", "Talk, release to send")),
            ])]),
            HelpSection(title: B("Ứng dụng", "App"), blocks: [.keys([
                ("⌘,", B("Cài đặt", "Settings")),
                ("⌘⇧/ (⌘?)", B("Trợ giúp", "Help")),
                ("⌘Q", B("Thoát", "Quit")),
            ])]),
        ])

    // MARK: Xử lý sự cố
    static let troubleshooting = HelpTopic(
        id: "troubleshooting", group: groups[4], title: B("Xử lý sự cố", "Troubleshooting"), symbol: "stethoscope", tint: .red,
        summary: B("Những vấn đề hay gặp và cách xử lý.", "Common problems and fixes."),
        sections: [
            HelpSection(title: B("Jarvis không nghe thấy gì", "Jarvis hears nothing"), blocks: [
                .bullets([
                    B("Dòng trạng thái hiện “Nothing heard yet…” kèm tên micro đang dùng. Kiểm tra đúng micro ở Cài đặt › Micro.", "The status line shows “Nothing heard yet…” with the mic in use. Check it is the right microphone in Settings › Microphone."),
                    B("Bấm **Cấp quyền** nếu app báo thiếu quyền Microphone hoặc Speech Recognition, rồi **Thử lại**.", "Click **Grant access** if the app reports missing Microphone or Speech Recognition permission, then **Retry**."),
                    B("Bật **Đọc chính tả của macOS** (Dictation) nếu báo lỗi liên quan.", "Turn on **macOS Dictation** if the error mentions it."),
                    B("Mic tắt hoặc đang ở chế độ Vô lăng: bật lại bằng ⌘⇧M hoặc bấm vô lăng.", "Mic off or Steering wheel on: turn it back on with ⌘⇧M or click the wheel."),
                ]),
            ]),
            HelpSection(title: B("Không dùng được tiếng Việt", "Vietnamese is unavailable"), blocks: [
                .text(B("Nút **VI** mờ nghĩa là chưa cài nhận dạng tiếng Việt: Cài đặt (⚙) › Thành phần offline › **Tải và cài đặt**. Lần đầu tải khoảng 3 GB rồi thu còn khoảng 1 GB. Dữ liệu ở `~/Library/Application Support/Jarvis/stt`.",
                        "A dimmed **VI** button means Vietnamese recognition is not installed: Settings (⚙) › Offline Components › **Download and install**. The first download is about 3 GB, shrinking to about 1 GB. Data lives in `~/Library/Application Support/Jarvis/stt`.")),
            ]),
            HelpSection(title: B("Jarvis nghe nhầm hoặc không hiểu lệnh", "Jarvis misunderstands"), blocks: [
                .bullets([
                    B("Dạy cách gọi riêng: bấm nút Lệnh giọng nói (⌘/), bấm vào lệnh rồi nói theo cách của bạn.", "Teach your own phrasing: click the Voice commands button (⌘/), click a command and say it your way."),
                    B("Câu không bắt đầu bằng “gõ / type” sẽ không được gửi cho trợ lý (cố ý). Hãy nói “Jarvis, gõ …”.", "A sentence not starting with “type / gõ” is not sent to the agent (by design). Say “Jarvis, type …”."),
                    B("Dấu thanh được bỏ qua nhưng ư / ơ / đ… được giữ: “dừng” khác “dùng”.", "Tone marks are ignored but ư / ơ / đ… are kept: “dừng” differs from “dùng”."),
                ]),
            ]),
            HelpSection(title: B("Jarvis không nói", "Jarvis does not speak"), blocks: [
                .bullets([
                    B("Kiểm tra **Tắt tiếng giọng đọc** (⌘⌥M), âm lượng ở nút loa, và chế độ **Vô lăng**.", "Check **Mute Voice** (⌘⌥M), the volume under the speaker button, and **Steering wheel** mode."),
                    B("Dùng giọng VieNeu: cần tải về ở Cài đặt › Giọng đọc. Thử bằng **Thử giọng đọc**.", "Using the VieNeu voice: it must be downloaded in Settings › Voice. Try **Test Voice**."),
                ]),
            ]),
            HelpSection(title: B("Tự duyệt không chạy", "Auto Approve does nothing"), blocks: [
                .bullets([
                    B("Đảm bảo nút **Tự duyệt** đang bật (xanh) và phiên đang chạy.", "Make sure **Auto Approve** is on (green) and a session is running."),
                    B("Chỉ nhận ra hộp hỏi quyền của Kiro (“Allow once / Deny once / Create allow rule…”) và subagent “approval pending”. Hộp hỏi khác vẫn cần bạn trả lời.", "It only recognises Kiro's permission box (“Allow once / Deny once / Create allow rule…”) and subagent “approval pending”. Other prompts still need you."),
                ]),
            ]),
            HelpSection(title: B("Liên hệ", "Contact"), blocks: [
                .text(B("Tác giả: LÊ NGỌC ANH, `anhle.ait@gmail.com`. Cài đặt › Giới thiệu có nút chép và gửi mail.", "Author: LÊ NGỌC ANH, `anhle.ait@gmail.com`. Settings › About has copy and send-mail buttons.")),
            ]),
        ])
}
