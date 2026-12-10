//! Danh sách lệnh nói / gõ được (hiện trong bảng "Lệnh").

pub struct Entry {
    pub vi: &'static str,
    pub en: &'static str,
    pub what_vi: &'static str,
    pub what_en: &'static str,
}

pub const COMMANDS: &[Entry] = &[
    Entry { vi: "mở Kiro / mở Claude", en: "open Kiro / open Claude", what_vi: "Mở terminal và chạy trợ lý", what_en: "Open a terminal and run the agent" },
    Entry { vi: "lên / xuống / trái / phải", en: "up / down / left / right", what_vi: "Phím mũi tên (thêm “3 lần” để lặp)", what_en: "Arrow keys (add “3 times” to repeat)" },
    Entry { vi: "gõ enter / nhấn enter", en: "press enter / hit enter", what_vi: "Nhấn Enter (phải có “gõ / nhấn / bấm” phía trước)", what_en: "Press Enter (needs “press / hit” first)" },
    Entry { vi: "huỷ / escape", en: "escape / esc", what_vi: "Nhấn Esc", what_en: "Press Esc" },
    Entry { vi: "tab / shift tab", en: "tab / shift tab", what_vi: "Nhấn Tab / Shift+Tab (đổi chế độ)", what_en: "Press Tab / Shift+Tab (switch mode)" },
    Entry { vi: "có / không / số 1…9", en: "yes / no / number 1…9", what_vi: "Gõ y, n hoặc chọn mục trong menu", what_en: "Type y, n or pick a menu item" },
    Entry { vi: "ngắt / control C", en: "interrupt / control C", what_vi: "Nhấn Ctrl+C", what_en: "Press Ctrl+C" },
    Entry { vi: "gõ <chữ> [enter]", en: "type <text> [enter]", what_vi: "Gõ chữ vào terminal, tuỳ chọn nhấn Enter", what_en: "Type text into the terminal, optionally press Enter" },
    Entry { vi: "dừng / stop / im lặng", en: "stop / silence", what_vi: "Dừng đọc; nếu trợ lý đang làm việc thì gửi Esc để nó dừng", what_en: "Stop reading; if the agent is working, send Esc to stop it" },
    Entry { vi: "làm đi / cứ làm đi / làm theo gợi ý", en: "do it / go ahead", what_vi: "Nhấn Tab rồi Enter để làm theo gợi ý của trợ lý, và đọc lại gợi ý đó", what_en: "Press Tab then Enter to follow the agent's suggestion, and read it back" },
    Entry { vi: "trạng thái / sao rồi / xong chưa", en: "status / how is it going", what_vi: "Đọc 5 dòng cuối của terminal", what_en: "Read the last 5 terminal lines" },
    Entry { vi: "đọc hết / đọc toàn bộ", en: "read all / read everything", what_vi: "Đọc toàn bộ câu trả lời gần nhất", what_en: "Read the whole last answer" },
    Entry { vi: "đọc lại / nhắc lại", en: "repeat / read again", what_vi: "Đọc lại kết quả gần nhất", what_en: "Read the last result again" },
    Entry { vi: "đọc nhanh lên / đọc chậm lại", en: "faster / slower", what_vi: "Đổi tốc độ đọc", what_en: "Change reading speed" },
    Entry { vi: "tắt tiếng / bật tiếng", en: "mute / unmute", what_vi: "Tắt hoặc bật giọng đọc", what_en: "Mute or unmute the reading voice" },
    Entry { vi: "nói to lên / nói nhỏ lại", en: "louder / quieter", what_vi: "Đổi âm lượng giọng đọc", what_en: "Change reading volume" },
    Entry { vi: "xoá đi / xoá hết", en: "clear line / delete all", what_vi: "Xoá phần đang gõ dở trên dòng lệnh", what_en: "Erase what is typed on the command line" },
    Entry { vi: "chuyển đến thư mục <tên>", en: "move to <name>", what_vi: "Tìm thư mục theo tên rồi mở lại trợ lý ở đó", what_en: "Find a folder by name and reopen the agent there" },
    Entry { vi: "phóng to / thu nhỏ lại", en: "full screen / exit full screen", what_vi: "Bật hoặc thoát toàn màn hình", what_en: "Enter or leave full screen" },
    Entry { vi: "ẩn đi / nổi lên", en: "hide / on top", what_vi: "Thu nhỏ cửa sổ / đưa lên trên cùng", what_en: "Minimize / bring to front" },
    Entry { vi: "đóng phiên", en: "close session", what_vi: "Đóng terminal", what_en: "Close the terminal" },
    Entry { vi: "tiếng Việt / tiếng Anh", en: "Vietnamese / English", what_vi: "Đổi ngôn ngữ", what_en: "Switch language" },
];
