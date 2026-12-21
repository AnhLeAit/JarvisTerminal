import SwiftUI

/// Một cửa sổ JarvisTerminal phụ (⌘N): shell riêng, không gắn giọng nói.
/// Giọng nói và trợ lý vẫn chỉ điều khiển phiên ở cửa sổ chính.
@MainActor @Observable final class ExtraTerminal {
    var runs: [ANSI.Run] = []
    var focusTick = 0
    var zoom = 1.0
    @ObservationIgnored var cols = 110
    var composing = ""
    /// Con trỏ thật của shell (dòng trong `runs`, cột UTF-16).
    var cursor: (line: Int, col: Int, visible: Bool)?
    var onExit: () -> Void = {}
    let cwd: String
    @ObservationIgnored weak var window: NSWindow?
    @ObservationIgnored private var session: PTYSession?

    init(cwd: String) {
        self.cwd = cwd
        session = PTYSession(command: "\"$SHELL\" -i", cwd: cwd) { [weak self] ev in
            MainActor.assumeIsolated { self?.handle(ev) }
        }
    }

    var running: Bool { session != nil }

    private func handle(_ ev: PTYSession.Event) {
        switch ev {
        case .styled(let t): runs = ANSI.parse(t)
        case .cursor(let line, let col, let visible): cursor = (line, col, visible)
        case .exit: session = nil; onExit()
        default: break
        }
    }

    func resize(cols: Int, rows: Int) { session?.resize(cols: cols, rows: rows) }

    func stop() { session?.stop(); session = nil }

    /// Lăn chuột: gửi vào chương trình nếu nó đang bắt chuột (xem `PTYSession.wheel`).
    func wheel(_ n: Int) -> Bool { session?.wheel(n) ?? false }

    func key(_ e: NSEvent) {
        guard let session else { NSSound.beep(); return }
        let f = e.modifierFlags.intersection([.command, .control, .option, .shift])
        if f.contains(.command) {
            if e.keyCode == 123 || e.keyCode == 124 { session.sendKey([e.keyCode == 123 ? 1 : 5]) }
            else if e.keyCode == 126 || e.keyCode == 125 {
                // ⌘↑ / ⌘↓: về đầu / cuối toàn bộ nội dung đang soạn.
                let down = e.keyCode == 125
                let lines = runs.map(\.text).joined().components(separatedBy: "\n")
                let rows = cursor.flatMap { $0.visible ? Brain.rowsToEdge(lines: lines, cursorLine: $0.line, down: down) : nil } ?? 0
                for _ in 0..<rows { session.sendKey(down ? [27, 91, 66] : [27, 91, 65]) }
                session.sendKey([down ? 5 : 1])
            }
            else if e.charactersIgnoringModifiers == "v", let t = NSPasteboard.general.string(forType: .string) {
                session.paste(t)
            }
            return
        }
        var bytes: [UInt8]?
        switch e.keyCode {
        case 36 where f.contains(.shift), 76 where f.contains(.shift): bytes = [10]   // Shift+Enter: xuống dòng, không thực thi
        case 36, 76: bytes = [13]
        case 51: bytes = [127]
        case 117: bytes = [27, 91, 51, 126]
        case 48: bytes = f.contains(.shift) ? [27, 91, 90] : [9]
        case 53: bytes = [27]
        case 126: bytes = [27, 91, 65]
        case 125: bytes = [27, 91, 66]
        case 124: bytes = f.contains(.option) ? [27, 102] : [27, 91, 67]   // ⌥→: sang từ sau (ESC f)
        case 123: bytes = f.contains(.option) ? [27, 98] : [27, 91, 68]    // ⌥←: về từ trước (ESC b)
        case 115: bytes = [27, 91, 72]
        case 119: bytes = [27, 91, 70]
        default:
            if f.contains(.control), let c = e.charactersIgnoringModifiers?.lowercased().unicodeScalars.first,
               (97...122).contains(c.value) {
                bytes = [UInt8(c.value - 96)]
            } else if let s = e.characters, !s.isEmpty,
                      !s.unicodeScalars.contains(where: { $0.value < 32 || (0xF700...0xF8FF).contains($0.value) }) {
                bytes = Array(s.utf8)
            }
        }
        if let bytes { session.sendKey(bytes) }
    }

    func text(_ text: String, deleting: Int) {
        guard let session else { return }
        let bytes = [UInt8](repeating: 127, count: deleting) + Array(text.utf8)
        if !bytes.isEmpty { session.sendKey(bytes) }
    }

    /// ⌘X / Delete trên vùng chọn: chỉ phần nằm trên dòng của con trỏ; tới cuối đoạn rồi Backspace theo số ký tự.
    func cut(_ range: NSRange) {
        let lines = runs.map(\.text).joined().components(separatedBy: "\n")
        if let session, let c = cursor, c.visible, let m = Brain.multiLineCut(lines: lines, range: range, cursorLine: c.line) {
            if m.cursorAtStart { for _ in 0..<m.count { session.sendKey([27, 91, 67]) } }
            for _ in 0..<m.count { session.sendKey([127]) }
            focusTick += 1
            return
        }
        guard let session, let c = cursor, c.visible, c.line < lines.count,
              let sel = Brain.cutSelection(lines: lines, range: range, cursorLine: c.line), sel.line == c.line else {
            NSSound.beep(); return
        }
        let ns = lines[sel.line] as NSString
        func chars(_ u: Int) -> Int { (ns.substring(to: min(max(0, u), ns.length)) as String).count }
        let n = chars(sel.hi) - chars(sel.lo)
        guard n > 0 else { NSSound.beep(); return }
        // Con trỏ có thể nằm sau phần chữ (dấu cách cuối dòng đã bị bỏ khi hiển thị).
        let from = c.col > ns.length ? (lines[sel.line] as String).count + (c.col - ns.length) : chars(c.col)
        let to = chars(sel.hi)
        for _ in 0..<min(300, abs(to - from)) { session.sendKey(to > from ? [27, 91, 67] : [27, 91, 68]) }
        for _ in 0..<min(n, 2000) { session.sendKey([127]) }
        focusTick += 1
    }

    func send(_ bytes: [UInt8]) { session?.sendKey(bytes); focusTick += 1 }

    func paste(_ urls: [URL]) {
        guard let session, !urls.isEmpty else { return }
        session.send(urls.map { " '" + $0.path.replacingOccurrences(of: "'", with: "'\\''") + "'" }.joined(), enter: false)
        focusTick += 1
    }
}

/// Cửa sổ JarvisTerminal phụ: cùng giao diện với cửa sổ chính (nền aurora, khung terminal bo góc, hàng phím nhanh).
struct ExtraTerminalView: View {
    @Bindable var term: ExtraTerminal
    var brain: Brain
    let number: Int
    @Environment(\.colorScheme) private var scheme

    private var colors: TermColors { TermColors(hex: brain.terminalBg, scheme: scheme) }
    private var bg: Color { colors.bg }
    private var fg: Color { colors.fg }
    private let keys: [(String, [UInt8])] = [("↑", [27, 91, 65]), ("↓", [27, 91, 66]), ("⏎", [13]), ("Esc", [27]), ("y", [121]), ("n", [110]), ("^C", [3])]

    var body: some View {
        VStack(spacing: 12) {
            HStack(spacing: 10) {
                Image(systemName: "terminal.fill").font(.system(size: 15, weight: .semibold))
                Text("JarvisTerminal").font(.system(size: 15, weight: .semibold, design: .rounded))
                Spacer(minLength: 0)
                HStack(spacing: 7) {
                    Circle().fill(term.running ? .green : .gray).frame(width: 8, height: 8)
                    Text(brain.tr("Cửa sổ \(number)", "Window \(number)")).font(.system(size: 12, weight: .medium))
                }
                .padding(.horizontal, 11).padding(.vertical, 6)
                .glassEffect(.regular, in: .capsule)
            }
            .padding(.leading, 64)      // chừa chỗ cho ba nút đèn giao thông
            .contentShape(Rectangle())
            .onTapGesture(count: 2) { term.window?.toggleFullScreen(nil); term.focusTick += 1 }
            VStack(spacing: 0) {
                GeometryReader { geo in
                    let fs = min(15, max(8, (geo.size.width - 28) / (110 * 0.602))) * term.zoom
                    TerminalTextView(
                        text: ANSI.attributed(ns: term.runs, dark: colors.dark, fg: NSColor(fg), bg: NSColor(bg), size: fs),
                        focusTick: term.focusTick,
                        onKey: { term.key($0) },
                        onCut: { term.cut($0) },
                        onFiles: { term.paste($0) },
                        onText: { term.text($0, deleting: $1) },
                        onZoom: { term.zoom = min(4, max(0.5, term.zoom * (1 + Double($0)))) },
                        onCompose: { term.composing = $0 },
                        onWheel: { term.wheel($0) },
                        cursor: term.cursor,
                        editCursor: ANSI.editCursor(runs: term.runs, cursor: term.cursor))
                    .onChange(of: [TerminalTextView.cols(width: geo.size.width, fs: fs), TerminalTextView.rows(height: geo.size.height, fs: fs)],
                              initial: true) { _, v in
                        term.cols = v[0]
                        term.resize(cols: v[0], rows: v[1])
                    }
                    .overlay(alignment: .bottomLeading) {
                        if !term.composing.isEmpty {
                            Text(term.composing)
                                .font(.system(size: 14, design: .monospaced)).underline()
                                .padding(.horizontal, 8).padding(.vertical, 4)
                                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 6))
                                .padding(10)
                                .allowsHitTesting(false)
                        }
                    }
                    // Hiệu ứng phím hiện giữa vùng terminal của cửa sổ này.
                    .overlay {
                        ZStack { ForEach(brain.flashes.filter { $0.window != nil && $0.window === term.window }) { KeyBadge(flash: $0) } }
                            .allowsHitTesting(false)
                    }
                }
                Divider().opacity(0.3)
                HStack(spacing: 8) {
                    Text(term.cwd).font(.system(size: 11)).foregroundStyle(fg.opacity(0.45))
                        .lineLimit(1).truncationMode(.head)
                    Spacer(minLength: 0)
                    ForEach(keys, id: \.0) { k in
                        Button(k.0) { term.send(k.1) }
                            .buttonStyle(.plain)
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .padding(.horizontal, 7).padding(.vertical, 3)
                            .background(fg.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
                            .foregroundStyle(fg)
                    }
                }
                .padding(.horizontal, 14).padding(.vertical, 9)
            }
            .background(bg.opacity(brain.terminalAlpha), in: RoundedRectangle(cornerRadius: 22))
            .overlay(RoundedRectangle(cornerRadius: 22).strokeBorder(fg.opacity(0.12)))
            .clipShape(RoundedRectangle(cornerRadius: 22))
        }
        .padding(.horizontal, 16).padding(.top, 10).padding(.bottom, 14)
        .frame(minWidth: 520, minHeight: 360)
        .background { Aurora(phase: .off, level: 0).opacity(0.96).ignoresSafeArea() }
        .task { term.focusTick += 1 }
    }
}

enum ExtraTerminalWindow {
    private static var open: [ObjectIdentifier: (NSWindow, ExtraTerminal)] = [:]
    private static var count = 0      // đánh số cửa sổ phụ (cửa sổ chính là số 1)

    /// Mở thêm một cửa sổ terminal mới ở thư mục làm việc hiện tại.
    @MainActor static func create(brain: Brain) {
        let term = ExtraTerminal(cwd: brain.workingDir)
        guard term.running else { NSSound.beep(); return }
        count += 1
        let w = NSWindow(contentViewController: NSHostingController(rootView: ExtraTerminalView(term: term, brain: brain, number: count + 1)))
        w.title = "JarvisTerminal"
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        w.titlebarAppearsTransparent = true
        w.titleVisibility = .hidden
        w.isMovableByWindowBackground = true
        w.collectionBehavior.insert(.fullScreenPrimary)
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 760, height: 520))
        term.window = w
        if let main = NSApp.windows.first(where: { $0.canBecomeMain && $0.isVisible }) {
            // Xếp lệch dần để các cửa sổ không chồng khít lên nhau.
            let n = CGFloat(open.count + 1) * 26
            w.setFrameTopLeftPoint(NSPoint(x: main.frame.maxX + 12 - n, y: main.frame.maxY - n))
        } else { w.center() }
        let id = ObjectIdentifier(w)
        open[id] = (w, term)
        term.onExit = { [weak w] in w?.close() }
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: w, queue: .main) { _ in
            MainActor.assumeIsolated { open[id]?.1.stop(); open[id] = nil }
        }
        NSApp.activate(ignoringOtherApps: true)
        w.makeKeyAndOrderFront(nil)
    }
}
