import SwiftUI

extension Phase {
    var colors: [Color] {
        switch self {
        case .off: return [.gray, .gray.opacity(0.6), .white.opacity(0.5)]
        case .listening: return [.cyan, .blue, .indigo]
        case .capturing: return [.mint, .green, .teal]
        case .working: return [.purple, .orange, .pink]
        case .speaking: return [.pink, .orange, .yellow]
        }
    }

    @MainActor func title(_ b: Brain) -> String {
        switch self {
        case .off: return b.tr("Đang tắt mic", "Mic is off")
        case .listening: return b.tr("Nói “Jarvis” để đánh thức", "Say “Jarvis” to wake me")
        case .capturing: return b.tr("Đang nghe…", "Listening…")
        case .working: return b.tr("Đang xử lý…", "Working…")
        case .speaking: return b.tr("Đang đọc…", "Speaking…")
        }
    }

    var symbol: String {
        switch self {
        case .off: return "mic.slash"
        case .listening: return "waveform"
        case .capturing: return "mic.fill"
        case .working: return "sparkles"
        case .speaking: return "speaker.wave.2.fill"
        }
    }
}

/// Màu nền + chữ của terminal. Nền do người dùng chọn (hex) hoặc đen / trắng theo giao diện;
/// chữ sáng hay tối theo độ sáng của nền để luôn đọc được.
struct TermColors {
    let bg: Color
    let fg: Color
    /// Nền tối: dùng bảng màu ANSI cho nền tối.
    let dark: Bool

    init(hex: String, scheme: ColorScheme) {
        if let c = NSColor(hex: hex) {
            dark = c.luminance < 0.5
            bg = Color(nsColor: c)
        } else {
            dark = scheme == .dark
            bg = dark ? .black : .white
        }
        fg = dark ? Color(white: 0.92) : Color(white: 0.08)
    }

    /// Màu có sẵn ("" = theo giao diện sáng / tối).
    static let presets: [(hex: String, vi: String, en: String)] = [
        ("", "Theo giao diện", "Match appearance"),
        ("#000000", "Đen", "Black"),
        ("#1E1E1E", "Xám đậm", "Charcoal"),
        ("#282A36", "Tím than", "Midnight"),
        ("#002B36", "Xanh đêm", "Deep teal"),
        ("#0C2340", "Xanh navy", "Navy"),
        ("#FDF6E3", "Giấy cũ", "Paper"),
        ("#FFFFFF", "Trắng", "White"),
    ]
}

extension NSColor {
    /// "#RRGGBB" → màu sRGB; nil nếu chuỗi rỗng / sai.
    convenience init?(hex: String) {
        var s = hex.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
        self.init(srgbRed: CGFloat((v >> 16) & 0xFF) / 255, green: CGFloat((v >> 8) & 0xFF) / 255,
                  blue: CGFloat(v & 0xFF) / 255, alpha: 1)
    }

    var hexString: String {
        guard let c = usingColorSpace(.sRGB) else { return "" }
        func b(_ x: CGFloat) -> Int { Int((min(max(x, 0), 1) * 255).rounded()) }
        return String(format: "#%02X%02X%02X", b(c.redComponent), b(c.greenComponent), b(c.blueComponent))
    }

    var luminance: CGFloat {
        guard let c = usingColorSpace(.sRGB) else { return 0 }
        return 0.2126 * c.redComponent + 0.7152 * c.greenComponent + 0.0722 * c.blueComponent
    }
}

/// Chọn màu nền terminal: ô màu có sẵn + bảng màu tuỳ ý.
struct TerminalBgPicker: View {
    @Bindable var brain: Brain
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        HStack(spacing: 6) {
            ForEach(TermColors.presets, id: \.hex) { p in
                swatch(p.hex).help(brain.tr(p.vi, p.en))
            }
            // Bảng màu tuỳ ý: tự mở để đặt ở giữa màn hình (ColorPicker của SwiftUI mở ở chỗ cũ, lung tung).
            Button {
                ColorPanelProxy.shared.open(color: NSColor(TermColors(hex: brain.terminalBg, scheme: scheme).bg)) { c in
                    brain.terminalBg = c.hexString
                }
            } label: {
                ZStack {
                    Circle().fill(AngularGradient(colors: [.red, .yellow, .green, .cyan, .blue, .purple, .red], center: .center))
                    Circle().strokeBorder(.primary.opacity(0.25), lineWidth: 1)
                }
                .frame(width: 20, height: 20)
                .padding(2)
                .overlay(Circle().strokeBorder(isCustom ? Color.accentColor : .clear, lineWidth: 2))
                .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .help(brain.tr("Màu khác…", "Other color…"))
        }
    }

    /// Màu đang dùng không nằm trong các ô có sẵn.
    private var isCustom: Bool {
        !TermColors.presets.contains { $0.hex == brain.terminalBg.uppercased() }
    }

    private func swatch(_ hex: String) -> some View {
        let selected = brain.terminalBg.uppercased() == hex
        return Button {
            ColorPanelProxy.shared.close()   // chọn ô có sẵn: đóng bảng màu tuỳ ý nếu đang mở
            brain.terminalBg = hex
        } label: {
            ZStack {
                if hex.isEmpty {
                    // "Theo giao diện": nửa đen nửa trắng.
                    Circle().fill(.white)
                    Circle().trim(from: 0.25, to: 0.75).fill(.black)
                } else {
                    Circle().fill(TermColors(hex: hex, scheme: scheme).bg)
                }
                Circle().strokeBorder(.primary.opacity(0.25), lineWidth: 1)
            }
            .frame(width: 20, height: 20)
            .padding(2)
            .overlay(Circle().strokeBorder(selected ? Color.accentColor : .clear, lineWidth: 2))
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
    }
}

/// Mở bảng màu của macOS ở chính giữa màn hình đang có cửa sổ app, báo màu mới mỗi lần đổi.
final class ColorPanelProxy: NSObject {
    static let shared = ColorPanelProxy()
    private var onChange: ((NSColor) -> Void)?

    func open(color: NSColor, onChange: @escaping (NSColor) -> Void) {
        let p = NSColorPanel.shared
        // Gỡ target trước khi đặt màu ban đầu để không báo nhầm một lần đổi màu.
        p.setTarget(nil)
        p.setAction(nil)
        p.showsAlpha = false
        p.isContinuous = true
        p.color = color
        self.onChange = onChange
        p.setTarget(self)
        p.setAction(#selector(changed(_:)))
        let screen = NSApp.keyWindow?.screen ?? NSApp.mainWindow?.screen ?? NSScreen.main
        if let f = screen?.visibleFrame {
            p.setFrameOrigin(NSPoint(x: (f.midX - p.frame.width / 2).rounded(), y: (f.midY - p.frame.height / 2).rounded()))
        }
        p.makeKeyAndOrderFront(nil)
    }

    /// Đóng bảng màu (nếu đang mở) và thôi báo màu.
    func close() {
        onChange = nil
        guard NSColorPanel.sharedColorPanelExists else { return }   // chưa mở lần nào: đừng tạo ra
        let p = NSColorPanel.shared
        guard p.isVisible else { return }
        p.setTarget(nil)
        p.setAction(nil)
        p.orderOut(nil)
    }

    @objc private func changed(_ p: NSColorPanel) { onChange?(p.color) }
}
