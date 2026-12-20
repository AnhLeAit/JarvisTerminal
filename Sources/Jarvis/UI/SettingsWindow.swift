import SwiftUI
import ServiceManagement

/// Cửa sổ Cài đặt đầy đủ (⌘,): thanh bên chia mục + các nhóm cài đặt kiểu System Settings.
/// Popover ⚙ trong cửa sổ chính vẫn giữ các cài đặt hay dùng.
enum SettingsWindow {
    private static var window: NSWindow?

    @MainActor static func show(_ pane: SettingsPane = .general) {
        let brain = Brain.shared
        brain.settingsPane = pane
        if let w = window {
            NSApp.activate(ignoringOtherApps: true)
            w.makeKeyAndOrderFront(nil)
            return
        }
        let host = NSHostingController(rootView: SettingsRoot(brain: brain))
        host.sizingOptions = []
        // Đưa tiêu đề + .toolbar của SwiftUI lên toolbar thật của cửa sổ: header Liquid Glass như System Settings.
        host.sceneBridgingOptions = [.title, .toolbars]
        let w = NSWindow(contentViewController: host)
        w.title = brain.tr("Cài đặt", "Settings")
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        w.toolbar = NSToolbar(identifier: "JarvisSettingsToolbar")
        w.toolbarStyle = .unified
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 860, height: 600))
        w.contentMinSize = NSSize(width: 720, height: 440)
        w.setFrameAutosaveName("JarvisSettings")
        if !w.setFrameUsingName("JarvisSettings") { w.center() }
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: w, queue: .main) { _ in
            MainActor.assumeIsolated { window = nil }
        }
        window = w
        NSApp.activate(ignoringOtherApps: true)
        w.makeKeyAndOrderFront(nil)
    }
}

enum SettingsPane: String, CaseIterable, Identifiable {
    case general, voice, microphone, agents, offline, advanced, about
    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .general: "gearshape.fill"
        case .voice: "speaker.wave.2.fill"
        case .microphone: "mic.fill"
        case .agents: "sparkles"
        case .offline: "arrow.down.circle.fill"
        case .advanced: "gearshape.2.fill"
        case .about: "info.circle.fill"
        }
    }
    var color: Color {
        switch self {
        case .general: .gray
        case .voice: .pink
        case .microphone: .orange
        case .agents: .purple
        case .offline: .blue
        case .advanced: .gray
        case .about: .teal
        }
    }
    @MainActor func title(_ b: Brain) -> String {
        switch self {
        case .general: b.tr("Chung", "General")
        case .voice: b.tr("Giọng đọc", "Voice")
        case .microphone: b.tr("Micro", "Microphone")
        case .agents: b.tr("Trợ lý AI", "AI Agents")
        case .offline: b.tr("Thành phần offline", "Offline Components")
        case .advanced: b.tr("Nâng cao", "Advanced")
        case .about: b.tr("Giới thiệu", "About")
        }
    }
    /// Từ khoá cho ô tìm kiếm (cả Việt lẫn Anh).
    var keywords: String {
        switch self {
        case .general: "ngôn ngữ language giao diện theme dark light tối sáng login khởi động thư mục folder độ trong opacity ngắt lời interrupt báo alert phím key hiệu ứng animation flash"
        case .voice: "giọng đọc voice vieneu tốc độ rate trầm depth pitch âm lượng volume tắt tiếng mute thử test"
        case .microphone: "micro microphone mic bluetooth quyền permission"
        case .agents: "trợ lý agent kiro claude lệnh command"
        case .offline: "offline phowhisper vieneu tải download cài install dictation"
        case .advanced: "tin tưởng trusted thư mục folder lệnh giọng nói voice commands"
        case .about: "giới thiệu about phiên bản version"
        }
    }
    static let groups: [(String, String, [SettingsPane])] = [
        ("Ứng dụng", "App", [.general, .voice, .microphone]),
        ("Tích hợp", "Integrations", [.agents, .offline]),
        ("Khác", "Other", [.advanced, .about]),
    ]
}

private struct SettingsRoot: View {
    @Bindable var brain: Brain
    @State private var search = ""
    // Lịch sử điều hướng giữa các mục, giống nút ‹ › của System Settings.
    @State private var backStack: [SettingsPane] = []
    @State private var forwardStack: [SettingsPane] = []
    @State private var navigating = false

    private func goBack() {
        guard let p = backStack.popLast() else { return }
        forwardStack.append(brain.settingsPane)
        navigating = true
        brain.settingsPane = p
    }

    private func goForward() {
        guard let p = forwardStack.popLast() else { return }
        backStack.append(brain.settingsPane)
        navigating = true
        brain.settingsPane = p
    }

    private func visible(_ panes: [SettingsPane]) -> [SettingsPane] {
        let q = search.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return panes }
        return panes.filter { $0.title(brain).lowercased().contains(q) || $0.keywords.contains(q) }
    }

    var body: some View {
        NavigationSplitView {
            List(selection: Binding(get: { brain.settingsPane }, set: { if let p = $0 { brain.settingsPane = p } })) {
                ForEach(SettingsPane.groups, id: \.1) { vi, en, panes in
                    let shown = visible(panes)
                    if !shown.isEmpty {
                        Section(brain.tr(vi, en)) {
                            ForEach(shown) { p in
                                Label { Text(p.title(brain)) } icon: { IconTile(symbol: p.symbol, color: p.color, size: 22) }
                                    .tag(p)
                            }
                        }
                    }
                }
            }
            .listStyle(.sidebar)
            .frame(minWidth: 250)
            .navigationSplitViewColumnWidth(min: 250, ideal: 260, max: 320)
            .searchable(text: $search, placement: .sidebar, prompt: brain.tr("Tìm kiếm", "Search"))
        } detail: {
            SettingsDetail(brain: brain, pane: brain.settingsPane)
                .navigationTitle(brain.settingsPane.title(brain))
                .toolbar {
                    ToolbarItem(placement: .navigation) {
                        ControlGroup {
                            Button(action: goBack) { Image(systemName: "chevron.left") }
                                .disabled(backStack.isEmpty)
                                .help(brain.tr("Quay lại", "Back"))
                                .keyboardShortcut("[", modifiers: .command)
                            Button(action: goForward) { Image(systemName: "chevron.right") }
                                .disabled(forwardStack.isEmpty)
                                .help(brain.tr("Tiếp", "Forward"))
                                .keyboardShortcut("]", modifiers: .command)
                        }
                        .controlGroupStyle(.navigation)
                    }
                }
        }
        .onChange(of: brain.settingsPane) { old, _ in
            if navigating { navigating = false; return }
            backStack.append(old)
            forwardStack.removeAll()
        }
    }
}

/// Ô vuông bo góc có màu + biểu tượng trắng, giống System Settings.
struct IconTile: View {
    let symbol: String
    let color: Color
    var size: CGFloat = 28
    var body: some View {
        RoundedRectangle(cornerRadius: size * 0.26, style: .continuous)
            .fill(color.gradient)
            .frame(width: size, height: size)
            .overlay(Image(systemName: symbol).font(.system(size: size * 0.52, weight: .semibold)).foregroundStyle(.white))
    }
}

/// Một dòng cài đặt: icon, tiêu đề, mô tả ngắn, điều khiển bên phải.
private struct SettingRow<Control: View>: View {
    let symbol: String
    let color: Color
    let title: String
    var detail: String? = nil
    @ViewBuilder var control: Control

    var body: some View {
        HStack(spacing: 12) {
            IconTile(symbol: symbol, color: color)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                if let detail {
                    Text(detail).font(.callout).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 16)
            control
        }
        .padding(.vertical, 4)
    }
}

private struct SettingsDetail: View {
    @Bindable var brain: Brain
    let pane: SettingsPane
    @State private var editingAgent: Agent?
    @State private var loginError: String?

    var body: some View {
        Form {
            switch pane {
            case .general: general
            case .voice: voice
            case .microphone: microphone
            case .agents: agents
            case .offline: offline
            case .advanced: advanced
            case .about: about
            }
        }
        .formStyle(.grouped)
        .scrollEdgeEffectStyle(.soft, for: .top)
        .toggleStyle(.switch)
        .sheet(item: $editingAgent) { a in AgentEditor(brain: brain, agent: a) { editingAgent = nil } }
    }

    // MARK: Chung

    @ViewBuilder private var general: some View {
        Section {
            SettingRow(symbol: "globe", color: .blue, title: brain.tr("Ngôn ngữ", "Language"),
                       detail: brain.tr("Ngôn ngữ nhận lệnh, đọc trả lời và giao diện. Tiếng Việt cần model nhận dạng offline.",
                                        "Language for commands, spoken replies and the interface. Vietnamese needs the offline recognition model.")) {
                Picker("", selection: $brain.lang) {
                    ForEach(Lang.allCases) { l in Text(l.label).tag(l).selectionDisabled(!brain.offlineLangs.contains(l)) }
                }
                .labelsHidden().fixedSize()
            }
            SettingRow(symbol: "circle.lefthalf.filled", color: .indigo, title: brain.tr("Giao diện", "Appearance")) {
                Picker("", selection: $brain.theme) {
                    Text(brain.tr("Theo hệ thống", "System")).tag(Brain.Theme.system)
                    Text(brain.tr("Tối", "Dark")).tag(Brain.Theme.dark)
                    Text(brain.tr("Sáng", "Light")).tag(Brain.Theme.light)
                }
                .labelsHidden().pickerStyle(.segmented).fixedSize()
            }
            SettingRow(symbol: "paintpalette", color: .pink, title: brain.tr("Màu nền terminal", "Terminal background"),
                       detail: brain.tr("Chữ tự đổi sáng / tối theo màu nền.", "Text switches light / dark to match.")) {
                TerminalBgPicker(brain: brain)
            }
            SettingRow(symbol: "rectangle.on.rectangle", color: .cyan, title: brain.tr("Độ đậm nền terminal", "Terminal opacity"),
                       detail: brain.tr("Giảm để nhìn xuyên qua cửa sổ terminal.", "Lower it to see through the terminal window.")) {
                Slider(value: $brain.terminalAlpha, in: 0.1...1).frame(width: 160)
            }
            SettingRow(symbol: "power", color: .green, title: brain.tr("Mở khi đăng nhập", "Open at Login"),
                       detail: loginError ?? brain.tr("Tự mở JarvisTerminal khi bạn đăng nhập vào Mac.", "Start JarvisTerminal when you log in.")) {
                Toggle("", isOn: Binding(get: { SMAppService.mainApp.status == .enabled }, set: setLogin)).labelsHidden()
            }
        }
        Section(brain.tr("Hành vi", "Behavior")) {
            SettingRow(symbol: "waveform.badge.mic", color: .orange, title: brain.tr("Ngắt lời bằng giọng nói", "Interrupt by Voice"),
                       detail: brain.tr("Mic vẫn mở khi đang đọc: nói “Jarvis, dừng / tiếp / bỏ qua”. Tắt nếu hay tự ngắt vì nghe tiếng loa.",
                                        "Mic stays on while reading: say “Jarvis, stop / continue / skip”. Turn off if it keeps interrupting itself.")) {
                Toggle("", isOn: $brain.bargeIn).labelsHidden()
            }
            SettingRow(symbol: "bell.badge.fill", color: .red, title: brain.tr("Báo khi CLI hỏi hoặc làm xong", "Alert When the CLI Asks or Finishes"),
                       detail: brain.tr("Claude / Kiro hỏi quyền (y/n) hoặc xong việc dài: phát chuông và đọc các lựa chọn.",
                                        "When Claude / Kiro asks permission (y/n) or finishes a long task: chime and read the options.")) {
                Toggle("", isOn: $brain.alertPrompts).labelsHidden()
            }
            SettingRow(symbol: "keyboard", color: .teal, title: brain.tr("Hiệu ứng phím vừa nhấn", "Key Press Animation"),
                       detail: brain.tr("Hiện phím vừa nhấn (↑ ↓ ⏎ ⌘ ⌃…) giữa ô terminal đang gõ.",
                                        "Show the key you just pressed (↑ ↓ ⏎ ⌘ ⌃…) in the middle of the terminal pane you're typing in.")) {
                Toggle("", isOn: $brain.showKeyFlash).labelsHidden()
            }
        }
        Section(brain.tr("Thư mục làm việc", "Working Folder")) {
            SettingRow(symbol: "folder.fill", color: .blue, title: brain.tr("Thư mục", "Folder"),
                       detail: (brain.workingDir as NSString).abbreviatingWithTildeInPath) {
                Button(brain.tr("Chọn…", "Choose…")) { brain.chooseFolder() }
            }
            if brain.isWorkingDirTrusted {
                SettingRow(symbol: "checkmark.shield.fill", color: .green, title: brain.tr("Đã tin tưởng thư mục này", "This folder is trusted"),
                           detail: brain.tr("Trợ lý được chạy lệnh trong thư mục này mà không hỏi lại.", "Agents may run commands here without asking again.")) {
                    Button(brain.tr("Bỏ tin tưởng", "Stop Trusting")) { brain.untrustWorkingDir() }
                }
            }
        }
    }

    private func setLogin(_ on: Bool) {
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            loginError = nil
        } catch {
            loginError = brain.tr("Không đổi được: \(error.localizedDescription)", "Couldn't change: \(error.localizedDescription)")
        }
    }

    // MARK: Giọng đọc

    private var voiceStatusText: String {
        switch brain.voiceStatus {
        case .notInstalled: brain.tr("Chưa tải giọng VieNeu.", "VieNeu voice is not downloaded.")
        case .installing: brain.tr("Đang tải và cài đặt… (giữ app mở)", "Downloading and installing… (keep the app open)")
        case .stopped: brain.tr("Chưa chạy", "Not running")
        case .starting: brain.tr("Đang nạp model… (tạm dùng giọng hệ thống)", "Loading model… (using system voice meanwhile)")
        case .ready: brain.tr("Sẵn sàng · chạy trên máy, miễn phí", "Ready · runs on this Mac, free")
        case .failed(let e): brain.tr("Lỗi: \(e). Đang dùng giọng hệ thống.", "Error: \(e). Using system voice.")
        }
    }

    @ViewBuilder private var voice: some View {
        Section {
            SettingRow(symbol: "speaker.wave.2.fill", color: .pink, title: brain.tr("Bộ đọc", "Voice Engine"),
                       detail: brain.ttsEngine == .local ? voiceStatusText : brain.tr("Giọng có sẵn của macOS.", "Built-in macOS voice.")) {
                Picker("", selection: $brain.ttsEngine) {
                    Text(brain.tr("Hệ thống macOS", "macOS System")).tag(Speaker.Engine.system)
                    Text(brain.tr("VieNeu (cục bộ, tự nhiên)", "VieNeu (local, natural)")).tag(Speaker.Engine.local)
                }
                .labelsHidden().fixedSize()
            }
            if brain.ttsEngine == .local {
                switch brain.voiceStatus {
                case .notInstalled, .failed:
                    SettingRow(symbol: "arrow.down.circle.fill", color: .blue, title: brain.tr("Tải giọng VieNeu", "Download VieNeu Voice"),
                               detail: brain.tr("~1,5 GB, miễn phí, chạy offline. Cần internet một lần.", "~1.5 GB, free, runs offline. Needs internet once.")) {
                        Button(brain.tr("Tải về", "Download")) { brain.installVoice() }
                    }
                case .installing(let line):
                    SettingRow(symbol: "arrow.down.circle.fill", color: .blue, title: brain.tr("Đang tải…", "Downloading…"), detail: line) {
                        HStack { ProgressView().controlSize(.small); Button(brain.tr("Huỷ", "Cancel")) { brain.cancelVoiceInstall() } }
                    }
                default: EmptyView()
                }
                SettingRow(symbol: "person.wave.2.fill", color: .purple, title: brain.tr("Giọng tiếng Việt", "Vietnamese Voice")) {
                    Picker("", selection: $brain.localVoice) {
                        ForEach(VoiceServer.maleVoices, id: \.name) { v in Text("\(v.name)  (\(v.info))").tag(v.name) }
                    }
                    .labelsHidden().frame(maxWidth: 260)
                    .onChange(of: brain.localVoice) { brain.testVoice() }
                }
            }
            SettingRow(symbol: "play.circle.fill", color: .green, title: brain.tr("Thử giọng đọc", "Test Voice")) {
                Button(brain.tr("Phát thử", "Play")) { brain.testVoice() }
            }
        }
        Section(brain.tr("Âm thanh", "Sound")) {
            SettingRow(symbol: "gauge.with.dots.needle.50percent", color: .orange, title: brain.tr("Tốc độ đọc", "Speech Rate")) {
                Slider(value: $brain.rate, in: 0.35...0.65).frame(width: 180)
            }
            SettingRow(symbol: "speaker.fill", color: .gray, title: brain.tr("Âm lượng", "Volume")) {
                Slider(value: $brain.volume, in: 0...1).frame(width: 180)
            }
            SettingRow(symbol: "speaker.slash.fill", color: .red, title: brain.tr("Tắt tiếng giọng đọc", "Mute Voice")) {
                Toggle("", isOn: $brain.muted).labelsHidden()
            }
        }
        Section(brain.tr("Giọng macOS", "macOS Voice")) {
            SettingRow(symbol: "waveform.path", color: .indigo, title: brain.tr("Độ trầm giọng nam", "Male Voice Depth")) {
                Slider(value: $brain.voicePitch, in: 0.7...1.1).frame(width: 180)
            }
        }
    }

    // MARK: Micro

    @ViewBuilder private var microphone: some View {
        Section {
            SettingRow(symbol: "mic.fill", color: .orange, title: brain.tr("Bật micro", "Microphone On"),
                       detail: brain.tr("Nghe từ đánh thức “Jarvis”.", "Listen for the wake word “Jarvis”.")) {
                Toggle("", isOn: Binding(get: { brain.listeningEnabled }, set: { _ in brain.toggleListening() })).labelsHidden()
            }
            SettingRow(symbol: brain.micInUse?.symbol ?? "mic.slash.fill", color: .gray, title: brain.tr("Đang dùng", "In Use"),
                       detail: brain.micInUse.map { "\($0.name) · \($0.kindLabel(brain.lang == .vi))" } ?? brain.tr("Không tìm thấy micro", "No microphone found")) {
                EmptyView()
            }
            SettingRow(symbol: "slider.horizontal.3", color: .blue, title: brain.tr("Chọn micro", "Choose Microphone"),
                       detail: brain.micInUse?.kind == .bluetooth
                           ? brain.tr("Micro Bluetooth làm giảm chất lượng âm thanh tai nghe. Nên dùng micro có sẵn của máy.",
                                      "A Bluetooth mic lowers headphone audio quality. Prefer the built-in mic.")
                           : nil) {
                Picker("", selection: $brain.micUID) {
                    Text(brain.tr("Tự động (theo macOS)", "Automatic (macOS default)")).tag("")
                    ForEach(brain.micInputs) { d in Text("\(d.name) (\(d.kindLabel(brain.lang == .vi)))").tag(d.uid) }
                }
                .labelsHidden().frame(maxWidth: 260)
            }
        }
        .onAppear { brain.refreshMics() }
        Section(brain.tr("Quyền", "Permissions")) {
            SettingRow(symbol: "hand.raised.fill", color: .blue, title: brain.tr("Quyền micro và nhận dạng giọng nói", "Microphone & Speech Recognition Access"),
                       detail: brain.tr("Mở Cài đặt hệ thống nếu Jarvis không nghe được.", "Open System Settings if Jarvis can't hear you.")) {
                Button(brain.tr("Mở…", "Open…")) { brain.openPrivacySettings() }
            }
        }
    }

    // MARK: Trợ lý

    @ViewBuilder private var agents: some View {
        Section {
            SettingRow(symbol: "star.fill", color: .yellow, title: brain.tr("Trợ lý mặc định", "Default Agent"),
                       detail: brain.tr("Mở khi bạn nói “Jarvis” lần đầu hoặc bấm ▶.", "Opened when you first say “Jarvis” or press ▶.")) {
                Picker("", selection: $brain.agent) {
                    ForEach(brain.agents) { Text($0.title).tag($0) }
                }
                .labelsHidden().fixedSize()
            }
        }
        Section(brain.tr("Danh sách trợ lý", "Agents")) {
            ForEach(brain.agents) { a in
                SettingRow(symbol: a.builtin ? "sparkles" : "terminal.fill", color: a.builtin ? .purple : .gray, title: a.title,
                           detail: "“Jarvis, \(a.voice)” → \(a.command)") {
                    if !a.builtin {
                        HStack(spacing: 6) {
                            Button(brain.tr("Sửa", "Edit")) { editingAgent = a }
                            Button(role: .destructive) { brain.deleteAgent(a) } label: { Image(systemName: "trash") }
                        }
                    }
                }
            }
            Button {
                editingAgent = Agent(id: UUID().uuidString, title: "", voice: "", command: "")
            } label: {
                Label(brain.tr("Thêm trợ lý…", "Add Agent…"), systemImage: "plus")
            }
        }
    }

    // MARK: Offline

    @ViewBuilder private var offline: some View {
        Section(footer: Text(brain.tr("Tải một lần, sau đó chạy hoàn toàn trên máy, không cần internet.",
                                      "Download once, then everything runs on this Mac without internet."))) {
            component("waveform", .blue, brain.tr("Nhận dạng tiếng Việt", "Vietnamese Recognition"), "PhoWhisper-medium · ~1 GB",
                      ok: STTServer.installed, busy: { if case .installing = brain.sttStatus { true } else { false } }())
            component("person.wave.2.fill", .purple, brain.tr("Giọng đọc VieNeu (tuỳ chọn)", "VieNeu Voice (optional)"), "~1,5 GB",
                      ok: VoiceServer.installed, busy: { if case .installing = brain.voiceStatus { true } else { false } }())
            HStack {
                Spacer()
                Button(STTServer.installed && VoiceServer.installed
                       ? brain.tr("Mở màn hình cài đặt…", "Open Setup Screen…")
                       : brain.tr("Tải và cài đặt…", "Download and Install…")) { brain.bringToFront(); brain.openSetup() }
            }
        }
        Section {
            SettingRow(symbol: "keyboard.fill", color: .gray, title: brain.tr("Đọc chính tả của macOS", "macOS Dictation"),
                       detail: brain.tr("Nhận dạng tiếng Anh dùng gói offline của macOS.", "English recognition uses macOS's offline language pack.")) {
                Button(brain.tr("Mở…", "Open…")) { brain.openDictationSettings() }
            }
        }
    }

    private func component(_ symbol: String, _ color: Color, _ title: String, _ detail: String, ok: Bool, busy: Bool) -> some View {
        SettingRow(symbol: symbol, color: color, title: title, detail: detail) {
            if busy { ProgressView().controlSize(.small) }
            else {
                Label(ok ? brain.tr("Đã cài", "Installed") : brain.tr("Chưa tải", "Not downloaded"),
                      systemImage: ok ? "checkmark.circle.fill" : "arrow.down.circle")
                    .foregroundStyle(ok ? .green : .orange)
            }
        }
    }

    // MARK: Nâng cao

    @ViewBuilder private var advanced: some View {
        Section(brain.tr("Thư mục đã tin tưởng", "Trusted Folders")) {
            if brain.trustedDirs.isEmpty {
                Text(brain.tr("Chưa có thư mục nào.", "No folders yet.")).foregroundStyle(.secondary)
            }
            ForEach(brain.trustedDirs, id: \.self) { d in
                SettingRow(symbol: "folder.fill", color: .blue, title: (d as NSString).lastPathComponent,
                           detail: (d as NSString).abbreviatingWithTildeInPath) {
                    Button(brain.tr("Gỡ", "Remove")) { brain.trustedDirs.removeAll { $0 == d } }
                }
            }
        }
        Section(brain.tr("Lệnh giọng nói", "Voice Commands")) {
            ForEach(voiceCommands, id: \.0) { say, does in
                LabeledContent(say) { Text(does).foregroundStyle(.secondary) }
            }
        }
    }

    private var voiceCommands: [(String, String)] {
        [
            (brain.tr("“Jarvis, <câu lệnh>”", "“Jarvis, <request>”"), brain.tr("Gửi vào CLI", "Send to the CLI")),
            (brain.tr("“dừng”", "“stop”"), brain.tr("Dừng đọc", "Stop speaking")),
            (brain.tr("“đọc lại”", "“repeat”"), brain.tr("Đọc lại câu trả lời", "Repeat the last answer")),
            ("“enter”", brain.tr("Nhấn Enter", "Press Enter")),
            (brain.tr("“huỷ”", "“escape”"), brain.tr("Nhấn Esc", "Press Esc")),
            (brain.tr("“tiếng Anh”", "“Vietnamese”"), brain.tr("Đổi ngôn ngữ", "Switch language")),
            (brain.tr("“đóng phiên”", "“close session”"), brain.tr("Đóng phiên terminal", "Close the terminal session")),
        ]
    }

    // MARK: Giới thiệu

    @ViewBuilder private var about: some View {
        Section { AboutView(brain: brain, embedded: true) }
    }
}
