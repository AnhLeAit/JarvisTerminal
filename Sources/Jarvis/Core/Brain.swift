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

/// Một phím / lệnh vừa được đưa vào terminal, hiện giữa màn hình rồi mờ dần.
struct KeyFlash: Identifiable {
    let id = UUID()
    let label: String
    var wide = false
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
    var screenText = ""
    var styledRuns: [ANSI.Run] = []
    var sessionRunning = false
    var errorText: String?
    var offlineLangs: Set<Lang> = [.en]   // ngôn ngữ đã có model nhận dạng offline
    var deniedPane: String?   // Privacy_Microphone / Privacy_SpeechRecognition
    var showTerminal = false
    var manualInput = ""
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
    var flashes: [KeyFlash] = []
    var focusTick = 0          // tăng để đưa focus về terminal
    private var tapCount = 0
    private var sessionGen = 0   // bỏ qua sự kiện muộn của phiên cũ
    private var cmdArmed = false
    private var talkHolding = false
    private var holdTask: Task<Void, Never>?
    private var tapTask: Task<Void, Never>?
    @ObservationIgnored private weak var parkedResponder: NSResponder?   // ô gõ bị tạm bỏ focus lúc đang nghe / đọc
    private var dirChoices: [String] = []     // thư mục tìm được, đang chờ người dùng chọn số
    private var awaitChoice = false            // đọc xong câu hỏi thì nghe câu trả lời ngay (không cần "Jarvis")
    @ObservationIgnored private var termCursor: (line: Int, col: Int, visible: Bool)?   // con trỏ thật của terminal
    @ObservationIgnored private var seekTask: Task<Void, Never>?
    private var typed = 0      // số ký tự đang gõ dở ở dòng lệnh (0 = dòng trống / đang ở menu)

    // MARK: Cài đặt (lưu UserDefaults)
    var lang: Lang { didSet { defaults.set(lang.rawValue, forKey: "lang"); speaker.fallback = lang; applyLang(); listener.restart(); AppInfo.localizeMenu() } }
    var agent: Agent { didSet { defaults.set(agent.id, forKey: "agent") } }
    var customAgents: [Agent] {
        didSet {
            defaults.set(try? JSONEncoder().encode(customAgents), forKey: "customAgents")
            if !agents.contains(agent) { agent = .kiro }
        }
    }
    var agents: [Agent] { [.kiro, .claude] + customAgents }
    var muted: Bool { didSet { if muted { speaker.stop() } } }
    /// Ngắt lời bằng giọng: mic vẫn mở khi đang đọc, nói "Jarvis, dừng" để dừng.
    var bargeIn: Bool { didSet { defaults.set(bargeIn, forKey: "bargeIn") } }
    /// Tự báo (chuông + đọc) khi CLI hỏi xác nhận hoặc xong việc dài, kể cả khi không vừa gửi lệnh.
    var alertPrompts: Bool { didSet { defaults.set(alertPrompts, forKey: "alertPrompts") } }
    var volume: Double { didSet { defaults.set(volume, forKey: "volume"); speaker.volume = Float(volume); if volume > 0 && muted { muted = false } } }
    var maleVoice: Bool { didSet { defaults.set(maleVoice, forKey: "maleVoice"); speaker.preferMale = maleVoice } }
    var localVoice: String { didSet { defaults.set(localVoice, forKey: "localVoice"); VoiceServer.voice = localVoice } }
    var voicePitch: Double { didSet { defaults.set(voicePitch, forKey: "voicePitch"); speaker.pitch = Float(voicePitch) } }
    var rate: Double { didSet { defaults.set(rate, forKey: "rate"); speaker.rate = Float(rate) } }
    var workingDir: String { didSet { defaults.set(workingDir, forKey: "cwd") } }

    private let defaults = UserDefaults.standard
    private let listener = SpeechListener()
    private let speaker = Speaker()
    private let voiceServer = VoiceServer()
    private var session: PTYSession?
    private var pendingSpeech: [String] = []
    private var lastAgentText = ""
    private var ackIndex = 0
    /// Cách gọi riêng của người dùng cho từng lệnh: id lệnh -> các câu đã dạy (giữ nguyên dấu để hiển thị).
    var personalPhrases: [String: [String]] { didSet { defaults.set(personalPhrases, forKey: "personalPhrases") } }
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
    private var watchTask: Task<Void, Never>?
    private var alertedPrompt = ""               // câu hỏi đã báo: không báo lại cùng một câu
    private var watchFinish = false              // đã đọc lúc CLI còn bận (hết hạn chờ): báo khi CLI xong
    private var decay: Timer?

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
        lang = savedLang.offlineReady ? savedLang : .en       // mặc định tiếng Anh; tiếng Việt chỉ khi đã có model offline
        offlineLangs = Set(Lang.allCases.filter(\.offlineReady))
        let custom = (defaults.data(forKey: "customAgents").flatMap { try? JSONDecoder().decode([Agent].self, from: $0) }) ?? []
        customAgents = custom
        let savedID = defaults.string(forKey: "agent") ?? "kiro"
        agent = ([Agent.kiro, .claude] + custom).first { $0.id == savedID } ?? .kiro
        rate = defaults.object(forKey: "rate") as? Double ?? 0.5
        workingDir = defaults.string(forKey: "cwd") ?? NSHomeDirectory()
        muted = false
        bargeIn = defaults.object(forKey: "bargeIn") as? Bool ?? true
        alertPrompts = defaults.object(forKey: "alertPrompts") as? Bool ?? true
        volume = defaults.object(forKey: "volume") as? Double ?? 1.0
        maleVoice = defaults.object(forKey: "maleVoice") as? Bool ?? true
        voicePitch = defaults.object(forKey: "voicePitch") as? Double ?? 0.86
        let lv = defaults.string(forKey: "localVoice") ?? "Phạm Tuyên"   // giọng nam trầm nhất (Bắc)
        localVoice = lv
        VoiceServer.voice = lv
        ttsEngine = Speaker.Engine(rawValue: defaults.string(forKey: "ttsEngine") ?? "") ?? (VoiceServer.installed ? .local : .system)
        trustedDirs = defaults.stringArray(forKey: "trustedDirs") ?? []
        personalPhrases = defaults.dictionary(forKey: "personalPhrases") as? [String: [String]] ?? [:]
        terminalAlpha = defaults.object(forKey: "termAlpha") as? Double ?? 1.0
        theme = Theme(rawValue: defaults.string(forKey: "theme") ?? "") ?? .system
        micUID = defaults.string(forKey: "micUID") ?? ""
        speaker.rate = Float(rate)
        speaker.fallback = lang
        sttStatus = sttServer.status
        sttServer.onStatus = { [weak self] st in Task { @MainActor in self?.sttStatus = st } }
        showSetup = !defaults.bool(forKey: "setupDone")
        applyLang()
        speaker.preferMale = maleVoice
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
        voiceServer.onStatus = { [weak self] st in Task { @MainActor in self?.voiceStatus = st } }
        speaker.useLocal = { [weak self] in self?.ttsEngine == .local && self?.voiceStatus == .ready }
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
                if e.type == .keyDown, e.modifierFlags.contains(.command) { self.commandChord() }
                // Đang nghe lệnh: Enter = gửi lệnh ngay, không chờ im lặng (không gửi Enter vào terminal).
                if e.type == .keyDown, e.keyCode == 36 || e.keyCode == 76, self.phase == .capturing,
                   e.window?.canBecomeMain == true, e.modifierFlags.intersection([.command, .control, .option]).isEmpty {
                    if !e.isARepeat { self.flash("⏎"); self.listener.finishNow() }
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
                    if added.contains(.control) { self.flash("⌃") }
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
                self.speaker.stop()
            }
            self.phase = .capturing
            self.partial = ""
            NSSound(named: "Glass")?.play()
        }
        listener.acceptBargeIn = { [weak self] _ in
            // Dòng đang đọc có chính từ "Jarvis" thì mic nghe thấy "Jarvis" chỉ là tiếng vọng của loa.
            guard let self, let t = self.speaker.currentText else { return true }
            return !WakeWord.split(t).found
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
        if awaitChoice {
            awaitChoice = false
            if !dirChoices.isEmpty { listener.forceCapture() }   // nghe "cái thứ mấy" ngay, không cần "Jarvis"
        }
    }

    // MARK: Micro
    func toggleListening() {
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
        if !now.contains(lang) { lang = .en }
    }

    /// Tiếng Việt: dùng PhoWhisper nếu đã cài (wake word "Jarvis" nghe bằng bộ nhận dạng tiếng Anh offline của Apple,
    /// nghe liên tục và nhẹ); nếu chưa cài mà máy có model tiếng Việt của Apple thì dùng Apple.
    private func applyLang() {
        if lang == .vi, STTServer.installed {
            listener.locale = Lang.en.locale
            listener.transcribe = { await STTServer.transcribe($0) }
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
    func launch(_ a: Agent, announce: String? = nil) {
        session?.stop()
        resetTerminalState()
        sessionGen += 1
        let gen = sessionGen
        agent = a
        messages.append(Message(role: .system, text: tr("Mở terminal và chạy \(a.command)…", "Opening terminal and running \(a.command)…")))
        let trusted = isWorkingDirTrusted
        if trusted && a.id == "claude" { setClaudeTrust(canon(workingDir), trusted: true) }
        let s = PTYSession(command: "\"$SHELL\" -i", cwd: workingDir) { [weak self] ev in self?.onPTY(ev, gen: gen) }
        session = s
        sessionRunning = s != nil
        guard let s else { errorText = tr("Không mở được terminal", "Could not start terminal"); return }
        if phase != .off { phase = .working }
        armWorkingTimeout()
        acknowledge(announce ?? tr("Tôi đã mở \(a.title).", "I've opened \(a.title)."))
        // Chờ shell nạp xong cấu hình rồi mới gõ lệnh.
        focusTick += 1
        let run = (a.id == "kiro" && trusted) ? "\(a.command) chat --trust-workspace" : a.command
        // cd tường minh vào thư mục đã chọn: .zshrc / plugin có thể đổi thư mục sau khi shell khởi động.
        let dir = "'" + workingDir.replacingOccurrences(of: "'", with: "'\\''") + "'"
        let cmd = "cd \(dir) && \(run)"
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { s.send(cmd) }
    }

    /// "open claude", "mở kiro", hoặc cụm giọng nói người dùng đặt -> trợ lý tương ứng (nil nếu không phải lệnh mở).
    private func openTarget(_ n: String) -> Agent? {
        guard n.split(separator: " ").count <= 5 else { return nil }
        // 1) Cụm giọng nói của từng trợ lý (ưu tiên cụm dài).
        for a in agents.sorted(by: { $0.voice.count > $1.voice.count }) {
            let v = fold(a.voice)
            if !v.isEmpty, n.contains(v) { return a }
        }
        // 2) Tên trợ lý + động từ mở (hoặc khi chưa có phiên nào).
        let verbs = ["open", "start", "launch", "run", "mo", "chay", "khoi dong", "bat"]
        guard verbs.contains(where: { n.hasPrefix($0 + " ") }) || session == nil else { return nil }
        for a in agents.sorted(by: { $0.title.count > $1.title.count }) {
            let t = fold(a.title)
            if !t.isEmpty, n.contains(t) { return a }
        }
        // 3) Gần đúng: tên nghe lệch một chút, vd "kilo" → Kiro, "cloud" → Claude.
        //    Bắt buộc cùng chữ cái đầu để "open folder" không bị hiểu thành Claude.
        let words = n.split(separator: " ").map(String.init).filter { !verbs.contains($0) }
        for a in agents.sorted(by: { $0.title.count > $1.title.count }) {
            let t = fold(a.title).replacingOccurrences(of: " ", with: "")
            guard t.count >= 4 else { continue }
            if words.contains(where: { $0.first == t.first && soundsLike($0, t, minCommon: 3) }) { return a }
        }
        return nil
    }

    // MARK: Quản lý trợ lý tuỳ chỉnh
    func saveAgent(_ a: Agent) {
        if let i = customAgents.firstIndex(where: { $0.id == a.id }) { customAgents[i] = a } else { customAgents.append(a) }
    }
    func deleteAgent(_ a: Agent) { customAgents.removeAll { $0.id == a.id } }

    func closeSession() {
        session?.stop(); session = nil
        sessionGen += 1
        sessionRunning = false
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
        watchTask?.cancel()
        alertedPrompt = ""
        watchFinish = false
    }

    private func onPTY(_ ev: PTYSession.Event, gen: Int) {
        guard gen == sessionGen else { return }
        switch ev {
        case .screen(let s):
            screenText = s
            armWorkingTimeout()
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

    /// CLI còn đang xử lý: Claude / Kiro hiện "esc to interrupt" hoặc "esc to cancel" khi đang chạy.
    private var cliBusy: Bool {
        let low = screenText.lowercased()
        return low.contains("esc to interrupt") || low.contains("esc to cancel") || low.contains("esc to stop")
    }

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
    /// Chỉ xét phần cuối màn hình: hộp hỏi của Claude / Kiro luôn nằm ở dưới cùng.
    var cliQuestion: String? {
        let lines = cleanLines(screenText).suffix(12)
        // Hỏi kiểu gõ chữ (y/n): chắc chắn là chờ trả lời.
        let inline = ["allow this action", "[y/n", "(y/n", "y/n/t", "[yes/no", "(yes/no"]
        // Hỏi kiểu menu: chỉ tính khi bên dưới có lựa chọn ("1. Yes", dòng đang chọn ❯), để câu trả lời thường
        // kết thúc bằng "Would you like…?" không bị hiểu là hộp hỏi quyền.
        let menu = ["do you want", "would you like", "trust this", "proceed?"]
        let selected = tr("Đang chọn:", "Selected:")
        guard let i = lines.lastIndex(where: { l in
            let low = l.lowercased()
            return inline.contains { low.contains($0) } || menu.contains { low.contains($0) }
        }) else { return nil }
        let after = lines[lines.index(after: i)...]
        let isInline = inline.contains { lines[i].lowercased().contains($0) }
        let hasOptions = after.contains { l in
            l.hasPrefix(selected) || l.range(of: #"^\d\.\s"#, options: .regularExpression) != nil
        }
        guard isInline || hasOptions else { return nil }
        // Câu hỏi và tối đa 5 dòng sau nó (các lựa chọn), bỏ dòng hướng dẫn phím.
        let tail = lines[i...].prefix(6).filter { l in
            let low = l.lowercased()
            return !(low.contains("esc to") || low.contains("tab to") || low.contains("enter to") || low.contains("to navigate"))
        }
        return tail.joined(separator: "\n")
    }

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
    func screenTail(_ n: Int) -> String {
        cleanLines(screenText).suffix(n).joined(separator: "\n")
    }

    /// Dòng Claude in dưới mỗi công cụ được tự cho phép ở auto mode: "⎿  Allowed by auto mode".
    private static func isAutoAllowed(_ line: String) -> Bool { line.lowercased().contains("allowed by auto mode") }

    /// Tình hình hiện tại để đọc khi hỏi trạng thái: nếu Claude (auto mode) có dòng "⎿ Allowed by auto mode"
    /// thì đọc các dòng ngay phía sau dòng đó gần nhất (kết quả của công cụ vừa chạy); không có thì đọc n dòng cuối.
    func statusTail(_ n: Int) -> String {
        let lines = cleanLines(screenText, keepAutoAllowed: true)
        if let i = lines.lastIndex(where: Self.isAutoAllowed) {
            let after = lines[(i + 1)...].filter { !Self.isAutoAllowed($0) }
            if !after.isEmpty { return after.prefix(n).joined(separator: "\n") }
        }
        return lines.filter { !Self.isAutoAllowed($0) }.suffix(n).joined(separator: "\n")
    }

    /// Các dòng có nội dung (bỏ khung, gợi ý phím tắt, dòng "Allowed by auto mode"); dòng đang chọn (❯) được đánh dấu.
    private func cleanLines(_ text: String, keepAutoAllowed: Bool = false) -> [String] {
        let deco = CharacterSet(charactersIn: "─━│┃╭╮╰╯┌┐└┘❯›>●⏺•·*|⎿").union(.whitespaces)
        var out: [String] = []
        for raw in text.split(separator: "\n", omittingEmptySubsequences: true) {
            let l = raw.trimmingCharacters(in: .whitespaces)
            guard l.contains(where: { $0.isLetter || $0.isNumber }) else { continue }
            let low = l.lowercased()
            if low.contains("esc to interrupt") || low.contains("ctrl+") { continue }
            if !keepAutoAllowed, Self.isAutoAllowed(l) { continue }
            let body = l.trimmingCharacters(in: deco)
            let selected = l.hasPrefix("❯") || l.hasPrefix("›") || l.hasPrefix("> ") && !l.hasPrefix("> /")
            out.append(selected ? tr("Đang chọn: \(body)", "Selected: \(body)") : body)
        }
        return out
    }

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
        guard !t.isEmpty else { return }
        manualInput = ""
        if let a = openTarget(fold(t)) { launch(a) } else { sendToCLI(t) }
    }

    func key(_ bytes: [UInt8]) {
        session?.sendKey(bytes)
        if session != nil, let l = Self.keyLabel(bytes) { flash(l) }
    }

    /// Chỉ các phím cơ bản mới có hiệu ứng: ↑ ↓ ⏎ ⌫ esc (⌘ và ⌃ xử lý riêng ở flagsChanged / Ctrl+chữ).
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

    func flash(_ label: String, wide: Bool = false) {
        let f = KeyFlash(label: label, wide: wide)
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
            if e.charactersIgnoringModifiers == "v", let t = NSPasteboard.general.string(forType: .string) {
                session.send(t, enter: false); typed += t.count
            }
            return
        }
        var bytes: [UInt8]?
        switch e.keyCode {
        case 36, 76: bytes = [13]; typed = 0; speaker.stop(); if phase != .off { phase = .working }; armWorkingTimeout()
        case 51: bytes = [127]; typed = max(0, typed - 1)
        case 117: bytes = [27, 91, 51, 126]
        case 48: bytes = f.contains(.shift) ? [27, 91, 90] : [9]
        case 53: bytes = [27]; typed = 0
        case 126: bytes = [27, 91, 65]
        case 125: bytes = [27, 91, 66]
        case 124: bytes = [27, 91, 67]
        case 123: bytes = [27, 91, 68]
        case 115: bytes = [27, 91, 72]
        case 119: bytes = [27, 91, 70]
        default:
            if f.contains(.control), let c = e.charactersIgnoringModifiers?.lowercased().unicodeScalars.first,
               (97...122).contains(c.value) {
                bytes = [UInt8(c.value - 96)]
                flash("⌃" + String(UnicodeScalar(c.value - 32)!))
                if c.value == 99 || c.value == 117 { typed = 0 }      // ^C, ^U
            } else if let s = e.characters, !s.isEmpty,
                      !s.unicodeScalars.contains(where: { $0.value < 32 || (0xF700...0xF8FF).contains($0.value) }) {
                bytes = Array(s.utf8); typed += s.count
            }
        }
        if let bytes {
            session.sendKey(bytes)
            if !f.contains(.control), let l = Self.keyLabel(bytes) { flash(l) }
        }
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
            guard abs(line - cur.line) <= 12, line < lines.count,
                  !(min(line, cur.line)...max(line, cur.line)).contains(where: { Self.isBorder(lines[$0]) }) else { return }
            let up = line < cur.line
            for _ in 0..<abs(line - cur.line) { session?.sendKey(up ? [27, 91, 65] : [27, 91, 66]) }
            flash(up ? "↑" : "↓")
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
        flash(to > from ? "→ \(d)" : "← \(d)", wide: true)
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

    /// Dòng viền của ô nhập ("╭────╮", "────────").
    private static func isBorder(_ l: String) -> Bool {
        let t = l.trimmingCharacters(in: .whitespaces)
        return t.contains("─") && t.allSatisfy { "─━╭╮╰╯┌┐└┘".contains($0) }
    }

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

    private func handleCommand(_ raw: String) {
        partial = ""
        if phase == .capturing { phase = .listening }
        defer {
            let p = pendingSpeech; pendingSpeech = []
            if !p.isEmpty, !muted { say(p.joined(separator: "\n")) }
        }
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { NSSound(named: "Funk")?.play(); return }

        let n = fold(text)
        let words = n.split(separator: " ").map(String.init)
        func any(_ list: [String]) -> Bool { list.contains { n.contains($0) } }
        let short = words.count <= 5

        // Đang chờ chọn thư mục ("cái thứ mấy?"): số 1–5 thì chuyển, "huỷ" thì thôi, câu khác chạy như lệnh thường.
        if !dirChoices.isEmpty {
            let choices = dirChoices
            dirChoices = []
            if let i = choiceNumber(words), i <= choices.count { switchDir(choices[i - 1]); return }
            if short, any(["huy", "thoi", "khong", "cancel", "never mind"]) {
                acknowledge(tr("Vâng, giữ nguyên thư mục.", "Okay, staying in this folder.")); return
            }
        }

        // "type …" / "gõ …" / "nhập …": gõ chữ vào terminal, KHÔNG nhấn Enter.
        if let t = typeText(text) {
            let tw = fold(t).split(separator: " ").map(String.init)
            // "gõ ok" / "gõ đồng ý" vẫn là gõ chữ; chỉ "gõ enter", "gõ xuống enter"… mới là phím.
            let wordy: Set<String> = ["ok", "okay", "chon", "select", "dong", "xac", "return"]
            if session != nil, !tw.isEmpty, !tw.contains(where: wordy.contains) {
                if let (id, times) = keyCommand(["nhan"] + tw) { for _ in 0..<times { perform(id) }; return }
                if let ids = keySequence(["nhan"] + tw) { ids.forEach { perform($0) }; return }
            }
            typeIntoTerminal(t); return
        }

        // "Jarvis đâu rồi, mau ra đây": câu dài hơn 5 từ nên xét riêng, trước mọi luật khác (tránh bị gửi cho CLI).
        if words.count <= 10, any(["dau roi mau ra", "mau ra day", "ra day mau", "ra day di", "jarvis dau roi", "where are you", "get over here", "come out here"]) {
            perform("front"); return
        }

        // Hỏi trạng thái ("đọc trạng thái", "Kiro sao rồi"…): đọc mấy dòng cuối, kể cả khi câu có tên trợ lý,
        // không bao giờ hiểu thành lệnh mở (mở lại = tắt phiên đang chạy).
        let asksStatus = words.count <= 10 && any(["ket qua", "trang thai", "tinh hinh", "tinh trang", "dong cuoi", "doc status", "last lines", "the nao roi", "sao roi", "ra sao roi", "xong chua", "toi dau roi",
                                                   "result", "how is it going", "how s it going", "how did it go", "what s the status", "status"])

        // 0) Cách gọi riêng người dùng đã dạy: ưu tiên trước mọi luật có sẵn (trừ lệnh mở khi đang hỏi trạng thái).
        if let id = personalMatch(n), !(asksStatus && id.hasPrefix("open:")), perform(id) { return }

        // "move to <tên>" / "chuyển đến thư mục <tên>": tìm thư mục rồi hỏi chọn cái nào.
        if let name = moveTarget(words) { findFolders(name); return }

        // Chỉnh giọng đọc: trước "dừng" và trước phím mũi tên ("nhanh lên" có chữ "lên").
        if short, any(["doc nhanh", "noi nhanh", "nhanh len", "tang toc", "faster", "speed up", "speak faster", "read faster"]) { perform("faster"); return }
        if short, any(["doc cham", "noi cham", "cham lai", "giam toc", "slower", "slow down", "speak slower", "read slower"]) { perform("slower"); return }
        // Bật / tắt tiếng: "unmute" chứa "mute" nên xét trước; trước "dừng" và trước lệnh mở ("mở loa").
        if short, any(Self.unmuteWords) { perform("unmute"); return }
        if short, any(Self.muteWords) { perform("mute"); return }
        if short, any(Self.louderWords) { perform("louder"); return }
        if short, any(Self.quieterWords) { perform("quieter"); return }
        if short, any(["doc het", "doc toan bo", "doc day du", "doc tat ca", "doc ca cau", "read all", "read everything", "read the whole", "read it all", "full answer"]) { perform("read-all"); return }
        if short, Self.doItWords.contains(where: { " \(n) ".contains(" \($0) ") }) { perform("do-it"); return }
        if short, any(Self.doneWords + ["stop", "dung", "im lang", "be quiet", "silence", "shut up"]) {
            perform("stop")
            // "Stop / dừng" (không phải "OK rồi") lúc trợ lý đang chạy: gửi Esc để nó dừng làm việc.
            if !any(Self.doneWords) { perform("interrupt") }
            return
        }
        if short, any(["tieng viet", "vietnamese"]) { perform("lang:vi"); return }
        if short, any(["tieng anh", "english"]) { perform("lang:en"); return }
        if short, any(["doc lai", "nhac lai", "repeat", "read again", "say again"]) { perform("repeat"); return }
        if asksStatus { perform("status"); return }
        if short, any(["dong phien", "close session", "end session"]) { perform("close"); return }
        // "xoá đi": xoá cả phần đang gõ dở ("xoá" một mình vẫn là phím ⌫).
        if short, any(["xoa di", "xoa het", "xoa sach", "xoa dong", "xoa tat ca", "clear line", "delete all", "erase all", "erase it", "delete it"]) { perform("clear-line"); return }
        if short, any(["an di", "tron di", "an minh", "bien di", "hide", "go away", "minimize", "get out of sight"]) { perform("hide"); return }
        // Toàn màn hình: "thoát toàn màn hình" chứa "toàn màn hình" nên xét lệnh thoát trước.
        if short, any(["thoat toan man hinh", "thoat full", "exit full screen", "exit fullscreen", "thu nho lai", "restore window"]) { perform("unfullscreen"); return }
        if short, any(["phong to", "phong lon", "toan man hinh", "full screen", "fullscreen", "maximize", "zoom in"]) { perform("fullscreen"); return }
        // Trước keyCommand: "nổi lên" có chữ "lên" (phím ↑).
        if short, any(["on top", "ontop", "noi len", "bring to front", "hien len", "where are you", "where r you", "dau roi", "nghe nay", "lai day", "come here", "listen up"]) { perform("front"); return }
        // Chỉ nghe được "enter" (hay "en tơ", "in tơ"…) mà không có "gõ / nhấn": có thể nghe lộn, bỏ qua.
        if session != nil, (1...3).contains(words.count), Self.enterSounds.contains(n) || words.allSatisfy({ Self.enterSounds.contains($0) }) {
            flash(tr("Nói “gõ enter”", "Say “press enter”"), wide: true)
            NSSound(named: "Funk")?.play()
            return
        }
        if session != nil, let (id, times) = keyCommand(words) {
            for _ in 0..<times { perform(id) }
            return
        }
        // Chuỗi phím liên tiếp: "enter enter", "xuống xuống enter", "nhấn lên lên".
        if session != nil, let ids = keySequence(words) {
            ids.forEach { perform($0) }
            return
        }
        if let a = openTarget(n) { perform("open:" + a.id); return }

        let hadSession = session != nil
        sendToCLI(text)
        if hadSession { acknowledge(tr("Tôi đã chuyển \(text) của bạn cho \(agent.title).", "I've passed your command \(text) to \(agent.title).")) }
    }

    /// Lệnh nói khi đang đọc ("Jarvis, …"): giọng đọc đang tạm dừng chờ lệnh này.
    private func handleBargeIn(_ raw: String) {
        bargePaused = false
        partial = ""
        let n = fold(raw)
        let words = n.split(separator: " ").map(String.init)
        func any(_ list: [String]) -> Bool { list.contains { " \(n) ".contains(" \($0) ") } }
        func keepReading() { phase = .speaking; listener.bargeIn = true }

        // Giọng đọc đã bị dừng bằng cách khác trong lúc nghe lệnh (⌘, tắt tiếng…): chạy như lệnh thường.
        guard speaker.isSpeaking else {
            listener.bargeIn = false
            handleCommand(raw)
            return
        }

        if n.isEmpty || words.count <= 4 {
            // Thứ tự quan trọng: "tạm dừng" chứa "dừng", "tiếp theo" chứa "tiếp".
            if any(["tam dung", "pause", "cho chut", "doi chut", "doi da", "wait", "hold on"]) {
                keepReading(); return                       // giữ nguyên tạm dừng; nói "Jarvis, tiếp" để đọc tiếp
            }
            if any(["bo qua", "tiep theo", "dong tiep", "dong ke", "next", "skip"]) {
                keepReading(); speaker.skip(); return
            }
            if n.isEmpty || any(["tiep", "tiep tuc", "doc tiep", "continue", "go on", "resume", "keep going"]) {
                keepReading(); speaker.resume(); return     // im lặng sau "Jarvis" = đọc tiếp
            }
            // Chỉnh âm lượng lúc đang đọc: đổi ngay rồi đọc tiếp; tắt tiếng thì dừng hẳn.
            if any(Self.muteWords) && !any(Self.unmuteWords) { stopBargeIn(); perform("mute"); return }
            if any(Self.louderWords) || any(Self.quieterWords) {
                setVolume(up: any(Self.louderWords))
                keepReading(); speaker.resume(); return
            }
            if any(Self.doneWords + ["dung", "dung lai", "ngung", "im", "im lang", "thoi", "du roi", "huy", "tat", "khong can", "stop", "quiet", "silence", "shut up", "enough", "cancel"]) {
                stopBargeIn(); return
            }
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

    /// Xác nhận lịch sự bằng giọng nói khi đã nhận và thực thi lệnh. `nil` = câu chung, đổi luân phiên.
    static let muteWords = ["mute", "tat tieng", "tat am thanh", "tat loa", "tat giong"]
    static let unmuteWords = ["unmute", "un mute", "bat tieng", "bat am thanh", "bat loa", "mo tieng", "mo loa", "mo am thanh", "bat giong"]
    static let louderWords = ["noi to", "doc to", "to len", "to hon", "to nua", "lon hon", "tang am", "tang tieng", "tang volume",
                              "louder", "volume up", "speak up", "turn up", "turn it up", "increase volume"]
    static let quieterWords = ["noi nho", "doc nho", "nho lai", "nho hon", "nho di", "be hon", "giam am", "giam tieng", "giam volume",
                               "quieter", "softer", "volume down", "turn down", "turn it down", "decrease volume", "lower volume"]

    /// Tăng / giảm 20% âm lượng giọng đọc (bật lại tiếng nếu đang tắt).
    private func setVolume(up: Bool) {
        muted = false
        volume = min(1, max(0.1, volume + (up ? 0.2 : -0.2)))
    }

    /// "OK rồi" / "Được rồi": đủ rồi, dừng đọc.
    static let doneWords = ["ok roi", "okay roi", "oke roi", "duoc roi"]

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

    /// Lệnh mở trợ lý nói đúng câu (vd "Open Kiro", "mở Claude", hoặc câu người dùng đã dạy) ở cuối đoạn nghe được:
    /// chạy luôn, không cần "Jarvis". Chỉ khớp nguyên cụm để tránh kích hoạt nhầm khi nói chuyện.

    private func directCommand(_ text: String) -> String? {
        let tokens = text.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        let norm = tokens.map { fold($0) }
        // Đang đọc mà nghe "OK rồi" / "Được rồi" (không cần "Jarvis") thì dừng đọc.
        // Bỏ qua nếu chính dòng đang đọc có câu đó (tiếng vọng của loa).
        if speaker.isSpeaking, norm.count >= 2 {
            let tail = norm.suffix(2).joined(separator: " ")
            let echo = " \(fold(speaker.currentText ?? "")) ".contains(" \(tail) ")
            if Self.doneWords.contains(tail), !echo { return tokens.suffix(2).joined(separator: " ") }
        }
        // Đang đọc thì không nhận lệnh mở không cần "Jarvis": có thể là tiếng vọng của chính giọng đọc.
        if speaker.isSpeaking { return nil }
        // "đọc trạng thái" / "đọc tình hình" / "đọc mấy dòng cuối": chạy luôn, không cần "Jarvis".
        let statusPhrases = ["doc trang thai", "doc tinh trang", "doc tinh hinh", "doc ket qua", "doc dong cuoi", "doc may dong cuoi",
                             "doc nhung dong cuoi", "doc vai dong cuoi", "read status", "read the status", "read last lines"]
        for k in stride(from: min(5, norm.count), through: 2, by: -1) {
            if statusPhrases.contains(norm.suffix(k).joined(separator: " ")) { return tokens.suffix(k).joined(separator: " ") }
        }
        let verbs = ["open", "mo", "chay", "start", "launch"]
        var phrases: Set<String> = []
        for a in agents {
            let t = fold(a.title)
            if !fold(a.voice).isEmpty { phrases.insert(fold(a.voice)) }
            if !t.isEmpty { verbs.forEach { phrases.insert("\($0) \(t)") } }
            for p in personalPhrases["open:" + a.id] ?? [] where !fold(p).isEmpty { phrases.insert(fold(p)) }
        }
        for k in stride(from: min(4, tokens.count), through: 2, by: -1) {
            let w = norm.suffix(k).joined(separator: " ")
            if phrases.contains(w) { return tokens.suffix(k).joined(separator: " ") }
        }
        // Gần đúng: "open clau" / "mở cloud" -> Claude (động từ mở + tên nghe lệch, cùng chữ cái đầu).
        if norm.count >= 2, verbs.contains(norm[norm.count - 2]) {
            let last = norm[norm.count - 1]
            for a in agents {
                let t = fold(a.title).replacingOccurrences(of: " ", with: "")
                if t.count >= 4, last.first == t.first, soundsLike(last, t, minCommon: 3) {
                    return tokens.suffix(2).joined(separator: " ")
                }
            }
        }
        return nil
    }

    /// Tách phần chữ sau "type" / "gõ" / "nhập" (từ đầu câu). Trả về nil nếu không phải lệnh gõ.
    private func typeText(_ text: String) -> String? {
        let tokens = text.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard let first = tokens.first else { return nil }
        let head = first.lowercased().trimmingCharacters(in: .punctuationCharacters)
        // So khớp trên chữ còn dấu: "gõ" khác "go" tiếng Anh.
        guard ["type", "gõ", "nhập"].contains(head) else { return nil }
        var rest = tokens.dropFirst().joined(separator: " ")
        // Bộ nhận dạng hay tự thêm dấu chấm cuối câu.
        while let c = rest.last, ".。".contains(c) { rest.removeLast() }
        return rest.trimmingCharacters(in: .whitespaces)
    }

    private func typeIntoTerminal(_ t: String) {
        var t = t
        // "gõ abc enter": gõ "abc" rồi nhấn Enter.
        var thenEnter = false
        let tw = t.split(separator: " ").map(String.init)
        for k in [2, 1] where tw.count > k {
            if Self.keyPhrases[fold(tw.suffix(k).joined(separator: " "))] == "enter",
               ["enter", "en to", "in to", "an to", "en ter", "in ter", "inter", "entor", "ento"].contains(fold(tw.suffix(k).joined(separator: " "))) {
                t = tw.dropLast(k).joined(separator: " "); thenEnter = true; break
            }
        }
        defer { if thenEnter, session != nil { perform("enter") } }
        guard !t.isEmpty else { NSSound(named: "Funk")?.play(); return }
        guard let session else {
            // Chưa có phiên: điền vào ô nhập để người dùng xem lại rồi Enter.
            manualInput += (manualInput.isEmpty ? "" : " ") + t
            acknowledge(tr("Vâng, đã điền vào ô lệnh.", "Done, it's in the command box."))
            return
        }
        // Gõ tiếp vào dòng đang dở thì chèn một dấu cách.
        let chunk = (typed > 0 ? " " : "") + t
        session.send(chunk, enter: false)
        typed += chunk.count
        flash("⌨ " + t, wide: true)
        focusTick += 1
        acknowledge(tr("Đã gõ.", "Typed."))
    }

    /// Từ đứng trước tên phím: "nhấn / bấm / ấn / phím / gõ" và các cách nghe lệch của "gõ" ("gọi", "gò", "góp"…).
    static let keyPrefixes: Set<String> = ["nhan", "bam", "an", "press", "hit", "phim", "key",
                                           "go", "goi", "gop", "goc", "nhap", "type"]

    /// Những cách bộ nhận dạng chép chữ "enter".
    static let enterSounds: Set<String> = ["enter", "en to", "in to", "an to", "en tor", "en ter", "in ter", "inter", "entor", "ento", "into", "enta", "en ta", "anh to", "ent"]

    /// Mã phím gửi vào terminal theo id lệnh.
    private static let keyBytes: [String: [UInt8]] = {
        var k: [String: [UInt8]] = [
            "up": [27, 91, 65], "down": [27, 91, 66], "left": [27, 91, 68], "right": [27, 91, 67],
            "tab": [9], "shift-tab": [27, 91, 90], "esc": [27], "enter": [13], "space": [32], "backspace": [127],
            "ctrl-c": [3], "ctrl-d": [4], "yes": [121], "no": [110],
            "page-up": [27, 91, 53, 126], "page-down": [27, 91, 54, 126], "home": [27, 91, 72], "end": [27, 91, 70],
        ]
        for d in 1...9 { k["digit:\(d)"] = [UInt8(48 + d)] }
        return k
    }()

    /// Cách nói (đã `fold`) -> id phím.
    private static let keyPhrases: [String: String] = {
        var m: [String: String] = [:]
        func add(_ id: String, _ list: [String]) { list.forEach { m[$0] = id } }
        add("up", ["up", "len", "mui ten len", "arrow up", "di len"])
        add("down", ["down", "xuong", "mui ten xuong", "arrow down", "di xuong"])
        add("left", ["left", "trai", "sang trai", "qua trai", "arrow left"])
        add("right", ["right", "phai", "sang phai", "qua phai", "arrow right"])
        // Giọng Việt: bộ nhận dạng hay nghe "enter" thành "en tơ", "in tơ", "ăn tơ", "entơ"…
        add("enter", ["enter", "ok", "okay", "return", "xac nhan", "dong y", "chon", "select",
                      "en to", "in to", "an to", "en tor", "en ter", "in ter", "inter", "entor", "ento", "into", "enta", "en ta", "anh to", "ent"])
        add("esc", ["escape", "esc", "huy", "thoat", "cancel"])
        add("tab", ["tab"])
        add("shift-tab", ["shift tab", "sip tab"])
        add("space", ["space", "dau cach", "khoang trang", "cach"])
        add("backspace", ["backspace", "back space", "xoa", "xoa lui", "delete"])
        add("ctrl-c", ["ctrl c", "control c", "control see", "ngat", "ngat lenh", "interrupt"])
        add("ctrl-d", ["ctrl d", "control d"])
        add("yes", ["yes", "co", "y"])
        add("no", ["no", "khong", "n"])
        add("page-up", ["page up", "len trang"])
        add("page-down", ["page down", "xuong trang"])
        add("home", ["home", "dau dong"])
        add("end", ["end", "cuoi dong"])
        let vi = ["mot", "hai", "ba", "bon", "nam", "sau", "bay", "tam", "chin"]
        let en = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"]
        for d in 1...9 {
            for w in ["\(d)", vi[d - 1], en[d - 1]] { m[w] = "digit:\(d)"; m["so \(w)"] = "digit:\(d)"; m["number \(w)"] = "digit:\(d)" }
        }
        return m
    }()

    /// Nhận lệnh phím: "[nhấn|bấm|press|phím] <phím> [N lần|N times]". Trả về (id, số lần) hoặc nil.
    private func keyCommand(_ words: [String]) -> (String, Int)? {
        var w = words
        guard !w.isEmpty, w.count <= 6 else { return nil }
        let pre: Set<String> = Self.keyPrefixes
        var hadPrefix = false
        while let f = w.first, pre.contains(f) { w.removeFirst(); hadPrefix = true }
        // Hậu tố lặp: "3 lần", "ba lần", "3 times".
        var times = 1
        if w.count >= 2, ["lan", "times", "time"].contains(w.last!) {
            let numWord = w[w.count - 2]
            if let id = Self.keyPhrases[numWord], id.hasPrefix("digit:"), let n = Int(id.dropFirst(6)) {
                times = n; w.removeLast(2)
            }
        }
        guard !w.isEmpty else { return nil }
        // Không có "nhấn/press" thì chỉ nhận câu ngắn (≤ 3 từ) để khỏi nuốt câu hỏi gửi cho trợ lý.
        guard hadPrefix || w.count <= 3 else { return nil }
        guard let id = Self.keyPhrases[w.joined(separator: " ")] else { return nil }
        // Enter dễ bị nghe lộn ("ok", "anh tơ"…): phải có "gõ / nhấn / bấm / phím" phía trước.
        if id == "enter", !hadPrefix { return nil }
        return (id, min(times, 9))
    }

    /// Tách cả câu thành chuỗi ≥ 2 phím (khớp cụm dài nhất trước). nil nếu có từ nào không phải phím.
    private func keySequence(_ words: [String]) -> [String]? {
        var w = words
        let pre: Set<String> = Self.keyPrefixes
        var hadPrefix = false
        while let f = w.first, pre.contains(f) { w.removeFirst(); hadPrefix = true }
        guard w.count >= 2, w.count <= 8 else { return nil }
        var ids: [String] = []
        var i = 0
        while i < w.count {
            var hit: (String, Int)?
            for k in stride(from: min(3, w.count - i), through: 1, by: -1) {
                if let id = Self.keyPhrases[w[i..<(i + k)].joined(separator: " ")] { hit = (id, k); break }
            }
            guard let (id, k) = hit else { return nil }
            ids.append(id); i += k
        }
        guard ids.count >= 2, hadPrefix || !ids.contains("enter") else { return nil }
        return ids
    }

    /// Thực thi một lệnh theo id. Trả về false nếu lệnh không áp dụng được lúc này (vd phím khi chưa có phiên).
    @discardableResult
    private func perform(_ id: String) -> Bool {
        if let k = Self.keyBytes[id] {
            guard session != nil else { return false }
            key(k)
            if ["esc", "enter", "ctrl-c"].contains(id) { typed = 0 }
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
        case "stop": cancelReply(); speaker.stop()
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
    /// Cách nói "làm đi" (đã `fold`, khớp nguyên từ).
    static let doItWords = ["lam di", "cu lam di", "lam theo goi y", "lam theo di", "lam nhu goi y", "do it", "go for it", "go ahead", "follow the suggestion", "take the suggestion"]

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
                                  what: "Mở terminal và chạy \($0.command)", whatEn: "Open terminal and run \($0.command)") } + [
            VoiceCommand(id: "up", vi: "lên", en: "up", what: "Phím ↑", whatEn: "Arrow ↑"),
            VoiceCommand(id: "down", vi: "xuống", en: "down", what: "Phím ↓", whatEn: "Arrow ↓"),
            VoiceCommand(id: "left", vi: "trái", en: "left", what: "Phím ←", whatEn: "Arrow ←"),
            VoiceCommand(id: "right", vi: "phải", en: "right", what: "Phím →", whatEn: "Arrow →"),
            VoiceCommand(id: "enter", vi: "gõ enter / nhấn enter / bấm xác nhận", en: "press enter / hit enter", what: "Nhấn Enter (phải có “gõ / nhấn / bấm” phía trước)", whatEn: "Press Enter (needs “press / hit” first)"),
            VoiceCommand(id: "esc", vi: "huỷ / escape", en: "escape / esc", what: "Nhấn Esc", whatEn: "Press Esc"),
            VoiceCommand(id: "tab", vi: "tab", en: "tab", what: "Nhấn Tab", whatEn: "Press Tab"),
            VoiceCommand(id: "shift-tab", vi: "shift tab", en: "shift tab", what: "Nhấn Shift+Tab (đổi chế độ)", whatEn: "Press Shift+Tab (switch mode)"),
            VoiceCommand(id: "space", vi: "dấu cách / space", en: "space", what: "Nhấn Space", whatEn: "Press Space"),
            VoiceCommand(id: "backspace", vi: "xoá / backspace", en: "backspace / delete", what: "Xoá 1 ký tự", whatEn: "Delete one character"),
            VoiceCommand(id: "ctrl-c", vi: "ngắt / control C", en: "control C / interrupt", what: "Nhấn Ctrl+C", whatEn: "Press Ctrl+C"),
            VoiceCommand(id: "yes", vi: "có / yes", en: "yes", what: "Gõ y", whatEn: "Type y"),
            VoiceCommand(id: "no", vi: "không / no", en: "no", what: "Gõ n", whatEn: "Type n"),
            VoiceCommand(id: "digit:1", vi: "số 1 / một", en: "number 1 / one", what: "Gõ 1 (chọn mục trong menu; nói được 1…9)", whatEn: "Type 1 (pick a menu item; 1…9 work)"),
            VoiceCommand(id: "digit:2", vi: "số 2 / hai", en: "number 2 / two", what: "Gõ 2", whatEn: "Type 2"),
            VoiceCommand(id: "digit:3", vi: "số 3 / ba", en: "number 3 / three", what: "Gõ 3", whatEn: "Type 3"),
            VoiceCommand(id: "stop", vi: "dừng / im lặng", en: "stop / silence", what: "Dừng đọc; nếu trợ lý đang làm việc thì gửi Esc để nó dừng", whatEn: "Stop reading; if the agent is working, send Esc to stop it"),
            VoiceCommand(id: "do-it", vi: "làm đi / cứ làm đi / làm theo gợi ý", en: "do it / go ahead", what: "Nhấn Tab rồi Enter để làm theo gợi ý của trợ lý, và đọc lại gợi ý đó", whatEn: "Press Tab then Enter to follow the agent's suggestion, and read it back"),
            VoiceCommand(id: "status", vi: "đọc tình trạng / trạng thái / tình hình / mấy dòng cuối / sao rồi / xong chưa", en: "how is it going / status", what: "Đọc 5 dòng cuối của terminal", whatEn: "Read the last 5 terminal lines"),
            VoiceCommand(id: "read-all", vi: "đọc hết / đọc toàn bộ", en: "read all / read everything", what: "Đọc toàn bộ câu trả lời gần nhất (không chỉ 5 dòng cuối)", whatEn: "Read the whole last answer (not just the last 5 lines)"),
            VoiceCommand(id: "faster", vi: "đọc nhanh lên", en: "faster", what: "Tăng tốc độ đọc", whatEn: "Speak faster"),
            VoiceCommand(id: "slower", vi: "đọc chậm lại", en: "slower", what: "Giảm tốc độ đọc", whatEn: "Speak slower"),
            VoiceCommand(id: "mute", vi: "tắt tiếng / mute đi", en: "mute", what: "Tắt tiếng giọng đọc", whatEn: "Mute the reading voice"),
            VoiceCommand(id: "unmute", vi: "bật tiếng / mở loa", en: "unmute", what: "Bật lại tiếng", whatEn: "Unmute"),
            VoiceCommand(id: "louder", vi: "nói to lên / tăng âm lượng", en: "louder / volume up", what: "Tăng âm lượng giọng đọc", whatEn: "Raise the reading volume"),
            VoiceCommand(id: "quieter", vi: "nói nhỏ lại / giảm âm lượng", en: "quieter / volume down", what: "Giảm âm lượng giọng đọc", whatEn: "Lower the reading volume"),
            VoiceCommand(id: "repeat", vi: "đọc lại / nhắc lại", en: "repeat / read again", what: "Đọc lại kết quả gần nhất", whatEn: "Read the last result again"),
            VoiceCommand(id: "lang:vi", vi: "tiếng Việt", en: "Vietnamese", what: "Nhận dạng tiếng Việt", whatEn: "Recognize Vietnamese"),
            VoiceCommand(id: "lang:en", vi: "tiếng Anh", en: "English", what: "Nhận dạng tiếng Anh", whatEn: "Recognize English"),
            VoiceCommand(id: "front", vi: "nổi lên / on top / đâu rồi / nghe này / lại đây", en: "on top / where are you", what: "Đưa cửa sổ app lên trên cùng", whatEn: "Bring the app window to the front"),
            VoiceCommand(id: "fullscreen", vi: "phóng to / toàn màn hình", en: "full screen / maximize", what: "Phóng cửa sổ app lên toàn màn hình", whatEn: "Make the app window full screen"),
            VoiceCommand(id: "unfullscreen", vi: "thu nhỏ lại / thoát toàn màn hình", en: "exit full screen", what: "Thoát chế độ toàn màn hình", whatEn: "Leave full screen"),
            VoiceCommand(id: "clear-line", vi: "xoá đi / xoá hết / xoá sạch", en: "delete all / clear line", what: "Xoá hết phần đang gõ dở trên dòng lệnh", whatEn: "Erase everything typed on the command line"),
            VoiceCommand(id: "hide", vi: "ẩn đi / trốn đi", en: "hide / go away / minimize", what: "Thu nhỏ cửa sổ app xuống Dock", whatEn: "Minimize the app window to the Dock"),
            VoiceCommand(id: "close", vi: "đóng phiên", en: "close session", what: "Đóng terminal", whatEn: "Close the terminal"),
        ]
    }

    // MARK: Chuyển thư mục bằng giọng nói
    /// "move to X", "chuyển đến (thư mục) X", "đi đến thư mục X", "cd X" → "x" (đã chuẩn hoá). nil nếu không phải lệnh này.
    private func moveTarget(_ words: [String]) -> String? {
        let prefixes = [["move", "to"], ["go", "to"], ["change", "to"], ["switch", "to"], ["cd"],
                        ["chuyen", "den"], ["chuyen", "toi"], ["chuyen", "sang"], ["chuyen", "vao"],
                        ["di", "den"], ["di", "toi"], ["vao", "thu", "muc"], ["mo", "thu", "muc"]]
        guard let p = prefixes.first(where: { words.starts(with: $0) }) else { return nil }
        var rest = Array(words.dropFirst(p.count))
        let filler: Set<String> = ["thu", "muc", "folder", "directory", "ten", "la", "the", "named", "called"]
        while let f = rest.first, filler.contains(f) { rest.removeFirst() }
        let name = rest.joined(separator: " ")
        guard !name.isEmpty, !["tieng viet", "tieng anh", "vietnamese", "english"].contains(name) else { return nil }
        return name
    }

    /// "1", "một", "thứ hai", "số ba", "the third"… → 1…5.
    private func choiceNumber(_ words: [String]) -> Int? {
        guard words.count <= 5 else { return nil }
        let map: [String: Int] = ["1": 1, "mot": 1, "nhat": 1, "one": 1, "first": 1,
                                  "2": 2, "hai": 2, "nhi": 2, "two": 2, "second": 2,
                                  "3": 3, "ba": 3, "three": 3, "third": 3,
                                  "4": 4, "bon": 4, "tu": 4, "four": 4, "fourth": 4,
                                  "5": 5, "nam": 5, "five": 5, "fifth": 5]
        return words.lazy.compactMap { map[$0] }.first
    }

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
            switchDir(found[0])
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

    /// "Jarvis, on top / nổi lên": đưa cửa sổ chính lên trên cùng (kể cả khi đang thu nhỏ hoặc ẩn app).
    func bringToFront() {
        NSApp.unhide(nil)
        let win = NSApp.windows.first { $0.canBecomeMain && ($0.isVisible || $0.isMiniaturized) }
        if let win {
            if win.isMiniaturized { win.deminiaturize(nil) }
            win.makeKeyAndOrderFront(nil)
            win.orderFrontRegardless()   // macOS 14+ có thể từ chối activate khi app khác đang dùng: vẫn đưa cửa sổ lên trên
        }
        NSApp.activate(ignoringOtherApps: true)
        // Kích hoạt qua LaunchServices (như bấm icon trên Dock): macOS chuyển sang desktop (Space) đang chứa cửa sổ.
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.activates = true
        NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: cfg)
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

    /// Tìm lệnh có cách gọi riêng khớp với câu vừa nói (đã chuẩn hoá). Khớp nguyên câu; cụm ≥ 2 từ thì khớp cả khi nằm trong câu.
    private func personalMatch(_ n: String) -> String? {
        var best: (id: String, len: Int)?
        for (id, list) in personalPhrases {
            for p in list {
                let f = fold(p)
                guard !f.isEmpty else { continue }
                let hit = n == f || (f.split(separator: " ").count >= 2 && " \(n) ".contains(" \(f) "))
                if hit, f.count > (best?.len ?? 0) { best = (id, f.count) }
            }
        }
        return best?.id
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
        if typeText(text) != nil {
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
        confirmTrust()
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
        listener.stop()
        speaker.stop()
        session?.stop(); session = nil
        voiceServer.stop()
        voiceServer.cancelInstall()
        sttServer.stop()
        sttServer.cancelInstall()
    }

    func recheckVoice() { voiceServer.refreshInstalled(); if ttsEngine == .local { voiceServer.start() } }

    func testVoice() { speaker.stop(); speaker.speak(tr("Xin chào, tôi là JarvisTerminal.", "Hello, I am JarvisTerminal.")) }
}
