import AppKit

/// Một tab terminal: phiên PTY, màn hình, trợ lý và thư mục riêng. Micro, loa, cài đặt và panel file dùng chung (ở `Brain`).
/// `Brain` đọc / ghi các thuộc tính phiên qua tab đang mở (`Brain.tab`), nên giọng nói và phím luôn điều khiển tab đó.
@MainActor @Observable final class TerminalTab: Identifiable {
    let id = UUID()
    var agent: Agent
    var workingDir: String
    var session: PTYSession?
    var sessionRunning = false
    /// Lệnh đang gõ ở ô nhập của tab (lúc chưa có phiên); mỗi tab một ô riêng, nằm trong khung terminal của tab.
    var manualInput = ""
    /// Terminal thường (không chạy trợ lý): mở khi gõ lệnh bất kỳ ở ô nhập lúc chưa có phiên.
    var isShell = false
    /// Chương trình khác đang chạy trong terminal (vd "nano", "htop"), không phải shell hay trợ lý: hiện trên tên tab.
    var program: String?
    /// Lúc mở phiên: vài giây đầu shell còn đang khởi động / chưa chạy trợ lý, chưa đọc chương trình phía trước.
    @ObservationIgnored var startedAt = Date.distantPast
    var screenText = ""
    var styledRuns: [ANSI.Run] = [] { didSet { styledVersion &+= 1 } }
    @ObservationIgnored private var styledVersion = 0
    @ObservationIgnored private var attrCache: (key: AttrKey, value: NSAttributedString)?
    private struct AttrKey: Equatable { var version: Int; var dark: Bool; var fg: NSColor; var bg: NSColor; var size: CGFloat }
    /// Chữ có màu cho khung terminal. Nhớ kết quả: con trỏ di chuyển (vẽ lại view) mà chữ không đổi thì không dựng lại.
    func attributed(dark: Bool, fg: NSColor, bg: NSColor, size: CGFloat) -> NSAttributedString {
        let key = AttrKey(version: styledVersion, dark: dark, fg: fg, bg: bg, size: size)
        if let c = attrCache, c.key == key { return c.value }
        let v = ANSI.attributed(ns: styledRuns, dark: dark, fg: fg, bg: bg, size: size)
        attrCache = (key, v)
        return v
    }
    /// Cỡ chữ riêng của tab (⌘+ / ⌘− / chụm hai ngón chỉ đổi tab đang gõ). Tab mới lấy cỡ vừa chỉnh gần nhất.
    var zoom = min(4, max(0.5, UserDefaults.standard.object(forKey: "termZoom") as? Double ?? 1.0))
    /// Tab nền: CLI đang hỏi hoặc vừa xong việc. Xoá khi mở tab.
    var attention = false
    /// Mã phiên (duy nhất trên mọi tab): bỏ qua sự kiện muộn của phiên cũ.
    @ObservationIgnored var gen = 0
    /// Con trỏ thật của terminal. Được theo dõi để ←/→ (chỉ con trỏ đổi, chữ giữ nguyên) vẫn vẽ lại con trỏ ngay.
    var termCursor: (line: Int, col: Int, visible: Bool)?
    /// Số cột vừa khung hiện tại (theo cỡ chữ và độ rộng); gửi cho PTY mỗi khi đổi.
    @ObservationIgnored var cols = 110
    /// Số hàng vừa chiều cao khung (gửi cho PTY cùng số cột).
    @ObservationIgnored var rows = 50
    @ObservationIgnored var typed = 0
    @ObservationIgnored var lastScreenAt = Date.distantPast
    // Tự duyệt (xem `Brain.scheduleAutoApprove`).
    @ObservationIgnored var approveTask: Task<Void, Never>?
    @ObservationIgnored var lastApproveAt = Date.distantPast
    @ObservationIgnored var approveMove: (at: Date, screen: String)?
    // Báo khi CLI hỏi / xong việc (xem `Brain.watchScreen`).
    @ObservationIgnored var watchTask: Task<Void, Never>?
    @ObservationIgnored var alertedPrompt = ""
    @ObservationIgnored var watchFinish = false

    init(agent: Agent, workingDir: String) {
        self.agent = agent
        self.workingDir = workingDir
    }

    var dirName: String { URL(fileURLWithPath: workingDir).lastPathComponent }
    /// Đang chạy trợ lý: "Kiro • JarvisTerminal"; chưa chạy: tên thư mục.
    var title: String { sessionRunning ? "\(program ?? (isShell ? "Terminal" : agent.title)) • \(dirName)" : dirName }

    func stop() {
        approveTask?.cancel(); approveTask = nil
        watchTask?.cancel(); watchTask = nil
        session?.stop(); session = nil
        sessionRunning = false
    }
}
