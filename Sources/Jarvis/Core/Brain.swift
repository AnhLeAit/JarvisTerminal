import Speech
import AppKit
import Foundation
import Observation

/// Một trợ lý AI chạy được trong terminal (Kiro, Claude hoặc lệnh do người dùng tự thêm).
struct Agent: Identifiable, Codable, Hashable {
    var id: String
    var title: String
    var voice: String      // gợi ý câu nói, vd "Open Claude"
    var command: String    // lệnh gõ vào terminal, vd "claude"
    var builtin = false

    static let kiro = Agent(id: "kiro", title: "Kiro", voice: "Open Kiro", command: "kiro-cli", builtin: true)
    static let claude = Agent(id: "claude", title: "Claude", voice: "Open Claude", command: "claude", builtin: true)
}

enum Phase {
    case off, listening, capturing, working, speaking
}

/// Một phím / lệnh vừa được đưa vào terminal, hiện giữa cửa sổ nhận phím rồi mờ dần.
struct KeyFlash: Identifiable {
    let id = UUID()
    let label: String
    var wide = false
    /// Cửa sổ nhận phím; nil = cửa sổ chính.
    weak var window: NSWindow?
    /// Tab nhận phím (cửa sổ chính): huy hiệu hiện giữa ô terminal đang hiện tab đó, không phải giữa cả vùng chia ô.
    var tab: UUID?
}

struct Message: Identifiable {
    enum Role { case user, agent, system }
    let id = UUID()
    let role: Role
    var text: String
}

/// Một lệnh giọng nói có thể dạy cách gọi riêng (cá nhân hoá).
struct VoiceCommand: Identifiable, Hashable {
    let id: String          // "open:<agent>", "up", "enter", ...
    let vi: String
    let en: String
    let what: String
    let whatEn: String
}

@MainActor
@Observable
final class Brain {
    static let shared = Brain()

    // MARK: Trạng thái hiển thị
    var phase: Phase = .off { didSet { if phase != oldValue { updateInputFocus(); scheduleTrayPhase() } } }
    /// Trạng thái hiện trên thanh menu: như `phase` nhưng chỉ đổi khi giữ được ~0,8 giây,
    /// để biểu tượng không nhấp nháy khi trạng thái đổi liên tục (vd đọc từng dòng, nghe lại sau mỗi câu).
    var trayPhase: Phase = .off
    @ObservationIgnored private var trayTask: DispatchWorkItem?
    private func scheduleTrayPhase() {
        trayTask?.cancel()
        let next = phase
        // Bật / tắt mic thì đổi ngay; các trạng thái khác chờ cho ổn định.
        if next == .off || trayPhase == .off { trayPhase = next; return }
        let work = DispatchWorkItem { [weak self] in if self?.trayPhase != next { self?.trayPhase = next } }
        trayTask = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8, execute: work)
    }
    var level: Float = 0
    var partial = ""
    var messages: [Message] = []
    // MARK: Tab
    /// Các tab terminal (luôn có ít nhất một). Thuộc tính phiên bên dưới đọc / ghi qua tab đang mở.
    var tabs: [TerminalTab]
    private(set) var activeTab = 0
    /// Bố cục chia màn hình (nil = chỉ hiện tab đang mở). Mọi lá đều là tab có thật; tab đang mở luôn nằm trong cây.
    var paneRoot: PaneNode?
    /// Đang chia: mỗi ô là một nhóm tab (ô hiện một tab, các tab khác của nhóm nằm trên thanh tab của ô).
    /// Chia lần đầu thì tab kéo ra thành nhóm riêng, các tab còn lại chung một nhóm.
    var paneGroups: [[UUID]] = []
    /// Tab đang được kéo ra khỏi thanh tab để thả vào khung terminal.
    var dockDrag: DockDrag?
    @ObservationIgnored var paneFrames: [UUID: CGRect] = [:]
    /// Khung (toàn cục) của các tab trên thanh tab của từng ô, để kéo đổi chỗ trong nhóm.
    @ObservationIgnored var paneChipFrames: [UUID: CGRect] = [:]
    var tab: TerminalTab { tabs[min(activeTab, tabs.count - 1)] }
    @ObservationIgnored private var genCounter = 0
    var screenText: String { get { tab.screenText } set { tab.screenText = newValue } }
    var styledRuns: [ANSI.Run] { get { tab.styledRuns } set { tab.styledRuns = newValue } }
    var sessionRunning: Bool { get { tab.sessionRunning } set { tab.sessionRunning = newValue } }
    var errorText: String?
    var offlineLangs: Set<Lang> = [.en]   // ngôn ngữ đã có model nhận dạng offline
    var dictationOff = false  // Siri & Đọc chính tả của macOS đang tắt (lỗi 201)
    var deniedPane: String?   // Privacy_Microphone / Privacy_SpeechRecognition
    var showTerminal = false
    var manualInput: String { get { tab.manualInput } set { tab.manualInput = newValue } }
    /// Tăng lên để đưa con trỏ về ô gõ lệnh (bấm vào terminal lúc chưa chạy gì).
    var manualFocusTick = 0
    var heard = ""            // nội dung mic vừa nghe được (để xác nhận)
    var micInfo = ""
    var trustedDirs: [String] { didSet { defaults.set(trustedDirs, forKey: "trustedDirs") } }
    var ttsEngine: Speaker.Engine { didSet { defaults.set(ttsEngine.rawValue, forKey: "ttsEngine"); if ttsEngine == .local { voiceServer.refreshInstalled(); voiceServer.start() } } }
    var voiceStatus: VoiceServer.Status = .notInstalled
    var sttStatus: STTServer.Status = .notInstalled
    @ObservationIgnored let sttServer = STTServer()
    /// Màn hình cài đặt lần đầu (tải mọi thứ một lần rồi dùng luôn).
    var showSetup = false
    var setupRunning = false
    var setupLine = ""
    var setupWithVoice = false
    var setupRequest = 0
    var terminalAlpha: Double { didSet { defaults.set(terminalAlpha, forKey: "termAlpha") } }
    /// Màu nền terminal "#RRGGBB" ("" = đen / trắng theo giao diện).
    var terminalBg: String { didSet { defaults.set(terminalBg, forKey: "termBg") } }
    /// Hệ số phóng chữ terminal (pinch trên trackpad), nhân với cỡ chữ tự vừa 110 cột.
    /// Cỡ chữ của tab đang gõ (mỗi tab / ô một cỡ); lưu lại làm cỡ của tab mới.
    var terminalZoom: Double {
        get { tab.zoom }
        set { tab.zoom = min(4, max(0.5, newValue)); defaults.set(tab.zoom, forKey: "termZoom") }
    }
    var flashes: [KeyFlash] = []
    var composing = ""         // chữ bộ gõ (Telex/VNI) đang soạn, chưa gửi vào terminal
    var focusTick = 0          // tăng để đưa focus về terminal
    private var tapCount = 0
    private var sessionGen: Int { tab.gen }
    private var cmdArmed = false
    private var talkHolding = false
    private var holdTask: Task<Void, Never>?
    private var tapTask: Task<Void, Never>?
    @ObservationIgnored private weak var parkedResponder: NSResponder?   // ô gõ bị tạm bỏ focus lúc đang nghe / đọc
    private var dirChoices: [String] = []     // thư mục tìm được, đang chờ người dùng chọn số
    /// Chế độ gõ: đã nói "gõ / type …", nên các câu nói sau (không cần "gõ") cũng được gửi cho trợ lý.
    /// Tắt bằng "thôi gõ / stop typing", khi mở trợ lý khác / đổi thư mục / đóng phiên, hoặc sau 5 phút không gửi gì.
    private(set) var typingMode = false
    @ObservationIgnored private var typingAt = Date.distantPast
    private var awaitChoice = false            // đọc xong câu hỏi thì nghe câu trả lời ngay (không cần "Jarvis")
    private var termCursor: (line: Int, col: Int, visible: Bool)? { get { tab.termCursor } set { tab.termCursor = newValue } }   // con trỏ thật của terminal
    @ObservationIgnored private var seekTask: Task<Void, Never>?
    private var typed: Int { get { tab.typed } set { tab.typed = newValue } }      // số ký tự đang gõ dở ở dòng lệnh (0 = dòng trống / đang ở menu)

    // MARK: Cài đặt (lưu UserDefaults)
    var lang: Lang {
        didSet {
            // Chỉ lưu khi người dùng chọn: tạm dùng EN lúc tiếng Việt chưa sẵn sàng không được ghi đè lựa chọn VI.
            if !autoLang { wantedLang = lang; defaults.set(lang.rawValue, forKey: "lang") }
            speaker.fallback = lang; applyLang(); listener.restart(); AppInfo.localizeMenu()
        }
    }
    /// Ngôn ngữ người dùng đã chọn (có thể khác `lang` khi đang tạm dùng EN).
    @ObservationIgnored private var wantedLang: Lang = .en
    @ObservationIgnored private var autoLang = false
    /// Đọc xong câu trả lời thì nghe lệnh tiếp ngay, không cần "Jarvis" (vd sau "nói gì đi").
    @ObservationIgnored private var listenAfterSpeech = false
    var agent: Agent { get { tab.agent } set { tab.agent = newValue; defaults.set(newValue.id, forKey: "agent") } }
    var customAgents: [Agent] {
        didSet {
            defaults.set(try? JSONEncoder().encode(customAgents), forKey: "customAgents")
            if !agents.contains(agent) { agent = .kiro }
        }
    }
    var agents: [Agent] { [.kiro, .claude] + customAgents }
    var muted: Bool { didSet { if muted { speaker.stop() } else if manualMode { muted = true } } }
    /// Chế độ "vô lăng": tự điều khiển bằng tay, tắt cả mic lẫn loa (không nghe lệnh, không đọc). Được lưu.
    private(set) var manualMode = false { didSet { defaults.set(manualMode, forKey: "manualMode") } }
    @ObservationIgnored private var manualRestore: (listening: Bool, muted: Bool)?
    /// Ngắt lời bằng giọng: mic vẫn mở khi đang đọc, nói "Jarvis, dừng" để dừng.
    var bargeIn: Bool { didSet { defaults.set(bargeIn, forKey: "bargeIn") } }
    /// Tự báo (chuông + đọc) khi CLI hỏi xác nhận hoặc xong việc dài, kể cả khi không vừa gửi lệnh.
    /// Khi Kiro hỏi quyền: tự chọn "Create allow rule" rồi "Trust entire tool". Được lưu.
    var autoApprove = false { didSet { defaults.set(autoApprove, forKey: "autoApprove"); for t in tabs { if autoApprove { scheduleAutoApprove(t, delay: 0) } else { t.approveTask?.cancel(); t.approveTask = nil } } } }
    var alertPrompts: Bool { didSet { defaults.set(alertPrompts, forKey: "alertPrompts") } }
    /// Hiện hiệu ứng phím vừa nhấn (↑ ↓ ⏎ ⌘ ⌃ ...) giữa cửa sổ. Các gợi ý dạng chữ dài vẫn hiện. Được lưu.
    var showKeyFlash: Bool { didSet { defaults.set(showKeyFlash, forKey: "showKeyFlash") } }
    var volume: Double { didSet { defaults.set(volume, forKey: "volume"); speaker.volume = Float(volume); if volume > 0 && muted { muted = false } } }
    var localVoice: String { didSet { defaults.set(localVoice, forKey: "localVoice"); VoiceServer.voice = localVoice } }
    var voicePitch: Double { didSet { defaults.set(voicePitch, forKey: "voicePitch"); speaker.pitch = Float(voicePitch) } }
    var rate: Double { didSet { defaults.set(rate, forKey: "rate"); speaker.rate = Float(rate) } }
    var workingDir: String { get { tab.workingDir } set { tab.workingDir = newValue; defaults.set(newValue, forKey: "cwd") } }

    private let defaults = UserDefaults.standard
    private let listener = SpeechListener()
    private let speaker = Speaker()
    private let voiceServer = VoiceServer()
    private var session: PTYSession? { get { tab.session } set { tab.session = newValue } }
    private var pendingSpeech: [String] = []
    private var lastAgentText = ""
    private var ackIndex = 0
    /// Cách gọi riêng của người dùng cho từng lệnh: id lệnh -> các câu đã dạy (giữ nguyên dấu để hiển thị).
    var personalPhrases: [String: [String]] {
        didSet {
            defaults.set(personalPhrases, forKey: "personalPhrases")
            WakeWord.learned = personalPhrases["wake"] ?? []      // tên gọi đã dạy (mục "Jarvis (tên gọi)")
        }
    }
    var trainingCommand: String?        // lệnh đang được dạy (đang nghe)
    var lastTrained: (id: String, phrase: String)?
    private var resumeWorking = false   // đọc xong câu xác nhận thì quay lại trạng thái "đang xử lý"
    private var bargePaused = false     // đang đọc thì nghe "Jarvis": đã tạm dừng giọng đọc, chờ lệnh
    private var discardTraining = false // huỷ dạy lệnh: bỏ câu đang nghe, không lưu cũng không thực thi
    private var workingTimer: Task<Void, Never>?
    // Tự đọc câu trả lời sau khi chuyển lệnh cho CLI.
    private var awaitingReply = false
    private var sentCommand = ""             // câu vừa gửi: bỏ dòng terminal lặp lại chính câu đó
    private var replyLines: [String] = []    // các dòng mới CLI nhả ra từ lúc gửi
    private var replyTask: Task<Void, Never>?
    private var replyDeadline = Date.distantPast
    private var lastReplyAll: [String] = []      // toàn bộ câu trả lời gần nhất ("đọc hết")
    // Tự báo khi CLI hỏi xác nhận / xong việc dài (xem `watchScreen`).
    // `alertedPrompt`: câu hỏi đã báo, không báo lại cùng một câu. `watchFinish`: đã đọc lúc CLI còn bận, báo khi CLI xong.
    private var watchTask: Task<Void, Never>? { get { tab.watchTask } set { tab.watchTask = newValue } }
    private var alertedPrompt: String { get { tab.alertedPrompt } set { tab.alertedPrompt = newValue } }
    private var watchFinish: Bool { get { tab.watchFinish } set { tab.watchFinish = newValue } }
    private var decay: Timer?
    /// Việc chờ người dùng nói "có / không" (xem `askConfirm`).
    @ObservationIgnored private var pendingConfirm: (() -> Void)?
    @ObservationIgnored private var lastCtrlC = Date.distantPast
    private var lastScreenAt: Date { get { tab.lastScreenAt } set { tab.lastScreenAt = newValue } }
    /// Câu lệnh chờ gửi sau khi mở trợ lý (nói lệnh lúc chưa có phiên).
    @ObservationIgnored private var queuedSend: Task<Void, Never>?

    /// Icon loa theo mức âm lượng.
    var volumeSymbol: String {
        if muted || volume <= 0 { return "speaker.slash.fill" }
        return volume < 0.34 ? "speaker.wave.1.fill" : (volume < 0.67 ? "speaker.wave.2.fill" : "speaker.wave.3.fill")
    }

    var listeningEnabled: Bool { phase != .off }

    /// Giao diện: theo hệ thống / luôn tối / luôn sáng (áp cho mọi cửa sổ của app).
    enum Theme: String, CaseIterable, Identifiable {
        case system, dark, light
        var id: String { rawValue }
        var appearance: NSAppearance? {
            switch self {
            case .system: return nil
            case .dark: return NSAppearance(named: .darkAqua)
            case .light: return NSAppearance(named: .aqua)
            }
        }
    }
    /// Micro: danh sách đang cắm, micro đang dùng, và lựa chọn của người dùng ("" = mặc định của macOS).
    var micInputs: [AudioInput] = []
    var micInUse: AudioInput?
    var micUID: String { didSet { defaults.set(micUID, forKey: "micUID"); listener.preferredMicUID = micUID; listener.reset() } }
    func refreshMics() {
        micInputs = AudioDevices.inputs()
        if phase == .off { micInUse = AudioDevices.resolve(uid: micUID) }
    }

    var theme: Theme { didSet { defaults.set(theme.rawValue, forKey: "theme"); applyTheme() } }
    func applyTheme() { NSApp?.appearance = theme.appearance }

    init() {
        let savedLang = Lang(rawValue: defaults.string(forKey: "lang") ?? "") ?? .en
        // Mặc định tiếng Anh; tiếng Việt khi đã có model offline. Lúc app vừa mở, macOS có thể tạm báo bộ nhận dạng
        // offline "chưa sẵn sàng": dùng EN tạm, giữ nguyên lựa chọn đã lưu và thử lại sau (xem `refreshOfflineLangs`).
        lang = savedLang.offlineReady ? savedLang : .en
        wantedLang = savedLang
        offlineLangs = Set(Lang.allCases.filter(\.offlineReady))
        let custom = (defaults.data(forKey: "customAgents").flatMap { try? JSONDecoder().decode([Agent].self, from: $0) }) ?? []
        customAgents = custom
        let savedID = defaults.string(forKey: "agent") ?? "kiro"
        let savedAgent = ([Agent.kiro, .claude] + custom).first { $0.id == savedID } ?? .kiro
        // Mở lại đúng các tab (thư mục, trợ lý, cỡ chữ) và bố cục chia màn hình lúc tắt app.
        if let r = Self.restoreTabLayout(agents: [.kiro, .claude] + custom, fallback: savedAgent) {
            tabs = r.tabs
            activeTab = r.active
            paneRoot = r.root
            paneGroups = r.groups
        } else {
            tabs = [TerminalTab(agent: savedAgent, workingDir: defaults.string(forKey: "cwd") ?? NSHomeDirectory())]
        }
        rate = defaults.object(forKey: "rate") as? Double ?? 0.5
        let wasManual = defaults.bool(forKey: "manualMode")
        manualMode = wasManual
        autoApprove = defaults.bool(forKey: "autoApprove")
        hideChrome = defaults.bool(forKey: "hideChrome")
        muted = wasManual          // vô lăng đang bật: mở app lên vẫn tắt mic và loa
        bargeIn = defaults.object(forKey: "bargeIn") as? Bool ?? true
        alertPrompts = defaults.object(forKey: "alertPrompts") as? Bool ?? true
        showKeyFlash = defaults.object(forKey: "showKeyFlash") as? Bool ?? true
        volume = defaults.object(forKey: "volume") as? Double ?? 1.0
        voicePitch = defaults.object(forKey: "voicePitch") as? Double ?? 0.86
        let lv = defaults.string(forKey: "localVoice") ?? "Phạm Tuyên"   // giọng nam trầm nhất (Bắc)
        localVoice = lv
        VoiceServer.voice = lv
        ttsEngine = Speaker.Engine(rawValue: defaults.string(forKey: "ttsEngine") ?? "") ?? (VoiceServer.installed ? .local : .system)
        trustedDirs = defaults.stringArray(forKey: "trustedDirs") ?? []
        personalPhrases = defaults.dictionary(forKey: "personalPhrases") as? [String: [String]] ?? [:]
        terminalAlpha = defaults.object(forKey: "termAlpha") as? Double ?? 1.0
        terminalBg = defaults.string(forKey: "termBg") ?? ""
        theme = Theme(rawValue: defaults.string(forKey: "theme") ?? "") ?? .system
        micUID = defaults.string(forKey: "micUID") ?? ""
        speaker.rate = Float(rate)
        speaker.fallback = lang
        sttStatus = sttServer.status
        sttServer.onStatus = { [weak self] st in Task { @MainActor in self?.sttStatus = st } }
        showSetup = !defaults.bool(forKey: "setupDone")
        applyLang()
        speaker.pitch = Float(voicePitch)
        speaker.volume = Float(volume)
        wire()
        listener.preferredMicUID = micUID
        listener.onDevice = { [weak self] d in self?.micInUse = d }
        refreshMics()
        // Cắm / rút micro (tai nghe Bluetooth, mic USB…): cập nhật danh sách; AVAudioEngine tự dựng lại khi thiết bị đổi.
        AudioDevices.observe { [weak self] in MainActor.assumeIsolated { self?.refreshMics() } }
        // Người dùng tải model xong rồi quay lại app: bật sáng nút chuyển ngôn ngữ.
        NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshOfflineLangs() }
        }
        voiceStatus = voiceServer.status
        WakeWord.learned = personalPhrases["wake"] ?? []      // tên gọi đã dạy
        // Thư mục và chương trình đang chạy trong terminal (cd, mở trợ lý khác, nano…): cập nhật mỗi giây lên tên tab.
        normalizeLayout()
        Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.syncTerminalState(); self?.saveTabLayout() }
        }
        // Hai máy chủ cục bộ (PhoWhisper, giọng đọc VieNeu) có thể tắt ngoài ý muốn: kiểm tra mỗi 5 giây, tắt thì chạy lại.
        Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                if self.lang == .vi, STTServer.installed { self.sttServer.ensureRunning() }
                if self.ttsEngine == .local { self.voiceServer.ensureRunning() }
            }
        }
        // Bộ nhận dạng offline có thể chưa sẵn sàng ngay lúc mở app: thử lại để về đúng ngôn ngữ đã chọn.
        for delay in [1.5, 4.0, 10.0] {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                MainActor.assumeIsolated { self?.refreshOfflineLangs() }
            }
        }
        voiceServer.onStatus = { [weak self] st in Task { @MainActor in self?.voiceStatus = st } }
        // Đã chọn giọng VieNeu (nam trầm): dùng cả lúc máy chủ đang khởi động (đoạn đọc chờ nó sẵn sàng), không
        // tạm đọc bằng giọng hệ thống, Chỉ khi máy chủ hỏng hẳn mới dùng giọng nam của macOS.
        speaker.useLocal = { [weak self] in
            guard let self, self.ttsEngine == .local else { return false }
            return self.voiceStatus == .ready || self.voiceStatus == .starting || self.voiceStatus == .stopped
        }
        if ttsEngine == .local { voiceServer.start() }
        NotificationCenter.default.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: .main) { [weak self] _ in
            self?.voiceServer.stop()
        }
        // Phím Command nhấn riêng (không kèm phím nào khác) = nghe lệnh / đọc / ngắt. Xem `commandFlags`.
        NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
            var swallow = false
            MainActor.assumeIsolated {
                guard let self else { return }
                // ⌘ + phím khác (⌘C, ⌘V, ⌘Tab…): không phải chạm ⌘ riêng.
                if e.type == .keyDown, e.modifierFlags.contains(.command) {
                    self.commandChord()
                    // Mọi tổ hợp ⌘ (⌘C, ⌘T, ⌘←…) đều hiện hiệu ứng phím; giữ phím thì chỉ hiện một lần.
                    if !e.isARepeat, e.window?.canBecomeMain == true,
                       !((e.window?.firstResponder as? TerminalTextView.KeyTextView)?.selectedRange().length ?? 0 > 0
                         && e.charactersIgnoringModifiers == "x") { self.flash(Self.chordLabel(e), window: e.window) }
                }
                if e.type == .keyDown, e.window != nil, e.window === self.mainWindow, self.tabShortcut(e) { swallow = true; return }
                // Đang nghe lệnh: Enter = gửi lệnh ngay, không chờ im lặng (không gửi Enter vào terminal).
                if e.type == .keyDown, e.keyCode == 36 || e.keyCode == 76, self.phase == .capturing,
                   e.window?.canBecomeMain == true, e.modifierFlags.intersection([.command, .control, .option]).isEmpty {
                    if !e.isARepeat { self.flash("⏎", window: e.window); self.listener.finishNow() }
                    swallow = true
                    return
                }
                // Tab / ⇧Tab ở ô gõ lệnh (chưa mở terminal): gợi ý tên file / thư mục như trong terminal.
                if e.type == .keyDown, e.keyCode == 48, self.session == nil, e.window === self.mainWindow,
                   e.modifierFlags.intersection([.command, .control, .option]).isEmpty,
                   let tv = e.window?.firstResponder as? NSTextView, tv.isFieldEditor, tv.string == self.manualInput {
                    self.completeManual(in: tv, backward: e.modifierFlags.contains(.shift))
                    swallow = true
                    return
                }
                guard e.type == .keyDown, e.window?.canBecomeMain == true, !(e.window?.firstResponder is NSText) else { return }
                // Gõ phím khác lúc ô gõ đang bị tạm bỏ focus: trả focus lại để phím đi vào đúng chỗ.
                if self.parkedResponder != nil, e.modifierFlags.intersection([.command]).isEmpty {
                    self.restoreInputFocus()
                    if e.window?.firstResponder is NSText { return }
                }
                // Phím điều hướng luôn đi thẳng vào terminal, bất kể đang focus control nào.
                let nav: Set<UInt16> = [123, 124, 125, 126, 36, 76, 53, 48, 51, 117, 115, 119]
                if nav.contains(e.keyCode), self.session != nil,
                   e.modifierFlags.intersection([.command]).isEmpty {
                    self.terminalKey(e); swallow = true
                }
            }
            return swallow ? nil : e
        }
        // ⌘ và ⌃ vừa được nhấn xuống cũng có hiệu ứng.
        var lastFlags: NSEvent.ModifierFlags = []
        NSEvent.addLocalMonitorForEvents(matching: .flagsChanged) { [weak self] e in
            let now = e.modifierFlags.intersection([.command, .control])
            let added = now.subtracting(lastFlags)
            lastFlags = now
            MainActor.assumeIsolated {
                guard let self else { return }
                if e.window?.canBecomeMain == true {
                    if added.contains(.control) { self.flash("⌃", window: e.window) }
                }
                self.commandFlags(e)
            }
            return e
        }
        // ⌘-click cũng là tổ hợp, không phải chạm ⌘ riêng.
        NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown]) { [weak self] e in
            if e.modifierFlags.contains(.command) { MainActor.assumeIsolated { self?.commandChord() } }
            return e
        }
        // Rời app (⌘Tab, Spotlight…) lúc đang giữ ⌘: bỏ lượt nhấn đó.
        NotificationCenter.default.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.commandChord() }
        }
        decay = Timer.scheduledTimer(withTimeInterval: 1 / 30, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.phase == .speaking else { return }
                self.level *= 0.88
            }
        }
    }

    // MARK: Focus
    /// Khi Jarvis đang nghe lệnh hoặc đang đọc, bỏ focus khỏi terminal / ô gõ (phím gõ lúc đó không lỡ đi vào terminal);
    /// xong thì trả focus lại như cũ.
    private func updateInputFocus() {
        if phase == .capturing || phase == .speaking {
            guard parkedResponder == nil,
                  let win = NSApp.keyWindow, win.canBecomeMain,
                  let tv = win.firstResponder as? NSTextView else { return }
            // Ô TextField dùng field editor chung: nhớ chính TextField để trả focus về đúng nó.
            parkedResponder = tv.isFieldEditor ? (tv.delegate as? NSResponder) ?? tv : tv
            win.makeFirstResponder(nil)
        } else {
            restoreInputFocus()
        }
    }

    private func restoreInputFocus() {
        guard let r = parkedResponder else { return }
        parkedResponder = nil
        guard let win = (r as? NSView)?.window else { return }
        // Người dùng đã tự bấm vào control khác thì thôi.
        if win.firstResponder === win || win.firstResponder == nil { win.makeFirstResponder(r) }
    }

    // MARK: Nối dây
    private func wire() {
        listener.onLevel = { [weak self] l in
            guard let self, self.phase == .listening || self.phase == .capturing else { return }
            self.level = self.level * 0.6 + l * 0.4
        }
        listener.onWake = { [weak self] in
            guard let self else { return }
            if self.phase == .speaking, self.listener.bargeIn {
                // Ngắt lời: tạm dừng (chưa huỷ) để nghe lệnh trong yên lặng; lệnh quyết định dừng hẳn hay đọc tiếp.
                self.speaker.pause()
                self.bargePaused = true
            } else {
                // Đổi phase TRƯỚC khi dừng đọc: nếu không, speechFinished (chạy khi giọng đọc dừng) khởi động lại mic
                // và huỷ luôn lượt ghi lệnh vừa mở (nói "Jarvis" lúc Jarvis đang đọc thì lệnh bị mất).
                self.phase = .capturing
                self.speaker.stop()
            }
            self.phase = .capturing
            self.partial = ""
            // Nhỏ tiếng: mic đang ghi lệnh cũng nghe thấy tiếng báo này.
            if let s = NSSound(named: "Glass") { s.volume = 0.25; s.play() }
        }
        listener.isSpeaking = { [weak self] in self?.speaker.isSpeaking ?? false }
        listener.acceptBargeIn = { [weak self] _ in
            // Dòng đang đọc có chính từ "Jarvis" thì mic nghe thấy "Jarvis" chỉ là tiếng vọng của loa.
            guard let self, let t = self.speaker.currentText else { return true }
            return !WakeWord.split(t).found
        }
        // Lệnh của Jarvis đã trọn vẹn thì chạy ngay khi nghe ra, không chờ nói xong. Câu gửi trợ lý ("gõ …", chế độ gõ)
        // và phím (có thể đang nói "xuống xuống xuống") thì chờ hết câu.
        listener.isComplete = { [weak self] t in
            guard let self, self.trainingCommand == nil else { return false }
            if self.bargePaused, Core.barge(t) != "other" { return true }
            switch Core.route(t, self.routeContext()) {
            case .command, .open, .personal, .answer, .confirm, .chooseDir, .cancelDir: return true
            default: return false
            }
        }
        listener.onHeard = { [weak self] t in if self?.heard != t { self?.heard = t } }
        listener.onInfo = { [weak self] t in if self?.micInfo != t { self?.micInfo = t } }
        listener.onPartial = { [weak self] t in if self?.partial != t { self?.partial = t } }
        listener.onCommand = { [weak self] t in
            guard let self else { return }
            if self.bargePaused { self.handleBargeIn(t) }
            else if self.trainingCommand != nil { self.finishTraining(t) } else { self.handleCommand(t) }
        }
        listener.directCommand = { [weak self] t in self?.directCommand(t) }
        listener.onError = { [weak self] e in if self?.errorText != e { self?.errorText = e } }
        listener.onRecovered = { [weak self] in if self?.deniedPane == nil { self?.errorText = nil } }
        listener.onDictationOff = { [weak self] off in
            guard let self, self.dictationOff != off else { return }
            self.dictationOff = off
            self.errorText = off ? self.tr("Đọc chính tả của macOS đang tắt nên không nghe được “Jarvis”. Bật: Cài đặt hệ thống → Bàn phím → Đọc chính tả.",
                                           "macOS Dictation is off, so I can't hear “Jarvis”. Turn it on in System Settings → Keyboard → Dictation.")
                                 : (self.deniedPane == nil ? nil : self.errorText)
        }

        speaker.onStart = { [weak self] in
            // Gọi ở đầu mỗi dòng: chỉ xử lý lần đầu chuyển sang đọc, và không phá lúc đang nghe lệnh ngắt lời.
            guard let self, self.phase != .off, self.phase != .speaking, !self.bargePaused else { return }
            if self.bargeIn, self.trainingCommand == nil {
                self.listener.bargeIn = true
                self.listener.restart()     // bỏ dở mọi thứ đang nghe, bắt đầu nghe wake word
            } else {
                self.listener.stop()
            }
            self.phase = .speaking
        }
        speaker.onPulse = { [weak self] in self?.level = Float.random(in: 0.5...1) }
        speaker.onFinish = { [weak self] in self?.speechFinished() }
    }

    private func speechFinished() {
        guard phase == .speaking else { return }
        level = 0
        phase = resumeWorking ? .working : .listening
        if resumeWorking { resumeWorking = false; armWorkingTimeout() }
        listener.bargeIn = false
        listener.restart()      // bỏ transcript lẫn tiếng vọng lúc đọc (không làm gì nếu mic đã tắt)
        listener.start()
        watchScreen()           // CLI có thể đã hỏi trong lúc đang đọc
        if listenAfterSpeech {
            listenAfterSpeech = false
            listener.forceCapture()     // vừa hỏi "xếp cần gì": nghe lệnh ngay, không cần "Jarvis"
        }
        if awaitChoice {
            awaitChoice = false
            // Nghe "cái thứ mấy" / "có hay không" ngay, không cần "Jarvis".
            if !dirChoices.isEmpty || pendingConfirm != nil { listener.forceCapture() }
        }
    }

    // MARK: Micro
    /// Bật: dừng nghe và tắt tiếng. Tắt: trả mic và loa về trạng thái trước đó.
    func toggleManualMode() {
        if manualMode {
            manualMode = false
            let r = manualRestore ?? (true, false)   // sau khi mở lại app không còn bản ghi: về mic bật, loa bật
            manualRestore = nil
            muted = r.muted
            if r.listening { startListening() }
            flash("🎙")
        } else {
            manualRestore = (listeningEnabled, muted)
            if listeningEnabled { toggleListening() }
            manualMode = true
            muted = true
            flash("🚫🎙")
        }
    }

    func toggleListening() {
        if manualMode { toggleManualMode(); return }
        if listeningEnabled {
            bargePaused = false
            listener.bargeIn = false
            listener.stop()
            speaker.stop()
            phase = .off
            level = 0
        } else {
            startListening()
        }
    }

    /// Xin quyền Micro + Nhận dạng giọng nói (hiện hộp thoại của macOS lần đầu), rồi bắt đầu nghe.
    func startListening(capture: Bool = false, hold: Bool = false) {
        guard !manualMode else { return }
        SpeechListener.requestAuthorization { [weak self] ok, what in
            guard let self else { return }
            if !ok {
                let mic = what == "microphone"
                self.deniedPane = mic ? "Privacy_Microphone" : "Privacy_SpeechRecognition"
                self.errorText = mic
                    ? self.tr("Chưa có quyền Micro.", "Microphone access is off.")
                    : self.tr("Chưa có quyền Nhận dạng giọng nói.", "Speech Recognition access is off.")
                self.phase = .off
                return
            }
            self.errorText = nil
            self.deniedPane = nil
            self.phase = .listening
            self.listener.start()
            // hold: chỉ ghi kiểu giữ-để-nói nếu ⌘ vẫn đang giữ (người dùng có thể đã thả trong lúc chờ quyền).
            if capture { self.listener.forceCapture(hold: hold && self.talkHolding) }
        }
    }

    func refreshOfflineLangs() {
        let now = Set(Lang.allCases.filter(\.offlineReady))
        if now != offlineLangs { offlineLangs = now }
        autoLang = true
        defer { autoLang = false }
        if now.contains(wantedLang) { if lang != wantedLang { lang = wantedLang } }
        else if !now.contains(lang) { lang = .en }
    }

    /// Tiếng Việt: dùng PhoWhisper nếu đã cài (wake word "Jarvis" nghe bằng bộ nhận dạng tiếng Anh offline của Apple,
    /// nghe liên tục và nhẹ); nếu chưa cài mà máy có model tiếng Việt của Apple thì dùng Apple.
    private func applyLang() {
        if lang == .vi, STTServer.installed {
            listener.locale = Lang.en.locale
            listener.transcribe = { [weak self] data in
                if let t = await STTServer.transcribe(data) { return t }
                // Máy chủ PhoWhisper (cục bộ) đã tắt: chạy lại rồi thử lại đúng câu này, thay vì báo lỗi.
                await MainActor.run { self?.sttServer.ensureRunning() }
                guard await STTServer.waitHealthy(40) else { return nil }
                return await STTServer.transcribe(data)
            }
            sttServer.refreshInstalled()
            sttServer.start()
        } else {
            listener.locale = lang.locale
            listener.transcribe = nil
        }
    }

    /// Cài mọi thứ một lần: quyền Micro + Nhận dạng giọng nói, PhoWhisper (tiếng Việt), tuỳ chọn giọng đọc VieNeu.
    func installAll() {
        guard !setupRunning else { return }
        setupRunning = true
        setupLine = tr("Xin quyền Micro và Nhận dạng giọng nói…", "Requesting microphone and speech access…")
        SpeechListener.requestAuthorization { [weak self] ok, _ in
            guard let self else { return }
            guard ok else {
                self.setupRunning = false
                self.setupLine = self.tr("Chưa có quyền. Bấm “Cấp quyền” rồi thử lại.", "Access denied. Click “Grant access”, then try again.")
                return
            }
            let next = { [weak self] in
                guard let self else { return }
                if self.setupWithVoice, !VoiceServer.installed {
                    self.voiceServer.install()
                    self.waitVoiceInstall()
                } else { self.finishSetup(ok: true) }
            }
            if STTServer.installed { next(); return }
            self.sttServer.install { [weak self] ok in
                guard let self else { return }
                if ok { next() } else { self.finishSetup(ok: false) }
            }
        }
    }

    private func waitVoiceInstall() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
            guard let self else { return }
            switch self.voiceStatus {
            case .installing: self.waitVoiceInstall()
            case .failed: self.finishSetup(ok: false)
            default:
                if self.setupWithVoice { self.ttsEngine = .local }
                self.finishSetup(ok: true)
            }
        }
    }

    private func finishSetup(ok: Bool) {
        setupRunning = false
        refreshOfflineLangs()
        setupLine = ok ? tr("Xong! Bấm “Bắt đầu dùng”.", "Done! Click “Start”.")
                       : tr("Cài chưa xong. Kiểm tra mạng rồi bấm “Cài đặt tất cả” lần nữa (phần đã tải sẽ không tải lại).",
                            "Setup didn't finish. Check your connection and click “Install everything” again (finished parts are kept).")
        if ok { applyLang(); listener.restart() }
    }

    /// Mở cửa sổ Cài đặt đầy đủ (⌘, / thanh menu).
    var settingsPane: SettingsPane = .general
    func openSettings() { SettingsWindow.show() }

    /// Mở lại màn hình cài đặt từ Cài đặt (đóng popover trước rồi mới hiện sheet).
    func openSetup() {
        setupRequest += 1
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in self?.showSetup = true }
    }

    func cancelSetup() {
        sttServer.cancelInstall()
        voiceServer.cancelInstall()
    }

    /// Đóng màn hình cài đặt (xong hoặc "Để sau"); mở lại được trong Cài đặt.
    func closeSetup() {
        defaults.set(true, forKey: "setupDone")
        showSetup = false
        refreshOfflineLangs()
    }

    /// Mở thẳng trang Dictation (Bàn phím) trong Cài đặt hệ thống.
    func openDictationSettings() {
        for u in ["x-apple.systempreferences:com.apple.Keyboard-Settings.extension?Dictation",
                  "x-apple.systempreferences:com.apple.Keyboard-Settings.extension"] {
            if let url = URL(string: u), NSWorkspace.shared.open(url) { return }
        }
    }

    /// Mở đúng trang Quyền riêng tư trong Cài đặt hệ thống.
    func openPrivacySettings() {
        let pane = deniedPane ?? "Privacy_Microphone"
        if let u = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") {
            NSWorkspace.shared.open(u)
        }
    }

    /// Chạm vào quả cầu: thu lệnh ngay / dừng đọc / chốt lệnh.
    func orbTapped() {
        switch phase {
        case .off: startListening()
        case .listening, .working: speaker.stop(); listener.forceCapture()
        case .capturing: listener.finishNow()
        case .speaking: speaker.stop()
        }
    }

    // MARK: Phiên CLI
    /// Mở một terminal (shell đăng nhập), rồi gõ `claude` / `kiro-cli` và Enter trong đó.
    /// `shellCommand` != nil: mở terminal thường (không chạy trợ lý) và chạy lệnh đó, như gõ ở ô nhập khi chưa có phiên.
    func launch(_ a: Agent, announce: String? = nil, shellCommand: String? = nil) {
        session?.stop()
        resetTerminalState()
        let t = tab
        genCounter += 1
        t.gen = genCounter
        let gen = t.gen
        if shellCommand == nil { agent = a }
        t.isShell = shellCommand != nil
        t.program = nil
        t.startedAt = Date()
        let shown = shellCommand ?? a.command
        messages.append(Message(role: .system, text: shown.isEmpty ? tr("Mở terminal…", "Opening terminal…")
                                 : tr("Mở terminal và chạy \(shown)…", "Opening terminal and running \(shown)…")))
        let trusted = isWorkingDirTrusted
        if trusted && a.id == "claude" { setClaudeTrust(canon(workingDir), trusted: true) }
        let s = PTYSession(command: "\"$SHELL\" -i", cwd: workingDir) { [weak self, weak t] ev in if let t { self?.onPTY(ev, tab: t, gen: gen) } }
        session = s
        sessionRunning = s != nil
        if let s { s.resize(cols: t.cols, rows: t.rows) }
        guard let s else { errorText = tr("Không mở được terminal", "Could not start terminal"); return }
        if phase != .off { phase = .working }
        armWorkingTimeout()
        if shellCommand == nil { acknowledge(announce ?? tr("Tôi đã mở \(a.title).", "I've opened \(a.title).")) }
        // Chờ shell nạp xong cấu hình rồi mới gõ lệnh.
        focusTick += 1
        let run = shellCommand ?? startCommand(a, trusted: trusted)
        // cd tường minh vào thư mục đã chọn: .zshrc / plugin có thể đổi thư mục sau khi shell khởi động.
        let dir = "'" + workingDir.replacingOccurrences(of: "'", with: "'\\''") + "'"
        let cmd = run.isEmpty ? "cd \(dir)" : "cd \(dir) && \(run)"
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { s.send(cmd) }
    }

    /// Lệnh gõ vào shell để chạy trợ lý (Kiro ở thư mục tin cậy thì không hỏi lại quyền thư mục).
    private func startCommand(_ a: Agent, trusted: Bool) -> String {
        (a.id == "kiro" && trusted) ? "\(a.command) chat --trust-workspace" : a.command
    }

    /// Dòng lệnh đang gõ trong terminal (sau dấu nhắc %, $, #, >, ❯…) là "open kiro" / "mở claude"… thì trả về id trợ lý
    /// (tên khớp id, tên hiển thị hoặc lệnh của một trợ lý, kể cả trợ lý tự thêm như Codex).
    /// Chỉ xét khi con trỏ nằm cuối dòng chữ, để không bắt nhầm khi đang sửa giữa dòng.
    private func openCommandOnLine() -> String? {
        guard !styledRuns.isEmpty else { return nil }
        let lines = styledRuns.map(\.text).joined().components(separatedBy: "\n")
        guard let cur = cursorPosition(lines), cur.line >= 0, cur.line < lines.count else { return nil }
        let line = lines[cur.line]
        let ns = line as NSString
        guard cur.col >= (line.replacingOccurrences(of: "│", with: " ")
            .replacingOccurrences(of: "\\s+$", with: "", options: .regularExpression) as NSString).length else { return nil }
        let re = try! NSRegularExpression(pattern: #"(?:^\s*|[%$#>❯➜→»)\]]\s+)(?:open|mở)\s+([^│]*?)\s*│?\s*$"#, options: [.caseInsensitive])
        guard let m = re.firstMatch(in: line, range: NSRange(location: 0, length: ns.length)) else { return nil }
        // Khớp đúng tên (không gần đúng như lệnh nói): "open" còn là lệnh mở file của macOS.
        let name = fold(ns.substring(with: m.range(at: 1)))
        return agents.first { a in
            [a.id, a.title, a.command, a.title + " code"].contains { fold($0) == name }
        }?.id
    }

    /// Gõ "open …" rồi Enter trong terminal đang chạy: như ô gõ lệnh lúc chưa có phiên.
    /// Terminal thường: xoá dòng rồi chạy trợ lý ngay trong shell đó (giữ thư mục hiện tại của shell).
    /// Đang chạy trợ lý khác: hỏi đóng nó rồi mở trợ lý mới. Trả về false nếu không xử lý (Enter đi vào terminal như thường).
    private func openFromTerminal(_ id: String) -> Bool {
        guard let session, let a = agents.first(where: { $0.id == id }) else { return false }
        if tab.isShell {
            let trusted = isWorkingDirTrusted
            if trusted && a.id == "claude" { setClaudeTrust(canon(workingDir), trusted: true) }
            session.sendKey([21])      // ⌃U: xoá cả dòng đang gõ
            session.send(startCommand(a, trusted: trusted))
            agent = a
            tab.isShell = false
            tab.program = nil
            tab.startedAt = Date()      // trợ lý đang khởi động: chưa đọc lại chương trình phía trước
            typed = 0
            if phase != .off { phase = .working }
            armWorkingTimeout()
            flash("open \(a.title) ⏎", wide: true)
            acknowledge(tr("Tôi đã mở \(a.title).", "I've opened \(a.title)."))
            return true
        }
        guard agent.id != a.id else { return false }
        return requestOpen(id)
    }

    // MARK: Quản lý trợ lý tuỳ chỉnh
    func saveAgent(_ a: Agent) {
        if let i = customAgents.firstIndex(where: { $0.id == a.id }) { customAgents[i] = a } else { customAgents.append(a) }
    }
    func deleteAgent(_ a: Agent) { customAgents.removeAll { $0.id == a.id } }

    func closeSession() {
        tab.stop()
        genCounter += 1
        tab.gen = genCounter
        resetTerminalState()
    }

    /// Xoá log terminal và mọi thứ liên quan tới phiên cũ.
    private func resetTerminalState() {
        speaker.stop()
        screenText = ""
        styledRuns = []
        messages.removeAll()
        lastAgentText = ""
        pendingSpeech.removeAll()
        typed = 0
        tapCount = 0
        tapTask?.cancel()
        cancelReply()
        queuedSend?.cancel()
        watchTask?.cancel()
        alertedPrompt = ""
        watchFinish = false
    }

    private func onPTY(_ ev: PTYSession.Event, tab t: TerminalTab, gen: Int) {
        guard gen == t.gen else { return }
        guard t === tab else { onBackgroundPTY(ev, tab: t); return }
        switch ev {
        case .screen(let s):
            screenText = s
            lastScreenAt = Date()
            armWorkingTimeout()
            scheduleAutoApprove(t)
            watchScreen()
        case .styled(let t):
            styledRuns = ANSI.parse(t)
        case .cursor(let line, let col, let visible):
            termCursor = (line, col, visible)
        case .speak(let t):
            messages.append(Message(role: .agent, text: t))
            if messages.count > 200 { messages.removeFirst(50) }
            lastAgentText = t
            deliver(t)
        case .exit:
            sessionRunning = false
            session = nil
            messages.append(Message(role: .system, text: tr("Phiên đã kết thúc.", "Session ended.")))
            if phase == .working { phase = .listening }
        }
    }

    enum ApprovalStep: Equatable {
        case enter          // mục cần chọn đang được chọn
        case move(Int)      // số lần ↓ (dương) hoặc ↑ (âm)
    }

    /// Việc cần làm với hộp hỏi quyền của Kiro (cùng logic với `approval_step` ở backend Rust), nil nếu không có hộp hỏi.
    /// Bước 1: tới "Create allow rule" rồi Enter. Bước 2: tới "Trust entire tool (...)" rồi Enter.
    /// Nhận theo khối lựa chọn, không dựa vào dòng "requires approval" (diff dài đẩy dòng đó khỏi phần đuôi).
    static func approvalStep(_ screen: String) -> ApprovalStep? {
        func label(_ l: Substring) -> Substring {
            l.trimmingCharacters(in: .whitespaces).drop(while: { !$0.isLetter && !$0.isNumber })[...]
        }
        func selected(_ l: Substring) -> Bool {
            guard let c = l.trimmingCharacters(in: .whitespaces).first else { return false }
            return "❯>›▸▶".contains(c)
        }
        let tail = Array(screen.split(separator: "\n").filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.suffix(16))
        // Subagent chờ duyệt ("N tool approval pending"): chọn "(a) Approve all pending" (không chọn "(f)" tự duyệt về sau).
        if let h = tail.lastIndex(where: { $0.lowercased().contains("approval pending") }) {
            let opts = Array(tail[(h + 1)..<min(tail.count, h + 6)])
            guard let a = opts.firstIndex(where: { $0.contains("(a)") && $0.contains("Approve all pending") }),
                  let sel = opts.firstIndex(where: selected) else { return nil }
            return a == sel ? .enter : .move(a - sel)
        }
        if let t = tail.firstIndex(where: { label($0).hasPrefix("Trust entire tool") }) {
            let range = max(0, t - 4)..<min(tail.count, t + 5)
            guard let sel = range.filter({ selected(tail[$0]) }).min(by: { abs($0 - t) < abs($1 - t) }) else { return nil }
            return sel == t ? .enter : .move(t - sel)
        }
        guard let start = tail.indices.first(where: { i in
            label(tail[i]).hasPrefix("Allow once") && tail[(i + 1)...].prefix(3).contains { $0.contains("Deny") }
        }) else { return nil }
        let opts = Array(tail[start..<min(tail.count, start + 5)])
        guard let sel = opts.firstIndex(where: selected) else { return nil }
        if let c = opts.firstIndex(where: { label($0).hasPrefix("Create allow rule") }) {
            return c == sel ? .enter : .move(c - sel)
        }
        return sel == 0 ? .enter : nil
    }

    /// Màn hình đổi thì hẹn xét lại sau 0,4s (không dời mốc khi màn hình đổi liên tục, ví dụ spinner).
    /// Enter tối đa một lần mỗi 0,8s; sau khi gửi ↑/↓ thì chờ màn hình vẽ lại (tối đa 1,5s) rồi mới xét tiếp.
    private func scheduleAutoApprove(_ t: TerminalTab? = nil, delay: Int = 400) {
        let t = t ?? tab
        guard autoApprove, t.sessionRunning else { t.approveTask?.cancel(); t.approveTask = nil; return }
        if delay > 0, t.approveTask != nil { return }
        t.approveTask?.cancel()
        t.approveTask = Task { @MainActor [weak self, weak t] in
            if delay > 0 { try? await Task.sleep(for: .milliseconds(delay)) }
            guard !Task.isCancelled, let self, let t else { return }
            t.approveTask = nil
            guard self.autoApprove, t.sessionRunning, let step = Self.approvalStep(t.screenText) else { return }
            if let m = t.approveMove, m.screen == t.screenText, Date().timeIntervalSince(m.at) < 1.5 {
                self.scheduleAutoApprove(t, delay: 300); return
            }
            let shown = t === self.tab      // tab nền: vẫn duyệt, nhưng không hiện hiệu ứng phím
            switch step {
            case .enter:
                let since = Date().timeIntervalSince(t.lastApproveAt)
                guard since > 0.8 else { self.scheduleAutoApprove(t, delay: Int((0.85 - since) * 1000)); return }
                t.lastApproveAt = Date()
                t.approveMove = nil
                t.session?.sendKey([13])
                if shown { self.flash("⏎") }
            case .move(let d):
                for _ in 0..<abs(d) { t.session?.sendKey(d > 0 ? [27, 91, 66] : [27, 91, 65]) }
                if shown { self.flash(d > 0 ? "↓" : "↑") }
                t.approveMove = (Date(), t.screenText)
                self.scheduleAutoApprove(t)
            }
        }
    }

    // MARK: Tab
    /// Sự kiện của phiên ở tab nền: cập nhật tab đó, tự duyệt, và báo khi CLI hỏi / xong việc.
    private func onBackgroundPTY(_ ev: PTYSession.Event, tab t: TerminalTab) {
        switch ev {
        case .screen(let s):
            t.screenText = s
            t.lastScreenAt = Date()
            scheduleAutoApprove(t)
            watchBackground(t)
        case .styled(let x): t.styledRuns = ANSI.parse(x)
        case .cursor(let line, let col, let visible): t.termCursor = (line, col, visible)
        case .speak: break
        case .exit: t.stop(); t.attention = true
        }
    }

    private func watchBackground(_ t: TerminalTab) {
        guard alertPrompts else { return }
        t.watchTask?.cancel()
        t.watchTask = Task { @MainActor [weak self, weak t] in
            try? await Task.sleep(for: .milliseconds(1500))
            guard !Task.isCancelled, let self, let t, t !== self.tab, t.sessionRunning else { return }
            let vi = self.lang == .vi
            let q = Core.cliQuestion(t.screenText, vi: vi)
            if q == nil { t.alertedPrompt = "" }
            let n = (self.tabs.firstIndex { $0 === t } ?? 0) + 1
            var line: String?
            if let q, fold(q) != fold(t.alertedPrompt) {
                t.alertedPrompt = q
                t.watchFinish = false
                line = self.tr("Tab \(n): \(t.agent.title) đang hỏi:", "Tab \(n): \(t.agent.title) is asking:") + "\n" + q
            } else if t.watchFinish, q == nil, !Core.cliBusy(t.screenText) {
                t.watchFinish = false
                line = self.tr("Tab \(n): \(t.agent.title) đã xong.", "Tab \(n): \(t.agent.title) is done.")
            }
            guard let line else { return }
            // Đang tự duyệt hộp hỏi quyền này thì không báo.
            if self.autoApprove, Self.approvalStep(t.screenText) != nil { return }
            t.attention = true
            guard !self.muted, self.phase == .listening || self.phase == .working else { return }
            NSSound(named: "Ping")?.play()
            self.say(line)
        }
    }

    /// Panel file bên phải và bảng phím tắt (bật từ nút hoặc từ thanh menu).
    var showFiles = false
    /// Ẩn header (quả cầu, trạng thái) và footer (nút điều khiển) để terminal rộng tối đa.
    var hideChrome = false { didSet { defaults.set(hideChrome, forKey: "hideChrome") } }
    var showHelp = false

    /// Phóng / thu chữ terminal (pinch, ⌘+ / ⌘-).
    func zoom(by k: Double) { terminalZoom = min(4, max(0.5, terminalZoom * k)) }

    /// Cửa sổ chính (gắn từ ContentView): phím tắt tab chỉ dùng ở đây, không ở cửa sổ Cài đặt / Giới thiệu.
    @ObservationIgnored weak var mainWindow: NSWindow?

    /// ⌘W đóng tab, ⌘1…⌘9 chọn tab (⌘9 = tab cuối như trình duyệt), ⌃Tab / ⌃⇧Tab tab sau / trước.
    /// ⌘T / ⌘N đi qua menu app (JarvisApp).
    private func tabShortcut(_ e: NSEvent) -> Bool {
        let f = e.modifierFlags.intersection([.command, .control, .option, .shift])
        if f == .command, let c = e.charactersIgnoringModifiers {
            if c == "w" { confirmCloseTab(); return true }
            if let n = Int(c), (1...9).contains(n) { selectTab(n == 9 ? tabs.count - 1 : n - 1); return true }
        }
        if e.keyCode == 48, f == .control { nextTab(1); return true }
        if e.keyCode == 48, f == [.control, .shift] { nextTab(-1); return true }
        return false
    }

    /// Đọc thư mục và chương trình đang chạy phía trước trong terminal ở mọi tab đang chạy (mỗi giây):
    /// - thư mục đổi (cd…): cập nhật `workingDir` của tab (tên tab, panel file, tab mới mở sau đó đều theo);
    /// - đang chạy một trợ lý (người dùng tự tắt trợ lý này rồi mở trợ lý khác ngay trong terminal): tab chuyển sang trợ lý đó;
    /// - về dấu nhắc shell: tab là terminal thường; chạy chương trình khác (nano…): tên chương trình hiện trên tab.
    func syncTerminalState() {
        for t in tabs {
            guard t.sessionRunning, let s = t.session, let fg = s.foreground() else { continue }
            if let d = fg.cwd, d != t.workingDir {
                var isDir: ObjCBool = false
                if FileManager.default.fileExists(atPath: d, isDirectory: &isDir), isDir.boolValue {
                    t.workingDir = d
                    if t === tab { defaults.set(d, forKey: "cwd") }
                }
            }
            // Vài giây đầu: shell vừa mở, lệnh chạy trợ lý chưa được gõ vào.
            guard Date().timeIntervalSince(t.startedAt) > 3, let name = fg.program else { continue }
            if fg.shell {
                if !t.isShell { t.isShell = true }
                if t.program != nil { t.program = nil }
            } else if let a = agents.first(where: { Self.programMatches(name, $0) }) {
                if t.isShell || t.agent.id != a.id { t.agent = a; t.isShell = false }
                if t.program != nil { t.program = nil }
            } else if t.program != name {
                t.program = name
            }
        }
    }

    /// Tên chương trình đang chạy là trợ lý `a`: khớp id hoặc tên file trong lệnh của trợ lý (vd "kiro-cli", "claude").
    static func programMatches(_ name: String, _ a: Agent) -> Bool {
        let cmd = a.command.split(separator: " ").first.map { (String($0) as NSString).lastPathComponent } ?? ""
        return [a.id, cmd, a.title].contains { !$0.isEmpty && fold($0) == fold(name) }
    }

    /// Mở tab mới ở thư mục của tab đang mở, chưa chạy trợ lý nào.
    func newTab() {
        // Đang chia màn hình (không còn thanh tab): tab mới vào ô đang mở.
        if paneRoot != nil { newPane(beside: tab.id); return }
        tabs.append(TerminalTab(agent: agent, workingDir: workingDir))
        selectTab(tabs.count - 1)
    }

    /// Nút + của một ô: tab mới vào nhóm của ô `id` (ngay sau tab đó) và hiện trong chính ô đó, không chia ô mới.
    func newPane(beside id: UUID) {
        let t = TerminalTab(agent: agent, workingDir: workingDir)
        tabs.append(t)
        guard let r = paneRoot, r.contains(id) else { selectTab(tabs.count - 1); return }
        if let g = paneGroups.firstIndex(where: { $0.contains(id) }) {
            let k = paneGroups[g].firstIndex(of: id)!
            paneGroups[g].insert(t.id, at: k + 1)
        } else {
            paneGroups.append([id, t.id])
        }
        paneRoot = r.replacing(id, with: .leaf(t.id))
        normalizeLayout()
        focusPane(t.id)
        focusTick += 1
    }

    func selectTab(_ i: Int) {
        guard tabs.indices.contains(i) else { return }
        if i != activeTab {
            let old = tab
            // Đang chia màn hình mà tab chọn chưa hiện: nó thay tab đang hiện trong ô của nhóm nó
            // (không thuộc nhóm nào thì vào nhóm của ô đang mở).
            if let r = paneRoot, !r.contains(tabs[i].id) {
                let id = tabs[i].id
                if let g = paneGroups.first(where: { $0.contains(id) }), let shown = g.first(where: { r.contains($0) }) {
                    paneRoot = r.replacing(shown, with: .leaf(id))
                } else {
                    paneRoot = r.replacing(old.id, with: .leaf(id))
                    if let g = paneGroups.firstIndex(where: { $0.contains(old.id) }) { paneGroups[g].append(id) } else { paneGroups.append([old.id, id]) }
                }
            }
            // Rời tab đang bận: báo khi nó xong việc.
            old.watchFinish = old.sessionRunning && Core.cliBusy(old.screenText)
            old.alertedPrompt = Core.cliQuestion(old.screenText, vi: lang == .vi) ?? ""
            speaker.stop()
            pendingSpeech.removeAll()
            cancelReply()
            queuedSend?.cancel()
            activeTab = i
            defaults.set(tab.workingDir, forKey: "cwd")
        }
        tab.attention = false
        tab.alertedPrompt = cliQuestion ?? ""
        focusTick += 1
    }

    /// Đóng tab (dừng phiên của nó). Đóng tab cuối thì còn lại một tab trống.
    /// Đóng tab từ giao diện (nút ×, ⌘W, menu): tab đang chạy trợ lý thì hỏi xác nhận trước, không thì đóng luôn.
    func confirmCloseTab(_ i: Int? = nil) {
        let i = i ?? activeTab
        guard tabs.indices.contains(i) else { return }
        let t = tabs[i]
        guard t.sessionRunning else { closeTab(i); return }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = tr("Đóng tab “\(t.title)”?", "Close tab “\(t.title)”?")
        alert.informativeText = tr("Phiên \(t.agent.title) đang chạy trong tab này sẽ bị dừng.", "The \(t.agent.title) session running in this tab will be stopped.")
        let ok = alert.addButton(withTitle: tr("Đóng tab", "Close Tab"))
        ok.hasDestructiveAction = true
        // Chỉ chữ đỏ, không nền: bỏ vai trò nút mặc định (nút mặc định được tô nền màu).
        ok.keyEquivalent = ""
        ok.contentTintColor = .systemRed
        alert.addButton(withTitle: tr("Huỷ", "Cancel"))
        // Tab có thể đã đổi chỗ khi hộp thoại đang mở: tìm lại theo id.
        let done: (NSApplication.ModalResponse) -> Void = { [weak self] r in
            guard let self else { return }
            if r == .alertFirstButtonReturn, let j = self.tabs.firstIndex(where: { $0.id == t.id }) { self.closeTab(j) }
            self.focusTick += 1
        }
        if let w = mainWindow { alert.beginSheetModal(for: w, completionHandler: done) } else { done(alert.runModal()) }
    }

    func closeTab(_ i: Int? = nil) {
        let i = i ?? activeTab
        guard tabs.indices.contains(i) else { return }
        if tabs.count == 1 { closeSession(); return }
        let wasActive = i == activeTab
        if wasActive { speaker.stop(); pendingSpeech.removeAll(); cancelReply(); queuedSend?.cancel() }
        // Đang chia: ô của tab này chuyển sang tab kế bên trong nhóm (nhóm còn tab khác).
        let next = paneRoot != nil ? leaveGroup(tabs[i].id) : nil
        tabs[i].stop()
        tabs.remove(at: i)
        if i < activeTab || activeTab >= tabs.count { activeTab = max(0, activeTab - 1) }
        normalizeLayout()
        if wasActive {
            if let next, let j = tabs.firstIndex(where: { $0.id == next }) { activeTab = j }
            selectTab(activeTab); defaults.set(tab.workingDir, forKey: "cwd")
        }
        focusTick += 1
    }

    /// Kéo đổi thứ tự tab: tab đang mở vẫn là tab đó.
    func moveTab(_ from: Int, to: Int) {
        guard tabs.indices.contains(from), tabs.indices.contains(to), from != to else { return }
        let current = tab.id
        tabs.insert(tabs.remove(at: from), at: to)
        activeTab = tabs.firstIndex { $0.id == current } ?? 0
    }

    func nextTab(_ step: Int) {
        // Đang chia màn hình: chuyển giữa các ô.
        if let ls = paneRoot?.leaves, let k = ls.firstIndex(of: tab.id) {
            focusPane(ls[((k + step) % ls.count + ls.count) % ls.count]); return
        }
        selectTab(((activeTab + step) % tabs.count + tabs.count) % tabs.count)
    }

    // MARK: Chia màn hình
    /// Đưa tab `id` thành tab đang mở (ô chứa nó được chọn).
    func focusPane(_ id: UUID) {
        if let i = tabs.firstIndex(where: { $0.id == id }), i != activeTab { selectTab(i) }
    }

    /// Kéo tab `id` trên thanh tab của ô tới chỗ tab `other` (cùng nhóm): đổi thứ tự trong nhóm.
    func moveInGroup(_ id: UUID, to other: UUID) {
        guard id != other, let g = paneGroups.firstIndex(where: { $0.contains(id) && $0.contains(other) }),
              let k = paneGroups[g].firstIndex(of: other) else { return }
        paneGroups[g].removeAll { $0 == id }
        paneGroups[g].insert(id, at: k)
    }

    /// Các tab cùng ô với tab `id` (theo thứ tự trên thanh tab của ô).
    func group(of id: UUID) -> [UUID] { paneGroups.first { $0.contains(id) } ?? [id] }

    /// Đưa tab `id` ra khỏi nhóm của nó. Ô đang hiện nó mà nhóm còn tab khác thì hiện tab kế bên (trả về tab đó).
    @discardableResult private func leaveGroup(_ id: UUID) -> UUID? {
        guard let g = paneGroups.firstIndex(where: { $0.contains(id) }) else { return nil }
        let members = paneGroups[g]
        var next: UUID?
        if let r = paneRoot, r.contains(id), members.count > 1, let k = members.firstIndex(of: id) {
            next = members[k > 0 ? k - 1 : k + 1]
            paneRoot = r.replacing(id, with: .leaf(next!))
        }
        paneGroups[g].removeAll { $0 == id }
        paneGroups.removeAll { $0.isEmpty }
        return next
    }

    /// Thả tab `id` vào cạnh `edge` của ô `target` (giữa = vào nhóm của ô đó và hiện ra).
    func dock(_ id: UUID, onto target: UUID, edge: DockEdge) {
        guard id != target, tabs.contains(where: { $0.id == id }), tabs.contains(where: { $0.id == target }) else { return }
        if paneRoot == nil {
            // Chia lần đầu: tab kéo ra thành ô riêng, các tab còn lại chung một nhóm ở ô kia.
            paneGroups = [tabs.map(\.id).filter { $0 != id }]
            paneRoot = .leaf(target)
        } else {
            leaveGroup(id)
        }
        guard var root = paneRoot, root.contains(target) else { return }
        if edge == .center {
            // Tab đang là ô riêng (nhóm của nó chỉ có nó, đã bị xoá ở trên): bỏ luôn ô đó, không để lá trùng.
            if root.contains(id) {
                guard let rest = root.removing(id), rest.contains(target) else { return }
                root = rest
            }
            if let g = paneGroups.firstIndex(where: { $0.contains(target) }) { paneGroups[g].append(id) } else { paneGroups.append([target, id]) }
            paneRoot = root.replacing(target, with: .leaf(id))
        } else {
            paneGroups.append([id])
            paneRoot = root.docking(id, onto: target, edge: edge)
        }
        normalizeLayout()
        focusPane(id)
        focusTick += 1
    }

    /// Chia: đặt tab `id` cạnh ô đang mở. Chính tab đang mở (chưa chia): đặt nó cạnh tab kế bên.
    func split(_ id: UUID, edge: DockEdge) {
        if id == tab.id {
            guard let partner = splitPartner(of: id) else { return }
            dock(id, onto: partner, edge: edge)
        } else {
            dock(id, onto: tab.id, edge: edge)
        }
    }

    /// Tab ở lại khi kéo chính tab đang hiện ra một cạnh: tab bên trái nó, không có thì bên phải
    /// (đang chia: trong nhóm của ô nó; nhóm chỉ có nó thì nil).
    func splitPartner(of id: UUID) -> UUID? {
        if paneRoot != nil {
            let members = group(of: id)
            guard members.count > 1, let k = members.firstIndex(of: id) else { return nil }
            return members[k > 0 ? k - 1 : k + 1]
        }
        guard let i = tabs.firstIndex(where: { $0.id == id }), tabs.count > 1 else { return nil }
        return tabs[i > 0 ? i - 1 : i + 1].id
    }

    /// Bỏ ô của tab `id` khỏi màn hình chia (tab vẫn còn).
    func removePane(_ id: UUID) {
        guard paneRoot != nil else { return }
        paneRoot = paneRoot?.removing(id)
        normalizeLayout()
        focusTick += 1
    }

    func unsplit() { paneRoot = nil; paneGroups = []; focusTick += 1 }

    func setRatio(_ sid: UUID, _ r: CGFloat) { paneRoot = paneRoot?.settingRatio(sid, r) }

    /// Thả tab đang kéo: true nếu đã thả vào một ô.
    @discardableResult func finishDock(_ d: DockDrag) -> Bool {
        defer { dockDrag = nil }
        guard let hit = dockHit(d) else { return false }
        dock(d.tab, onto: hit.target, edge: hit.edge)
        return true
    }

    /// Giữ bố cục hợp lệ: bỏ ô của tab đã đóng, còn một ô thì thôi chia, tab đang mở luôn nằm trong một ô.
    private func normalizeLayout() {
        guard var r = paneRoot else { return }
        let ids = Set(tabs.map(\.id))
        for l in r.leaves where !ids.contains(l) {
            guard let n = r.removing(l) else { paneRoot = nil; paneGroups = []; return }
            r = n
        }
        let ls = r.leaves
        if ls.count < 2 { paneRoot = nil; paneGroups = [] } else { paneRoot = r }
        if paneRoot != nil {
            // Nhóm chỉ giữ tab còn mở; mỗi ô có nhóm; tab chưa thuộc nhóm nào vào nhóm của ô đang mở.
            paneGroups = paneGroups.map { $0.filter(ids.contains) }.filter { !$0.isEmpty }
            for l in ls where !paneGroups.contains(where: { $0.contains(l) }) { paneGroups.append([l]) }
            let home = ls.contains(tab.id) ? tab.id : ls[0]
            for t in tabs where !paneGroups.contains(where: { $0.contains(t.id) }) {
                if let g = paneGroups.firstIndex(where: { $0.contains(home) }) { paneGroups[g].append(t.id) }
            }
        }
        guard let first = ls.first else { return }
        if !ls.contains(tab.id), let i = tabs.firstIndex(where: { $0.id == first }) { selectTab(i) }
    }

    private func armWorkingTimeout() {
        workingTimer?.cancel()
        workingTimer = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled, let self, self.phase == .working else { return }
            self.phase = .listening
        }
    }

    // MARK: Đọc
    /// Không tự đọc kết quả của CLI: chỉ đọc khi người dùng hỏi ("trạng thái", "sao rồi", ⌘…).
    /// Không tự đọc mọi thứ CLI in ra; chỉ đọc câu trả lời cho lệnh vừa chuyển (xem `armReply`).
    private func deliver(_ text: String) {
        if phase == .working { phase = .listening }
        guard awaitingReply else { return }
        let echo = fold(sentCommand)
        for l in cleanLines(text) where !(echo.count > 3 && fold(l).contains(echo)) {
            if replyLines.last != l { replyLines.append(l) }
        }
        if replyLines.count > 60 { replyLines.removeFirst(replyLines.count - 60) }
        scheduleReplyRead()
    }

    /// Bắt đầu chờ câu trả lời cho lệnh vừa gửi.
    private func armReply(_ text: String) {
        replyTask?.cancel()
        sentCommand = text
        replyLines = []
        awaitingReply = true
        replyDeadline = Date().addingTimeInterval(300)   // chờ tối đa 5 phút
        scheduleReplyRead()
    }

    private func cancelReply() {
        replyTask?.cancel(); replyTask = nil
        awaitingReply = false
        replyLines = []
    }

    /// Đọc khi CLI đã im khoảng 2,5 giây và không còn báo đang bận ("esc to interrupt", vòng quay…).
    private func scheduleReplyRead() {
        replyTask?.cancel()
        replyTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(2500))
            guard !Task.isCancelled, let self, self.awaitingReply else { return }
            // Đang hỏi xác nhận ("Esc to cancel" trên hộp hỏi quyền) không phải đang bận: đọc luôn câu hỏi.
            if self.cliBusy, self.cliQuestion == nil, Date() < self.replyDeadline { self.scheduleReplyRead(); return }
            self.readReply()
        }
    }

    /// CLI còn đang xử lý ("esc to interrupt"…, chỉ xét phần cuối màn hình). Xem core/src/brain/screen.rs.
    private var cliBusy: Bool { Core.cliBusy(screenText) }

    private func readReply() {
        let lines = replyLines
        cancelReply()
        guard sessionRunning, !muted, phase != .off else { return }
        if !lines.isEmpty { lastReplyAll = lines }
        // Hết hạn chờ mà CLI vẫn bận: đọc tạm, khi CLI xong sẽ báo thêm.
        watchFinish = cliBusy && cliQuestion == nil
        // CLI đang hỏi xác nhận: đọc nguyên câu hỏi và các lựa chọn (không báo lại lần nữa).
        if let q = cliQuestion {
            alertedPrompt = q
            let text = tr("\(agent.title) hỏi:", "\(agent.title) asks:") + "\n" + q
            lastAgentText = q
            if phase == .capturing { pendingSpeech.append(text); return }
            say(text)
            return
        }
        // Không có dòng mới đáng đọc (vd chỉ là khung nhập): đọc mấy dòng cuối màn hình.
        let t = lines.isEmpty ? statusTail(5) : lines.suffix(5).joined(separator: "\n")
        guard !t.isEmpty else { return }
        let text = tr("\(agent.title) trả lời:", "\(agent.title) says:") + "\n" + t
        lastAgentText = t
        if phase == .capturing { pendingSpeech.append(text); return }   // đang nghe lệnh: đọc sau
        say(text)
    }

    private func say(_ text: String) {
        speaker.speak(text)
    }

    // MARK: Tự báo khi CLI cần mình
    /// Câu hỏi CLI đang chờ trả lời (hỏi quyền chạy công cụ, sửa file, y/n…): câu hỏi + các lựa chọn. nil nếu không hỏi gì.
    var cliQuestion: String? { Core.cliQuestion(screenText, vi: lang == .vi) }

    /// Mỗi lần màn hình đổi: chờ màn hình đứng yên 1,5 giây rồi xem CLI có đang hỏi / vừa xong việc không.
    /// Lúc đang chờ trả lời cho lệnh vừa gửi thì `readReply` lo, ở đây bỏ qua.
    private func watchScreen() {
        guard alertPrompts else { return }
        watchTask?.cancel()
        watchTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(1500))
            guard !Task.isCancelled, let self else { return }
            self.checkAttention()
        }
    }

    private func checkAttention() {
        guard alertPrompts, sessionRunning, !awaitingReply else { return }
        let q = cliQuestion
        if q == nil { alertedPrompt = "" }
        // Đang nghe lệnh / đang đọc / mic tắt: không chen vào; lần đổi màn hình sau sẽ xét lại.
        guard !muted, phase == .listening || phase == .working else { return }
        if let q, fold(q) != fold(alertedPrompt) {
            alertedPrompt = q
            watchFinish = false
            NSSound(named: "Ping")?.play()
            lastAgentText = q
            say(tr("\(agent.title) đang hỏi:", "\(agent.title) is asking:") + "\n" + q)
            return
        }
        if watchFinish, q == nil, !cliBusy {
            watchFinish = false
            NSSound(named: "Hero")?.play()
            let t = statusTail(5)
            lastAgentText = t
            say(tr("\(agent.title) đã xong.", "\(agent.title) is done.") + (t.isEmpty ? "" : "\n" + t))
        }
    }

    /// Phím Command đổi trạng thái. Chỉ tính khi nhấn ⌘ một mình (không kèm ⇧ ⌥ ⌃, không kèm phím nào khác).
    private func commandFlags(_ e: NSEvent) {
        let mods = e.modifierFlags.intersection([.command, .shift, .option, .control])
        if mods == .command, !cmdArmed {
            // Vừa nhấn ⌘.
            guard NSApp.isActive, (e.window ?? NSApp.keyWindow)?.canBecomeMain == true else { return }
            cmdArmed = true
            flash("⌘")
            talkKeyDown()
        } else if cmdArmed, !mods.contains(.command) {
            // Thả ⌘ mà chưa bấm phím nào khác: là một lần chạm ⌘.
            cmdArmed = false
            if NSApp.isActive { talkKeyUp() } else { commandChord() }
        } else if cmdArmed, mods != .command {
            commandChord()          // thêm ⇧ / ⌥ / ⌃ khi đang giữ ⌘
        }
    }

    /// ⌘ được dùng làm phím tắt (⌘C, ⌘Tab, ⌘-click…): bỏ lượt nhấn này; lỡ đã bắt đầu ghi âm thì huỷ.
    private func commandChord() {
        guard cmdArmed || talkHolding else { return }
        cmdArmed = false
        holdTask?.cancel()
        if talkHolding {
            talkHolding = false
            listener.restart()
            if phase == .capturing { phase = .listening }
            partial = ""
        }
    }

    /// Nhấn xuống ⌘: nếu giữ quá 0,5s (không bấm thêm phím nào) thì chuyển sang ghi âm (push-to-talk).
    private func talkKeyDown() {
        holdTask?.cancel()
        holdTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled, let self else { return }
            self.talkHolding = true
            self.startPushToTalk()
        }
    }

    /// Thả ⌘: nếu đang ghi âm thì chốt lệnh, nếu chỉ là chạm nhanh thì xử lý nhấn 1/2/3 lần.
    private func talkKeyUp() {
        holdTask?.cancel()
        if talkHolding {
            talkHolding = false
            listener.endHold()
        } else {
            talkKeyTap()
        }
    }

    private func startPushToTalk() {
        tapCount = 0; tapTask?.cancel()
        // Đổi phase trước khi dừng đọc: nếu không, speechFinished (chạy sau speaker.stop) sẽ restart mic
        // và huỷ luôn lượt ghi âm vừa mở.
        if phase == .speaking { phase = .listening }
        cancelPendingWork()
        // Mic đang tắt: bật mic rồi ghi âm luôn.
        if phase == .off { startListening(capture: true, hold: true); return }
        listener.start()            // mic bị tắt tạm lúc đọc (không ngắt lời bằng giọng): bật lại
        listener.forceCapture(hold: true)
    }

    /// Chạm phím ⌘ (nhấn riêng), nhận diện theo số lần nhấn liên tiếp (<0,35s):
    /// - Nhấn 1 lần: huỷ ngay lệnh Jarvis đang xử lý (đang đọc, hàng đợi, lệnh thu dở, câu hỏi đang chờ)
    ///   rồi nghe lệnh mới, không cần "Jarvis". Phiên Claude / Kiro trong terminal không bị đụng tới.
    /// - Nhấn 2 lần: đọc 6 dòng cuối; 3 lần: đọc 3 dòng cuối.
    func talkKeyTap() {
        tapTask?.cancel()
        tapCount += 1
        if tapCount == 1 {
            if phase != .off, !listener.healthy {
                // Mic đang lỗi / treo: dựng lại mic và nghe lệnh mới ngay.
                cancelPendingWork()
                errorText = nil
                listener.reset(capture: true)
            } else {
                listenForCommand()
            }
        }
        if tapCount >= 3 { resolveTaps(); return }
        tapTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(350))
            guard !Task.isCancelled else { return }
            self?.resolveTaps()
        }
    }

    /// Huỷ lệnh Jarvis đang xử lý (không đụng tới phiên CLI đang chạy).
    private func cancelPendingWork() {
        cancelReply()
        cancelTraining()
        bargePaused = false
        listener.bargeIn = false
        pendingSpeech.removeAll()
        dirChoices.removeAll()
        pendingConfirm = nil
        queuedSend?.cancel()
        awaitChoice = false
        resumeWorking = false
        speaker.stop()
        heard = ""
        partial = ""
    }

    /// ⌘ 1 lần: huỷ việc đang dở và nghe lệnh mới ngay; mic đang tắt thì bật mic rồi nghe.
    private func listenForCommand() {
        cancelPendingWork()
        if phase == .off { startListening(capture: true); return }
        listener.start()            // không làm gì nếu mic đã chạy
        listener.restart()          // bỏ transcript và lệnh đang thu dở
        listener.forceCapture()     // thu lệnh mới ngay, không cần "Jarvis"
    }

    private func resolveTaps() {
        tapTask?.cancel()
        let n = tapCount
        tapCount = 0
        guard n >= 2 else { return }    // 1 lần: đã nghe lệnh ngay lúc nhấn
        // 2-3 lần: bỏ lượt nghe vừa mở, đọc vài dòng cuối.
        listener.restart()
        if phase == .capturing { phase = .listening }
        partial = ""
        let t = n >= 3 ? screenTail(3) : statusTail(6)
        if !t.isEmpty { say(t) } else { repeatLast() }
    }

    /// Nút "đọc": đang đọc thì dừng, ngược lại đọc vài dòng cuối của terminal.
    func toggleRead() {
        if speaker.isSpeaking { speaker.stop(); return }
        let t = statusTail(6)
        if !t.isEmpty { say(t) } else { repeatLast() }
    }

    /// Vài dòng cuối có nội dung của màn hình; dòng đang chọn (❯) được đánh dấu.
    func screenTail(_ n: Int) -> String { Core.screenTail(screenText, n, vi: lang == .vi) }

    /// Tình hình hiện tại để đọc khi hỏi trạng thái (ưu tiên kết quả công cụ vừa chạy ở auto mode của Claude).
    func statusTail(_ n: Int) -> String { Core.statusTail(screenText, n, vi: lang == .vi) }

    private func cleanLines(_ text: String) -> [String] { Core.cleanLines(text, vi: lang == .vi) }

    /// "Kết quả thế nào rồi?": đọc 5 dòng cuối của terminal.
    private func readStatus() {
        speaker.stop()
        guard sessionRunning else {
            say(tr("Chưa có phiên nào đang chạy. Hãy nói: mở Claude, hoặc mở Kiro.", "No session is running. Say: open Claude, or open Kiro."))
            return
        }
        let t = statusTail(5)
        let head = tr("Đang chạy \(agent.title), tình hình là:", "\(agent.title) is running, here's where it stands:")
        say(t.isEmpty ? tr("Đang chạy \(agent.title), terminal chưa có nội dung nào.", "\(agent.title) is running, nothing on screen yet.") : head + "\n" + t)
    }

    func repeatLast() { if !lastAgentText.isEmpty { speaker.stop(); say(lastAgentText) } }
    func stopSpeaking() { speaker.stop() }

    // MARK: Lệnh
    func submitManual() {
        let t = manualInput.trimmingCharacters(in: .whitespacesAndNewlines)
        manualInput = ""
        // Enter ở ô trống: mở terminal thường, đã cd sẵn vào thư mục của tab.
        guard !t.isEmpty else {
            if session == nil { launch(agent, shellCommand: "") }
            return
        }
        // Chữ gõ tay: "open claude / kiro" mở trợ lý. Chưa có phiên thì mọi lệnh khác mở một terminal thường và chạy lệnh đó.
        if case .open(let id) = Core.route(t, routeContext(spoken: false)) { execute("open:" + id) }
        else if session == nil { launch(agent, shellCommand: t) }
        else { sendCommand(t, spoken: false) }
    }

    /// Lần Tab trước để lần lượt qua các kết quả: chữ đã chèn bắt đầu ở `start`, ô gõ lệnh lúc đó là `text`, con trỏ ở `end`.
    @ObservationIgnored private var tabCycle: (start: Int, end: Int, text: String, options: [String], index: Int)?

    /// Tab gợi ý file / thư mục / lệnh cho ô gõ lệnh, tính từ thư mục của tab đang mở. Xem `PathCompletion`.
    func completeManual(in tv: NSTextView, backward: Bool) {
        let cursor = NSMaxRange(tv.selectedRange())
        func put(_ text: String, from start: Int) {
            tv.insertText(text, replacementRange: NSRange(location: start, length: cursor - start))
            manualInput = tv.string
        }
        if var c = tabCycle, tv.string == c.text, cursor == c.end {
            c.index = (c.index + (backward ? c.options.count - 1 : 1)) % c.options.count
            put(c.options[c.index], from: c.start)
            c.end = NSMaxRange(tv.selectedRange()); c.text = tv.string
            tabCycle = c
            return
        }
        tabCycle = nil
        let s = tv.string as NSString
        let (start, raw) = PathCompletion.token(in: s, cursor: cursor)
        let firstWord = s.substring(to: start).trimmingCharacters(in: .whitespaces).isEmpty
        guard let r = PathCompletion.complete(raw, cwd: workingDir, firstWord: firstWord) else { NSSound.beep(); return }
        if r.options.count == 1 {
            put(r.options[0] + (r.finished ? " " : ""), from: start)
        } else if r.common != raw {
            put(r.common, from: start)
        } else {
            // Không điền thêm được: Tab lần lượt qua từng kết quả (⇧Tab đi ngược).
            let i = backward ? r.options.count - 1 : 0
            put(r.options[i], from: start)
            tabCycle = (start, NSMaxRange(tv.selectedRange()), tv.string, r.options, i)
        }
    }

    func key(_ bytes: [UInt8]) {
        session?.sendKey(bytes)
        if session != nil, let l = Self.keyLabel(bytes) { flash(l) }
    }

    /// Chỉ các phím cơ bản mới có hiệu ứng: ↑ ↓ ⏎ ⌫ esc (⌘ và ⌃ xử lý riêng ở flagsChanged / Ctrl+chữ).
    /// Nhãn tổ hợp phím kiểu macOS: ⌃⌥⇧⌘ + phím (vd "⇧⌘T", "⌘←").
    static func chordLabel(_ e: NSEvent) -> String {
        let f = e.modifierFlags
        var s = ""
        if f.contains(.control) { s += "⌃" }
        if f.contains(.option) { s += "⌥" }
        if f.contains(.shift) { s += "⇧" }
        if f.contains(.command) { s += "⌘" }
        let named: [UInt16: String] = [123: "←", 124: "→", 125: "↓", 126: "↑", 36: "⏎", 76: "⏎", 51: "⌫", 117: "⌦",
                                       48: "⇥", 53: "esc", 49: "Space", 115: "↖", 119: "↘", 116: "⇞", 121: "⇟"]
        if let n = named[e.keyCode] { return s + n }
        return s + (e.charactersIgnoringModifiers ?? "").uppercased()
    }

    static func keyLabel(_ b: [UInt8]) -> String? {
        switch b {
        case [13]: return "⏎"
        case [27]: return "esc"
        case [127], [27, 91, 51, 126]: return "⌫"
        case [3]: return "⌃C"
        case [27, 91, 65]: return "↑"
        case [27, 91, 66]: return "↓"
        default: return nil
        }
    }

    func flash(_ label: String, wide: Bool = false, window: NSWindow? = nil) {
        if !wide && !showKeyFlash { return }
        let main = window == nil || window === mainWindow
        let f = KeyFlash(label: label, wide: wide, window: main ? nil : window, tab: main ? tab.id : nil)
        flashes.append(f)
        if flashes.count > 4 { flashes.removeFirst() }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(1100))
            self?.flashes.removeAll { $0.id == f.id }
        }
    }

    /// Bàn phím gõ thẳng vào terminal như bình thường.
    func terminalKey(_ e: NSEvent) {
        guard let session else { NSSound.beep(); return }
        let f = e.modifierFlags.intersection([.command, .control, .option, .shift])
        if f.contains(.command) {
            // ⌘← / ⌘→: về đầu / cuối dòng đang soạn (^A / ^E như iTerm2).
            if e.keyCode == 123 || e.keyCode == 124 {
                let start = e.keyCode == 123
                session.sendKey([start ? 1 : 5])
                if start { typed = 0 }
                return
            }
            // ⌘↑ / ⌘↓: về đầu / cuối toàn bộ nội dung đang soạn.
            if e.keyCode == 126 || e.keyCode == 125 {
                let lines = styledRuns.map(\.text).joined().components(separatedBy: "\n")
                let rows = cursorPosition(lines).flatMap { Self.rowsToEdge(lines: lines, cursorLine: $0.line, down: e.keyCode == 125) } ?? 0
                for _ in 0..<rows { session.sendKey(e.keyCode == 125 ? [27, 91, 66] : [27, 91, 65]) }
                session.sendKey([e.keyCode == 125 ? 5 : 1])
                typed = 0
                return
            }
            if e.charactersIgnoringModifiers == "v" {
                let pb = NSPasteboard.general
                if let urls = pb.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL], !urls.isEmpty {
                    pasteFiles(urls)
                } else if let t = pb.string(forType: .string) {
                    session.paste(t); typed += t.count
                }
            }
            return
        }
        var bytes: [UInt8]?
        switch e.keyCode {
        case 36 where f.contains(.shift), 76 where f.contains(.shift): bytes = [10]   // Shift+Enter: xuống dòng, không thực thi
        case 36, 76:
            if let id = openCommandOnLine(), openFromTerminal(id) { return }
            bytes = [13]; typed = 0; speaker.stop(); if phase != .off { phase = .working }; armWorkingTimeout()
        case 51: bytes = [127]; typed = max(0, typed - 1)
        case 117: bytes = [27, 91, 51, 126]
        case 48: bytes = f.contains(.shift) ? [27, 91, 90] : [9]
        case 53: bytes = [27]; typed = 0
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
                if !e.isARepeat { flash("⌃" + String(UnicodeScalar(c.value - 32)!)) }
                if c.value == 99 || c.value == 117 { typed = 0 }      // ^C, ^U
            } else if let s = e.characters, !s.isEmpty,
                      !s.unicodeScalars.contains(where: { $0.value < 32 || (0xF700...0xF8FF).contains($0.value) }) {
                bytes = Array(s.utf8); typed += s.count
            }
        }
        if let bytes {
            session.sendKey(bytes)
            // Giữ phím (auto-repeat): chỉ hiện nhãn một lần lúc nhấn xuống, như phím ⌘.
            if !f.contains(.control), !e.isARepeat, let l = Self.keyLabel(bytes) { flash(l) }
        }
    }

    /// Chữ từ bộ gõ (Telex/VNI của macOS...): xoá `deleting` ký tự đang soạn rồi gửi `text`.
    func terminalText(_ text: String, deleting: Int) {
        guard let session else { NSSound.beep(); return }
        let bytes = [UInt8](repeating: 127, count: deleting) + Array(text.utf8)
        guard !bytes.isEmpty else { return }
        session.sendKey(bytes)
        typed = max(0, typed - deleting) + text.count
    }

    /// Kéo thả / dán file: gõ đường dẫn dạng ' /đường dẫn' (có dấu cách ở đầu, trong dấu nháy đơn), không nhấn Enter.
    func pasteFiles(_ urls: [URL]) {
        guard let session, !urls.isEmpty else { NSSound.beep(); return }
        let t = urls.map { " '" + $0.path.replacingOccurrences(of: "'", with: "'\\''") + "'" }.joined()
        session.send(t, enter: false); typed += t.count
        focusTick += 1
    }

    // MARK: Click để di chuyển con trỏ
    /// Bấm chuột vào chỗ trong ô soạn lệnh: gửi ←/→ (và ↑/↓ nếu ô nhập nhiều dòng) để con trỏ tới đúng chỗ đó.
    /// `index` là vị trí chèn (UTF-16) trong chữ đang hiển thị (ghép từ `styledRuns`).
    func terminalClick(at index: Int) {
        guard session != nil, !styledRuns.isEmpty else { return }
        let lines = styledRuns.map(\.text).joined().components(separatedBy: "\n")
        var start = 0, line = 0
        while line < lines.count - 1, start + (lines[line] as NSString).length < index {
            start += (lines[line] as NSString).length + 1
            line += 1
        }
        let col = max(0, index - start)
        guard let cur = cursorPosition(lines) else { return }
        seekTask?.cancel()
        if line != cur.line {
            // Khác dòng: chỉ đi khi cả hai dòng nằm trong cùng ô nhập (không vắt qua viền ─), để ↑/↓ không lỡ mở lịch sử lệnh.
            guard abs(line - cur.line) <= 12, line < lines.count, cur.line >= 0, cur.line < lines.count,
                  !(min(line, cur.line)...max(line, cur.line)).contains(where: { Self.isBorder(lines[$0]) }),
                  Self.inBorderedBox(lines, min(line, cur.line), max(line, cur.line)) else { return }
            let up = line < cur.line
            for _ in 0..<abs(line - cur.line) { session?.sendKey(up ? [27, 91, 65] : [27, 91, 66]) }
            // Chờ màn hình vẽ lại rồi chỉnh cột trên dòng mới.
            seekTask = Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(300))
                guard !Task.isCancelled, let self else { return }
                let now = self.styledRuns.map(\.text).joined().components(separatedBy: "\n")
                if let c = self.cursorPosition(now), c.line == line, line < now.count { self.moveColumn(in: now[line], from: c.col, to: col) }
            }
        } else {
            moveColumn(in: lines[line], from: cur.col, to: col)
        }
        typed = 0       // không còn biết chắc con trỏ ở cuối dòng: "xoá đi" dùng ⌃U
        focusTick += 1
    }

    /// ⌘X / Delete: xoá vùng chọn `range` (UTF-16 trong chữ đang hiển thị) khỏi dòng lệnh đang soạn:
    /// đưa con trỏ tới cuối vùng chọn rồi gửi Backspace đúng số ký tự.
    /// Vùng chọn dính ký tự xuống dòng ở cuối (kéo quá cuối dòng, bấm ba lần) hay vắt qua nhiều dòng thì chỉ lấy phần
    /// nằm trên dòng của con trỏ; nằm trên dòng khác của cùng ô nhập thì ↑/↓ tới đó trước. Không xoá được thì kêu bíp.
    func terminalCut(_ range: NSRange) {
        guard session != nil, range.length > 0, !styledRuns.isEmpty else { return }
        let lines = styledRuns.map(\.text).joined().components(separatedBy: "\n")
        guard let cur = cursorPosition(lines) else { NSSound.beep(); return }
        // Vùng chọn nhiều dòng trong ô nhập có viền: xoá hết, không chỉ phần nằm trên dòng của con trỏ.
        if let m = Self.multiLineCut(lines: lines, range: range, cursorLine: cur.line) {
            seekTask?.cancel()
            typed = 0
            focusTick += 1
            if m.cursorAtStart { for _ in 0..<m.count { session?.sendKey([27, 91, 67]) } }
            for _ in 0..<m.count { session?.sendKey([127]) }
            return
        }
        guard let sel = Self.cutSelection(lines: lines, range: range, cursorLine: cur.line) else { NSSound.beep(); return }
        seekTask?.cancel()
        typed = 0
        focusTick += 1
        if sel.line == cur.line {
            deleteSpan(in: lines[sel.line], cursorCol: cur.col, sel.lo, sel.hi)
            return
        }
        // Dòng khác trong cùng ô nhập có viền ─ trên và dưới (ô nhập của Claude / Kiro): ↑/↓ tới đó, chờ vẽ lại rồi xoá.
        // Ngoài ô có viền (vd. shell) thì không bấm ↑/↓, để không lỡ mở lịch sử lệnh.
        let top = min(sel.line, cur.line), bottom = max(sel.line, cur.line)
        guard abs(sel.line - cur.line) <= 12, cur.line >= 0, cur.line < lines.count,
              !(top...bottom).contains(where: { Self.isBorder(lines[$0]) }),
              lines[..<top].last(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }).map(Self.isBorder) == true,
              lines[(bottom + 1)...].first(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }).map(Self.isBorder) == true else {
            NSSound.beep(); return
        }
        let up = sel.line < cur.line
        for _ in 0..<abs(sel.line - cur.line) { session?.sendKey(up ? [27, 91, 65] : [27, 91, 66]) }
        let want = lines[sel.line]
        seekTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled, let self else { return }
            let now = self.styledRuns.map(\.text).joined().components(separatedBy: "\n")
            guard let c = self.cursorPosition(now), c.line == sel.line, sel.line < now.count, now[sel.line] == want else {
                NSSound.beep(); return
            }
            self.deleteSpan(in: now[sel.line], cursorCol: c.col, sel.lo, sel.hi)
        }
    }

    /// Xoá cột [lo, hi) (UTF-16) trên dòng có con trỏ: tới cuối đoạn rồi Backspace theo số ký tự.
    private func deleteSpan(in line: String, cursorCol: Int, _ lo: Int, _ hi: Int) {
        let ns = line as NSString
        let a = min(lo, ns.length), b = min(hi, ns.length)
        let n = (ns.substring(with: NSRange(location: a, length: max(0, b - a))) as String).count
        guard n > 0 else { NSSound.beep(); return }
        moveColumn(in: line, from: cursorCol, to: b)
        for _ in 0..<min(n, 2000) { session?.sendKey([127]) }
    }

    /// Vùng chọn vắt qua nhiều dòng của một ô nhập có viền ─ (Claude / Kiro), con trỏ ở một đầu của nó (như khi chọn bằng ⇧):
    /// số ký tự cần xoá và con trỏ đang ở đầu trên (`cursorAtStart`: sang phải hết vùng chọn rồi Backspace) hay đầu dưới.
    /// Mỗi chỗ xuống dòng tính một ký tự; chỗ thụt đầu dòng (dấu nhắc, dấu cách căn lề) không tính. nil nếu không phải trường hợp đó.
    nonisolated static func multiLineCut(lines: [String], range: NSRange, cursorLine: Int) -> (count: Int, cursorAtStart: Bool)? {
        guard !lines.isEmpty, range.length > 0 else { return nil }
        let lens = lines.map { ($0 as NSString).length }
        var starts: [Int] = [], acc = 0
        for l in lens { starts.append(acc); acc += l + 1 }
        func locate(_ index: Int) -> (line: Int, col: Int) {
            var line = 0
            while line < lines.count - 1, starts[line] + lens[line] < index { line += 1 }
            return (line, min(lens[line], max(0, index - starts[line])))
        }
        var from = locate(range.location), to = locate(NSMaxRange(range))
        while from.line < to.line, from.col >= lens[from.line] { from = (from.line + 1, 0) }
        while to.line > from.line, to.col == 0 { to = (to.line - 1, lens[to.line - 1]) }
        guard from.line < to.line, to.line - from.line <= 30, cursorLine == from.line || cursorLine == to.line,
              !(from.line...to.line).contains(where: { Core.isBorder(lines[$0]) }),
              inBorderedBox(lines, from.line, to.line) else { return nil }
        var n = 0
        for i in from.line...to.line {
            let ns = lines[i] as NSString
            var lo = 0
            if i == from.line { lo = from.col }
            else { while lo < ns.length, ns.character(at: lo) == 32 { lo += 1 } }
            let hi = i == to.line ? to.col : ns.length
            if hi > lo { n += ns.substring(with: NSRange(location: lo, length: hi - lo)).count }
            if i < to.line { n += 1 }
        }
        return n > 0 ? (min(n, 2000), cursorLine == from.line) : nil
    }

    /// Phần vùng chọn có thể xoá: một dòng và đoạn cột [lo, hi) (UTF-16) trên dòng đó.
    /// Bỏ các ký tự xuống dòng thừa ở hai đầu; còn vắt qua nhiều dòng thì chỉ lấy phần trên dòng của con trỏ.
    nonisolated static func cutSelection(lines: [String], range: NSRange, cursorLine: Int) -> (line: Int, lo: Int, hi: Int)? {
        guard !lines.isEmpty, range.length > 0 else { return nil }
        let lens = lines.map { ($0 as NSString).length }
        var starts: [Int] = [], acc = 0
        for l in lens { starts.append(acc); acc += l + 1 }
        func locate(_ index: Int) -> (line: Int, col: Int) {
            var line = 0
            while line < lines.count - 1, starts[line] + lens[line] < index { line += 1 }
            return (line, min(lens[line], max(0, index - starts[line])))
        }
        var from = locate(range.location), to = locate(NSMaxRange(range))
        // Bắt đầu ở cuối một dòng (chỉ chọn mỗi dấu xuống dòng của nó): sang đầu dòng sau.
        while from.line < to.line, from.col >= lens[from.line] { from = (from.line + 1, 0) }
        // Kết thúc ở đầu một dòng (chọn cả dấu xuống dòng phía trước): lùi về cuối dòng trước.
        while to.line > from.line, to.col == 0 { to = (to.line - 1, lens[to.line - 1]) }
        if from.line != to.line {
            guard (from.line...to.line).contains(cursorLine) else { return nil }
            let lo = cursorLine == from.line ? from.col : 0
            let hi = cursorLine == to.line ? to.col : lens[cursorLine]
            return hi > lo ? (cursorLine, lo, hi) : nil
        }
        return to.col > from.col ? (from.line, from.col, to.col) : nil
    }

    /// Các dòng `top...bottom` nằm trong ô nhập có viền ─ ở trên và dưới (Claude / Kiro). Ngoài ô có viền (vd. shell) là false:
    /// ↑/↓ ở đó mở lịch sử lệnh, nên bấm chuột vào dòng khác không được gửi ↑/↓.
    nonisolated static func inBorderedBox(_ lines: [String], _ top: Int, _ bottom: Int) -> Bool {
        guard top >= 0, bottom < lines.count else { return false }
        let blank: (String) -> Bool = { $0.trimmingCharacters(in: .whitespaces).isEmpty }
        guard let a = lines[..<top].last(where: { !blank($0) }), let b = lines[(bottom + 1)...].first(where: { !blank($0) }) else { return false }
        return Core.isBorder(a) && Core.isBorder(b)
    }

    /// Số dòng từ dòng con trỏ tới dòng đầu (`down` = false) / cuối của ô nhập có viền ─ (Claude / Kiro).
    /// nil nếu không nằm trong ô có viền (vd. shell): khi đó chỉ về đầu / cuối dòng, để ↑/↓ không mở lịch sử lệnh.
    nonisolated static func rowsToEdge(lines: [String], cursorLine: Int, down: Bool) -> Int? {
        guard cursorLine >= 0, cursorLine < lines.count, !Core.isBorder(lines[cursorLine]) else { return nil }
        var l = cursorLine
        while true {
            let n = down ? l + 1 : l - 1
            guard n >= 0, n < lines.count, abs(n - cursorLine) <= 12 else { return nil }
            if Core.isBorder(lines[n]) { return abs(l - cursorLine) }
            l = n
        }
    }

    /// Gửi ←/→ theo số ký tự (không phải UTF-16) giữa hai cột trên cùng một dòng.
    private func moveColumn(in line: String, from a: Int, to b: Int) {
        let ns = line as NSString
        func chars(_ u: Int) -> Int {
            let u = min(max(0, u), ns.length)
            return (ns.substring(to: u) as String).count
        }
        // Bấm quá cuối dòng: coi như cuối dòng (CLI tự dừng ở cuối phần chữ).
        let from = a > ns.length ? line.count + (a - ns.length) : chars(a)
        let to = b > ns.length ? line.count + (b - ns.length) : chars(b)
        let d = min(300, abs(to - from))
        guard d > 0 else { return }
        let k: [UInt8] = to > from ? [27, 91, 67] : [27, 91, 68]
        for _ in 0..<d { session?.sendKey(k) }      // từng phím một: lõi Rust đổi sang ESC O x khi CLI bật DECCKM
    }

    /// Vị trí con trỏ đang soạn: con trỏ thật nếu đang hiện; Claude Code ẩn con trỏ thật và tự vẽ một ô đảo màu,
    /// nên khi con trỏ bị ẩn thì lấy ô đảo màu 1 ký tự cuối cùng trên màn hình.
    private func cursorPosition(_ lines: [String]) -> (line: Int, col: Int)? {
        if let c = termCursor, c.visible { return (c.line, c.col) }
        var line = 0, col = 0
        var found: (Int, Int)?
        for r in styledRuns {
            let parts = r.text.components(separatedBy: "\n")
            for (i, p) in parts.enumerated() {
                if i > 0 { line += 1; col = 0 }
                if r.inverse, p.count == 1, parts.count == 1 { found = (line, col) }
                col += (p as NSString).length
            }
        }
        if let found { return found }
        return termCursor.map { ($0.line, $0.col) }
    }

    private static func isBorder(_ l: String) -> Bool { Core.isBorder(l) }

    private func sendToCLI(_ text: String) {
        guard let session else {
            say(tr("Chưa có phiên nào. Hãy nói: mở Kiro, hoặc mở Claude.", "No session yet. Say: open Kiro, or open Claude."))
            return
        }
        messages.append(Message(role: .user, text: text))
        NSSound(named: "Pop")?.play()
        if phase != .off { phase = .working }
        armWorkingTimeout()
        session.send(text)
        armReply(text)
    }

    /// Trạng thái hiện tại cho bộ phân loại lệnh.
    private func routeContext(spoken: Bool = true) -> RouteContext {
        if typingMode, Date().timeIntervalSince(typingAt) > 300 { typingMode = false }
        return RouteContext(spoken: spoken,
                     typing: spoken && typingMode,
                     hasSession: session != nil,
                     agentAsking: session != nil && cliQuestion != nil,
                     confirmPending: pendingConfirm != nil,
                     dirChoices: dirChoices.count,
                     agents: agents.map { RouteAgent(id: $0.id, title: $0.title, voice: $0.voice) },
                     personal: personalPhrases.filter { $0.key != "wake" })
    }

    /// Một câu lệnh vừa nghe xong. Phân loại ở lõi dùng chung (core/src/brain/router.rs), ở đây chỉ thực thi.
    private func handleCommand(_ raw: String) {
        partial = ""
        if phase == .capturing { phase = .listening }
        defer {
            let p = pendingSpeech; pendingSpeech = []
            if !p.isEmpty, !muted { say(p.joined(separator: "\n")) }
        }
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { NSSound(named: "Funk")?.play(); return }

        let route = Core.route(text, routeContext())
        if case .confirm(let ok) = route { resolveConfirm(ok); return }
        // Đang chờ "có / không" mà nói câu khác: bỏ câu hỏi đó, chạy câu mới như bình thường.
        if pendingConfirm != nil {
            pendingConfirm = nil
            messages.append(Message(role: .system, text: tr("Đã bỏ qua câu hỏi xác nhận.", "Confirmation dismissed.")))
        }
        let choices = dirChoices
        dirChoices = []

        switch route {
        case .none, .confirm: break
        case .chooseDir(let i): requestSwitchDir(choices[i - 1])
        case .cancelDir: acknowledge(tr("Vâng, giữ nguyên thư mục.", "Okay, staying in this folder."))
        case .personal(let id): execute(id)
        case .keys(let ids): sendKeys(ids)
        case .moveDir(let name): typingMode = false; findFolders(name)
        case .command(let id): execute(id)
        case .answer(let yes): answerQuestion(yes)
        case .open(let id): typingMode = false; execute("open:" + id)
        case .enterMisheard:
            flash(tr("Nói “gõ enter”", "Say “press enter”"), wide: true)
            NSSound(named: "Funk")?.play()
        case .send(let t):
            if !typingMode { flash(tr("⌨︎ Chế độ gõ: câu sau không cần “gõ”", "⌨︎ Typing mode: no need to say “type” next"), wide: true) }
            typingMode = true
            typingAt = Date()
            sendCommand(t)
        case .unknown(let t):
            // Câu nói không có "gõ / type": không gửi cho trợ lý, nhắc cách nói.
            NSSound(named: "Funk")?.play()
            flash(tr("Nói “gõ …” để gửi cho \(agent.title)", "Say “type …” to send to \(agent.title)"), wide: true)
            messages.append(Message(role: .system, text: tr("Chưa gửi: “\(t)”. Muốn gửi cho \(agent.title), hãy nói: gõ \(t)",
                                                            "Not sent: “\(t)”. To send it to \(agent.title), say: type \(t)")))
            acknowledge(tr("Muốn gửi cho \(agent.title), hãy nói gõ, rồi nội dung.", "To send it to \(agent.title), say type, then your message."))
        }
    }

    /// Chạy lệnh theo id (lệnh Jarvis, phím, mở trợ lý), kèm hỏi xác nhận với lệnh làm mất phiên.
    @discardableResult
    private func execute(_ id: String) -> Bool {
        if Core.keyBytes(id) != nil {
            if id == "yes" || id == "no", session != nil, cliQuestion != nil { answerQuestion(id == "yes"); return true }
            sendKeys([id]); return true
        }
        if id.hasPrefix("open:") { return requestOpen(String(id.dropFirst(5))) }
        switch id {
        case "stop":
            perform("stop")
            perform("interrupt")        // trợ lý đang chạy thì gửi Esc để nó dừng
            return true
        case "close": typingMode = false; requestClose(); return true
        case "ping":
            if muted { listener.forceCapture(); return true }
            listenAfterSpeech = true
            speaker.stop()
            say(tr("Xếp cần gì, tôi sẵn sàng.", "I'm listening, sir. Do you need my help?"))
            return true
        case "typing-off":
            typingMode = false
            acknowledge(tr("Đã tắt chế độ gõ. Muốn gửi cho \(agent.title), hãy nói gõ, rồi nội dung.", "Typing mode off. To send to \(agent.title), say type, then your message."))
            return true
        default: return perform(id)
        }
    }

    // MARK: Hỏi xác nhận
    /// Hỏi "có / không" trước khi làm việc khó quay lại (đóng phiên, mở lại trợ lý, Ctrl+C / Ctrl+D…).
    /// Mic đang tắt thì hỏi bằng hộp thoại.
    private func askConfirm(_ question: String, _ action: @escaping () -> Void) {
        if phase == .off {
            let alert = NSAlert()
            alert.messageText = question
            alert.addButton(withTitle: tr("Đồng ý", "OK"))
            alert.addButton(withTitle: tr("Huỷ", "Cancel"))
            if alert.runModal() == .alertFirstButtonReturn { action() }
            return
        }
        pendingConfirm = action
        messages.append(Message(role: .system, text: question))
        flash(tr("Có / Không?", "Yes / No?"), wide: true)
        if muted {
            listener.forceCapture()     // không đọc được câu hỏi: nghe câu trả lời ngay
        } else {
            awaitChoice = true          // đọc xong câu hỏi thì nghe câu trả lời, không cần "Jarvis"
            speaker.stop()
            say(question + tr(" Nói có hoặc không.", " Say yes or no."))
        }
    }

    private func resolveConfirm(_ ok: Bool) {
        let action = pendingConfirm
        pendingConfirm = nil
        if ok { action?() } else { acknowledge(tr("Vâng, tôi huỷ.", "Okay, cancelled.")) }
    }

    /// Mở trợ lý. Đang chạy đúng trợ lý đó: chỉ đọc tình hình. Đang chạy trợ lý khác: hỏi trước khi đóng nó.
    private func requestOpen(_ id: String) -> Bool {
        guard let a = agents.first(where: { $0.id == id }) else { return false }
        if sessionRunning, agent.id == a.id { readStatus(); return true }
        if sessionRunning {
            let cur = agent.title
            askConfirm(tr("Đang chạy \(cur). Đóng \(cur) và mở \(a.title)?", "\(cur) is running. Close it and open \(a.title)?")) { [weak self] in
                self?.launch(a)
            }
            return true
        }
        launch(a)
        return true
    }

    private func requestClose() {
        guard session != nil else { acknowledge(tr("Chưa có phiên nào.", "No session is running.")); return }
        askConfirm(tr("Đóng phiên \(agent.title)?", "Close the \(agent.title) session?")) { [weak self] in
            guard let self else { return }
            self.closeSession()
            self.acknowledge(self.tr("Vâng, đã đóng phiên.", "Okay, session closed."))
        }
    }

    /// Gửi phím. Ctrl+D, hoặc Ctrl+C lần hai liền nhau, có thể thoát hẳn trợ lý: hỏi trước.
    private func sendKeys(_ ids: [String]) {
        guard session != nil else {
            say(tr("Chưa có phiên nào. Hãy nói: mở Kiro, hoặc mở Claude.", "No session yet. Say: open Kiro, or open Claude."))
            return
        }
        let ctrlC = ids.filter { $0 == "ctrl-c" }.count
        let risky = ids.contains("ctrl-d") || ctrlC >= 2 || (ctrlC == 1 && Date().timeIntervalSince(lastCtrlC) < 5)
        let run: () -> Void = { [weak self] in ids.forEach { self?.perform($0) } }
        if risky {
            askConfirm(tr("Lệnh này có thể thoát \(agent.title). Bạn chắc chứ?", "This may quit \(agent.title). Are you sure?"), run)
        } else {
            run()
        }
    }

    /// Trả lời hộp hỏi của trợ lý: [y/n] thì gõ y / n rồi Enter; menu thì chọn đúng mục "Yes…" / "No…" theo số.
    private func answerQuestion(_ yes: Bool) {
        guard let session, let q = cliQuestion else { sendKeys([yes ? "yes" : "no"]); return }
        switch Core.answer(q, yes: yes) {
        case .text(let t):
            session.send(t)
            flash(t + " ⏎", wide: true)
            typed = 0
            armReply("")
        case .key(let id):
            perform(id)
        }
    }

    /// Câu chuyển cho trợ lý. Chưa có phiên: mở trợ lý rồi gửi. Trợ lý đang hỏi xác nhận: hỏi trước
    /// (nếu cứ gõ câu + Enter vào menu thì Enter sẽ chọn mục đang sáng, thường là "Yes").
    private func sendCommand(_ text: String, spoken: Bool = true) {
        guard session != nil else { launchAndSend(text); return }
        if cliQuestion != nil {
            askConfirm(tr("\(agent.title) đang chờ bạn trả lời một câu hỏi. Huỷ câu hỏi đó và gửi lệnh mới?",
                          "\(agent.title) is waiting for an answer. Dismiss its question and send your new command?")) { [weak self] in
                guard let self, self.session != nil else { return }
                self.key([27]); self.typed = 0
                Task { @MainActor [weak self] in
                    try? await Task.sleep(for: .milliseconds(500))
                    guard let self else { return }
                    self.sendToCLI(text)
                    if spoken { self.acknowledge(self.tr("Đã gửi cho \(self.agent.title).", "Sent to \(self.agent.title).")) }
                }
            }
            return
        }
        sendToCLI(text)
        if spoken { acknowledge(tr("Đã gửi cho \(agent.title).", "Sent to \(agent.title).")) }
    }

    /// Mở trợ lý đang chọn, chờ nó sẵn sàng (màn hình đứng yên, không bận, không hỏi gì) rồi gửi câu lệnh.
    private func launchAndSend(_ text: String) {
        let a = agent
        launch(a, announce: tr("Chưa có phiên. Tôi mở \(a.title) rồi gửi lệnh của bạn.",
                               "No session yet. Opening \(a.title), then I'll send your command."))
        guard session != nil else { return }
        let gen = sessionGen
        let start = Date()
        queuedSend = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(500))
                guard !Task.isCancelled, let self, self.sessionGen == gen, self.session != nil else { return }
                let waited = Date().timeIntervalSince(start)
                if waited > 4, Date().timeIntervalSince(self.lastScreenAt) > 1.5, !self.screenText.isEmpty,
                   !self.cliBusy, self.cliQuestion == nil {
                    self.sendToCLI(text)
                    return
                }
                if waited > 90 {
                    self.manualInput = text
                    self.acknowledge(self.tr("\(a.title) chưa sẵn sàng. Lệnh của bạn đang nằm trong ô nhập.",
                                             "\(a.title) isn't ready. Your command is waiting in the input box."))
                    return
                }
            }
        }
    }

    /// Lệnh nói khi đang đọc ("Jarvis, …"): giọng đọc đang tạm dừng chờ lệnh này.
    private func handleBargeIn(_ raw: String) {
        bargePaused = false
        partial = ""
        func keepReading() { phase = .speaking; listener.bargeIn = true }

        // Giọng đọc đã bị dừng bằng cách khác trong lúc nghe lệnh (⌘, tắt tiếng…): chạy như lệnh thường.
        guard speaker.isSpeaking else {
            listener.bargeIn = false
            handleCommand(raw)
            return
        }

        // Cả câu phải là lệnh ("tạm dừng", "đọc tiếp"…); câu khác coi là lệnh mới. Xem `router::barge` trong core.
        switch Core.barge(raw) {
        case "resume": keepReading(); speaker.resume(); return       // im lặng sau "Jarvis" = đọc tiếp
        case "pause": keepReading(); return                          // giữ tạm dừng; nói "Jarvis, tiếp" để đọc tiếp
        case "skip": keepReading(); speaker.skip(); return
        case "mute": stopBargeIn(); perform("mute"); return
        case "louder", "quieter":
            setVolume(up: Core.barge(raw) == "louder")
            keepReading(); speaker.resume(); return
        case "stop": stopBargeIn(); return
        default: break
        }
        // Lệnh khác: dừng đọc hẳn rồi chạy như lệnh bình thường (vd "Jarvis, xuống", "Jarvis, <câu hỏi mới>").
        stopBargeIn()
        handleCommand(raw)
    }

    private func stopBargeIn() {
        phase = .listening          // trước speaker.stop(): speechFinished bỏ qua vì không còn .speaking
        listener.bargeIn = false
        level = 0
        pendingSpeech = []
        speaker.stop()
        if resumeWorking { resumeWorking = false; phase = .working; armWorkingTimeout() }
    }

    /// Tăng / giảm 20% âm lượng giọng đọc (bật lại tiếng nếu đang tắt).
    private func setVolume(up: Bool) {
        muted = false
        volume = min(1, max(0.1, volume + (up ? 0.2 : -0.2)))
    }

    private func acknowledge(_ text: String?) {
        guard !muted, phase != .off else { return }
        let vi = ["Vâng, tôi làm ngay.", "Đã rõ, đang xử lý.", "Vâng, xin chờ một chút.", "Được ạ, tôi gửi ngay."]
        let en = ["Right away.", "Understood, working on it.", "Certainly, one moment.", "On it."]
        let line = text ?? {
            ackIndex += 1
            let list = lang == .vi ? vi : en
            return list[ackIndex % list.count]
        }()
        resumeWorking = phase == .working
        say(line)
    }

    /// Câu nghe được mà không có "Jarvis" nhưng vẫn chạy ngay. Xem `router::is_direct` trong core.
    private func directCommand(_ text: String) -> String? {
        let tokens = text.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        let norm = tokens.map { fold($0) }
        // Đang đọc mà nghe "OK rồi" / "Được rồi" (không cần "Jarvis") thì dừng đọc.
        // Bỏ qua nếu chính dòng đang đọc có câu đó (tiếng vọng của loa).
        if speaker.isSpeaking, norm.count >= 2 {
            let tail = norm.suffix(2).joined(separator: " ")
            let echo = " \(fold(speaker.currentText ?? "")) ".contains(" \(tail) ")
            if ["ok roi", "okay roi", "oke roi", "duoc roi"].contains(tail), !echo { return tokens.suffix(2).joined(separator: " ") }
        }
        // Đang đọc thì không nhận lệnh không cần "Jarvis": có thể là tiếng vọng của chính giọng đọc.
        if speaker.isSpeaking { return nil }
        return Core.direct(text, routeContext())
    }

    /// Thực thi một lệnh theo id. Trả về false nếu lệnh không áp dụng được lúc này (vd phím khi chưa có phiên).
    @discardableResult
    private func perform(_ id: String) -> Bool {
        if let k = Core.keyBytes(id) {
            guard session != nil else { return false }
            key(k)
            if ["esc", "enter", "ctrl-c"].contains(id) { typed = 0 }
            if id == "ctrl-c" { lastCtrlC = Date() }
            // Chọn / xác nhận trên menu của CLI: cũng đọc phản hồi. Esc / Ctrl+C: thôi chờ.
            if id == "enter" || id.hasPrefix("digit:") || id == "yes" || id == "no" { armReply("") }
            if id == "esc" || id == "ctrl-c" { cancelReply() }
            return true
        }
        if id.hasPrefix("open:") {
            guard let a = agents.first(where: { "open:" + $0.id == id }) else { return false }
            // Trợ lý này đang chạy: không tắt rồi mở lại, chỉ đọc tình hình. Muốn mở lại thì "đóng phiên" trước.
            if sessionRunning, agent.id == a.id { readStatus(); return true }
            launch(a)
            return true
        }
        switch id {
        case "stop", "silence": cancelReply(); speaker.stop()
        case "interrupt":
            guard session != nil, cliBusy else { return false }
            key([27]); typed = 0; cancelReply()
            acknowledge(tr("Đã dừng \(agent.title).", "Stopped \(agent.title)."))
        case "do-it": followSuggestion()
        case "front": bringToFront(); acknowledge(tr("Tôi đây, xếp cần gì?", "I'm here, sir."))
        case "fullscreen":
            setFullScreen(true); acknowledge(tr("Vâng, đã phóng to toàn màn hình.", "Going full screen."))
        case "unfullscreen":
            setFullScreen(false); acknowledge(tr("Vâng, đã thu nhỏ lại.", "Exiting full screen."))
        case "clear-line":
            guard session != nil else { return false }
            if typed > 0 {
                key(Array(repeating: 127, count: typed))   // ⌫ đúng số ký tự đã gõ
            } else {
                session?.sendKey([21])                     // ⌃U: xoá cả dòng khi không rõ đã gõ bao nhiêu
            }
            typed = 0
        case "hide":
            acknowledge(tr("Vâng, tôi ẩn đi đây. Gọi Jarvis nổi lên khi cần.", "Hiding now. Say Jarvis, on top when you need me."))
            hideWindow()
        case "repeat": repeatLast()
        case "status": readStatus()
        case "faster", "slower":
            rate = min(0.65, max(0.35, rate + (id == "faster" ? 0.05 : -0.05)))
            speaker.stop()
            say(rate >= 0.65 ? tr("Đây là tốc độ nhanh nhất.", "This is the fastest.")
                : rate <= 0.35 ? tr("Đây là tốc độ chậm nhất.", "This is the slowest.")
                : id == "faster" ? tr("Vâng, tôi đọc nhanh hơn.", "Okay, reading faster.") : tr("Vâng, tôi đọc chậm lại.", "Okay, reading slower."))
        case "auto-approve-on", "auto-approve-off":
            autoApprove = id == "auto-approve-on"
            acknowledge(autoApprove ? tr("Đã bật tự duyệt: Kiro hỏi quyền tôi sẽ tạo luật tin cả công cụ.", "Auto approve is on: I'll create a rule trusting the whole tool.")
                                    : tr("Đã tắt tự duyệt.", "Auto approve is off."))
        case "mute":
            muted = true            // giữ mức âm lượng cũ để bật lại
            NSSound(named: "Pop")?.play()
        case "unmute":
            muted = false
            if volume < 0.1 { volume = 0.6 }
            speaker.stop()
            say(tr("Đã bật tiếng.", "Sound is back on."))
        case "louder", "quieter":
            setVolume(up: id == "louder")
            speaker.stop()
            say(volume >= 1 ? tr("Đây là mức to nhất.", "This is the loudest.")
                : volume <= 0.1 ? tr("Đây là mức nhỏ nhất.", "This is the quietest.")
                : id == "louder" ? tr("Vâng, tôi nói to hơn.", "Okay, louder.") : tr("Vâng, tôi nói nhỏ lại.", "Okay, quieter."))
        case "read-all":
            speaker.stop()
            if !lastReplyAll.isEmpty { say(lastReplyAll.joined(separator: "\n")) }
            else if sessionRunning { let t = screenTail(20); say(t.isEmpty ? tr("Màn hình chưa có gì.", "Nothing on screen yet.") : t) }
            else { say(tr("Chưa có câu trả lời nào.", "There's no answer yet.")) }
        case "lang:vi":
            if Lang.vi.offlineReady { offlineLangs.insert(.vi); lang = .vi; say("Đã chuyển sang tiếng Việt.") }
            else { openSetup(); say("Vietnamese is not installed yet. Please install it in the setup window.") }
        case "lang:en": lang = .en; say("Switched to English.")
        case "close":
            let had = session != nil
            closeSession()
            if had { acknowledge(tr("Vâng, đã đóng phiên.", "Okay, session closed.")) }
        default: return false
        }
        return true
    }

    // MARK: Làm theo gợi ý
    /// Gợi ý trợ lý đang hiện trong ô nhập (chữ mờ sau con trỏ, nhấn Tab để nhận). nil nếu không có.
    private func suggestionText() -> String? {
        guard !styledRuns.isEmpty else { return nil }
        let lines = styledRuns.map(\.text).joined().components(separatedBy: "\n")
        guard let cur = cursorPosition(lines), cur.line < lines.count else { return nil }
        let ns = lines[cur.line] as NSString
        guard cur.col < ns.length else { return nil }
        let border = CharacterSet(charactersIn: "│┃╮╯┐┘").union(.whitespaces)
        let s = ns.substring(from: cur.col).trimmingCharacters(in: border)
        return s.contains(where: { $0.isLetter || $0.isNumber }) ? s : nil
    }

    /// "Làm đi": Tab nhận gợi ý, rồi Enter để chạy; đọc lại gợi ý vừa làm theo.
    private func followSuggestion() {
        guard session != nil else { return }
        guard let s = suggestionText() else {
            acknowledge(tr("\(agent.title) chưa có gợi ý nào.", "\(agent.title) has no suggestion right now."))
            return
        }
        key([9])
        flash("⇥", wide: false)
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(150))
            guard let self, self.session != nil else { return }
            self.key([13])
            self.typed = 0
            self.armReply("")
        }
        let shown = s.count > 200 ? String(s.prefix(200)) + "…" : s
        let line = tr("Đã làm theo gợi ý của \(agent.title): \(shown)", "Followed \(agent.title)'s suggestion: \(shown)")
        messages.append(Message(role: .system, text: line))
        acknowledge(line)
    }

    // MARK: Cá nhân hoá lệnh
    /// Danh sách lệnh có thể dạy cách gọi riêng.
    var trainableCommands: [VoiceCommand] {
        agents.map { VoiceCommand(id: "open:" + $0.id, vi: "mở \($0.title)", en: "open \($0.title)",
                                  what: "Mở terminal và chạy \($0.command)", whatEn: "Open terminal and run \($0.command)") }
            + Core.catalog.map { VoiceCommand(id: $0.id, vi: $0.vi, en: $0.en, what: $0.what_vi, whatEn: $0.what_en) }
    }

    // MARK: Chuyển thư mục bằng giọng nói
    /// Tìm thư mục có tên giống `name` trong thư mục nhà, đọc tối đa 5 kết quả rồi hỏi chọn cái nào.
    private func findFolders(_ name: String) {
        dirChoices = []
        Task.detached(priority: .userInitiated) {
            let found = Self.searchFolders(name)
            await MainActor.run { [weak self] in self?.presentFolders(found, name: name) }
        }
    }

    private func presentFolders(_ found: [String], name: String) {
        let home = NSHomeDirectory()
        func where_(_ p: String) -> String {
            let parent = URL(fileURLWithPath: p).deletingLastPathComponent()
            return parent.path == home ? tr("thư mục nhà", "home") : parent.lastPathComponent
        }
        func title(_ p: String) -> String { URL(fileURLWithPath: p).lastPathComponent }
        switch found.count {
        case 0:
            acknowledge(tr("Tôi không tìm thấy thư mục nào tên \(name).", "I couldn't find a folder named \(name)."))
        case 1:
            requestSwitchDir(found[0])
        default:
            dirChoices = found
            messages.append(Message(role: .system, text: found.enumerated().map { "\($0.offset + 1). \($0.element)" }.joined(separator: "\n")))
            let list = found.enumerated().map { tr("Số \($0.offset + 1): \(title($0.element)), trong \(where_($0.element)).",
                                                     "Number \($0.offset + 1): \(title($0.element)), in \(where_($0.element)).") }
            awaitChoice = true
            acknowledge(tr("Tôi tìm thấy \(found.count) thư mục.\n", "I found \(found.count) folders.\n")
                        + list.joined(separator: "\n")
                        + tr("\nBạn chọn cái thứ mấy?", "\nWhich one?"))
        }
    }

    /// Đổi thư mục; đang có phiên thì hỏi trước, vì trợ lý sẽ được mở lại (mất cuộc hội thoại đang dở).
    private func requestSwitchDir(_ path: String) {
        guard sessionRunning else { switchDir(path); return }
        let name = URL(fileURLWithPath: path).lastPathComponent
        askConfirm(tr("Chuyển sang thư mục \(name)? \(agent.title) sẽ được mở lại ở đó, phiên hiện tại sẽ đóng.",
                      "Switch to \(name)? \(agent.title) will reopen there and the current session will close.")) { [weak self] in
            self?.switchDir(path)
        }
    }

    /// Đổi thư mục làm việc của app; đang có phiên thì mở lại trợ lý đó ở thư mục mới.
    private func switchDir(_ path: String) {
        dirChoices = []
        workingDir = path
        let name = URL(fileURLWithPath: path).lastPathComponent
        if sessionRunning {
            let a = agent
            launch(a, announce: tr("Đã chuyển sang thư mục \(name) và mở lại \(a.title) ở đó.",
                                   "Switched to \(name) and reopened \(a.title) there."))
        } else {
            acknowledge(tr("Đã chuyển sang thư mục \(name).", "Switched to folder \(name)."))
        }
    }

    /// Spotlight (mdfind) tìm thư mục theo từ dài nhất trong tên, rồi xếp hạng theo độ khớp với cả tên.
    /// Không có kết quả thì duyệt thư mục nhà (sâu tối đa 4 cấp) và so gần đúng.
    nonisolated static func searchFolders(_ name: String) -> [String] {
        let home = NSHomeDirectory()
        let q = name.replacingOccurrences(of: " ", with: "")
        let qWords = name.split(separator: " ").map(String.init)
        let skip = ["/Library/", "/node_modules/", "/.build/", "/Pods/", "/DerivedData/", "/.Trash/", ".app/", "/build/", "/target/", "/.git/"]
        func squash(_ s: String) -> String { fold(s).replacingOccurrences(of: " ", with: "") }
        func ok(_ p: String) -> Bool {
            let path = p + "/"
            return !skip.contains { path.contains($0) } && !p.dropFirst(home.count).contains("/.") && !p.hasSuffix(".app")
        }
        func score(_ p: String) -> Int? {
            let key = squash(URL(fileURLWithPath: p).lastPathComponent)
            let spaced = fold(URL(fileURLWithPath: p).lastPathComponent)
            if key == q { return 0 }
            if key.hasPrefix(q) { return 1 }
            if key.contains(q) { return 2 }
            if qWords.allSatisfy({ spaced.contains($0) || key.contains($0) }) { return 3 }
            if soundsLike(key, q) { return 4 }
            return nil
        }
        func rank(_ paths: [String]) -> [String] {
            paths.filter(ok).compactMap { p in score(p).map { (p, $0) } }
                .sorted { a, b in
                    if a.1 != b.1 { return a.1 < b.1 }
                    let da = a.0.split(separator: "/").count, db = b.0.split(separator: "/").count
                    return da != db ? da < db : a.0 < b.0
                }
                .prefix(5).map(\.0)
        }

        var paths: [String] = []
        if let word = qWords.max(by: { $0.count < $1.count }), word.count >= 2 {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: "/usr/bin/mdfind")
            let safe = word.replacingOccurrences(of: "'", with: "").replacingOccurrences(of: "*", with: "")
            p.arguments = ["-onlyin", home, "kMDItemContentType == 'public.folder' && kMDItemFSName == '*\(safe)*'cd"]
            let out = Pipe()
            p.standardOutput = out
            p.standardError = FileHandle.nullDevice
            if (try? p.run()) != nil {
                let data = out.fileHandleForReading.readDataToEndOfFile()
                p.waitUntilExit()
                paths = String(decoding: data, as: UTF8.self).split(separator: "\n").map(String.init)
            }
        }
        let ranked = rank(paths)
        if !ranked.isEmpty { return ranked }

        // Dự phòng: tên nghe lệch nên Spotlight không khớp.
        var all: [String] = []
        let fm = FileManager.default
        let base = URL(fileURLWithPath: home)
        if let en = fm.enumerator(at: base, includingPropertiesForKeys: [.isDirectoryKey],
                                  options: [.skipsHiddenFiles, .skipsPackageDescendants]) {
            for case let u as URL in en {
                if en.level > 4 || ["Library", "node_modules", "Pods", "DerivedData", "build", "target"].contains(u.lastPathComponent) {
                    en.skipDescendants()
                    if en.level > 4 { continue }
                }
                if (try? u.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true { all.append(u.path) }
                if all.count > 50_000 { break }
            }
        }
        return rank(all)
    }

    /// "Jarvis, lại đây / on top / nổi lên": đưa cửa sổ chính sang màn hình (desktop / Space) người dùng đang đứng
    /// và nổi lên trên mọi cửa sổ, kể cả khi đang thu nhỏ hoặc ẩn app. Không nhảy sang desktop đang chứa cửa sổ.
    func bringToFront() {
        NSApp.unhide(nil)
        guard let win = NSApp.windows.first(where: { $0.canBecomeMain && ($0.isVisible || $0.isMiniaturized) }) else {
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        if win.isMiniaturized { win.deminiaturize(nil) }
        // Cửa sổ toàn màn hình có Space riêng, không mang đi được: chuyển sang Space đó như bấm icon trên Dock.
        if win.styleMask.contains(.fullScreen) {
            win.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
            let cfg = NSWorkspace.OpenConfiguration()
            cfg.activates = true
            NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: cfg)
            focusTick += 1
            return
        }
        // Tạm cho cửa sổ "có mặt ở mọi desktop" rồi đưa lên trước: nó hiện ngay trên desktop hiện tại.
        // Bỏ cờ đó đi thì cửa sổ ở lại desktop này (không kéo người dùng sang desktop cũ).
        let saved = win.collectionBehavior
        var moving = saved
        moving.remove(.moveToActiveSpace)
        moving.insert(.canJoinAllSpaces)
        win.collectionBehavior = moving
        win.orderFrontRegardless()      // macOS 14+ có thể từ chối activate khi app khác đang dùng: vẫn nổi lên trên cùng
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak win] in
            guard let win else { return }
            win.collectionBehavior = saved
            win.orderFrontRegardless()
        }
        focusTick += 1
    }

    /// "Jarvis, phóng to": đưa cửa sổ lên trước rồi bật/tắt chế độ toàn màn hình của macOS.
    func setFullScreen(_ on: Bool) {
        if on { bringToFront() }
        guard let win = NSApp.windows.first(where: { $0.canBecomeMain && ($0.isVisible || $0.isMiniaturized) }) else { return }
        win.collectionBehavior.insert(.fullScreenPrimary)
        let isFull = win.styleMask.contains(.fullScreen)
        guard isFull != on else { return }
        // Chờ cửa sổ hiện ra / hết thu nhỏ rồi mới chuyển, nếu không macOS có thể bỏ qua.
        DispatchQueue.main.asyncAfter(deadline: .now() + (on ? 0.35 : 0)) {
            if win.styleMask.contains(.fullScreen) != on { win.toggleFullScreen(nil) }
        }
    }

    /// "Jarvis, ẩn đi / trốn đi": thu nhỏ cửa sổ xuống Dock (vẫn nghe "Jarvis" để gọi lại bằng "nổi lên").
    func hideWindow() {
        guard let win = NSApp.windows.first(where: { $0.canBecomeMain && $0.isVisible && !$0.isMiniaturized }) else { return }
        // Đang toàn màn hình thì macOS không cho thu nhỏ: thoát toàn màn hình xong mới thu nhỏ.
        if win.styleMask.contains(.fullScreen) {
            win.toggleFullScreen(nil)
            miniaturizeWhenWindowed(win, tries: 20)
        } else {
            win.miniaturize(nil)
        }
    }

    /// Chờ hiệu ứng thoát toàn màn hình chạy xong (tối đa ~3 giây) rồi thu nhỏ.
    private func miniaturizeWhenWindowed(_ win: NSWindow, tries: Int) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self, weak win] in
            guard let win else { return }
            if !win.styleMask.contains(.fullScreen) || tries <= 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { win.miniaturize(nil) }
            } else {
                self?.miniaturizeWhenWindowed(win, tries: tries - 1)
            }
        }
    }

    /// Bắt đầu dạy cách gọi riêng cho một lệnh: nghe ngay (không cần “Jarvis”), câu nghe được sẽ được lưu.
    func startTraining(_ id: String) {
        if trainingCommand == id { listener.finishNow(); return }
        trainingCommand = id
        lastTrained = nil
        switch phase {
        case .off:
            startListening()
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in
                guard let self, self.trainingCommand == id, self.phase == .listening else { return }
                self.listener.forceCapture()
            }
        case .capturing:
            listener.forceCapture()
        default:
            speaker.stop()      // đang đọc: dừng, mic tự bật lại
            listener.forceCapture()
        }
    }

    func cancelTraining() {
        guard trainingCommand != nil else { return }
        // finishNow() gọi onCommand ngay (đồng bộ) nếu đang ghi: đánh dấu để câu đó bị bỏ,
        // không bị lưu và cũng không bị chạy như một lệnh thường.
        discardTraining = true
        listener.finishNow()
        discardTraining = false
        trainingCommand = nil
        partial = ""
        if phase == .capturing { phase = .listening }
    }

    private func finishTraining(_ raw: String) {
        guard let id = trainingCommand else { return }
        trainingCommand = nil
        partial = ""
        if phase == .capturing { phase = .listening }
        let pending = pendingSpeech; pendingSpeech = []
        defer { if !pending.isEmpty, !muted { say(pending.joined(separator: "\n")) } }
        guard !discardTraining else { return }
        var text = raw.trimmingCharacters(in: CharacterSet(charactersIn: " ,.!?:;-").union(.whitespacesAndNewlines))
        // Lệnh luôn được nói sau "Jarvis", nên nếu người dùng lỡ nói cả "Jarvis" khi dạy thì bỏ phần đó đi.
        let w = WakeWord.split(text)
        if w.found, !w.command.isEmpty { text = w.command }
        guard !fold(text).isEmpty else { NSSound(named: "Funk")?.play(); return }
        // Câu bắt đầu bằng "gõ / nhập / type" luôn được hiểu là lệnh gõ chữ, không dùng làm cách gọi riêng được.
        if Core.sendText(text) != nil {
            NSSound(named: "Funk")?.play()
            if !muted { say(tr("Câu này trùng với lệnh gõ chữ, hãy chọn cách nói khác.", "That phrase is reserved for typing, please pick another.")) }
            return
        }
        // Một câu chỉ thuộc về một lệnh: gỡ khỏi lệnh khác nếu đã có.
        let f = fold(text)
        for (k, v) in personalPhrases { personalPhrases[k] = v.filter { fold($0) != f } }
        var list = personalPhrases[id] ?? []
        list.append(text)
        personalPhrases[id] = Array(list.suffix(5))
        personalPhrases = personalPhrases.filter { !$0.value.isEmpty }
        lastTrained = (id, text)
        if !muted { say(tr("Đã ghi nhớ: \(text).", "Got it: \(text).")) }
    }

    func removePhrase(_ phrase: String, from id: String) {
        personalPhrases[id]?.removeAll { $0 == phrase }
        if personalPhrases[id]?.isEmpty == true { personalPhrases[id] = nil }
    }

    // MARK: Tiện ích
    func tr(_ vi: String, _ en: String) -> String { lang == .vi ? vi : en }

    // MARK: Thư mục làm việc + tin tưởng
    private func canon(_ path: String) -> String {
        URL(fileURLWithPath: path).resolvingSymlinksInPath().path
    }

    var isWorkingDirTrusted: Bool { trustedDirs.contains(canon(workingDir)) }
    /// "../project/TerminalJavis": thư mục hiện tại kèm thư mục cha; "~" nếu là thư mục home.
    var workingDirLabel: String {
        let home = NSHomeDirectory()
        if workingDir == home { return "~" }
        let parts = URL(fileURLWithPath: workingDir).pathComponents.filter { $0 != "/" }
        guard let last = parts.last else { return "/" }
        guard parts.count >= 2 else { return "/" + last }
        let parent = parts[parts.count - 2]
        // Cha trực tiếp của home (vd /Users/ten) thì hiện ~/tên.
        return (URL(fileURLWithPath: workingDir).deletingLastPathComponent().path == home ? "~/" : "../") + (parts.count >= 3 && URL(fileURLWithPath: workingDir).deletingLastPathComponent().path != home ? parent + "/" : "") + last
    }
    var workingDirName: String { URL(fileURLWithPath: workingDir).lastPathComponent }

    /// Chọn thư mục làm việc, rồi hỏi có tin tưởng không để Claude/Kiro khỏi hỏi lại.
    func chooseFolder() {
        let p = NSOpenPanel()
        p.canChooseDirectories = true; p.canChooseFiles = false
        p.prompt = tr("Chọn", "Choose")
        p.message = tr("Chọn thư mục để Kiro / Claude làm việc", "Choose the folder Kiro / Claude will work in")
        p.directoryURL = URL(fileURLWithPath: workingDir)
        guard p.runModal() == .OK, let u = p.url else { return }
        workingDir = u.path
        cdShellToWorkingDir()
        confirmTrust()
    }

    /// Terminal thường đang ở dấu nhắc shell: xoá dòng đang gõ rồi `cd` vào thư mục làm việc vừa chọn.
    /// Đang chạy trợ lý hay chương trình khác (nano…) thì không gõ gì vào.
    private func cdShellToWorkingDir() {
        guard let session, tab.isShell, tab.program == nil else { return }
        let dir = "'" + workingDir.replacingOccurrences(of: "'", with: "'\\''") + "'"
        session.sendKey([21])      // ⌃U: xoá cả dòng đang gõ
        session.send("cd \(dir)")
    }

    private func confirmTrust() {
        let dir = canon(workingDir)
        let alert = NSAlert()
        alert.messageText = tr("Tin tưởng thư mục này?", "Trust this folder?")
        alert.informativeText = tr(
            "\(dir)\n\nNếu tin tưởng, Claude Code và Kiro sẽ không hỏi “trust folder” khi mở ở đây. Chúng có thể đọc, sửa và chạy lệnh trong thư mục này. Chỉ chọn thư mục bạn tin cậy.\n\nÁp dụng từ lần mở kế tiếp.",
            "\(dir)\n\nIf trusted, Claude Code and Kiro won’t ask the “trust folder” question here. They can read, edit and run commands in this folder. Only pick folders you trust.\n\nApplies from the next launch.")
        alert.addButton(withTitle: tr("Tin tưởng", "Trust"))
        alert.addButton(withTitle: tr("Không", "Don’t trust"))
        if alert.runModal() == .alertFirstButtonReturn {
            if !trustedDirs.contains(dir) { trustedDirs.append(dir) }
            if !setClaudeTrust(dir, trusted: true) {
                errorText = tr("Không ghi được ~/.claude.json (Kiro vẫn được tin tưởng).", "Could not update ~/.claude.json (Kiro is still trusted).")
            }
        }
    }

    func untrustWorkingDir() {
        let dir = canon(workingDir)
        trustedDirs.removeAll { $0 == dir }
        _ = setClaudeTrust(dir, trusted: false)
    }

    /// Đặt cờ tin tưởng của Claude Code cho một thư mục trong ~/.claude.json (có sao lưu một lần).
    @discardableResult
    private func setClaudeTrust(_ dir: String, trusted: Bool) -> Bool {
        let url = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(".claude.json")
        let fm = FileManager.default
        var root: [String: Any] = [:]
        if fm.fileExists(atPath: url.path) {
            guard let data = try? Data(contentsOf: url),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return false }
            root = obj
            let bak = url.appendingPathExtension("jarvis.bak")
            if !fm.fileExists(atPath: bak.path) { try? fm.copyItem(at: url, to: bak) }
        } else if !trusted { return true }
        var projects = root["projects"] as? [String: Any] ?? [:]
        var entry = projects[dir] as? [String: Any] ?? [:]
        entry["hasTrustDialogAccepted"] = trusted
        projects[dir] = entry
        root["projects"] = projects
        guard let out = try? JSONSerialization.data(withJSONObject: root, options: [.prettyPrinted, .withoutEscapingSlashes]) else { return false }
        return (try? out.write(to: url, options: .atomic)) != nil
    }

    func installVoice() { voiceServer.install() }
    func cancelVoiceInstall() { voiceServer.cancelInstall() }

    /// Dọn sạch khi thoát: dừng mic, giọng đọc, terminal (cả nhóm tiến trình con) và server giọng nói.
    func shutdown() {
        saveTabLayout()
        listener.stop()
        speaker.stop()
        for t in tabs { t.stop() }
        voiceServer.stop()
        voiceServer.cancelInstall()
        sttServer.stop()
        sttServer.cancelInstall()
    }

    func recheckVoice() { voiceServer.refreshInstalled(); if ttsEngine == .local { voiceServer.start() } }

    func testVoice() { speaker.stop(); speaker.speak(tr("Xin chào, tôi là JarvisTerminal.", "Hello, I am JarvisTerminal.")) }
}
