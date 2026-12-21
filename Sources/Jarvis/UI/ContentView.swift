import SwiftUI

struct ContentView: View {
    @Bindable var brain: Brain
    @State private var showSettings = false
    @State private var showCoffee = false
    @State private var showAgents = false
    @State private var showVolume = false
    @State private var editingAgent: Agent?

    var body: some View {
        VStack(spacing: 8) {
            if !brain.hideChrome { topBar.transition(.move(edge: .top).combined(with: .opacity)) }
            HStack(spacing: 12) {
                TerminalPanel(brain: brain)
                if brain.showFiles { FilePanel(brain: brain).transition(.move(edge: .trailing).combined(with: .opacity)) }
            }
            .frame(maxHeight: .infinity)   // ~80% chiều cao
            .animation(.easeInOut(duration: 0.2), value: brain.showFiles)
            if !brain.hideChrome { controls.transition(.move(edge: .bottom).combined(with: .opacity)) }
        }
        .animation(.easeInOut(duration: 0.2), value: brain.hideChrome)
        .padding(.horizontal, brain.hideChrome ? 8 : 16)
        .padding(.top, brain.hideChrome ? 10 : 4)
        .padding(.bottom, brain.hideChrome ? 8 : 10)
        // Rộng tối thiểu = hàng nút dưới đủ hết nút (Coffee là nút tròn): 44 + 232 (thư mục) + 44 × 3
        // + 96 (ngôn ngữ) + 44 + 44, 8 khoảng 12, cộng lề 16 × 2 = 720.
        .frame(minWidth: 620, minHeight: 480)
        .overlay { if brain.hideChrome { floatingToggle } }
        .containerBackground(for: .window) { LiveAurora(brain: brain) }
        .background(WindowReader { brain.mainWindow = $0; TitlebarDoubleClick.install() })
        .task { brain.focusTick += 1; if brain.phase == .off { brain.startListening() } }
        .sheet(isPresented: $brain.showSetup) { SetupView(brain: brain).interactiveDismissDisabled() }
        .onChange(of: brain.setupRequest) { showSettings = false }
    }

    /// Khi header và footer đang ẩn: nút hiện lại và nút panel file nằm ở góc trên phải; bấm đúp dải này cũng bật / tắt toàn màn hình.
    private var floatingToggle: some View {
        ZStack(alignment: .topTrailing) {
            WindowDragArea { (brain.mainWindow ?? NSApp.keyWindow)?.toggleFullScreen(nil); brain.focusTick += 1 }
                .frame(height: 30)
            // Dock góc trên phải: nút hiện lại header / footer nằm bên trái nút panel file.
            HStack(spacing: 8) {
                GlassButton(symbol: "rectangle.expand.vertical", active: false, size: 28) { brain.hideChrome = false; brain.focusTick += 1 }
                    .help(brain.tr("Hiện header và footer (⌘⇧H)", "Show header and footer (⌘⇧H)"))
                GlassButton(symbol: "sidebar.right", active: brain.showFiles, size: 28) { brain.showFiles.toggle(); brain.focusTick += 1 }
                    .help(brain.tr("Duyệt file trong thư mục hiện tại", "Browse files in the current folder"))
            }
            .padding(.trailing, 8).padding(.top, 6)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .ignoresSafeArea(edges: .top)
    }

    /// Hàng đầu nhỏ gọn: quả cầu + trạng thái + sóng âm + phiên.
    private var topBar: some View {
        HStack(spacing: 10) {
            LiveOrb(brain: brain)
            VStack(alignment: .leading, spacing: 1) {
                Text(brain.phase.title(brain))
                    .font(.system(size: 13, weight: .semibold, design: .rounded))
                LiveHeard(brain: brain)
                LiveBars(brain: brain).frame(height: 8)
            }
            Spacer(minLength: 0)
            if brain.deniedPane != nil {
                Button(brain.tr("Cấp quyền", "Grant access")) { brain.openPrivacySettings() }
                    .buttonStyle(.glass)
                Button(brain.tr("Thử lại", "Retry")) { brain.startListening() }
                    .buttonStyle(.glass)
            }
            GlassButton(symbol: "rectangle.compress.vertical", active: false) { brain.hideChrome = true; brain.focusTick += 1 }
                .help(brain.tr("Ẩn header và footer để có thêm chỗ làm việc (⌘⇧H)", "Hide header and footer for more room (⌘⇧H)"))
            GlassButton(symbol: "sidebar.right", active: brain.showFiles) { brain.showFiles.toggle(); brain.focusTick += 1 }
                .help(brain.tr("Duyệt file trong thư mục hiện tại", "Browse files in the current folder"))
        }
        // Bấm đúp vào chỗ trống của header (cả dải thanh tiêu đề phía trên, hai bên lề và khoảng cách bên dưới):
        // bật / tắt toàn màn hình. Nền nằm dưới nút nên không ăn mất cú bấm của nút.
        .background {
            WindowDragArea { (brain.mainWindow ?? NSApp.keyWindow)?.toggleFullScreen(nil); brain.focusTick += 1 }
                .padding(.horizontal, -16).padding(.bottom, -6)
                .ignoresSafeArea(edges: .top)
        }
    }

    private var controls: some View {
        GlassEffectContainer(spacing: 4) {     // < khoảng cách HStack (8) để các nút kính không chảy dính vào nhau
            HStack(spacing: 8) {
                GlassButton(symbol: "steeringwheel", active: brain.manualMode, highlight: .orange) { brain.toggleManualMode(); brain.focusTick += 1 }
                    .help(brain.tr("Vô lăng: tự điều khiển, tắt cả mic lẫn loa. Bấm lần nữa để bật lại.", "Steering wheel: manual control, mutes both mic and speaker. Click again to restore."))
                Button { brain.chooseFolder() } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "folder.fill")
                            .font(.system(size: 14))
                            .foregroundStyle(Color.primary)
                            .frame(width: 20, height: 18)
                        Marquee(text: brain.workingDirLabel, font: .system(size: 12, weight: .regular), width: 170)
                    }
                    .foregroundStyle(Color.primary)
                    .padding(.horizontal, 12).frame(height: 32)
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .glassEffect(.regular.interactive(), in: .capsule)
                .help("\(brain.workingDir)\n" + brain.tr("Chọn thư mục làm việc", "Choose working folder"))

                if !brain.manualMode {
                    // Bấm: mở thanh trượt âm lượng (nút tắt tiếng nằm dưới thanh trượt).
                    Image(systemName: brain.volumeSymbol)
                        .font(.system(size: 13, weight: .medium))
                        .frame(width: 32, height: 32)
                        .foregroundStyle(Color.primary)
                        .contentShape(Circle())
                        .glassEffect(showVolume || brain.muted ? .regular.tint(.white.opacity(0.12)).interactive() : .regular.interactive(), in: .circle)
                        .onTapGesture { showVolume.toggle() }
                        .help(brain.tr("Bấm: chỉnh âm lượng", "Click: volume"))
                        .popover(isPresented: $showVolume, arrowEdge: .top) { VolumeView(brain: brain) }
                }
                GlassButton(symbol: "text.line.first.and.arrowtriangle.forward", active: brain.showHelp) { brain.showHelp.toggle() }
                    .popover(isPresented: $brain.showHelp, arrowEdge: .top) { VoiceHelpView(brain: brain) }

                GlassButton(symbol: "wand.and.sparkles", active: showAgents) { showAgents.toggle() }
                    .popover(isPresented: $showAgents, arrowEdge: .top) {
                        AgentMenuView(brain: brain, dismiss: { showAgents = false },
                                      edit: { a in showAgents = false; DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { editingAgent = a } })
                    }
                    .sheet(item: $editingAgent) { a in AgentEditor(brain: brain, agent: a) { editingAgent = nil } }

                Spacer(minLength: 0)

                HStack(spacing: 2) {
                    ForEach(Lang.allCases) { l in
                        let ready = brain.offlineLangs.contains(l)
                        Button { brain.lang = l } label: {
                            Text(l.short)
                                .font(.system(size: 12, weight: .medium))
                                .foregroundStyle(Color.primary.opacity(ready ? 1 : 0.3))
                                .frame(width: 36, height: 26)
                                .background(brain.lang == l ? Color.accentColor.opacity(0.45) : Color.clear, in: .capsule)
                                .contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                        .disabled(!ready)
                        .help(ready ? "" : brain.tr("Chưa cài nhận dạng tiếng Việt: Cài đặt (⚙) → Thành phần offline → Tải và cài đặt", "Vietnamese recognition not installed: Settings (⚙) → Offline components → Download and install"))
                    }
                }
                .padding(3)                 // cao 32 như các nút tròn bên cạnh
                .glassEffect(.regular, in: .capsule)

                // Nút cà phê kiểu MirrorTest: nút tròn, ly cà phê đầy/cạn + khói bay; bấm mở thẻ mời cà phê (MoMo / Wise).
                Button { showCoffee.toggle() } label: {
                    CoffeeIcon()
                        .frame(width: 32, height: 32)
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .glassEffect(showCoffee ? .regular.tint(.white.opacity(0.12)).interactive() : .regular.interactive(), in: .circle)
                .help(brain.tr("Mời mình ly cà phê", "Buy me a coffee"))
                .popover(isPresented: $showCoffee, arrowEdge: .top) { CoffeeView(brain: brain) }

                GlassButton(symbol: "gearshape", active: false) { showSettings.toggle() }
                    .popover(isPresented: $showSettings) { SettingsView(brain: brain) }
            }
        }
    }
}

// Các view con tự đọc `brain.level` để chỉ chúng render lại (~30 lần/giây khi đang đọc),
// không kéo theo cả ContentView, nếu không các nút sẽ bị nuốt click.
private struct LiveOrb: View {
    let brain: Brain
    var body: some View { Orb(phase: brain.phase, level: brain.level, size: 44) { brain.orbTapped() } }
}

private struct LiveHeard: View {
    let brain: Brain
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .top, spacing: 4) {
                Image(systemName: "ear").font(.system(size: 10)).foregroundStyle(.secondary)
                Text(heardLine)
                    .font(.system(size: 11))
                    .foregroundStyle(brain.partial.isEmpty ? .secondary : .primary)
                    .lineLimit(1)
            }
            if brain.typingMode {
                Label(brain.tr("Chế độ gõ: câu nói được gửi cho trợ lý · “thôi gõ” để tắt", "Typing mode: speech goes to the agent · “stop typing” to end"),
                      systemImage: "keyboard")
                    .font(.system(size: 11)).foregroundStyle(Color.accentColor).lineLimit(1)
            }
            if let e = brain.errorText {
                HStack(spacing: 8) {
                    Text(e).font(.system(size: 11)).foregroundStyle(.orange).lineLimit(2)
                    if brain.dictationOff {
                        Button(brain.tr("Bật Đọc chính tả", "Turn on Dictation")) { brain.openDictationSettings() }
                            .controlSize(.small).buttonStyle(.glass)
                    }
                }
            }
        }
        .animation(.smooth, value: brain.partial)
    }

    private var heardLine: String {
        if !brain.partial.isEmpty { return "→ “\(brain.partial)”" }
        if !brain.heard.isEmpty { return "“\(brain.heard)”" }
        if brain.phase == .off { return brain.tr("Mic đang tắt", "Mic is off") }
        return brain.tr("Chưa nghe thấy gì… (\(brain.micInfo))", "Nothing heard yet… (\(brain.micInfo))")
    }
}

private struct LiveBars: View {
    let brain: Brain
    var body: some View { Bars(phase: brain.phase, level: brain.level) }
}

private struct LiveAurora: View {
    let brain: Brain
    var body: some View { Aurora(phase: brain.phase, level: brain.level).opacity(0.96) }
}

struct GlassButton: View {
    let symbol: String
    let active: Bool
    var highlight: Color? = nil     // màu nổi bật khi bật (mặc định chỉ sáng nhẹ)
    var size: CGFloat = 32
    let action: () -> Void
    @Environment(\.colorScheme) private var scheme

    /// Màu nền khi bật: nền sáng thì tươi và sáng hơn (đủ đậm, bão hoà cao); nền tối giữ như cũ.
    private var tint: Color {
        guard let h = highlight else { return .white.opacity(0.12) }
        guard scheme == .light, let c = NSColor(h).usingColorSpace(.sRGB) else { return h.opacity(0.85) }
        var hue: CGFloat = 0, sat: CGFloat = 0, bri: CGFloat = 0, a: CGFloat = 0
        c.getHue(&hue, saturation: &sat, brightness: &bri, alpha: &a)
        return Color(hue: Double(hue), saturation: min(1, Double(sat) * 1.05), brightness: 1)
    }

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: size * 0.4, weight: .medium))
                .frame(width: size, height: size)
                .foregroundStyle(active && highlight != nil ? Color.white : Color.primary)
                .contentShape(Circle())     // bấm được cả vùng trong nút, không chỉ trên icon
        }
        .buttonStyle(.plain)
        .glassEffect(active ? .regular.tint(tint).interactive() : .regular.interactive(), in: .circle)
    }
}

/// Khung chữ terminal: chọn / copy được (kéo chuột, ⌘A, ⌘C), phím gõ vẫn chuyển thẳng vào terminal.
struct TerminalTextView: NSViewRepresentable {
    /// Số cột vừa một dòng ở cỡ chữ `fs` (trừ lề 14 × 2 của khung và đệm 5 × 2 của dòng): đổi cỡ chữ thì số ký tự mỗi dòng đổi theo.
    static func cols(width: CGFloat, fs: CGFloat) -> Int {
        let adv = NSFont.monospacedSystemFont(ofSize: fs, weight: .regular).maximumAdvancement.width
        return max(20, Int(((width - 38) / max(adv, 1)).rounded(.down)))
    }

    /// Số hàng vừa chiều cao khung ở cỡ chữ `fs` (trừ lề trên / dưới 14 × 2): chương trình dùng cả màn hình
    /// (Claude Code ở màn hình phụ, vim…) vẽ vừa khung như ở iTerm.
    static func rows(height: CGFloat, fs: CGFloat) -> Int {
        let lh = NSLayoutManager().defaultLineHeight(for: NSFont.monospacedSystemFont(ofSize: fs, weight: .regular))
        return max(8, Int(((height - 28) / max(lh, 1)).rounded(.down)))
    }

    var text: NSAttributedString
    var focusTick: Int
    var isActive = true
    var onFocus: () -> Void = {}
    var onKey: (NSEvent) -> Void
    var onClick: (Int) -> Void = { _ in }
    /// ⌘X: đã copy chữ đang chọn; gọi với vùng chọn (UTF-16) để xoá nó khỏi dòng lệnh đang soạn.
    var onCut: (NSRange) -> Void = { _ in }
    var onFiles: ([URL]) -> Void = { _ in }
    var onText: (String, Int) -> Void = { _, _ in }
    var onZoom: (CGFloat) -> Void = { _ in }
    var onCompose: (String) -> Void = { _ in }
    /// Lăn chuột n nấc (dương = lên): true nếu chương trình trong terminal nhận (xem `PTYSession.wheel`).
    var onWheel: (Int) -> Bool = { _ in false }
    /// Con trỏ thật của terminal (dòng trong `text`, cột UTF-16): vẽ thanh nháy khi khung đang giữ focus.
    var cursor: (line: Int, col: Int, visible: Bool)? = nil
    /// Chưa chạy gì (đang hiện lời hướng dẫn): chuột giữ hình mũi tên, bấm vào thì gọi `onIdleClick` (về ô gõ lệnh).
    var idle = false
    var onIdleClick: () -> Void = {}

    final class Coordinator { var tick = -1 }
    func makeCoordinator() -> Coordinator { Coordinator() }

    final class KeyTextView: NSTextView {
        var onKey: (NSEvent) -> Void = { _ in }
        var onFocus: () -> Void = {}
        var onClick: (Int) -> Void = { _ in }
        var onCut: (NSRange) -> Void = { _ in }
        var onFiles: ([URL]) -> Void = { _ in }
        var onText: (String, Int) -> Void = { _, _ in }
        var onZoom: (CGFloat) -> Void = { _ in }
        var onCompose: (String) -> Void = { _ in }
        var onWheel: (Int) -> Bool = { _ in false }
        var onIdleClick: () -> Void = {}
        var idle = false { didSet { if idle != oldValue { window?.invalidateCursorRects(for: self) } } }
        private var ime: NSTextInputContext?
        var cursor: (line: Int, col: Int, visible: Bool)? { didSet { if cursor?.line != oldValue?.line || cursor?.col != oldValue?.col || cursor?.visible != oldValue?.visible { blinkOn = true; needsDisplay = true } } }
        private var blinkOn = true
        private var blinkTimer: Timer?
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            blinkTimer?.invalidate()
            guard window != nil else { blinkTimer = nil; stopArrowRepeat(); return }
            blinkTimer = Timer.scheduledTimer(withTimeInterval: 0.53, repeats: true) { [weak self] _ in
                guard let self else { return }
                self.blinkOn.toggle()
                self.needsDisplay = true
            }
        }
        private var isFocused: Bool { window?.isKeyWindow == true && window?.firstResponder === self }

        // MARK: Shift + ←/→/↑/↓/Home/End: chọn chữ trên dòng lệnh
        /// Vị trí con trỏ lúc bắt đầu chọn bằng bàn phím (dòng, cột UTF-16 trong chữ đang hiển thị).
        private var shiftAnchor: (line: Int, col: Int)?
        private func isShiftSelectKey(_ e: NSEvent) -> Bool {
            let f = e.modifierFlags.intersection([.command, .control, .option, .shift])
            if f == .shift { return [123, 124, 125, 126, 115, 119].contains(e.keyCode) }
            if f == [.shift, .option] { return e.keyCode == 123 || e.keyCode == 124 }       // ⇧⌥←/→: chọn từng từ
            return f == [.command, .shift] && [123, 124, 125, 126].contains(e.keyCode)   // ⇧⌘←/→: chọn tới đầu / cuối dòng; ⇧⌘↑/↓: tới đầu / cuối nội dung
        }
        /// Vị trí chèn (UTF-16) của ô (dòng, cột); cột vượt cuối dòng thì dừng ở cuối dòng.
        private func index(line: Int, col: Int) -> Int? {
            let ns = string as NSString
            var idx = 0, l = 0
            while l < line {
                let r = ns.range(of: "\n", range: NSRange(location: idx, length: ns.length - idx))
                if r.location == NSNotFound { return nil }
                idx = NSMaxRange(r); l += 1
            }
            let e = ns.range(of: "\n", range: NSRange(location: idx, length: ns.length - idx)).location
            return min(e == NSNotFound ? ns.length : e, idx + max(0, col))
        }
        /// Tô sáng vùng từ điểm bắt đầu tới con trỏ thật của terminal (gọi lại mỗi khi chữ / con trỏ đổi).
        func syncShiftSelection() {
            guard let a = shiftAnchor, let c = cursor, c.visible,
                  let ai = index(line: a.line, col: a.col), let ci = index(line: c.line, col: c.col) else { return }
            let r = NSRange(location: min(ai, ci), length: abs(ai - ci))
            if selectedRange() != r { setSelectedRange(r) }
        }
        /// Đang có vùng chọn bằng ⇧ nằm trọn trên dòng của con trỏ: trả về (đầu, cuối, vị trí con trỏ thật).
        private func shiftSelectionSpan() -> (lo: Int, hi: Int, caret: Int)? {
            guard shiftAnchor != nil, !hasMarkedText(), selectedRange().length > 0,
                  let a = shiftAnchor, let c = cursor, c.visible, a.line == c.line,
                  let ai = index(line: a.line, col: a.col), let ci = index(line: c.line, col: c.col), ai != ci else { return nil }
            return (min(ai, ci), max(ai, ci), ci)
        }
        /// Gõ chữ / dán khi đang chọn bằng ⇧: xoá vùng chọn trước (chữ mới thay vào chỗ đó), như trình soạn thảo thường.
        func replaceShiftSelection() {
            guard shiftSelectionSpan() != nil else { return }
            let r = selectedRange()
            shiftAnchor = nil
            setSelectedRange(NSRange(location: r.location, length: 0))
            onCut(r)
        }
        private func clearShiftSelection() {
            guard shiftAnchor != nil else { return }
            shiftAnchor = nil
            setSelectedRange(NSRange(location: selectedRange().location, length: 0))
        }
        private func caretRect() -> NSRect? {
            guard let c = cursor, c.visible, let win = window else { return nil }
            let ns = string as NSString
            var idx = 0
            var line = 0
            while line < c.line {
                let r = ns.range(of: "\n", range: NSRange(location: idx, length: ns.length - idx))
                if r.location == NSNotFound { return nil }
                idx = NSMaxRange(r); line += 1
            }
            // Dòng hiện ra đã bỏ dấu cách cuối (vd. "% " của prompt): cột vượt cuối dòng thì
            // đặt ở cuối dòng rồi dời thêm bấy nhiêu ô chữ, không lấn sang dòng sau.
            let lineEnd = ns.range(of: "\n", range: NSRange(location: idx, length: ns.length - idx)).location
            let end = lineEnd == NSNotFound ? ns.length : lineEnd
            let past = max(0, idx + c.col - end)
            idx = min(end, idx + c.col)
            var actual = NSRange()
            let screen = firstRect(forCharacterRange: NSRange(location: idx, length: 0), actualRange: &actual)
            guard !screen.isEmpty || screen.height > 0 else { return nil }
            let r = convert(win.convertFromScreen(screen), from: nil)
            var x = r.minX
            if past > 0 {
                let at = max(0, min(idx, ns.length) - 1)
                let font = (ns.length > 0 ? textStorage?.attribute(.font, at: at, effectiveRange: nil) as? NSFont : nil)
                    ?? NSFont.monospacedSystemFont(ofSize: 13, weight: .regular)
                x += CGFloat(past) * (" " as NSString).size(withAttributes: [.font: font]).width
            }
            return NSRect(x: x, y: r.minY, width: 2, height: r.height)
        }
        override func draw(_ dirtyRect: NSRect) {
            super.draw(dirtyRect)
            guard blinkOn, isFocused, let r = caretRect() else { return }
            NSColor.controlAccentColor.setFill()
            r.fill()
        }
        override func becomeFirstResponder() -> Bool {
            let ok = super.becomeFirstResponder()
            if ok { onFocus(); blinkOn = true; needsDisplay = true }
            return ok
        }
        override func resignFirstResponder() -> Bool {
            let ok = super.resignFirstResponder()
            stopArrowRepeat()
            needsDisplay = true
            return ok
        }
        private var markedString = ""       // chữ bộ gõ đang soạn (đã gửi vào terminal, bộ gõ còn có thể sửa)
        private var pendingEvent: NSEvent?
        /// Sau ↑/↓ (duyệt lịch sử lệnh) cuộn xuống cuối khi nội dung đổi, để thấy dòng lệnh đang soạn.
        var forceBottomUntil: Date = .distantPast
        /// Sau ⌘V: luôn cuộn xuống cuối trong lúc đoạn dán (có thể dài) được vẽ ra qua nhiều lần cập nhật.
        var stickBottomUntil: Date = .distantPast
        private func fileURLs(_ info: NSDraggingInfo) -> [URL] {
            info.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        }
        override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { fileURLs(sender).isEmpty ? [] : .copy }
        override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { fileURLs(sender).isEmpty ? [] : .copy }
        override func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool { !fileURLs(sender).isEmpty }
        override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
            let urls = fileURLs(sender)
            guard !urls.isEmpty else { return false }
            onFiles(urls)
            return true
        }
        override var acceptsFirstResponder: Bool { true }
        /// Bấm một lần (không kéo chọn chữ) = di chuyển con trỏ soạn thảo tới đó.
        private func clickDown(_ event: NSEvent) {
            let idx = characterIndexForInsertion(at: convert(event.locationInWindow, from: nil))
            shiftAnchor = nil
            super.mouseDown(with: event)      // chạy hết vòng kéo chọn chữ, trả về khi nhả chuột
            guard event.clickCount == 1, selectedRange().length == 0,
                  event.modifierFlags.intersection([.command, .shift, .option, .control]).isEmpty else { return }
            onClick(idx)
        }
        /// ⌘X: copy chữ đang chọn rồi xoá nó khỏi dòng lệnh (không có vùng chọn thì không làm gì).
        override func cut(_ sender: Any?) {
            let r = selectedRange()
            guard r.length > 0 else { return }
            copy(sender)
            shiftAnchor = nil
            setSelectedRange(NSRange(location: r.location, length: 0))   // bỏ tô chọn ở vùng chữ vừa xoá
            onCut(r)
        }
        override func magnify(with event: NSEvent) { onZoom(event.magnification) }
        private var wheelAccum: CGFloat = 0
        /// Lăn chuột / vuốt trackpad: chương trình đang bắt chuột (Claude Code ở màn hình phụ, vim, less…) tự cuộn nội dung
        /// của nó như ở iTerm; không thì cuộn lịch sử của khung terminal. Giữ ⇧ khi lăn: luôn cuộn khung terminal.
        override func scrollWheel(with event: NSEvent) {
            guard !event.modifierFlags.contains(.shift), !event.modifierFlags.contains(.command), onWheel(0) else {
                wheelAccum = 0
                super.scrollWheel(with: event)
                return
            }
            // Trackpad: delta tính bằng điểm, ~16 điểm một nấc. Chuột thường: delta tính bằng dòng.
            wheelAccum += event.hasPreciseScrollingDeltas ? event.scrollingDeltaY / 16 : event.scrollingDeltaY
            let n = Int(wheelAccum)
            if n != 0, onWheel(n) { wheelAccum -= CGFloat(n) }
        }
        // Lúc chờ: mũi tên thường thay cho con trỏ chữ (I).
        override func resetCursorRects() {
            if idle { addCursorRect(visibleRect, cursor: .arrow) } else { super.resetCursorRects() }
        }
        override func cursorUpdate(with event: NSEvent) {
            if idle { NSCursor.arrow.set() } else { super.cursorUpdate(with: event) }
        }
        override func mouseMoved(with event: NSEvent) {
            if idle { NSCursor.arrow.set() } else { super.mouseMoved(with: event) }
        }

        // MARK: Bộ gõ (Telex/VNI...) qua NSTextInputClient
        override var inputContext: NSTextInputContext? {
            if ime == nil { ime = NSTextInputContext(client: self) }
            return ime
        }
        private static let specialKeys: Set<UInt16> = [36, 76, 51, 117, 48, 53, 115, 119, 116, 121, 123, 124, 125, 126]
        /// Gõ phím: cuộn xuống cuối ngay (đang xem đoạn cũ phía trên) và giữ ở cuối khi chữ vừa gõ hiện ra.
        private func followTyping() {
            forceBottomUntil = Date().addingTimeInterval(1)
            scrollToEndOfDocument(nil)
        }
        override func keyDown(with event: NSEvent) {
            // Đang chọn chữ mà nhấn Delete / ⌦: xoá đúng vùng chọn (như ⌘X nhưng không copy), không hiện hiệu ứng phím.
            if (event.keyCode == 51 || event.keyCode == 117), !hasMarkedText(), selectedRange().length > 0,
               event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty {
                followTyping()
                shiftAnchor = nil
                let r = selectedRange()
                setSelectedRange(NSRange(location: r.location, length: 0))   // bỏ tô chọn ở vùng chữ vừa xoá
                onCut(r)
                return
            }
            // Shift + ←/→/Home/End: con trỏ thật di chuyển như thường, vùng từ chỗ bắt đầu tới con trỏ được chọn.
            if isShiftSelectKey(event), !hasMarkedText() {
                if shiftAnchor == nil, let c = cursor, c.visible { shiftAnchor = (c.line, c.col) }
                followTyping()
                onKey(event)
                return
            }
            let plainFlags = event.modifierFlags.intersection([.command, .control, .option, .shift])
            // ← / → khi đang có vùng chọn: bỏ chọn và đưa con trỏ về đầu / cuối vùng chọn (không đi thêm một bước).
            if (event.keyCode == 123 || event.keyCode == 124), plainFlags.isEmpty, let span = shiftSelectionSpan() {
                let target = event.keyCode == 123 ? span.lo : span.hi
                shiftAnchor = nil
                setSelectedRange(NSRange(location: target, length: 0))
                if target != span.caret {
                    let n = (string as NSString).substring(with: NSRange(location: min(target, span.caret), length: abs(target - span.caret))).count
                    followTyping()
                    for _ in 0..<min(n, 2000) { onKey(event) }
                }
                return
            }
            // Gõ chữ khi đang chọn: thay vùng chọn bằng chữ mới.
            if plainFlags.intersection([.command, .control]).isEmpty, !Self.specialKeys.contains(event.keyCode),
               !(event.characters ?? "").isEmpty { replaceShiftSelection() }
            if !event.modifierFlags.contains(.command) || [123, 124, 125, 126].contains(event.keyCode) { clearShiftSelection() }
            // ⌘ + phím (trừ ⌘V dán) không gõ gì vào terminal: giữ nguyên chỗ đang xem.
            if !event.modifierFlags.contains(.command) || event.charactersIgnoringModifiers == "v" { followTyping() }
            // Giữ ←/→/↑/↓: tự lặp nhanh và đều thay cho tốc độ lặp phím của hệ thống (xem `startArrowRepeat`).
            // Nhấn một lần = đúng một bước. Chỉ khi hệ thống báo phím đang được giữ thật (sự kiện lặp đầu tiên)
            // mới bắt đầu tự lặp, nên máy bận vẽ lại cũng không làm một lần nhấn đi thành hai bước.
            if Self.arrowKeys.contains(event.keyCode), !hasMarkedText(),
               event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty {
                if event.isARepeat {
                    lastSystemRepeat = Date()
                    if arrowTimer == nil { startArrowRepeat(event) }
                    return
                }
                stopArrowRepeat()
                onKey(event)
                return
            }
            stopArrowRepeat()
            if event.modifierFlags.contains(.command) || event.modifierFlags.contains(.control)
                || (!hasMarkedText() && Self.specialKeys.contains(event.keyCode)) {
                onKey(event); return
            }
            pendingEvent = event
            defer { pendingEvent = nil }
            if inputContext?.handleEvent(event) != true { onKey(event) }
        }
        private static let arrowKeys: Set<UInt16> = [123, 124, 125, 126]
        private var arrowTimer: Timer?
        /// Lần cuối hệ thống gửi sự kiện lặp phím (còn đến đều thì phím vẫn đang được giữ).
        private var lastSystemRepeat = Date.distantPast
        /// Nhấn giữ mũi tên (gọi ở sự kiện lặp đầu tiên của hệ thống): gửi đều ~40 bước / giây, giữ lâu thì nhanh dần.
        /// Màn hình gom nhiều bước vào một lần vẽ nên con trỏ chạy mượt, không ùn phím như lặp phím của hệ thống.
        private func startArrowRepeat(_ e: NSEvent) {
            stopArrowRepeat()
            let code = e.keyCode
            guard let rep = NSEvent.keyEvent(with: .keyDown, location: e.locationInWindow, modifierFlags: e.modifierFlags,
                                             timestamp: e.timestamp, windowNumber: e.windowNumber, context: nil,
                                             characters: e.characters ?? "", charactersIgnoringModifiers: e.charactersIgnoringModifiers ?? "",
                                             isARepeat: true, keyCode: code) else { return }
            let start = Date()
            var next = start
            // Không còn sự kiện lặp của hệ thống trong khoảng này: coi như đã nhả phím (keyUp có thể đến muộn khi máy bận).
            let alive = max(0.15, NSEvent.keyRepeatInterval * 3)
            let t = Timer(timeInterval: 0.008, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    // Đổi cửa sổ / mất focus thì không còn nhận keyUp: dừng luôn.
                    guard self.window?.isKeyWindow == true, self.window?.firstResponder === self,
                          Date().timeIntervalSince(self.lastSystemRepeat) < alive else {
                        self.stopArrowRepeat(); return
                    }
                    let now = Date()
                    guard now >= next else { return }
                    let held = now.timeIntervalSince(start)
                    let step = held < 0.5 ? 1.0 / 40 : (held < 1.5 ? 1.0 / 65 : 1.0 / 100)
                    // Mỗi nhịp đúng một bước, không bù nhịp trễ: máy bận thì chậm lại chứ không vọt quá chỗ cần tới.
                    self.followTyping()
                    self.onKey(rep)
                    next = now.addingTimeInterval(step)
                }
            }
            RunLoop.main.add(t, forMode: .common)
            arrowTimer = t
        }
        private func stopArrowRepeat() { arrowTimer?.invalidate(); arrowTimer = nil }
        override func keyUp(with event: NSEvent) {
            if Self.arrowKeys.contains(event.keyCode) { stopArrowRepeat() }
            super.keyUp(with: event)
        }

        private func plain(_ s: Any) -> String {
            (s as? NSAttributedString)?.string ?? (s as? String) ?? ""
        }
        override func insertText(_ string: Any, replacementRange: NSRange) {
            compose(plain(string))
            markedString = ""
        }
        override func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
            compose(plain(string))
        }
        override func unmarkText() {
            // Chữ đang soạn đã nằm trong terminal (xem `compose`): chỉ cần chốt lại.
            markedString = ""
        }
        /// Bộ gõ (Telex/VNI) đổi chữ đang soạn: gửi thẳng vào terminal ngay, như gõ thường. Chỉ phần khác với lần
        /// trước được sửa: Backspace bỏ phần cuối cũ rồi gõ phần mới (vd "tie" → "tiê" gửi ⌫ + "ê").
        private func compose(_ s: String) {
            let new = s.precomposedStringWithCanonicalMapping
            let a = Array(markedString.unicodeScalars), b = Array(new.unicodeScalars)
            var p = 0
            while p < a.count, p < b.count, a[p] == b[p] { p += 1 }
            markedString = new
            let deleting = a.count - p
            var tail = String.UnicodeScalarView()
            tail.append(contentsOf: b[p...])
            if deleting > 0 || !tail.isEmpty { onText(String(tail), deleting) }
        }
        override func hasMarkedText() -> Bool { !markedString.isEmpty }
        override func markedRange() -> NSRange { NSRange(location: NSNotFound, length: 0) }
        override func mouseDown(with event: NSEvent) {
            if idle { onIdleClick(); return }
            if hasMarkedText() { inputContext?.discardMarkedText(); markedString = "" }
            clickDown(event)
        }
        override func doCommand(by selector: Selector) {
            if let e = pendingEvent { onKey(e) }
        }
        override func performKeyEquivalent(with event: NSEvent) -> Bool {
            guard window?.firstResponder === self, event.modifierFlags.contains(.command) else { return false }
            // ⌘← / ⌘→ (về đầu / cuối dòng) và ⇧⌘← / ⇧⌘→ (chọn tới đó): đi qua keyDown để xử lý vùng chọn.
            if [123, 124, 125, 126].contains(event.keyCode) { keyDown(with: event); return true }
            switch event.charactersIgnoringModifiers {
            case "v":
                followTyping(); stickBottomUntil = Date().addingTimeInterval(1.5)
                replaceShiftSelection()
                onKey(event); return true
            case "c": copy(nil); return true
            case "x": cut(nil); return true
            case "a": selectAll(nil); return true
            default: return false
            }
        }
    }

    func makeNSView(context: Context) -> NSScrollView {
        let sv = NSScrollView()
        sv.drawsBackground = false
        sv.hasVerticalScroller = true
        sv.autohidesScrollers = true
        let tv = KeyTextView()
        tv.isEditable = false
        tv.isSelectable = true
        tv.drawsBackground = false
        tv.isRichText = true
        tv.textContainerInset = NSSize(width: 14, height: 14)
        tv.isVerticallyResizable = true
        tv.isHorizontallyResizable = false
        tv.autoresizingMask = [.width]
        tv.textContainer?.widthTracksTextView = true
        tv.onKey = onKey
        tv.onFocus = onFocus
        tv.onClick = onClick
        tv.onCut = onCut
        tv.onFiles = onFiles
        tv.onText = onText
        tv.onZoom = onZoom
        tv.onCompose = onCompose
        tv.onWheel = onWheel
        tv.onIdleClick = onIdleClick
        tv.idle = idle
        tv.registerForDraggedTypes([.fileURL])
        sv.documentView = tv
        return sv
    }

    /// Độ dài phần đầu và phần cuối giống nhau (cả chữ lẫn thuộc tính) giữa hai chuỗi.
    private static func changedRange(old: NSAttributedString, new: NSAttributedString) -> (prefix: Int, suffix: Int) {
        let a = old.string as NSString, b = new.string as NSString
        let n = min(a.length, b.length)
        func same(_ i: Int, _ j: Int) -> Bool { a.character(at: i) == b.character(at: j) }
        var p = 0
        while p < n {
            var ra = NSRange(), rb = NSRange()
            let aa = old.attributes(at: p, effectiveRange: &ra), ab = new.attributes(at: p, effectiveRange: &rb)
            guard NSDictionary(dictionary: aa).isEqual(to: ab) else { break }
            let end = min(NSMaxRange(ra), NSMaxRange(rb), n)
            while p < end, same(p, p) { p += 1 }
            if p < end { break }
        }
        var q = 0
        while q < n - p {
            var ra = NSRange(), rb = NSRange()
            let ia = a.length - 1 - q, ib = b.length - 1 - q
            let aa = old.attributes(at: ia, effectiveRange: &ra), ab = new.attributes(at: ib, effectiveRange: &rb)
            guard NSDictionary(dictionary: aa).isEqual(to: ab) else { break }
            let limit = min(ia - ra.location, ib - rb.location, n - p - q - 1)
            var k = 0
            while k <= limit, same(ia - k, ib - k) { k += 1 }
            q += k
            if k <= limit { break }
        }
        return (p, q)
    }

    /// Vị trí vùng chọn sau khi `replaced` bị thay bằng đoạn dài `newLength`. nil nếu chữ được chọn đã biến mất.
    private static func shiftedSelection(_ sel: NSRange, replaced: NSRange, newLength: Int, total: Int) -> NSRange? {
        let delta = newLength - replaced.length
        let oldEnd = NSMaxRange(replaced), newEnd = replaced.location + newLength
        var s = sel.location, e = NSMaxRange(sel)
        if e <= replaced.location {
            // nằm trước đoạn đổi: giữ nguyên
        } else if s >= oldEnd {
            s += delta; e += delta
        } else {
            // chồng lên đoạn đổi (ví dụ dòng trạng thái được vẽ lại): giữ nguyên phần còn tồn tại
            s = min(s, newEnd)
            e = e >= oldEnd ? e + delta : min(e, newEnd)
        }
        s = max(0, min(s, total)); e = max(0, min(e, total))
        return e > s ? NSRange(location: s, length: e - s) : nil
    }

    func updateNSView(_ sv: NSScrollView, context: Context) {
        guard let tv = sv.documentView as? KeyTextView else { return }
        tv.onKey = onKey
        tv.onFocus = onFocus
        tv.onClick = onClick
        tv.onCut = onCut
        tv.onFiles = onFiles
        tv.onText = onText
        tv.onZoom = onZoom
        tv.onCompose = onCompose
        tv.onWheel = onWheel
        tv.onIdleClick = onIdleClick
        tv.idle = idle
        tv.cursor = cursor
        if let storage = tv.textStorage, !storage.isEqual(to: text) {
            let clip = sv.contentView.bounds
            let atBottom = clip.maxY >= tv.frame.height - 24
            let forced = tv.forceBottomUntil > Date() || tv.stickBottomUntil > Date()
            // Chỉ thay đoạn khác nhau (không thay cả văn bản) để không nhấp nháy khi gõ / di chuyển con trỏ.
            let (p, q) = Self.changedRange(old: storage, new: text)
            let oldRange = NSRange(location: p, length: storage.length - p - q)
            let newRange = NSRange(location: p, length: text.length - p - q)
            // NSTextView làm mất vùng chọn (vẫn copy được nhưng không còn tô sáng) khi nội dung đổi: ghi nhớ rồi đặt lại.
            let sel = tv.selectedRange()
            storage.beginEditing()
            storage.replaceCharacters(in: oldRange, with: text.attributedSubstring(from: newRange))
            storage.endEditing()
            if sel.length > 0, let keep = Self.shiftedSelection(sel, replaced: oldRange, newLength: newRange.length, total: storage.length) {
                if tv.selectedRange() != keep { tv.setSelectedRange(keep) }
            }
            if atBottom || forced { tv.scrollToEndOfDocument(nil) }
            if forced { tv.forceBottomUntil = .distantPast }
        }
        tv.syncShiftSelection()
        if context.coordinator.tick != focusTick {
            context.coordinator.tick = focusTick
            if isActive { DispatchQueue.main.async { tv.window?.makeFirstResponder(tv) } }
        }
    }
}

struct TerminalPanel: View {
    @Bindable var brain: Brain
    @FocusState private var manualFocused: Bool
    @Environment(\.colorScheme) private var scheme

    private var colors: TermColors { TermColors(hex: brain.terminalBg, scheme: scheme) }
    private var bg: Color { colors.bg }
    private var fg: Color { colors.fg }
    private let cols: CGFloat = 110

    /// Khung terminal: góc trên nhỏ hơn để tab (kiểu Chrome) nằm sát mép trên và liền với nó.
    private var shape: UnevenRoundedRectangle {
        UnevenRoundedRectangle(topLeadingRadius: 12, bottomLeadingRadius: 22, bottomTrailingRadius: 22, topTrailingRadius: 12)
    }

    var body: some View {
        VStack(spacing: 0) {
            // Đã chia từ 2 ô: mỗi ô có tab và nút + riêng, bỏ thanh tab trên cùng.
            if brain.paneRoot == nil {
                TabStrip(brain: brain, fg: fg, fill: bg.opacity(brain.terminalAlpha))
                    .padding(.horizontal, 6)
            }
            panel
        }
    }

    private var panel: some View {
        VStack(spacing: 0) {
            // Hiệu ứng phím vừa nhấn: hiện giữa ô terminal của tab nhận phím (xem `TerminalPane`).
            SplitArea(brain: brain, fg: fg, bg: bg)
            Divider().opacity(0.3)
            HStack(spacing: 8) {
                if brain.sessionRunning {
                    Text(brain.tr("⌘: nghe lệnh  ·  ⌘ ×2: đọc  ·  giữ ⌘: nói", "⌘: listen  ·  ⌘ ×2: read  ·  hold ⌘: talk"))
                        .font(.system(size: 11)).foregroundStyle(fg.opacity(0.45))
                    Spacer(minLength: 0)
                } else {
                    Text("›").font(.system(size: 14, design: .monospaced)).foregroundStyle(fg.opacity(0.5))
                    TextField(brain.tr("Enter để mở terminal, gõ lệnh bất kỳ rồi Enter để chạy, hoặc “open claude” / “open kiro”…", "Press Enter to open a terminal, type any command and Enter to run it, or “open claude” / “open kiro”…"),
                              text: $brain.manualInput)
                        .textFieldStyle(.plain)
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundStyle(fg)
                        .focused($manualFocused)
                        .onSubmit { brain.submitManual() }
                        .task { manualFocused = true }
                        .onChange(of: brain.manualFocusTick) { manualFocused = true }
                        .onChange(of: brain.focusTick) {
                            // Terminal giành focus sau mỗi focusTick: chờ nó xong rồi trả focus lại ô gõ lệnh để con trỏ nháy.
                            Task { @MainActor in
                                try? await Task.sleep(for: .milliseconds(80))
                                if !brain.sessionRunning, brain.phase != .capturing, brain.phase != .speaking { manualFocused = true }
                            }
                        }
                }
                Image(systemName: "circle.lefthalf.filled").font(.system(size: 11)).foregroundStyle(fg.opacity(0.5))
                Slider(value: $brain.terminalAlpha, in: 0.1...1, onEditingChanged: { if !$0 { brain.focusTick += 1 } })
                    .controlSize(.mini)
                    .frame(width: 70)
                    .help(brain.tr("Độ trong suốt của terminal", "Terminal opacity"))
                Button { brain.autoApprove.toggle(); brain.focusTick += 1 } label: {
                    Label(brain.tr("Tự duyệt", "Auto Approve"), systemImage: brain.autoApprove ? "checkmark.shield.fill" : "checkmark.shield")
                }
                .buttonStyle(.plain)
                .font(.system(size: 11, weight: .semibold))
                .padding(.horizontal, 7).padding(.vertical, 3)
                .background((brain.autoApprove ? Color.green : fg).opacity(brain.autoApprove ? 0.25 : 0.12), in: RoundedRectangle(cornerRadius: 6))
                .foregroundStyle(brain.autoApprove ? Color.green : fg)
                .help(brain.tr("Khi Kiro hỏi quyền: tự chọn “Create allow rule” rồi “Trust entire tool” (được lưu)", "When Kiro asks for approval: pick “Create allow rule”, then “Trust entire tool” (saved)"))
                if brain.sessionRunning {
                    // Thoát nhanh phiên Claude / Kiro: đóng terminal và xoá log.
                    Button { brain.closeSession() } label: {
                        Label(brain.tr("Thoát", "Quit"), systemImage: "xmark")
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .semibold))
                    .padding(.horizontal, 8).padding(.vertical, 3)
                    .background(Color.red.opacity(0.18), in: RoundedRectangle(cornerRadius: 6))
                    .foregroundStyle(Color.red)
                    .help(brain.tr("Đóng phiên \(brain.agent.title) và xoá terminal", "Close the \(brain.agent.title) session and clear the terminal"))
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 9)
        }
        .background(bg.opacity(brain.terminalAlpha), in: shape)
        .clipShape(shape)
    }
}

struct SettingsView: View {
    @Bindable var brain: Brain
    @State private var showAdvanced = false

    private var voiceStatusText: String {
        switch brain.voiceStatus {
        case .notInstalled: return brain.tr("Chưa tải giọng này.", "This voice is not downloaded yet.")
        case .installing: return brain.tr("Đang tải và cài đặt… (giữ app mở)", "Downloading and installing… (keep the app open)")
        case .stopped: return brain.tr("Chưa chạy", "Not running")
        case .starting: return brain.tr("Đang nạp model… (tạm dùng giọng hệ thống)", "Loading model… (using system voice meanwhile)")
        case .ready: return brain.tr("Sẵn sàng · chạy trên máy, miễn phí", "Ready · runs on this Mac, free")
        case .failed(let e): return brain.tr("Lỗi: \(e). Đang dùng giọng hệ thống.", "Error: \(e). Using system voice.")
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(brain.tr("Cài đặt", "Settings")).font(.title3.weight(.semibold))
                Spacer()
                Button { AppInfo.showAbout() } label: {
                    Image(systemName: "info.circle").font(.system(size: 15))
                        .frame(width: 28, height: 28).contentShape(Circle())
                }
                .buttonStyle(.plain).foregroundStyle(.secondary)
                .help(brain.tr("Giới thiệu JarvisTerminal \(AppInfo.version)", "About JarvisTerminal \(AppInfo.version)"))
            }
            .padding(.horizontal, 22).padding(.top, 14).padding(.bottom, 8)

            ScrollView {
                VStack(spacing: 12) {
                    generalCard
                    voiceCard
                    behaviorCard
                    folderCard
                    advancedCard
                    Button(brain.tr("Tất cả cài đặt…", "All Settings…")) { SettingsWindow.show() }
                        .buttonStyle(.link).padding(.top, 2)
                }
                .padding(.top, 2).padding(.bottom, 16)
            }
            .contentMargins(.horizontal, 16, for: .scrollContent)
            .scrollIndicators(.hidden)
        }
        .frame(width: 360, height: 560)
        .onAppear { brain.refreshMics() }
    }

    // MARK: - Cards

    private var generalCard: some View {
        card {
            row(brain.tr("Ngôn ngữ", "Language"), "globe") {
                Picker("", selection: $brain.lang) {
                    ForEach(Lang.allCases) { l in Text(l.label).tag(l).selectionDisabled(!brain.offlineLangs.contains(l)) }
                }
                .labelsHidden().fixedSize()
            }
            row(brain.tr("Trợ lý mặc định", "Default agent"), "sparkles") {
                Picker("", selection: $brain.agent) {
                    ForEach(brain.agents) { Text($0.title).tag($0) }
                }
                .labelsHidden().fixedSize()
            }
            Picker("", selection: $brain.theme) {
                Text(brain.tr("Theo hệ thống", "System")).tag(Brain.Theme.system)
                Text(brain.tr("Tối", "Dark")).tag(Brain.Theme.dark)
                Text(brain.tr("Sáng", "Light")).tag(Brain.Theme.light)
            }
            .pickerStyle(.segmented).labelsHidden()
            row(brain.tr("Nền terminal", "Terminal background"), "paintpalette") { EmptyView() }
            TerminalBgPicker(brain: brain)
        }
    }

    private var voiceCard: some View {
        card(brain.tr("Giọng nói", "Voice")) {
            row(brain.tr("Micro", "Microphone"), brain.micInUse?.symbol ?? "mic.slash") {
                Picker("", selection: $brain.micUID) {
                    Text(brain.tr("Tự động (theo macOS)", "Automatic (macOS default)")).tag("")
                    ForEach(brain.micInputs) { d in Text(d.name).tag(d.uid) }
                }
                .labelsHidden().frame(maxWidth: 170)
            }
            if brain.micInUse == nil {
                Text(brain.tr("Không tìm thấy micro", "No microphone found")).font(.caption).foregroundStyle(.orange)
            } else if brain.micInUse?.kind == .bluetooth {
                Text(brain.tr("Micro Bluetooth làm giảm chất lượng âm thanh tai nghe. Nên chọn micro có sẵn của máy.",
                              "Bluetooth mic lowers headphone audio quality. Prefer the built-in mic."))
                    .font(.caption).foregroundStyle(.secondary)
            }
            row(brain.tr("Giọng đọc", "Voice engine"), "speaker.wave.2") {
                Picker("", selection: $brain.ttsEngine) {
                    Text(brain.tr("macOS", "macOS")).tag(Speaker.Engine.system)
                    Text("VieNeu").tag(Speaker.Engine.local)
                }
                .labelsHidden().fixedSize()
            }
            if brain.ttsEngine == .local { localVoiceSection }
            row(brain.tr("Tốc độ đọc", "Speech rate"), "gauge.with.dots.needle.50percent") {
                Slider(value: $brain.rate, in: 0.35...0.65).frame(width: 130)
                Button { brain.testVoice() } label: { Image(systemName: "play.circle.fill").font(.system(size: 18)) }
                    .buttonStyle(.plain).help(brain.tr("Thử giọng đọc", "Test voice"))
            }
        }
    }

    @ViewBuilder private var localVoiceSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(voiceStatusText).font(.caption).foregroundStyle(brain.voiceStatus == .ready ? .green : .secondary)
            switch brain.voiceStatus {
            case .notInstalled, .failed:
                Button(brain.tr("Tải giọng VieNeu (~1,5 GB)", "Download VieNeu voice (~1.5 GB)")) { brain.installVoice() }
                Text(brain.tr("Miễn phí, chạy offline. Cần internet một lần để tải.", "Free, runs offline. Needs internet once to download."))
                    .font(.caption2).foregroundStyle(.secondary)
            case .installing(let line):
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(line).font(.system(size: 10, design: .monospaced)).lineLimit(1).truncationMode(.head)
                }
                Button(brain.tr("Huỷ", "Cancel")) { brain.cancelVoiceInstall() }
            default: EmptyView()
            }
        }
        row(brain.tr("Giọng tiếng Việt", "Vietnamese voice"), "person.wave.2") {
            Picker("", selection: $brain.localVoice) {
                ForEach(VoiceServer.maleVoices, id: \.name) { v in Text("\(v.name)  (\(v.info))").tag(v.name) }
            }
            .labelsHidden().frame(maxWidth: 170)
            .onChange(of: brain.localVoice) { brain.testVoice() }
        }
    }

    private var behaviorCard: some View {
        card(brain.tr("Hành vi", "Behavior")) {
            switchRow(brain.tr("Ngắt lời bằng giọng nói", "Interrupt by voice"), "waveform.badge.mic", $brain.bargeIn)
                .help(brain.tr("Mic vẫn mở khi đang đọc: nói “Jarvis, dừng / tiếp / bỏ qua”. Nếu hay tự ngắt vì nghe tiếng loa, tắt mục này.",
                               "Mic stays on while reading: say “Jarvis, stop / continue / skip”. Turn off if it keeps interrupting itself."))
            switchRow(brain.tr("Báo khi CLI hỏi / làm xong", "Alert when CLI asks or finishes"), "bell.badge", $brain.alertPrompts)
                .help(brain.tr("Claude / Kiro hỏi quyền (y/n) hoặc xong việc dài: phát tiếng chuông và đọc các lựa chọn.",
                               "When Claude / Kiro asks permission (y/n) or finishes a long task: chime and read the options."))
        }
    }

    private var folderCard: some View {
        card {
            row(brain.tr("Thư mục", "Folder"), "folder") {
                Text(brain.workingDir).font(.callout).foregroundStyle(.secondary)
                    .lineLimit(1).truncationMode(.head).frame(maxWidth: 130, alignment: .trailing)
                Button(brain.tr("Chọn…", "Choose…")) { brain.chooseFolder() }.controlSize(.small)
            }
            if brain.isWorkingDirTrusted {
                Button(brain.tr("Bỏ tin tưởng thư mục này", "Stop trusting this folder")) { brain.untrustWorkingDir() }
                    .controlSize(.small)
            }
        }
    }

    private var advancedCard: some View {
        card {
            DisclosureGroup(isExpanded: $showAdvanced) {
                VStack(alignment: .leading, spacing: 10) {
                    Text(brain.tr("Thành phần offline", "Offline components")).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        .padding(.top, 8)
                    componentRow(brain.tr("Nhận dạng tiếng Việt (~1 GB)", "Vietnamese recognition (~1 GB)"),
                                 ok: STTServer.installed, busy: { if case .installing = brain.sttStatus { return true } else { return false } }())
                    componentRow(brain.tr("Giọng VieNeu (~1,5 GB)", "VieNeu voice (~1.5 GB)"),
                                 ok: VoiceServer.installed, busy: { if case .installing = brain.voiceStatus { return true } else { return false } }())
                    Button(STTServer.installed && VoiceServer.installed
                           ? brain.tr("Mở màn hình cài đặt…", "Open setup screen…")
                           : brain.tr("Tải và cài đặt…", "Download and install…")) { brain.openSetup() }
                        .controlSize(.small)
                    Divider()
                    row(brain.tr("Độ trầm giọng nam", "Male voice depth"), "waveform.path") {
                        Slider(value: $brain.voicePitch, in: 0.7...1.1).frame(width: 150)
                    }
                    Divider()
                    Text(brain.tr("Lệnh giọng nói: “dừng”, “đọc lại”, “enter”, “huỷ”, “tiếng Anh”, “đóng phiên”.",
                                  "Voice commands: “stop”, “repeat”, “enter”, “escape”, “Vietnamese”, “close session”."))
                        .font(.caption).foregroundStyle(.secondary)
                }
            } label: {
                Label(brain.tr("Nâng cao", "Advanced"), systemImage: "slider.horizontal.3").font(.callout.weight(.medium))
            }
        }
    }

    // MARK: - Building blocks

    private func card<C: View>(_ title: String? = nil, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            if let title { Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary).textCase(.uppercase) }
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(14)
        .background(.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(.primary.opacity(0.08)))
    }

    private func row<C: View>(_ title: String, _ symbol: String, @ViewBuilder _ content: () -> C) -> some View {
        HStack(spacing: 8) {
            Image(systemName: symbol).frame(width: 18).foregroundStyle(.secondary)
            Text(title).lineLimit(1)
            Spacer(minLength: 6)
            content()
        }
    }

    private func switchRow(_ title: String, _ symbol: String, _ isOn: Binding<Bool>) -> some View {
        row(title, symbol) {
            Toggle("", isOn: isOn).labelsHidden().toggleStyle(.switch).controlSize(.small)
        }
    }

    private func componentRow(_ title: String, ok: Bool, busy: Bool) -> some View {
        HStack {
            Text(title).font(.callout)
            Spacer()
            if busy { ProgressView().controlSize(.small) }
            else {
                Label(ok ? brain.tr("Đã cài", "Installed") : brain.tr("Chưa tải", "Not downloaded"),
                      systemImage: ok ? "checkmark.circle.fill" : "arrow.down.circle")
                    .font(.caption).foregroundStyle(ok ? .green : .orange)
            }
        }
    }
}

/// Hướng dẫn lệnh giọng nói (Việt / Anh), mở từ nút trên thanh dưới.
struct VoiceHelpView: View {
    let brain: Brain

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(brain.tr("Lệnh giọng nói", "Voice commands")).font(.headline)
            Text(brain.tr("Nói “Jarvis” trước, rồi nói lệnh. Lệnh ngắn (≤ 2 từ) chạy khi đã có terminal.",
                          "Say “Jarvis” first, then the command. Short commands (≤ 2 words) need a running terminal."))
                .font(.caption).foregroundStyle(.secondary)
            Text(brain.tr("Bấm vào một lệnh rồi nói cách bạn muốn gọi nó: Jarvis sẽ nhớ giọng và cách nói của bạn.",
                          "Click a command, then say it your way: Jarvis will remember how you say it."))
                .font(.caption).foregroundStyle(Color.accentColor)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(brain.tr("🗣 Jarvis, gõ <câu lệnh>", "🗣 Jarvis, type <your request>")).font(.system(size: 12.5, weight: .medium))
                        Text(brain.tr("Gửi câu cho trợ lý (dán vào CLI và Enter). Câu nói phải mở đầu bằng “gõ / type”; sau đó bật chế độ gõ: các câu tiếp theo không cần “gõ” nữa, nói “thôi gõ” để tắt.",
                                      "Send it to the agent (paste into the CLI and press Enter). Start with “type / gõ”; typing mode then stays on so the next sentences need no “type”. Say “stop typing” to end it."))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 8).padding(.vertical, 5)
                    ForEach(brain.trainableCommands) { CommandRow(brain: brain, cmd: $0) }
                }
            }
            .frame(maxHeight: 380)
            Divider()
            Text(brain.tr("⌘ 1 lần (nhấn riêng) = huỷ lệnh Jarvis đang xử lý (đang đọc, lệnh nghe dở) và nghe lệnh mới ngay, không cần “Jarvis”; nhấn Enter để gửi lệnh ngay. Phiên Claude / Kiro vẫn chạy bình thường.",
                          "⌘ ×1 (on its own) = cancel Jarvis's current command (reading, half-heard command) and listen for a new one, no “Jarvis” needed; press Enter to send it right away. Claude / Kiro sessions keep running."))
                .font(.caption).foregroundStyle(.secondary)
            Text(brain.tr("⌘ 2 lần = đọc 6 dòng cuối, 3 lần = đọc 3 dòng cuối (thường là các lựa chọn).", "⌘ ×2 = read last 6 lines, ×3 = read last 3 lines (usually the options)."))
                .font(.caption).foregroundStyle(.secondary)
            Text(brain.tr("Giữ ⌘ để nói (không cần “Jarvis”), thả ra để gửi lệnh. Chạm quả cầu cũng nói ngay.", "Hold ⌘ to talk (no “Jarvis” needed), release to send. Tapping the orb also works."))
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button(brain.tr("Đọc lại kết quả (⌘ ×2)", "Read result (⌘ ×2)")) { brain.toggleRead() }
                Spacer(minLength: 0)
                Button(brain.tr("Trợ giúp đầy đủ…", "Full Help…")) { HelpWindow.show("voice") }
                    .buttonStyle(.link)
            }
        }
        .padding(16)
        .frame(width: 380)
        .onDisappear { brain.cancelTraining() }
    }
}

/// Một lệnh trong bảng trợ giúp: bấm để dạy cách gọi riêng, hiện các cách gọi đã dạy.
private struct CommandRow: View {
    let brain: Brain
    let cmd: VoiceCommand
    @State private var hover = false

    private var training: Bool { brain.trainingCommand == cmd.id }
    private var phrases: [String] { brain.personalPhrases[cmd.id] ?? [] }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Button { brain.startTraining(cmd.id) } label: {
                HStack(alignment: .top, spacing: 8) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text("🇻🇳 \(cmd.vi)").font(.system(size: 12.5, weight: .medium))
                        Text("🇬🇧 \(cmd.en)").font(.system(size: 12.5, weight: .medium))
                        Text(training ? listeningText : brain.tr(cmd.what, cmd.whatEn))
                            .font(.caption)
                            .foregroundStyle(training ? Color.accentColor : .secondary)
                            .lineLimit(2)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: training ? "waveform" : "mic.badge.plus")
                        .font(.system(size: 14))
                        .foregroundStyle(training || hover ? Color.accentColor : .secondary)
                        .symbolEffect(.variableColor.iterative, isActive: training)
                        .frame(width: 22)
                }
                .padding(.horizontal, 8).padding(.vertical, 5)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(training ? Color.accentColor.opacity(0.18) : (hover ? Color.primary.opacity(0.06) : .clear),
                            in: .rect(cornerRadius: 8))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { hover = $0 }
            .help(training ? brain.tr("Bấm lần nữa để lưu ngay", "Click again to save now")
                           : brain.tr("Bấm rồi nói cách bạn gọi lệnh này", "Click, then say how you call this command"))

            if !phrases.isEmpty {
                FlowChips(items: phrases, highlight: brain.lastTrained?.id == cmd.id ? brain.lastTrained?.phrase : nil) {
                    brain.removePhrase($0, from: cmd.id)
                }
                .padding(.horizontal, 8)
            }
        }
    }

    private var listeningText: String {
        brain.partial.isEmpty
            ? brain.tr("Đang nghe… hãy nói lệnh theo cách của bạn", "Listening… say the command your way")
            : "→ “\(brain.partial)”"
    }
}

/// Xếp các view con thành hàng, hết chỗ thì xuống dòng.
private struct Flow: Layout {
    var spacing: CGFloat = 4
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let maxW = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, rowH: CGFloat = 0, w: CGFloat = 0
        for v in subviews {
            let sz = v.sizeThatFits(.unspecified)
            if x > 0, x + sz.width > maxW { x = 0; y += rowH + spacing; rowH = 0 }
            x += sz.width + spacing; rowH = max(rowH, sz.height); w = max(w, x - spacing)
        }
        return CGSize(width: min(w, maxW), height: y + rowH)
    }
    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = b.minX, y = b.minY, rowH: CGFloat = 0
        for v in subviews {
            let sz = v.sizeThatFits(.unspecified)
            if x > b.minX, x + sz.width > b.maxX { x = b.minX; y += rowH + spacing; rowH = 0 }
            v.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(sz))
            x += sz.width + spacing; rowH = max(rowH, sz.height)
        }
    }
}

/// Các cách gọi đã dạy, xếp thành hàng; bấm ✕ để xoá.
private struct FlowChips: View {
    let items: [String]
    let highlight: String?
    let remove: (String) -> Void

    var body: some View {
        Flow(spacing: 4) {
            ForEach(items, id: \.self) { p in
                HStack(spacing: 3) {
                    Text("“\(p)”").font(.system(size: 11)).lineLimit(1)
                    Button { remove(p) } label: { Image(systemName: "xmark").font(.system(size: 8, weight: .bold)) }
                        .buttonStyle(.plain)
                }
                .padding(.horizontal, 7).padding(.vertical, 3)
                .background((p == highlight ? Color.accentColor.opacity(0.35) : Color.primary.opacity(0.1)), in: .capsule)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Mời tác giả một ly cà phê qua Momo.
struct CoffeeView: View {
    let brain: Brain
    /// Cách mời cà phê: MoMo / VietQR (trong nước) hoặc Wise (quốc tế).
    private enum Method: String, CaseIterable, Identifiable {
        case momo = "MoMo", wise = "Wise"
        var id: Self { self }
    }
    @State private var method: Method = .momo
    @State private var copied = false
    @State private var copiedWise = false
    @State private var copiedMail = false
    private let email = "anhle.ait@gmail.com"
    private let phone = "0838059792"
    private let wiseURL = URL(string: "https://wise.com/pay/me/ngocl293")!

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("☕ " + brain.tr("Mời mình ly cà phê", "Buy me a coffee")).font(.headline)
            Text(brain.tr("Mình làm app này để bạn không phải làm nó nữa. Nếu bạn thấy thích những gì mình đang làm, hãy mời mình một ly cà phê nhé. Cảm ơn bạn rất nhiều!",
                          "I built this so you don’t have to. If you like what I’m doing, feel free to buy me a coffee. Thank you so much!"))
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            Picker(brain.tr("Thanh toán bằng", "Pay with"), selection: $method) {
                ForEach(Method.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .frame(width: 180)
            .frame(maxWidth: .infinity)
            switch method {
            case .momo: momo
            case .wise: wise
            }
            Divider()
            VStack(alignment: .leading, spacing: 6) {
                Text(brain.tr("Góp ý / phản hồi", "Feedback / contact")).font(.caption).foregroundStyle(.secondary)
                Text(email).font(.system(size: 14, weight: .medium, design: .monospaced)).textSelection(.enabled)
                HStack {
                    Button(copiedMail ? brain.tr("Đã sao chép ✓", "Copied ✓") : brain.tr("Sao chép email", "Copy email")) {
                        copy(email)
                        copiedMail = true
                    }
                    Button(brain.tr("Gửi email", "Send email")) {
                        let subject = "JarvisTerminal feedback".addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ""
                        if let u = URL(string: "mailto:\(email)?subject=\(subject)") { NSWorkspace.shared.open(u) }
                    }
                }
            }
        }
        .padding(16)
        .frame(width: 340)
    }

    private var momo: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(spacing: 6) {
                if let img = bundled("MomoQR") {
                    // Mã QR thật của tác giả (VietQR / MoMo).
                    qrImage(img, width: 230)
                } else if let qr = QR.image(QR.momoPayload(phone: phone, name: "LÊ NGỌC ANH"), size: 200) {
                    Image(nsImage: qr).interpolation(.none).resizable().frame(width: 200, height: 200)
                        .padding(10).background(.white, in: RoundedRectangle(cornerRadius: 14))
                }
                Text(brain.tr("Quét bằng MoMo hoặc app ngân hàng (VietQR)", "Scan with MoMo or any banking app (VietQR)"))
                    .font(.caption).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity)
            VStack(alignment: .leading, spacing: 4) {
                Text("MoMo").font(.caption).foregroundStyle(.secondary)
                Text(phone).font(.system(size: 22, weight: .semibold, design: .monospaced)).textSelection(.enabled)
                Text("LÊ NGỌC ANH").font(.system(size: 13, weight: .medium))
            }
            .padding(12).frame(maxWidth: .infinity, alignment: .leading)
            .glassEffect(.regular, in: .rect(cornerRadius: 14))
            Button(copied ? brain.tr("Đã sao chép ✓", "Copied ✓") : brain.tr("Sao chép số MoMo", "Copy MoMo number")) {
                copy(phone)
                copied = true
            }
        }
    }

    private var wise: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(spacing: 6) {
                if let img = bundled("WiseQR") { qrImage(img, width: 200) }
                Text(brain.tr("Quét bằng điện thoại, hoặc trả từ tài khoản Wise", "Scan with your phone, or pay from your Wise account"))
                    .font(.caption).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity)
            HStack {
                Button(brain.tr("Mở Wise", "Open Wise")) { NSWorkspace.shared.open(wiseURL) }
                    .buttonStyle(.borderedProminent)
                Button(copiedWise ? brain.tr("Đã sao chép ✓", "Copied ✓") : brain.tr("Sao chép link", "Copy link")) {
                    copy(wiseURL.absoluteString)
                    copiedWise = true
                }
            }
        }
    }

    private func bundled(_ name: String) -> NSImage? {
        Bundle.main.url(forResource: name, withExtension: "png").flatMap { NSImage(contentsOf: $0) }
    }

    private func qrImage(_ img: NSImage, width: CGFloat) -> some View {
        Image(nsImage: img)
            .resizable().interpolation(.high)
            .aspectRatio(img.size, contentMode: .fit)
            .frame(width: width)
            .clipShape(RoundedRectangle(cornerRadius: 16))
    }

    private func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

/// Chữ một dòng; nếu dài hơn khung thì chạy qua lại (marquee).
struct Marquee: View {
    let text: String
    var font: Font
    var width: CGFloat
    @State private var textW: CGFloat = 0

    var body: some View {
        let overflow = max(0, textW - width)
        TimelineView(.animation(paused: overflow == 0)) { tl in
            let x = overflow == 0 ? 0 : offset(overflow, tl.date.timeIntervalSinceReferenceDate)
            Text(text)
                .font(font)
                .lineLimit(1)
                .fixedSize()
                .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { textW = $0 }
                .offset(x: -x)
                .frame(width: min(width, max(textW, 1)), alignment: .leading)
                .clipped()
        }
        .frame(width: width, alignment: .leading)
    }

    /// Dừng 1s ở đầu, chạy tới cuối, dừng 1s, chạy về.
    private func offset(_ overflow: CGFloat, _ t: TimeInterval) -> CGFloat {
        let speed: Double = 38, pause = 1.0
        let dur = Double(overflow) / speed
        let ph = t.truncatingRemainder(dividingBy: (dur + pause) * 2)
        if ph < pause { return 0 }
        if ph < pause + dur { return CGFloat((ph - pause) * speed) }
        if ph < 2 * pause + dur { return overflow }
        return overflow - CGFloat((ph - 2 * pause - dur) * speed)
    }
}

/// Tạo mã QR bằng CoreImage (không cần thư viện ngoài).
enum QR {
    /// Định dạng mã nhận tiền cá nhân của MoMo: 2|99|SĐT|Tên|Email|0|0|Số tiền|Lời nhắn|transfer_myqr (số tiền 0 = người quét tự nhập).
    static func momoPayload(phone: String, name: String, amount: Int = 0, note: String = "") -> String {
        "2|99|\(phone)|\(name)||0|0|\(amount)|\(note)|transfer_myqr"
    }

    static func image(_ text: String, size: CGFloat) -> NSImage? {
        guard let f = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        f.setValue(Data(text.utf8), forKey: "inputMessage")
        f.setValue("M", forKey: "inputCorrectionLevel")
        guard let out = f.outputImage else { return nil }
        let k = max(1, (size * 2 / out.extent.width).rounded(.down))
        let scaled = out.transformed(by: CGAffineTransform(scaleX: k, y: k))
        let rep = NSCIImageRep(ciImage: scaled)
        let img = NSImage(size: NSSize(width: rep.size.width / 2, height: rep.size.height / 2))
        img.addRepresentation(rep)
        return img
    }
}


/// Danh sách mở trợ lý (Kiro, Claude, lệnh tự thêm), hiện dạng popover có mũi tên.
struct AgentMenuView: View {
    let brain: Brain
    var dismiss: () -> Void
    var edit: (Agent) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(brain.agents) { a in
                HStack(spacing: 0) {
                    row(symbol: "terminal", title: brain.tr("Mở \(a.title)", "Open \(a.title)")) { brain.launch(a) }
                    if !a.builtin {
                        iconButton("pencil") { edit(a) }
                        iconButton("trash") { brain.deleteAgent(a) }
                    }
                }
            }
            Divider().padding(.vertical, 3)
            row(symbol: "plus.circle", title: brain.tr("Tạo lệnh mở mới…", "New launcher…")) {
                edit(Agent(id: UUID().uuidString, title: "", voice: "", command: ""))
            }
            if brain.sessionRunning {
                row(symbol: "xmark.circle", title: brain.tr("Đóng phiên", "Close session")) { brain.closeSession() }
            }
        }
        .padding(8)
        .frame(width: 240)
    }

    private func iconButton(_ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 11)).foregroundStyle(Color.primary.opacity(0.7))
                .frame(width: 24, height: 24).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func row(symbol: String, title: String, action: @escaping () -> Void) -> some View {
        Button {
            dismiss(); action()
        } label: {
            HStack(spacing: 8) {
                Image(systemName: symbol).frame(width: 18)
                Text(title).lineLimit(1)
                Spacer(minLength: 0)
            }
            .foregroundStyle(Color.primary)
            .padding(.horizontal, 10).padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// Form thêm / sửa một lệnh mở trợ lý AI.
struct AgentEditor: View {
    let brain: Brain
    @State var agent: Agent
    var close: () -> Void

    private var valid: Bool {
        !agent.title.trimmingCharacters(in: .whitespaces).isEmpty
            && !agent.command.trimmingCharacters(in: .whitespaces).isEmpty
    }

    var body: some View {
        let hint = agent.voice.isEmpty ? "Open Claude" : agent.voice
        VStack(alignment: .leading, spacing: 14) {
            Text(brain.tr("Lệnh mở trợ lý AI", "AI assistant launcher")).font(.headline)
            Form {
                TextField(brain.tr("Tên", "Name"), text: $agent.title, prompt: Text("Claude"))
                TextField(brain.tr("Giọng nói (gợi ý)", "Voice (hint)"), text: $agent.voice, prompt: Text("Open Claude"))
                TextField(brain.tr("Lệnh", "Command"), text: $agent.command, prompt: Text("claude"))
                    .font(.system(.body, design: .monospaced))
            }
            .formStyle(.grouped)
            Text(brain.tr("Nói “Jarvis, \(hint)” hoặc chọn trong menu ▶ để gõ lệnh này vào terminal.",
                          "Say “Jarvis, \(hint)” or pick it from the ▶ menu to type this command in the terminal."))
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button(brain.tr("Huỷ", "Cancel"), role: .cancel) { close() }
                Button(brain.tr("Lưu", "Save")) {
                    var a = agent
                    a.title = a.title.trimmingCharacters(in: .whitespaces)
                    a.voice = a.voice.trimmingCharacters(in: .whitespaces)
                    a.command = a.command.trimmingCharacters(in: .whitespaces)
                    if a.voice.isEmpty { a.voice = "Open \(a.title)" }
                    brain.saveAgent(a)
                    close()
                }
                .keyboardShortcut(.defaultAction)
                .disabled(!valid)
            }
        }
        .padding(18)
        .frame(width: 400)
    }
}

/// Huy hiệu kính bung ra giữa cửa sổ rồi nở thêm và mờ đi.
struct KeyBadge: View {
    let flash: KeyFlash
    @State private var scale: CGFloat = 0.4
    @State private var opacity: Double = 0

    var body: some View {
        Text(flash.label)
            .font(.system(size: flash.wide ? 22 : (flash.label.count > 1 ? 36 : 56), weight: .semibold, design: .rounded))
            .foregroundStyle(Color.primary)
            .lineLimit(1)
            .padding(.horizontal, flash.wide ? 24 : 0)
            .frame(minWidth: flash.wide ? 0 : 112, minHeight: flash.wide ? 58 : 112)
            .glassEffect(.regular, in: .rect(cornerRadius: flash.wide ? 29 : 32))
            .scaleEffect(scale)
            .opacity(opacity)
            .onAppear {
                withAnimation(.spring(response: 0.28, dampingFraction: 0.55)) { scale = 1; opacity = 1 }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.32) {
                    withAnimation(.easeOut(duration: 0.65)) { scale = 1.4; opacity = 0 }
                }
            }
    }
}

/// Thanh trượt dọc chỉnh âm lượng đọc, kèm nút tắt tiếng.
struct VolumeView: View {
    @Bindable var brain: Brain

    var body: some View {
        VStack(spacing: 10) {
            Text("\(Int((brain.muted ? 0 : brain.volume) * 100))%")
                .font(.system(size: 13, weight: .medium, design: .rounded)).monospacedDigit()
            VerticalSlider(value: Binding(get: { brain.muted ? 0 : brain.volume }, set: { brain.volume = $0 }))
                .frame(width: 36, height: 150)
            // Kéo thanh trượt lên lại là tự bật tiếng.
            Button { brain.volume = 0; brain.muted = true } label: {
                Image(systemName: "speaker.slash.fill").font(.system(size: 15)).frame(width: 34, height: 34)
                    .foregroundStyle(Color.primary)
            }
            .buttonStyle(.plain)
            .glassEffect(.regular.interactive(), in: .circle)
            .help(brain.tr("Tắt tiếng", "Mute"))
            Text(brain.tr("Chỉ giọng đọc của app", "App voice only"))
                .font(.system(size: 10)).foregroundStyle(.secondary)
        }
        .padding(14)
    }
}

/// Thanh trượt dọc dùng NSSlider của AppKit (bản SwiftUI tự vẽ không nhận chuột trong popover).
struct VerticalSlider: NSViewRepresentable {
    @Binding var value: Double
    var height: CGFloat = 150

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> NSSlider {
        let s = NSSlider(value: value, minValue: 0, maxValue: 1,
                         target: context.coordinator, action: #selector(Coordinator.changed(_:)))
        s.isVertical = true
        s.isContinuous = true
        s.controlSize = .regular
        s.setAccessibilityLabel("Volume")
        s.translatesAutoresizingMaskIntoConstraints = false
        s.heightAnchor.constraint(equalToConstant: height).isActive = true
        return s
    }

    func updateNSView(_ s: NSSlider, context: Context) {
        context.coordinator.parent = self
        if abs(s.doubleValue - value) > 0.0001 { s.doubleValue = value }
    }

    final class Coordinator: NSObject {
        var parent: VerticalSlider
        init(_ p: VerticalSlider) { parent = p }
        @objc func changed(_ s: NSSlider) { parent.value = s.doubleValue }
    }
}


/// Hình tab kiểu Chrome: bo góc trên, hai chân loe ra ở đáy để liền với khung terminal bên dưới.
struct ChromeTabShape: Shape {
    var radius: CGFloat = 9     // bo góc trên
    var flare: CGFloat = 8      // chân loe ở đáy (nằm ngoài thân tab)
    func path(in r: CGRect) -> Path {
        var p = Path()
        let f = flare, rr = radius
        p.move(to: CGPoint(x: r.minX, y: r.maxY))
        p.addQuadCurve(to: CGPoint(x: r.minX + f, y: r.maxY - f), control: CGPoint(x: r.minX + f, y: r.maxY))
        p.addLine(to: CGPoint(x: r.minX + f, y: r.minY + rr))
        p.addQuadCurve(to: CGPoint(x: r.minX + f + rr, y: r.minY), control: CGPoint(x: r.minX + f, y: r.minY))
        p.addLine(to: CGPoint(x: r.maxX - f - rr, y: r.minY))
        p.addQuadCurve(to: CGPoint(x: r.maxX - f, y: r.minY + rr), control: CGPoint(x: r.maxX - f, y: r.minY))
        p.addLine(to: CGPoint(x: r.maxX - f, y: r.maxY - f))
        p.addQuadCurve(to: CGPoint(x: r.maxX, y: r.maxY), control: CGPoint(x: r.maxX - f, y: r.maxY))
        p.closeSubpath()
        return p
    }
}

/// Thanh tab kiểu Chrome ngay trên khung terminal: tab đang mở cùng màu nền với terminal và liền với nó,
/// các tab khác không có nền (chỉ hiện nền nhạt khi rê chuột), ngăn nhau bằng vạch mảnh. Tab chia đều chiều ngang.
/// Chấm xanh = đang chạy, chấm cam = tab nền đang hỏi / vừa xong.
struct TabStrip: View {
    @Bindable var brain: Brain
    let fg: Color
    let fill: Color             // nền tab đang mở = nền khung terminal
    @State private var hover: UUID?
    @State private var hoverClose: UUID?
    @State private var hoverPlus = false
    // Kéo đổi chỗ tab (chỉ theo chiều ngang, kiểu Chrome): tab đang kéo, độ lệch hiện tại, phần đã "tiêu" khi đổi chỗ.
    @State private var dragID: UUID?
    @State private var dragOffset: CGFloat = 0
    @State private var dragBase: CGFloat = 0
    @State private var widths: [UUID: CGFloat] = [:]
    @Environment(\.colorScheme) private var scheme
    private var halo: Color { scheme == .dark ? .black.opacity(0.45) : .white.opacity(0.6) }

    private let height: CGFloat = 36
    private let flare: CGFloat = 8
    private let swapAt: CGFloat = 0.75

    var body: some View {
        HStack(spacing: -flare) {
            // Đang chia màn hình: tab đã nằm trong một ô hiện ở góc trên trái của ô đó, không lặp lại trên thanh này.
            ForEach(Array(brain.tabs.enumerated()).filter { brain.paneRoot?.contains($0.element.id) != true }, id: \.element.id) { i, t in
                cell(i, t).zIndex(dragID == t.id ? 2 : (i == brain.activeTab ? 1 : 0))
            }
            // Nút + kiểu liquid glass: kính nhuộm nhẹ màu nền terminal, rê chuột thì sáng hơn.
            Button { brain.newTab() } label: {
                Image(systemName: "plus").font(.system(size: 12, weight: .bold))
                    .foregroundStyle(fg.opacity(hoverPlus ? 1 : 0.85))
                    .frame(width: 26, height: 26)
                    .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .glassEffect(.regular.tint(fill.opacity(hoverPlus ? 0.75 : 0.45)).interactive(), in: .circle)
            .shadow(color: .black.opacity(0.12), radius: 3, y: 1)
            .onHover { hoverPlus = $0 }
            .animation(.easeOut(duration: 0.15), value: hoverPlus)
            .padding(.leading, flare + 4)
            .help(brain.tr("Tab mới (⌘T)", "New tab (⌘T)"))
            // Chỗ trống bên phải các tab: kéo để di chuyển cửa sổ, bấm đúp để bật / tắt toàn màn hình.
            WindowDragArea { (brain.mainWindow ?? NSApp.keyWindow)?.toggleFullScreen(nil); brain.focusTick += 1 }
        }
        .frame(height: height)
    }

    /// Kéo tab theo chiều ngang: kéo qua 75% tab bên cạnh thì tab đó mới trượt sang chỗ cũ; không kéo ra ngoài hai đầu.
    /// Ngưỡng > 50% tạo khoảng đệm: vừa đổi chỗ xong thì phải kéo ngược lại khá xa mới đổi lại, nên không nhấp nháy qua lại.
    private func drag(_ t: TerminalTab, _ dx: CGFloat) {
        if dragID != t.id { dragID = t.id; dragBase = 0 }
        guard var i = brain.tabs.firstIndex(where: { $0.id == t.id }) else { return }
        var off = dx - dragBase
        let anim = Animation.easeInOut(duration: 0.18)
        while i + 1 < brain.tabs.count, let w = widths[brain.tabs[i + 1].id], off > (w - flare) * swapAt {
            withAnimation(anim) { brain.moveTab(i, to: i + 1) }
            dragBase += w - flare; off -= w - flare; i += 1
        }
        while i > 0, let w = widths[brain.tabs[i - 1].id], off < -(w - flare) * swapAt {
            withAnimation(anim) { brain.moveTab(i, to: i - 1) }
            dragBase -= w - flare; off += w - flare; i -= 1
        }
        if i == 0 { off = max(off, 0) }
        if i == brain.tabs.count - 1 { off = min(off, 0) }
        dragOffset = off
    }

    @ViewBuilder private func cell(_ i: Int, _ t: TerminalTab) -> some View {
        let active = i == brain.activeTab
        let hovered = hover == t.id
        // Vạch ngăn bên phải: ẩn khi tab này hoặc tab kế bên đang mở / đang rê chuột.
        let next = i + 1 < brain.tabs.count ? brain.tabs[i + 1] : nil
        let showDivider = !active && !hovered && next.map { i + 1 != brain.activeTab && hover != $0.id } ?? false
        HStack(spacing: 7) {
            Circle()
                .fill(t.attention ? Color.orange : (t.sessionRunning ? Color.green : fg.opacity(0.25)))
                .frame(width: 7, height: 7)
            Text(t.title)
                .font(.system(size: 12, weight: active ? .semibold : .medium))
                .foregroundStyle(fg.opacity(active ? 1 : 0.9))
                // Tab không mở nằm trên nền aurora: đổ bóng màu nền để chữ nổi lên.
                .shadow(color: active ? .clear : halo, radius: 2)
                .lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 0)
            // Gợi ý phím chọn nhanh ⌘1…⌘9; rê chuột hoặc tab đang mở thì thay bằng nút đóng.
            ZStack {
                if i < 9, !(active || hovered) {
                    Text("⌘\(i + 1)")
                        .font(.system(size: 10, weight: .medium))
                        .foregroundStyle(fg.opacity(0.55))
                        .shadow(color: halo, radius: 2)
                }
                // Nút đóng: tab đang mở màu đỏ, tab không mở màu xanh (kính trong vì nằm trên nền aurora);
                // rê chuột vào nút thì nền đậm, chữ trắng.
                let onClose = hoverClose == t.id
                Button { brain.confirmCloseTab(i) } label: {
                    Image(systemName: "xmark").font(.system(size: 8.5, weight: .bold))
                        .foregroundStyle(onClose ? Color.white : (active ? Color.red : Color.blue))
                        .frame(width: 18, height: 18)
                        .background {
                            Circle().fill((active ? Color.red : Color.blue).opacity(onClose ? 0.9 : 0.14))
                        }
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .glassEffect(active ? .identity : .clear.interactive(), in: .circle)
                .onHover { hoverClose = $0 ? t.id : (hoverClose == t.id ? nil : hoverClose) }
                .animation(.easeOut(duration: 0.12), value: onClose)
                .opacity(active || hovered ? 1 : 0)
                .help(brain.tr("Đóng tab (⌘W)", "Close tab (⌘W)"))
            }
            .frame(width: 24)
        }
        .padding(.leading, 12).padding(.trailing, 7)
        .padding(.horizontal, flare)
        .frame(minWidth: 110, maxWidth: 230, maxHeight: .infinity)
        .padding(.top, 4)
        .background {
            if active {
                ChromeTabShape(flare: flare).fill(fill)
            } else if hovered {
                RoundedRectangle(cornerRadius: 8).fill(fg.opacity(0.1))
                    .padding(.horizontal, flare + 2).padding(.top, 4).padding(.bottom, 4)
            }
        }
        .overlay(alignment: .trailing) {
            if showDivider {
                Rectangle().fill(fg.opacity(0.3)).frame(width: 1, height: 16).padding(.top, 4).padding(.trailing, flare / 2)
            }
        }
        .contentShape(Rectangle())
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { widths[t.id] = $0 }
        .offset(x: dragID == t.id ? dragOffset : 0)
        // Tab đang kéo đi theo chuột (không hiệu ứng); các tab khác trượt sang chỗ mới có hiệu ứng.
        .transaction { if dragID == t.id { $0.animation = nil } }
        .onTapGesture { brain.selectTab(i) }
        .onHover { hover = $0 ? t.id : (hover == t.id ? nil : hover) }
        .gesture(
            // Toạ độ toàn cục: toạ độ cục bộ dời theo `.offset` của chính tab đang kéo, làm độ lệch đổi qua lại (giật).
            DragGesture(minimumDistance: 6, coordinateSpace: .global)
                .onChanged { v in
                    // Kéo xuống khỏi thanh tab: chuyển sang thả vào khung terminal để chia màn hình (kéo lại gần thì quay về đổi chỗ tab).
                    let away = abs(v.translation.height)
                    if away > 28 || (brain.dockDrag != nil && away > 14) {
                        if dragID != t.id { dragID = t.id; dragBase = 0 }
                        withAnimation(.spring(response: 0.25, dampingFraction: 0.85)) { dragOffset = 0 }
                        brain.dockDrag = DockDrag(tab: t.id, point: v.location)
                    } else {
                        brain.dockDrag = nil
                        drag(t, v.translation.width)
                    }
                }
                .onEnded { v in
                    withAnimation(.spring(response: 0.25, dampingFraction: 0.85)) { dragOffset = 0 }
                    dragID = nil; dragBase = 0
                    // Không thả vào ô nào: như Chrome, tab vừa kéo thành tab đang mở.
                    let docked = brain.dockDrag.map { brain.finishDock($0) } ?? false
                    brain.dockDrag = nil
                    if !docked, let i = brain.tabs.firstIndex(where: { $0.id == t.id }) { brain.selectTab(i) }
                }
        )
        .contextMenu {
            let selfSplit = t.id == brain.tab.id
            Button(brain.tr("Chia sang phải", "Split Right")) { brain.split(t.id, edge: .right) }
                .disabled(selfSplit && (brain.paneRoot != nil || brain.tabs.count < 2))
            Button(brain.tr("Chia xuống dưới", "Split Down")) { brain.split(t.id, edge: .bottom) }
                .disabled(selfSplit && (brain.paneRoot != nil || brain.tabs.count < 2))
            if brain.paneRoot != nil {
                Divider()
                Button(brain.tr("Bỏ chia màn hình", "Unsplit")) { brain.unsplit() }
            }
        }
        .help(t.workingDir)
    }
}

/// Bấm đúp vào dải thanh tiêu đề (cạnh ba nút đỏ / vàng / xanh) của cửa sổ chính: bật / tắt toàn màn hình.
/// Dải này do AppKit giữ nên view SwiftUI không nhận được cú bấm; bắt ở mức sự kiện (hành vi mặc định của hệ thống là phóng to / thu cửa sổ).
@MainActor enum TitlebarDoubleClick {
    private static var monitor: Any?
    static func install() {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .leftMouseDown) { e in
            MainActor.assumeIsolated {
                let b = Brain.shared
                guard e.clickCount == 2, let w = e.window, w === b.mainWindow, !w.styleMask.contains(.fullScreen) else { return e }
                let fromTop = w.frame.height - e.locationInWindow.y
                let x = e.locationInWindow.x
                // Chỉ dải thanh tiêu đề; chừa ba nút bên trái và, khi header ẩn, hai nút nhỏ ở góc trên phải.
                guard fromTop >= 0, fromTop < 30, x > 84, !(b.hideChrome && x > w.frame.width - 100) else { return e }
                w.toggleFullScreen(nil)
                b.focusTick += 1
                return nil
            }
        }
    }
}

/// Vùng trống kéo để di chuyển cửa sổ; bấm đúp thì chạy `onDoubleClick`.
struct WindowDragArea: NSViewRepresentable {
    var onDoubleClick: () -> Void
    final class V: NSView {
        var onDoubleClick: () -> Void = {}
        override var mouseDownCanMoveWindow: Bool { true }
        override func mouseDown(with event: NSEvent) {
            if event.clickCount == 2 { onDoubleClick() } else { window?.performDrag(with: event) }
        }
    }
    func makeNSView(context: Context) -> V { let v = V(); v.onDoubleClick = onDoubleClick; return v }
    func updateNSView(_ v: V, context: Context) { v.onDoubleClick = onDoubleClick }
}

/// Lấy NSWindow chứa view (để `Brain` biết đâu là cửa sổ chính).
private struct WindowReader: NSViewRepresentable {
    let onWindow: (NSWindow?) -> Void
    final class V: NSView {
        var onWindow: (NSWindow?) -> Void = { _ in }
        override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); onWindow(window) }
    }
    func makeNSView(context: Context) -> V { let v = V(); v.onWindow = onWindow; return v }
    func updateNSView(_ v: V, context: Context) { v.onWindow = onWindow }
}
