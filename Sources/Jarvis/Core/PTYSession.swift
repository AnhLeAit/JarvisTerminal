import Foundation
import CJarvis

/// Swift wrapper quanh lõi Rust (PTY + giả lập terminal).
final class PTYSession {
    enum Event {
        case screen(String)   // toàn bộ nội dung đã làm sạch
        case styled(String)   // như screen nhưng có mã màu SGR
        case cursor(line: Int, col: Int, visible: Bool)   // con trỏ: dòng trong `styled`, cột UTF-16
        case speak(String)    // phần mới nên đọc
        case exit
    }

    private var handle: OpaquePointer?
    private let sendQueue = DispatchQueue(label: "jarvis.pty.send")
    let onEvent: (Event) -> Void

    init?(command: String, cwd: String, onEvent: @escaping (Event) -> Void) {
        self.onEvent = onEvent
        let callback: JvCallback = { user, kind, text in
            guard let user else { return }
            let me = Unmanaged<PTYSession>.fromOpaque(user).takeUnretainedValue()
            let s = text.map { String(cString: $0) } ?? ""
            let ev: Event
            switch Int(kind) {
            case Int(JV_EV_SCREEN): ev = .screen(s)
            case Int(JV_EV_SPEAK): ev = .speak(s)
            case Int(JV_EV_STYLED): ev = .styled(s)
            case Int(JV_EV_CURSOR):
                let p = s.split(separator: " ").compactMap { Int($0) }
                guard p.count == 3 else { return }
                ev = .cursor(line: p[0], col: p[1], visible: p[2] != 0)
            default: ev = .exit
            }
            DispatchQueue.main.async { me.onEvent(ev) }
        }
        // Giữ self sống đến hết chương trình để callback từ luồng Rust luôn an toàn.
        let user = Unmanaged.passRetained(self).toOpaque()
        guard let h = jv_start(command, cwd, callback, user) else {
            Unmanaged<PTYSession>.fromOpaque(user).release()
            return nil
        }
        handle = h
    }

    /// Dán văn bản vào CLI và nhấn Enter.
    func send(_ text: String, enter: Bool = true) {
        sendQueue.async { [weak self] in
            guard let h = self?.handle else { return }
            jv_send(h, text, enter ? 1 : 0)
        }
    }

    /// Dán chữ: dùng bracketed paste nếu CLI bật (xem `jv_paste`).
    func paste(_ text: String) {
        sendQueue.async { [weak self] in
            guard let h = self?.handle else { return }
            jv_paste(h, text)
        }
    }

    /// Chương trình đang chạy phía trước trong terminal (xem `jv_foreground` ở lõi).
    struct Foreground: Decodable {
        var cwd: String?
        var program: String?
        var shell: Bool
    }

    /// Thư mục và chương trình đang chạy phía trước (shell sau khi cd, trợ lý, nano…). nil nếu không biết.
    func foreground() -> Foreground? {
        let json = sendQueue.sync { handle.flatMap { coreString(jv_foreground($0)) } }
        return json.flatMap { try? JSONDecoder().decode(Foreground.self, from: Data($0.utf8)) }
    }

    /// Lăn chuột `count` nấc (dương = lên). Chương trình đang bắt chuột (vd Claude Code ở màn hình phụ) thì gửi vào nó
    /// và trả true; false thì khung terminal tự cuộn lịch sử như thường. `count` = 0 chỉ hỏi.
    func wheel(_ count: Int) -> Bool {
        sendQueue.sync { handle.map { jv_wheel($0, count > 0 ? 1 : 0, Int32(clamping: abs(count))) != 0 } ?? false }
    }

    func sendKey(_ bytes: [UInt8]) {
        sendQueue.async { [weak self] in
            guard let h = self?.handle else { return }
            bytes.withUnsafeBufferPointer { jv_send_raw(h, $0.baseAddress, $0.count) }
        }
    }

    /// Đặt số cột và số hàng của terminal cho vừa khung (cỡ chữ hoặc cỡ cửa sổ đổi).
    func resize(cols: Int, rows: Int) {
        sendQueue.async { [weak self] in
            guard let h = self?.handle else { return }
            jv_resize_rows(h, UInt16(clamping: cols), UInt16(clamping: rows))
        }
    }

    func stop() {
        sendQueue.sync {
            if let h = handle { jv_stop(h) }
            handle = nil
        }
    }
}
