import SwiftUI

/// Biểu tượng trên thanh menu (hiện ở mọi Desktop): trạng thái và các cài đặt hay dùng, thao tác nhanh không cần mở cửa sổ.
struct MenuBarMenu: View {
    @Bindable var brain: Brain

    var body: some View {
        // Trạng thái (chỉ đọc): Jarvis đang nghe / đang nói / đang xử lý / mic tắt.
        Label(statusText, systemImage: brain.phase.symbol)
        Text(brain.tr("Micro: ", "Mic: ") + (brain.micInUse.map { "\($0.name) · \($0.kindLabel(brain.lang == .vi))" } ?? brain.tr("không có", "none")))
        Text(brain.tr("Ngôn ngữ: ", "Language: ") + brain.lang.label)
        Text(brain.sessionRunning ? brain.tr("Phiên: \(brain.agent.title) đang chạy", "Session: \(brain.agent.title) running")
                                  : brain.tr("Chưa có phiên", "No session"))
        if let e = brain.errorText { Text("⚠︎ " + e) }

        Divider()
        Button(brain.tr("Hiện JarvisTerminal", "Show JarvisTerminal")) { brain.bringToFront() }
            .keyboardShortcut("j")
        Toggle(brain.tr("Bật micro", "Microphone on"), isOn: Binding(get: { brain.listeningEnabled }, set: { _ in brain.toggleListening() }))
        Toggle(brain.tr("Tắt tiếng giọng đọc", "Mute voice"), isOn: $brain.muted)
        Button(brain.tr("Đọc lại câu trả lời", "Repeat last answer")) { brain.repeatLast() }
        Button(brain.tr("Dừng đọc", "Stop speaking")) { brain.stopSpeaking() }

        Divider()
        Menu(brain.tr("Ngôn ngữ", "Language")) {
            ForEach(Lang.allCases) { l in
                Toggle(l.label, isOn: Binding(get: { brain.lang == l }, set: { if $0 { brain.lang = l } }))
                    .disabled(!brain.offlineLangs.contains(l))
            }
        }
        Menu(brain.tr("Micro", "Microphone")) {
            Toggle(brain.tr("Tự động (theo macOS)", "Automatic (macOS default)"),
                   isOn: Binding(get: { brain.micUID.isEmpty }, set: { if $0 { brain.micUID = "" } }))
            ForEach(brain.micInputs) { d in
                Toggle("\(d.name) (\(d.kindLabel(brain.lang == .vi)))",
                       isOn: Binding(get: { brain.micUID == d.uid }, set: { if $0 { brain.micUID = d.uid } }))
            }
        }
        Menu(brain.tr("Giọng đọc", "Voice engine")) {
            Toggle(brain.tr("Hệ thống macOS", "macOS system"),
                   isOn: Binding(get: { brain.ttsEngine == .system }, set: { if $0 { brain.ttsEngine = .system } }))
            Toggle(brain.tr("VieNeu (cục bộ, tự nhiên)", "VieNeu (local, natural)"),
                   isOn: Binding(get: { brain.ttsEngine == .local }, set: { if $0 { brain.ttsEngine = .local } }))
                .disabled(!VoiceServer.installed)
        }
        Menu(brain.tr("Giao diện", "Theme")) {
            ForEach(Brain.Theme.allCases) { t in
                Toggle(themeName(t), isOn: Binding(get: { brain.theme == t }, set: { if $0 { brain.theme = t } }))
            }
        }
        Toggle(brain.tr("Ngắt lời bằng giọng nói", "Interrupt by voice"), isOn: $brain.bargeIn)
        Toggle(brain.tr("Báo khi CLI hỏi xác nhận / làm xong", "Alert when the CLI asks or finishes"), isOn: $brain.alertPrompts)

        Divider()
        Button(brain.tr("Cài đặt…", "Settings…")) { brain.openSettings() }
            .keyboardShortcut(",")
        Button(brain.tr("Cài đặt thành phần offline…", "Offline components…")) { brain.bringToFront(); brain.openSetup() }
        Button(brain.tr("Giới thiệu JarvisTerminal", "About JarvisTerminal")) { AppInfo.showAbout() }
        Divider()
        Button(brain.tr("Thoát JarvisTerminal", "Quit JarvisTerminal")) { NSApp.terminate(nil) }
            .keyboardShortcut("q")
    }

    private var statusText: String {
        switch brain.phase {
        case .off: return brain.tr("Mic đang tắt", "Mic is off")
        case .listening: return brain.tr("Đang chờ “Jarvis”", "Waiting for “Jarvis”")
        case .capturing: return brain.tr("Jarvis đang nghe lệnh", "Jarvis is listening")
        case .working: return brain.tr("Đang xử lý", "Working")
        case .speaking: return brain.tr("Jarvis đang nói", "Jarvis is speaking")
        }
    }

    private func themeName(_ t: Brain.Theme) -> String {
        switch t {
        case .system: return brain.tr("Theo hệ thống", "System")
        case .dark: return brain.tr("Tối", "Dark")
        case .light: return brain.tr("Sáng", "Light")
        }
    }
}

/// Biểu tượng trên thanh menu, dựng bằng NSStatusItem độ rộng cố định (MenuBarExtra của SwiftUI dựng lại
/// nút mỗi khi state đổi làm biểu tượng giật qua lại). Chỉ thay ảnh khi trạng thái hiển thị thật sự đổi.
@MainActor final class StatusBarController {
    private let brain: Brain
    private let item = NSStatusBar.system.statusItem(withLength: 28)
    private var shown: MenuBarIcon.Look?

    init(brain: Brain) {
        self.brain = brain
        item.button?.imagePosition = .imageOnly
        item.menu = NSHostingMenu(rootView: MenuBarMenu(brain: brain))
        update()
        observe()
    }

    private func observe() {
        withObservationTracking { _ = brain.trayPhase } onChange: { [weak self] in
            DispatchQueue.main.async { self?.update(); self?.observe() }
        }
    }

    private func update() {
        let look = MenuBarIcon.look(brain.trayPhase)
        guard look != shown else { return }
        shown = look
        item.button?.image = MenuBarIcon.image(look)
        item.button?.toolTip = MenuBarIcon.tooltip(look, brain)
    }
}

/// Ảnh biểu tượng: luôn là ">_" giống icon app (hình không đổi nên không nhảy), thêm chấm màu ở góc dưới phải:
/// xanh lá = đang nghe lệnh, cam = Jarvis đang nói. Mờ = mic tắt.
enum MenuBarIcon {
    enum Look { case off, idle, listening, speaking }

    static func look(_ p: Phase) -> Look {
        switch p {
        case .off: .off
        case .listening, .working: .idle
        case .capturing: .listening
        case .speaking: .speaking
        }
    }

    @MainActor static func tooltip(_ l: Look, _ b: Brain) -> String {
        switch l {
        case .off: b.tr("JarvisTerminal · mic tắt", "JarvisTerminal · mic off")
        case .idle: b.tr("JarvisTerminal · chờ “Jarvis”", "JarvisTerminal · waiting for “Jarvis”")
        case .listening: b.tr("JarvisTerminal · đang nghe", "JarvisTerminal · listening")
        case .speaking: b.tr("JarvisTerminal · đang nói", "JarvisTerminal · speaking")
        }
    }

    private static var cache: [Look: NSImage] = [:]

    static func image(_ look: Look) -> NSImage {
        if let img = cache[look] { return img }
        let dot: NSColor? = switch look {
        case .listening: .systemGreen
        case .speaking: .systemOrange
        default: nil
        }
        // Vẽ lại theo giao diện thanh menu (sáng / tối) vì ảnh có màu không dùng template được.
        let img = NSImage(size: NSSize(width: 22, height: 16), flipped: false) { _ in
            let ink = NSColor.labelColor.withAlphaComponent(look == .off ? 0.4 : 1)
            ink.setStroke(); ink.setFill()
            let chevron = NSBezierPath()
            chevron.move(to: NSPoint(x: 2.5, y: 12.5))
            chevron.line(to: NSPoint(x: 7.5, y: 8))
            chevron.line(to: NSPoint(x: 2.5, y: 3.5))
            chevron.lineWidth = 2; chevron.lineCapStyle = .round; chevron.lineJoinStyle = .round
            chevron.stroke()
            NSBezierPath(roundedRect: NSRect(x: 9.5, y: 2.5, width: 6.5, height: 2), xRadius: 1, yRadius: 1).fill()
            if let dot {
                dot.setFill()
                NSBezierPath(ovalIn: NSRect(x: 15.5, y: 9, width: 6, height: 6)).fill()
            }
            return true
        }
        img.isTemplate = dot == nil
        cache[look] = img
        return img
    }
}
