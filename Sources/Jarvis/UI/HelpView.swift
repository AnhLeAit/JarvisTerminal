import SwiftUI

/// Trợ giúp › JarvisTerminal Help (⌘?): mọi tính năng theo chủ đề, có tìm kiếm. Nội dung ở `HelpContent`.
@MainActor @Observable final class HelpState {
    static let shared = HelpState()
    var topic = "start"
    var query = ""
}

enum HelpWindow {
    private static var window: NSWindow?

    /// Mở cửa sổ Trợ giúp, ở chủ đề `topic` nếu có.
    @MainActor static func show(_ topic: String? = nil) {
        if let topic { HelpState.shared.topic = topic; HelpState.shared.query = "" }
        if let w = window {
            NSApp.activate(ignoringOtherApps: true)
            w.makeKeyAndOrderFront(nil)
            return
        }
        let host = NSHostingController(rootView: HelpView(brain: Brain.shared))
        let w = NSWindow(contentViewController: host)
        w.title = Brain.shared.tr("Trợ giúp JarvisTerminal", "JarvisTerminal Help")
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable]
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 920, height: 660))
        w.contentMinSize = NSSize(width: 760, height: 520)
        w.setFrameAutosaveName("JarvisHelp")
        w.center()
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: w, queue: .main) { _ in
            MainActor.assumeIsolated { window = nil }
        }
        window = w
        NSApp.activate(ignoringOtherApps: true)
        w.makeKeyAndOrderFront(nil)
    }
}

struct HelpView: View {
    @Bindable var brain: Brain
    @Bindable private var state = HelpState.shared

    private var topics: [HelpTopic] {
        let q = state.query.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return HelpContent.all }
        return HelpContent.all.filter { $0.searchText.localizedCaseInsensitiveContains(q) || fold($0.searchText).contains(fold(q)) }
    }

    private func fold(_ s: String) -> String { s.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: nil) }

    var body: some View {
        NavigationSplitView {
            List(selection: Binding(get: { state.topic as String? }, set: { if let t = $0 { state.topic = t } })) {
                ForEach(HelpContent.groups, id: \.vi) { g in
                    let items = topics.filter { $0.group.vi == g.vi }
                    if !items.isEmpty {
                        Section(g.text(brain.lang)) {
                            ForEach(items) { t in
                                Label {
                                    Text(t.title.text(brain.lang))
                                } icon: {
                                    HelpIcon(symbol: t.symbol, tint: t.tint, size: 24)
                                }
                                .tag(t.id)
                            }
                        }
                    }
                }
            }
            .navigationSplitViewColumnWidth(min: 210, ideal: 240, max: 300)
        } detail: {
            if let t = topics.first(where: { $0.id == state.topic }) ?? topics.first {
                TopicDetail(brain: brain, topic: t, query: state.query)
                    .id(t.id)
            } else {
                ContentUnavailableView(brain.tr("Không có kết quả", "No Results"), systemImage: "magnifyingglass",
                                       description: Text(brain.tr("Thử từ khoá khác.", "Try another keyword.")))
            }
        }
        .searchable(text: $state.query, placement: .sidebar, prompt: brain.tr("Tìm trong Trợ giúp", "Search Help"))
        .onChange(of: state.query) {
            if let first = topics.first, !topics.contains(where: { $0.id == state.topic }) { state.topic = first.id }
        }
        .frame(minWidth: 760, minHeight: 520)
    }
}

private struct TopicDetail: View {
    let brain: Brain
    let topic: HelpTopic
    let query: String

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                HStack(spacing: 14) {
                    HelpIcon(symbol: topic.symbol, tint: topic.tint, size: 56)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(topic.title.text(brain.lang)).font(.system(size: 26, weight: .bold))
                        Text(topic.summary.text(brain.lang)).font(.callout).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                ForEach(Array(topic.sections.enumerated()), id: \.offset) { _, sec in
                    VStack(alignment: .leading, spacing: 10) {
                        Text(sec.title.text(brain.lang)).font(.title3.weight(.semibold))
                        ForEach(Array(sec.blocks.enumerated()), id: \.offset) { _, b in block(b) }
                    }
                }
            }
            .padding(28)
            .frame(maxWidth: 720, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// Markdown nội dòng (**đậm**, *nghiêng*, `mã`); lỗi thì hiện chữ thô.
    private func md(_ s: String) -> Text {
        let opts = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        if let a = try? AttributedString(markdown: s, options: opts) { return Text(a) }
        return Text(s)
    }

    @ViewBuilder private func block(_ b: HelpBlock) -> some View {
        switch b {
        case .text(let t):
            md(t.text(brain.lang)).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        case .bullets(let items):
            VStack(alignment: .leading, spacing: 7) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, i in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("•").foregroundStyle(Color.accentColor)
                        md(i.text(brain.lang)).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    }
                }
            }
        case .steps(let items):
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(items.enumerated()), id: \.offset) { n, i in
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text("\(n + 1)")
                            .font(.caption.weight(.bold)).foregroundStyle(.white)
                            .frame(width: 20, height: 20)
                            .background(Color.accentColor, in: Circle())
                        md(i.text(brain.lang)).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    }
                }
            }
        case .terms(let items):
            card {
                ForEach(Array(items.enumerated()), id: \.offset) { n, i in
                    if n > 0 { Divider().opacity(0.5) }
                    HStack(alignment: .firstTextBaseline, spacing: 14) {
                        md("**" + i.0.text(brain.lang) + "**")
                            .frame(width: 200, alignment: .leading)
                        md(i.1.text(brain.lang)).foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 2)
                }
            }
        case .keys(let items):
            card {
                ForEach(Array(items.enumerated()), id: \.offset) { n, i in
                    if n > 0 { Divider().opacity(0.5) }
                    HStack(alignment: .firstTextBaseline, spacing: 14) {
                        Text(i.0)
                            .font(.system(size: 12.5, weight: .medium, design: .monospaced))
                            .padding(.horizontal, 7).padding(.vertical, 2)
                            .background(Color.primary.opacity(0.08), in: RoundedRectangle(cornerRadius: 5))
                            .frame(width: 170, alignment: .leading)
                        md(i.1.text(brain.lang)).foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 2)
                }
            }
        case .liveCommands:
            card {
                let list = brain.trainableCommands
                ForEach(Array(list.enumerated()), id: \.offset) { n, c in
                    if n > 0 { Divider().opacity(0.5) }
                    VStack(alignment: .leading, spacing: 2) {
                        Text("🇻🇳 \(c.vi)").font(.system(size: 13, weight: .medium))
                        Text("🇬🇧 \(c.en)").font(.system(size: 13, weight: .medium))
                        Text(brain.tr(c.what, c.whatEn)).font(.callout).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 2)
                }
            }
        }
    }

    private func card<C: View>(@ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 6) { content() }
            .padding(.horizontal, 14).padding(.vertical, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

/// Ô biểu tượng bo góc, nền gradient màu, biểu tượng trắng (như System Settings).
struct HelpIcon: View {
    let symbol: String
    let tint: Color
    let size: CGFloat

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: size * 0.52, weight: .semibold))
            .foregroundStyle(.white)
            .shadow(color: .black.opacity(0.18), radius: 1, y: 0.5)
            .frame(width: size, height: size)
            .background(
                RoundedRectangle(cornerRadius: size * 0.23, style: .continuous)
                    .fill(LinearGradient(colors: [tint.opacity(0.85), tint], startPoint: .top, endPoint: .bottom))
            )
            .overlay(RoundedRectangle(cornerRadius: size * 0.23, style: .continuous).strokeBorder(.white.opacity(0.22), lineWidth: 0.5))
    }
}
