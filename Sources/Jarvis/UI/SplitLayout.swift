import SwiftUI

// Chia đôi màn hình kiểu VS Code: kéo một tab từ thanh tab xuống khung terminal, thả vào cạnh (trái / phải / trên / dưới)
// của một ô để chia, hoặc thả vào giữa ô để đổi tab trong ô đó. Mỗi ô là một tab (một phiên PTY); ô đang gõ là tab đang mở (`Brain.tab`).

enum SplitAxis { case horizontal, vertical }     // horizontal = hai ô cạnh nhau, vertical = hai ô chồng lên nhau
enum DockEdge { case left, right, top, bottom, center }

/// Cây bố cục các ô. Lá = id của tab; nút chia có hai nhánh và tỉ lệ của nhánh đầu.
indirect enum PaneNode: Equatable {
    case leaf(UUID)
    case split(id: UUID, axis: SplitAxis, ratio: CGFloat, a: PaneNode, b: PaneNode)

    var leaves: [UUID] {
        switch self {
        case .leaf(let id): [id]
        case .split(_, _, _, let a, let b): a.leaves + b.leaves
        }
    }

    func contains(_ id: UUID) -> Bool { leaves.contains(id) }

    /// Bỏ lá `id` rồi gộp nhánh còn lại; nil nếu cây hết lá.
    func removing(_ id: UUID) -> PaneNode? {
        switch self {
        case .leaf(let x): return x == id ? nil : self
        case .split(let s, let ax, let r, let a, let b):
            let na = a.removing(id), nb = b.removing(id)
            if let na, let nb { return .split(id: s, axis: ax, ratio: r, a: na, b: nb) }
            return na ?? nb
        }
    }

    func replacing(_ id: UUID, with n: PaneNode) -> PaneNode {
        switch self {
        case .leaf(let x): return x == id ? n : self
        case .split(let s, let ax, let r, let a, let b):
            return .split(id: s, axis: ax, ratio: r, a: a.replacing(id, with: n), b: b.replacing(id, with: n))
        }
    }

    func settingRatio(_ sid: UUID, _ ratio: CGFloat) -> PaneNode {
        switch self {
        case .leaf: return self
        case .split(let s, let ax, let r, let a, let b):
            return .split(id: s, axis: ax, ratio: s == sid ? ratio : r, a: a.settingRatio(sid, ratio), b: b.settingRatio(sid, ratio))
        }
    }

    /// Đặt tab `tab` vào cạnh `edge` của ô `target` (tab đang ở ô khác thì được chuyển đi).
    func docking(_ tab: UUID, onto target: UUID, edge: DockEdge) -> PaneNode {
        guard tab != target, let base = removing(tab), base.contains(target) else { return self }
        let t = PaneNode.leaf(tab), g = PaneNode.leaf(target)
        let node: PaneNode
        switch edge {
        case .center: node = t
        case .left: node = .split(id: UUID(), axis: .horizontal, ratio: 0.5, a: t, b: g)
        case .right: node = .split(id: UUID(), axis: .horizontal, ratio: 0.5, a: g, b: t)
        case .top: node = .split(id: UUID(), axis: .vertical, ratio: 0.5, a: t, b: g)
        case .bottom: node = .split(id: UUID(), axis: .vertical, ratio: 0.5, a: g, b: t)
        }
        return base.replacing(target, with: node)
    }
}

/// Tab đang được kéo ra khỏi thanh tab (toạ độ toàn cục của cửa sổ).
struct DockDrag: Equatable {
    var tab: UUID
    var point: CGPoint
}

struct DockHit {
    var target: UUID
    var edge: DockEdge
    var rect: CGRect        // vùng xem trước (toạ độ toàn cục)
}

extension Brain {
    /// Ô và cạnh dưới con trỏ khi kéo tab; nil nếu con trỏ ngoài mọi ô hoặc ô đó chính là tab đang kéo.
    /// Chưa chia mà kéo chính tab đang mở: thả vào một cạnh thì nó sang cạnh đó, tab bên cạnh nó lấp phần còn lại.
    func dockHit(_ d: DockDrag) -> DockHit? {
        let visible = paneRoot?.leaves ?? [tab.id]
        guard let shown = visible.first(where: { paneFrames[$0]?.contains(d.point) == true }),
              let r = paneFrames[shown], r.width > 0, r.height > 0 else { return nil }
        var id = shown
        if id == d.tab {
            guard let partner = splitPartner(of: d.tab) else { return nil }
            id = partner
        }
        let fx = (d.point.x - r.minX) / r.width, fy = (d.point.y - r.minY) / r.height
        let m = min(fx, 1 - fx, fy, 1 - fy)
        let edge: DockEdge
        // Thả lên thanh tab của ô (28 pt trên cùng) = vào nhóm của ô đó, như thả vào giữa.
        if paneRoot != nil, d.point.y - r.minY < 28 { edge = .center }
        else if m > 0.3 { edge = .center }
        else if m == fx { edge = .left }
        else if m == 1 - fx { edge = .right }
        else if m == fy { edge = .top }
        else { edge = .bottom }
        if shown == d.tab, edge == .center { return nil }   // thả giữa: vẫn như cũ
        let preview: CGRect
        switch edge {
        case .center: preview = r
        case .left: preview = CGRect(x: r.minX, y: r.minY, width: r.width / 2, height: r.height)
        case .right: preview = CGRect(x: r.midX, y: r.minY, width: r.width / 2, height: r.height)
        case .top: preview = CGRect(x: r.minX, y: r.minY, width: r.width, height: r.height / 2)
        case .bottom: preview = CGRect(x: r.minX, y: r.midY, width: r.width, height: r.height / 2)
        }
        return DockHit(target: id, edge: edge, rect: preview)
    }
}

/// Vùng terminal: một ô (chưa chia) hoặc cây các ô, kèm lớp gợi ý vùng thả khi đang kéo tab.
struct SplitArea: View {
    @Bindable var brain: Brain
    let fg: Color
    let bg: Color

    var body: some View {
        Group {
            if let root = brain.paneRoot {
                // Lùi vào 4: viền ô (bo 8) đồng tâm với góc ngoài (bo 12) của khung terminal nên không bị cắt.
                PaneTreeView(brain: brain, node: root, fg: fg, bg: bg).padding(4)
            } else {
                TerminalPane(brain: brain, tab: brain.tab, split: false, fg: fg, bg: bg).id(brain.tab.id)
            }
        }
        .overlay { DockOverlay(brain: brain) }
    }
}

private struct PaneTreeView: View {
    @Bindable var brain: Brain
    let node: PaneNode
    let fg: Color
    let bg: Color
    @State private var startRatio: CGFloat?
    private static let gap: CGFloat = 10
    @State private var hoverDivider = false

    var body: some View {
        switch node {
        case .leaf(let id):
            if let t = brain.tabs.first(where: { $0.id == id }) {
                TerminalPane(brain: brain, tab: t, split: true, fg: fg, bg: bg).id(id)
            }
        case .split(let sid, let axis, let ratio, let a, let b):
            GeometryReader { geo in
                let horizontal = axis == .horizontal
                let total = max(1, (horizontal ? geo.size.width : geo.size.height) - Self.gap)
                let minSize: CGFloat = horizontal ? 200 : 90
                let first = min(max(total * ratio, minSize), max(minSize, total - minSize))
                let layout = horizontal ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
                layout {
                    PaneTreeView(brain: brain, node: a, fg: fg, bg: bg)
                        .frame(width: horizontal ? first : nil, height: horizontal ? nil : first)
                    divider(horizontal)
                        .gesture(
                            DragGesture(minimumDistance: 1, coordinateSpace: .global)
                                .onChanged { v in
                                    let start = startRatio ?? ratio
                                    startRatio = start
                                    let d = horizontal ? v.translation.width : v.translation.height
                                    brain.setRatio(sid, min(0.9, max(0.1, start + d / total)))
                                }
                                .onEnded { _ in startRatio = nil; brain.focusTick += 1 }
                        )
                    PaneTreeView(brain: brain, node: b, fg: fg, bg: bg)
                }
            }
        }
    }

    /// Thanh ngăn có ba chấm ở giữa (gợi ý kéo được); rê chuột hoặc đang kéo thì sáng màu nhấn.
    private func divider(_ horizontal: Bool) -> some View {
        let lit = hoverDivider || startRatio != nil
        return ZStack {
            RoundedRectangle(cornerRadius: 3)
                .fill(lit ? Color.accentColor.opacity(0.75) : fg.opacity(0.22))
                .frame(width: horizontal ? 4 : nil, height: horizontal ? nil : 4)
            Group {
                if horizontal { VStack(spacing: 3) { dots(lit) } } else { HStack(spacing: 3) { dots(lit) } }
            }
            .padding(2)
            .background(Capsule().fill(lit ? Color.accentColor : fg.opacity(0.45)))
        }
        .frame(width: horizontal ? Self.gap : nil, height: horizontal ? nil : Self.gap)
        .contentShape(Rectangle())
        .onHover { inside in
            hoverDivider = inside
            if inside { (horizontal ? NSCursor.resizeLeftRight : NSCursor.resizeUpDown).push() } else { NSCursor.pop() }
        }
        .animation(.easeOut(duration: 0.12), value: lit)
        .help(brain.tr("Kéo để đổi kích thước", "Drag to resize"))
    }

    @ViewBuilder private func dots(_ lit: Bool) -> some View {
        ForEach(0..<3, id: \.self) { _ in Circle().fill(lit ? Color.white : bgDot).frame(width: 3, height: 3) }
    }
    private var bgDot: Color { Color(nsColor: .windowBackgroundColor) }
}

/// Một ô terminal của một tab. Bấm / gõ vào ô thì tab đó thành tab đang mở.
struct TerminalPane: View {
    @Bindable var brain: Brain
    let tab: TerminalTab
    let split: Bool
    let fg: Color
    let bg: Color
    @Environment(\.colorScheme) private var scheme
    @FocusState private var manualFocused: Bool
    private let cols: CGFloat = 110

    private var active: Bool { brain.tab.id == tab.id }

    /// Ô nhập lệnh của tab (lúc chưa có phiên), nằm ngay trong khung terminal của tab.
    private var manualRow: some View {
        VStack(spacing: 0) {
            Divider().opacity(0.3)
            HStack(spacing: 8) {
                Text("›").font(.system(size: 14, design: .monospaced)).foregroundStyle(fg.opacity(0.5))
                TextField(brain.tr("Enter để mở terminal, gõ lệnh bất kỳ rồi Enter để chạy, hoặc “open claude” / “open kiro”…", "Press Enter to open a terminal, type any command and Enter to run it, or “open claude” / “open kiro”…"),
                          text: Bindable(tab).manualInput)
                    .textFieldStyle(.plain)
                    .font(.system(size: 12.5, design: .monospaced))
                    .foregroundStyle(fg)
                    .focused($manualFocused)
                    .onSubmit { brain.focusPane(tab.id); brain.submitManual() }
                    .task { if active { manualFocused = true } }
                    .onChange(of: manualFocused) { _, on in if on { brain.focusPane(tab.id) } }
                    .onChange(of: brain.manualFocusTick) { if active { manualFocused = true } }
                    .onChange(of: brain.focusTick) {
                        // Terminal giành focus sau mỗi focusTick: chờ nó xong rồi trả focus lại ô gõ lệnh để con trỏ nháy.
                        Task { @MainActor in
                            try? await Task.sleep(for: .milliseconds(80))
                            if active, !tab.sessionRunning, brain.phase != .capturing, brain.phase != .speaking { manualFocused = true }
                        }
                    }
            }
            .padding(.horizontal, 14).padding(.vertical, 9)
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            if split { header }
            GeometryReader { geo in
                let fs = min(15, max(8, (geo.size.width - 28) / (cols * 0.602))) * tab.zoom
                TerminalTextView(
                    text: tab.styledRuns.isEmpty
                        ? NSAttributedString(
                            string: tab.screenText.isEmpty
                                ? brain.tr("Nói “Jarvis, mở Claude” hoặc “Jarvis, mở Kiro”.\n⌘ (nhấn riêng): nghe lệnh, ⌘ ×2: đọc vài dòng cuối. Gõ phím như terminal bình thường.",
                                           "Say “Jarvis, open Claude” or “Jarvis, open Kiro”.\n⌘ (on its own): listen for a command, ⌘ ×2: read the last lines. Type as in a normal terminal.")
                                : tab.screenText,
                            attributes: [.font: NSFont.monospacedSystemFont(ofSize: tab.screenText.isEmpty ? max(fs, 14) : fs,
                                                                         weight: tab.screenText.isEmpty ? .medium : .regular),
                                         .foregroundColor: NSColor(tab.screenText.isEmpty ? fg.opacity(0.9) : fg)])
                        : tab.attributed(dark: TermColors(hex: brain.terminalBg, scheme: scheme).dark, fg: NSColor(fg), bg: NSColor(bg), size: fs),
                    focusTick: brain.focusTick,
                    isActive: active,
                    onFocus: { brain.focusPane(tab.id) },
                    onKey: { brain.focusPane(tab.id); brain.terminalKey($0) },
                    onClick: { brain.focusPane(tab.id); brain.terminalClick(at: $0) },
                    onCut: { brain.focusPane(tab.id); brain.terminalCut($0) },
                    onFiles: { brain.focusPane(tab.id); brain.pasteFiles($0) },
                    onText: { brain.focusPane(tab.id); brain.terminalText($0, deleting: $1) },
                    // Chụm hai ngón trên một ô: chỉ ô đó đổi cỡ chữ.
                    onZoom: { brain.focusPane(tab.id); brain.terminalZoom = tab.zoom * (1 + Double($0)) },
                    onCompose: { brain.composing = $0 },
                    onWheel: { tab.session?.wheel($0) ?? false },
                    cursor: tab.termCursor,
                    editCursor: ANSI.editCursor(runs: tab.styledRuns, cursor: tab.termCursor),
                    idle: !tab.sessionRunning && tab.screenText.isEmpty,
                    onIdleClick: { brain.focusPane(tab.id); brain.manualFocusTick += 1 })
                .onChange(of: [TerminalTextView.cols(width: geo.size.width, fs: fs), TerminalTextView.rows(height: geo.size.height, fs: fs)],
                          initial: true) { _, v in
                    tab.cols = v[0]
                    tab.rows = v[1]
                    tab.session?.resize(cols: v[0], rows: v[1])
                }
                // Hiệu ứng phím vừa nhấn: giữa ô terminal đang hiện tab nhận phím.
                .overlay {
                    ZStack { ForEach(brain.flashes.filter { $0.window == nil && $0.tab == tab.id }) { KeyBadge(flash: $0) } }
                        .allowsHitTesting(false)
                }
                .overlay(alignment: .bottomLeading) {
                    if active, !brain.composing.isEmpty {
                        Text(brain.composing)
                            .font(.system(size: 14, design: .monospaced)).underline()
                            .padding(.horizontal, 8).padding(.vertical, 4)
                            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 6))
                            .padding(10)
                            .allowsHitTesting(false)
                    }
                }
            }
            if !tab.sessionRunning { manualRow }
        }
        .clipShape(RoundedRectangle(cornerRadius: split ? 8 : 0))
        .overlay {
            if split {
                RoundedRectangle(cornerRadius: 8)
                    .strokeBorder(active ? Color.accentColor.opacity(0.9) : fg.opacity(0.3), lineWidth: active ? 2 : 1)
                    .allowsHitTesting(false)
            }
        }
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { brain.paneFrames[tab.id] = $0 }
    }

    /// Thanh tab của ô: mọi tab trong nhóm của ô (tab đang hiện nổi lên), rồi nút +.
    private var header: some View {
        let members = brain.group(of: tab.id).compactMap { id in brain.tabs.first { $0.id == id } }
        // Nền thanh hơi đậm hơn terminal; tab đang hiện không tô nên liền một màu với terminal bên dưới.
        let bar = fg.opacity(0.06)
        return HStack(spacing: 0) {
            ForEach(members, id: \.id) { t in
                PaneTabChip(brain: brain, tab: t, shown: t.id == tab.id, paneActive: active, fg: fg)
            }
            PanePlusButton(fg: fg) { brain.newPane(beside: tab.id) }
                .padding(.leading, 4).padding(.trailing, 2)
                .frame(maxHeight: .infinity)
                .background(bar)
                .help(brain.tr("Tab mới trong ô này (⌘T)", "New tab in this pane (⌘T)"))
            bar
        }
        .frame(height: 28, alignment: .bottom)
        .contentShape(Rectangle())
        .onTapGesture { brain.focusPane(tab.id) }
    }
}

/// Một tab trên thanh tab của ô: bấm để hiện, (x) đóng, kéo ra một cạnh / sang ô khác để chia lại.
private struct PaneTabChip: View {
    @Bindable var brain: Brain
    let tab: TerminalTab
    let shown: Bool          // tab đang hiện trong ô
    let paneActive: Bool     // ô đang gõ
    let fg: Color
    @State private var hover = false
    @State private var hoverClose = false

    var body: some View {
        let lit = shown && paneActive
        let index = brain.tabs.firstIndex { $0.id == tab.id }
        HStack(spacing: 7) {
            // Chấm trạng thái bên trái: cam = đang chờ trả lời, xanh = đang chạy phiên.
            Circle()
                .fill(tab.attention ? Color.orange : (tab.sessionRunning ? Color.green : fg.opacity(0.25)))
                .frame(width: 7, height: 7)
            Text(tab.title)
                .font(.system(size: 12, weight: lit ? .semibold : .medium))
                .foregroundStyle(fg.opacity(lit ? 1 : shown ? 0.8 : 0.6))
                .lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 0)
            // Gợi ý ⌘1…⌘9 như thanh tab trên cùng; tab đang hiện hoặc rê chuột thì thay bằng nút đóng.
            ZStack {
                if let index, index < 9, !(shown || hover) {
                    Text("⌘\(index + 1)")
                        .font(.system(size: 10, weight: .medium))
                        .foregroundStyle(fg.opacity(0.5))
                }
                // Nút đóng kính lỏng: rê chuột vào thì nền đỏ, dấu x trắng. Đang chạy phiên thì hỏi trước.
                Button { if let i = brain.tabs.firstIndex(where: { $0.id == tab.id }) { brain.confirmCloseTab(i) } } label: {
                    Image(systemName: "xmark").font(.system(size: 8.5, weight: .bold))
                        .foregroundStyle(hoverClose ? Color.white : fg.opacity(0.7))
                        .frame(width: 18, height: 18)
                        .background { Circle().fill(Color.red.opacity(hoverClose ? 0.9 : 0)) }
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .glassEffect(.clear.interactive(), in: .circle)
                .onHover { hoverClose = $0 }
                .animation(.easeOut(duration: 0.12), value: hoverClose)
                .opacity(shown || hover ? 1 : 0)
                .help(brain.tr("Đóng tab (⌘W)", "Close tab (⌘W)"))
            }
            .frame(width: 24)
        }
        .padding(.leading, 12).padding(.trailing, 5)
        .frame(maxHeight: .infinity)
        .frame(minWidth: 110, maxWidth: 200)
        // Tab đang hiện: không tô, để cùng màu với terminal bên dưới. Tab khác: tô nền thanh (đậm hơn khi rê chuột).
        .background(shown ? Color.clear : fg.opacity(hover ? 0.14 : 0.06))
        .contentShape(Rectangle())
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { brain.paneChipFrames[tab.id] = $0 }
        .onHover { hover = $0 }
        .onTapGesture { if let i = brain.tabs.firstIndex(where: { $0.id == tab.id }) { brain.selectTab(i) } }
        .gesture(
            DragGesture(minimumDistance: 6, coordinateSpace: .global)
                .onChanged { v in
                    // Kéo ngang trên thanh tab: đổi chỗ trong nhóm. Kéo xuống / ra xa: thả vào ô để chia lại.
                    let away = abs(v.translation.height)
                    if away > 28 || (brain.dockDrag != nil && away > 14) {
                        brain.dockDrag = DockDrag(tab: tab.id, point: v.location)
                    } else {
                        brain.dockDrag = nil
                        let x = v.location.x
                        if let other = brain.group(of: tab.id).first(where: { id in
                            guard id != tab.id, let r = brain.paneChipFrames[id] else { return false }
                            // Qua giữa tab bên cạnh thì đổi chỗ (không lắc qua lại ở mép).
                            return x > r.minX + r.width * 0.25 && x < r.maxX - r.width * 0.25
                        }) {
                            withAnimation(.spring(response: 0.25, dampingFraction: 0.85)) { brain.moveInGroup(tab.id, to: other) }
                        }
                    }
                }
                .onEnded { _ in
                    let docked = brain.dockDrag.map { brain.finishDock($0) } ?? false
                    brain.dockDrag = nil
                    if !docked, let i = brain.tabs.firstIndex(where: { $0.id == tab.id }) { brain.selectTab(i) }
                }
        )
        .help(tab.workingDir)
    }
}

/// Nút + nhỏ trên thanh tab của một ô; rê chuột thì nền đậm hơn.
private struct PanePlusButton: View {
    let fg: Color
    let action: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            Image(systemName: "plus").font(.system(size: 10, weight: .bold))
                .foregroundStyle(fg.opacity(hover ? 1 : 0.7))
                .frame(width: 20, height: 20)
                .background(Circle().fill(fg.opacity(hover ? 0.18 : 0.08)))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .animation(.easeOut(duration: 0.12), value: hover)
    }
}

/// Gợi ý vùng thả (xanh) và nhãn tab đi theo con trỏ khi đang kéo tab ra khỏi thanh tab.
private struct DockOverlay: View {
    @Bindable var brain: Brain

    var body: some View {
        GeometryReader { geo in
            let o = geo.frame(in: .global).origin
            if let d = brain.dockDrag {
                ZStack(alignment: .topLeading) {
                    if let hit = brain.dockHit(d) {
                        RoundedRectangle(cornerRadius: 6)
                            .fill(Color.accentColor.opacity(0.22))
                            .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color.accentColor.opacity(0.8), lineWidth: 2))
                            .frame(width: hit.rect.width, height: hit.rect.height)
                            .offset(x: hit.rect.minX - o.x, y: hit.rect.minY - o.y)
                            .animation(.easeOut(duration: 0.12), value: hit.rect)
                    }
                    Text(brain.tabs.first { $0.id == d.tab }?.title ?? "")
                        .font(.system(size: 12, weight: .medium))
                        .padding(.horizontal, 10).padding(.vertical, 5)
                        .background(.regularMaterial, in: Capsule())
                        .offset(x: d.point.x - o.x + 12, y: d.point.y - o.y + 12)
                }
            }
        }
        .allowsHitTesting(false)
    }
}
