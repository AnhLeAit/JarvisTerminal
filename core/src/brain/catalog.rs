//! Danh sách lệnh hiện trong bảng "Lệnh giọng nói" (và dạy cách gọi riêng). Lệnh mở từng trợ lý do app thêm vào đầu danh sách.

use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Entry {
    pub id: &'static str,
    pub vi: &'static str,
    pub en: &'static str,
    pub what_vi: &'static str,
    pub what_en: &'static str,
}

const fn e(id: &'static str, vi: &'static str, en: &'static str, what_vi: &'static str, what_en: &'static str) -> Entry {
    Entry { id, vi, en, what_vi, what_en }
}

pub const COMMANDS: &[Entry] = &[
    e("up", "lên", "up", "Phím ↑ (thêm “3 lần” để lặp)", "Arrow ↑ (add “3 times” to repeat)"),
    e("down", "xuống", "down", "Phím ↓", "Arrow ↓"),
    e("left", "trái", "left", "Phím ←", "Arrow ←"),
    e("right", "phải", "right", "Phím →", "Arrow →"),
    e("enter", "gõ enter / nhấn enter / bấm xác nhận", "press enter / hit enter", "Nhấn Enter (phải có “gõ / nhấn / bấm” phía trước)", "Press Enter (needs “press / hit” first)"),
    e("esc", "huỷ / escape", "escape / esc", "Nhấn Esc", "Press Esc"),
    e("tab", "tab", "tab", "Nhấn Tab", "Press Tab"),
    e("shift-tab", "shift tab", "shift tab", "Nhấn Shift+Tab (đổi chế độ)", "Press Shift+Tab (switch mode)"),
    e("space", "dấu cách / space", "space", "Nhấn Space", "Press Space"),
    e("backspace", "xoá / backspace", "backspace / delete", "Xoá 1 ký tự", "Delete one character"),
    e("ctrl-c", "ngắt / control C", "control C / interrupt", "Nhấn Ctrl+C (lần hai liền nhau sẽ hỏi trước, vì có thể thoát trợ lý)", "Press Ctrl+C (asks first if repeated, since it may quit the agent)"),
    e("yes", "có / đồng ý / cho phép", "yes / allow", "Trả lời “có” khi trợ lý đang hỏi (chọn mục Yes, hoặc gõ y + Enter)", "Answer yes when the agent asks (picks Yes, or types y + Enter)"),
    e("no", "không / từ chối", "no / deny", "Trả lời “không” khi trợ lý đang hỏi (chọn mục No, hoặc gõ n + Enter)", "Answer no when the agent asks (picks No, or types n + Enter)"),
    e("digit:1", "số 1 / một", "number 1 / one", "Gõ 1 (chọn mục trong menu; nói được 1…9)", "Type 1 (pick a menu item; 1…9 work)"),
    e("digit:2", "số 2 / hai", "number 2 / two", "Gõ 2", "Type 2"),
    e("digit:3", "số 3 / ba", "number 3 / three", "Gõ 3", "Type 3"),
    e("stop", "dừng / dừng lại / ngừng", "stop", "Dừng đọc; nếu trợ lý đang làm việc thì gửi Esc để nó dừng", "Stop reading; if the agent is working, send Esc to stop it"),
    e("silence", "im lặng / thôi / được rồi", "be quiet / silence / enough", "Chỉ dừng đọc, không đụng tới trợ lý", "Stop reading only, leave the agent alone"),
    e("do-it", "làm đi / cứ làm đi / làm theo gợi ý", "do it / go ahead", "Nhấn Tab rồi Enter để làm theo gợi ý của trợ lý, và đọc lại gợi ý đó", "Press Tab then Enter to follow the agent's suggestion, and read it back"),
    e("status", "đọc tình trạng / trạng thái / tình hình / mấy dòng cuối / sao rồi / xong chưa", "how is it going / status", "Đọc 5 dòng cuối của terminal", "Read the last 5 terminal lines"),
    e("read-all", "đọc hết / đọc toàn bộ", "read all / read everything", "Đọc toàn bộ câu trả lời gần nhất (không chỉ 5 dòng cuối)", "Read the whole last answer (not just the last 5 lines)"),
    e("faster", "đọc nhanh lên", "faster", "Tăng tốc độ đọc", "Speak faster"),
    e("slower", "đọc chậm lại", "slower", "Giảm tốc độ đọc", "Speak slower"),
    e("mute", "tắt tiếng / mute đi", "mute", "Tắt tiếng giọng đọc", "Mute the reading voice"),
    e("unmute", "bật tiếng / mở loa", "unmute", "Bật lại tiếng", "Unmute"),
    e("auto-approve-on", "bật tự duyệt", "auto approve on", "Khi Kiro hỏi quyền: tự tạo luật tin cả công cụ", "When Kiro asks for approval: create a rule trusting the whole tool"),
    e("auto-approve-off", "tắt tự duyệt", "auto approve off", "Tắt tự duyệt, Kiro hỏi quyền thì tự bạn chọn", "Turn auto approve off"),
    e("louder", "nói to lên / tăng âm lượng", "louder / volume up", "Tăng âm lượng giọng đọc", "Raise the reading volume"),
    e("quieter", "nói nhỏ lại / giảm âm lượng", "quieter / volume down", "Giảm âm lượng giọng đọc", "Lower the reading volume"),
    e("repeat", "đọc lại / nhắc lại", "repeat / read again", "Đọc lại kết quả gần nhất", "Read the last result again"),
    e("lang:vi", "tiếng Việt", "Vietnamese", "Nhận dạng tiếng Việt", "Recognize Vietnamese"),
    e("lang:en", "tiếng Anh", "English", "Nhận dạng tiếng Anh", "Recognize English"),
    e("ping", "nói gì đi / có đó không", "say something / are you there", "Jarvis trả lời “Xếp cần gì, tôi sẵn sàng” rồi nghe lệnh ngay", "Jarvis answers “I'm listening, sir” and listens right away"),
    e("wake", "Jarvis (tên gọi)", "Jarvis (wake word)", "Dạy tên gọi: bấm rồi nói “Jarvis” theo giọng của bạn; chữ bộ nhận dạng nghe ra sẽ dùng để đánh thức Jarvis", "Teach the wake word: click, then say “Jarvis” your way; what the recognizer hears becomes a wake word"),
    e("front", "lại đây / chạy lại đây / nổi lên / on top", "come here / on top / where are you", "Đưa cửa sổ app sang màn hình (desktop) bạn đang dùng và nổi lên trên mọi cửa sổ", "Bring the app window to the desktop you're on, above all other windows"),
    e("fullscreen", "phóng to / toàn màn hình / full screen", "full screen / maximize", "Phóng cửa sổ app lên toàn màn hình", "Make the app window full screen"),
    e("unfullscreen", "thu nhỏ lại / thoát toàn màn hình", "exit full screen", "Thoát chế độ toàn màn hình", "Leave full screen"),
    e("clear-line", "xoá đi / xoá hết / xoá sạch", "delete all / clear line", "Xoá hết phần đang gõ dở trên dòng lệnh", "Erase everything typed on the command line"),
    e("typing-off", "thôi gõ / hết gõ", "stop typing", "Tắt chế độ gõ: câu nói lại phải có “gõ” mới gửi cho trợ lý", "Turn off typing mode: spoken sentences need “type” again"),
    e("hide", "ẩn đi / trốn đi", "hide / go away / minimize", "Thu nhỏ cửa sổ app", "Minimize the app window"),
    e("close", "đóng phiên", "close session", "Đóng terminal (hỏi trước)", "Close the terminal (asks first)"),
];
