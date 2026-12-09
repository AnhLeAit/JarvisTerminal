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

@MainActor
@Observable
final class Brain {
    static let shared = Brain()

    // MARK: Trạng thái hiển thị
    var phase: Phase = .off
    var level: Float = 0
    var partial = ""
    var messages: [Message] = []
    var screenText = ""
    var styledRuns: [ANSI.Run] = []
    var sessionRunning = false
    var errorText: String?
    var deniedPane: String?   // Privacy_Microphone / Privacy_SpeechRecognition
    var showTerminal = false
    var manualInput = ""
    var heard = ""            // nội dung mic vừa nghe được (để xác nhận)
    var micInfo = ""
    var trustedDirs: [String] { didSet { defaults.set(trustedDirs, forKey: "trustedDirs") } }
    var ttsEngine: Speaker.Engine { didSet { defaults.set(ttsEngine.rawValue, forKey: "ttsEngine"); if ttsEngine == .local { voiceServer.refreshInstalled(); voiceServer.start() } } }
    var voiceStatus: VoiceServer.Status = .notInstalled
    var terminalAlpha: Double { didSet { defaults.set(terminalAlpha, forKey: "termAlpha") } }
    var flashes: [KeyFlash] = []
    var focusTick = 0          // tăng để đưa focus về terminal
    private var spaceCount = 0
    private var sessionGen = 0   // bỏ qua sự kiện muộn của phiên cũ
    private var spaceHandled = false
    private var spaceHolding = false
    private var holdTask: Task<Void, Never>?
    private var spaceIdle = false
    private var spaceTask: Task<Void, Never>?
    private var typed = 0      // số ký tự đang gõ dở ở dòng lệnh (0 = dòng trống / đang ở menu)

    // MARK: Cài đặt (lưu UserDefaults)
    var lang: Lang { didSet { defaults.set(lang.rawValue, forKey: "lang"); speaker.fallback = lang; listener.locale = lang.locale; listener.restart() } }
    var agent: Agent { didSet { defaults.set(agent.id, forKey: "agent") } }
    var customAgents: [Agent] {
        didSet {
            defaults.set(try? JSONEncoder().encode(customAgents), forKey: "customAgents")
            if !agents.contains(agent) { agent = .kiro }
        }
    }
    var agents: [Agent] { [.kiro, .claude] + customAgents }
    var muted: Bool { didSet { if muted { speaker.stop() } } }
    var volume: Double { didSet { defaults.set(volume, forKey: "volume"); speaker.volume = Float(volume); if volume > 0 && muted { muted = false } } }
    var maleVoice: Bool { didSet { defaults.set(maleVoice, forKey: "maleVoice"); speaker.preferMale = maleVoice } }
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
    private var workingTimer: Task<Void, Never>?
    private var decay: Timer?

    /// Icon loa theo mức âm lượng.
    var volumeSymbol: String {
        if muted || volume <= 0 { return "speaker.slash.fill" }
        return volume < 0.34 ? "speaker.wave.1.fill" : (volume < 0.67 ? "speaker.wave.2.fill" : "speaker.wave.3.fill")
    }

    var listeningEnabled: Bool { phase != .off }

    init() {
        lang = Lang(rawValue: defaults.string(forKey: "lang") ?? "") ?? .vi
        let custom = (defaults.data(forKey: "customAgents").flatMap { try? JSONDecoder().decode([Agent].self, from: $0) }) ?? []
        customAgents = custom
        let savedID = defaults.string(forKey: "agent") ?? "kiro"
        agent = ([Agent.kiro, .claude] + custom).first { $0.id == savedID } ?? .kiro
        rate = defaults.object(forKey: "rate") as? Double ?? 0.5
        workingDir = defaults.string(forKey: "cwd") ?? NSHomeDirectory()
        muted = false
        volume = defaults.object(forKey: "volume") as? Double ?? 1.0
        maleVoice = defaults.object(forKey: "maleVoice") as? Bool ?? true
        voicePitch = defaults.object(forKey: "voicePitch") as? Double ?? 0.86
        ttsEngine = Speaker.Engine(rawValue: defaults.string(forKey: "ttsEngine") ?? "") ?? (VoiceServer.installed ? .local : .system)
        trustedDirs = defaults.stringArray(forKey: "trustedDirs") ?? []
        terminalAlpha = defaults.object(forKey: "termAlpha") as? Double ?? 1.0
        speaker.rate = Float(rate)
        speaker.fallback = lang
        listener.locale = lang.locale
        speaker.preferMale = maleVoice
        speaker.pitch = Float(voicePitch)
        speaker.volume = Float(volume)
        wire()
        voiceStatus = voiceServer.status
        voiceServer.onStatus = { [weak self] st in Task { @MainActor in self?.voiceStatus = st } }
        speaker.useLocal = { [weak self] in self?.ttsEngine == .local && self?.voiceStatus == .ready }
        if ttsEngine == .local { voiceServer.start() }
        NotificationCenter.default.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: .main) { [weak self] _ in
            self?.voiceServer.stop()
        }
        // Space (khi không đang gõ chữ) = đọc kết quả gần nhất / dừng đọc.
        NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
            var swallow = false
            MainActor.assumeIsolated {
                guard let self else { return }
                if e.keyCode == 49 {
                    if e.type == .keyUp {
                        if self.spaceHandled { self.spaceHandled = false; self.spaceUp(); swallow = true }
                        return
                    }
                    guard e.window?.canBecomeMain == true, !(e.window?.firstResponder is NSText) else { return }
                    guard e.modifierFlags.intersection([.command, .control]).isEmpty else { return }
                    if e.isARepeat { swallow = self.spaceHandled; return }
                    self.flash("space")
                    // Đang gõ dở một dòng: Space là dấu cách. Option+Space luôn là "đọc / nói".
                    if !e.modifierFlags.contains(.option) && self.typed > 0 && self.session != nil { return }
                    self.spaceHandled = true
                    self.spaceDown()
                    swallow = true
                    return
                }
                guard e.type == .keyDown, e.window?.canBecomeMain == true, !(e.window?.firstResponder is NSText) else { return }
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
            if e.window?.canBecomeMain == true {
                MainActor.assumeIsolated {
                    if added.contains(.command) { self?.flash("⌘") }
                    if added.contains(.control) { self?.flash("⌃") }
                }
            }
            return e
        }
        decay = Timer.scheduledTimer(withTimeInterval: 1 / 30, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.phase == .speaking else { return }
                self.level *= 0.88
            }
        }
    }

    // MARK: Nối dây
    private func wire() {
        listener.onLevel = { [weak self] l in
            guard let self, self.phase == .listening || self.phase == .capturing else { return }
            self.level = self.level * 0.6 + l * 0.4
        }
        listener.onWake = { [weak self] in
            guard let self else { return }
            self.phase = .capturing
            self.partial = ""
            self.speaker.stop()
            NSSound(named: "Glass")?.play()
        }
        listener.onHeard = { [weak self] t in self?.heard = t }
        listener.onInfo = { [weak self] t in self?.micInfo = t }
        listener.onPartial = { [weak self] t in self?.partial = t }
        listener.onCommand = { [weak self] t in self?.handleCommand(t) }
        listener.onError = { [weak self] e in self?.errorText = e }

        speaker.onStart = { [weak self] in
            guard let self, self.phase != .off else { return }
            self.listener.stop()
            self.phase = .speaking
        }
        speaker.onPulse = { [weak self] in self?.level = Float.random(in: 0.5...1) }
        speaker.onFinish = { [weak self] in self?.speechFinished() }
    }

    private func speechFinished() {
        guard phase == .speaking else { return }
        level = 0
        phase = .listening
        listener.start()
    }

    // MARK: Micro
    func toggleListening() {
        if listeningEnabled {
            listener.stop()
            speaker.stop()
            phase = .off
            level = 0
        } else {
            startListening()
        }
    }

    /// Xin quyền Micro + Nhận dạng giọng nói (hiện hộp thoại của macOS lần đầu), rồi bắt đầu nghe.
    func startListening() {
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
    func launch(_ a: Agent) {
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
        // Chờ shell nạp xong cấu hình rồi mới gõ lệnh.
        focusTick += 1
        let cmd = (a.id == "kiro" && trusted) ? "\(a.command) chat --trust-workspace" : a.command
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
        spaceCount = 0
        spaceTask?.cancel()
    }

    private func onPTY(_ ev: PTYSession.Event, gen: Int) {
        guard gen == sessionGen else { return }
        switch ev {
        case .screen(let s):
            screenText = s
            armWorkingTimeout()
        case .styled(let t):
            styledRuns = ANSI.parse(t)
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
    private func deliver(_ text: String) {
        if phase == .off { return }
        if muted { if phase == .working { phase = .listening }; return }
        let tail = text.split(separator: "\n").suffix(6).joined(separator: "\n")
        if phase == .capturing { pendingSpeech.append(tail); return }
        say(tail)
    }

    private func say(_ text: String) {
        speaker.speak(text)
    }

    /// Nhấn xuống Space: nếu giữ quá 0,3s thì chuyển sang ghi âm (push-to-talk).
    private func spaceDown() {
        holdTask?.cancel()
        holdTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled, let self else { return }
            self.spaceHolding = true
            self.startPushToTalk()
        }
    }

    /// Thả Space: nếu đang ghi âm thì chốt lệnh, nếu chỉ là chạm nhanh thì xử lý nhấn 1/2/3 lần.
    private func spaceUp() {
        holdTask?.cancel()
        if spaceHolding {
            spaceHolding = false
            listener.endHold()
        } else {
            spaceKey()
        }
    }

    private func startPushToTalk() {
        guard phase != .off else {
            errorText = tr("Mic đang tắt. Bật mic để dùng giữ Space.", "Mic is off. Turn it on to hold Space to talk.")
            return
        }
        spaceCount = 0; spaceTask?.cancel()
        speaker.stop()
        listener.forceCapture(hold: true)
    }

    /// Phím Space (khi không đang gõ dở), nhận diện theo số lần nhấn liên tiếp (<0,35s):
    /// - Đang đọc: 1 = tạm dừng/tiếp tục, 2 = bỏ qua dòng này, 3 = huỷ đọc.
    /// - Không đọc: 1-2 = đọc 6 dòng cuối, 3 = đọc 3 dòng cuối.
    func spaceKey() {
        if spaceCount == 0 { spaceIdle = !speaker.isSpeaking }
        spaceCount += 1
        spaceTask?.cancel()
        if spaceCount >= 3 { resolveSpace(); return }
        spaceTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(350))
            guard !Task.isCancelled else { return }
            self?.resolveSpace()
        }
    }

    private func resolveSpace() {
        spaceTask?.cancel()
        let n = spaceCount
        spaceCount = 0
        if spaceIdle {
            let t = screenTail(n >= 3 ? 3 : 6)
            if !t.isEmpty { say(t) } else { repeatLast() }
            return
        }
        switch n {
        case 1: speaker.togglePause()
        case 2: speaker.skip()
        default: speaker.stop()
        }
    }

    /// Nút "đọc": đang đọc thì dừng, ngược lại đọc vài dòng cuối của terminal.
    func toggleRead() {
        if speaker.isSpeaking { speaker.stop(); return }
        let t = screenTail(6)
        if !t.isEmpty { say(t) } else { repeatLast() }
    }

    /// Vài dòng cuối có nội dung của màn hình; dòng đang chọn (❯) được đánh dấu.
    func screenTail(_ n: Int) -> String {
        let deco = CharacterSet(charactersIn: "─━│┃╭╮╰╯┌┐└┘❯›>●⏺•·*|").union(.whitespaces)
        var out: [String] = []
        for raw in screenText.split(separator: "\n", omittingEmptySubsequences: true) {
            let l = raw.trimmingCharacters(in: .whitespaces)
            guard l.contains(where: { $0.isLetter || $0.isNumber }) else { continue }
            let low = l.lowercased()
            if low.contains("esc to interrupt") || low.contains("ctrl+") { continue }
            let body = l.trimmingCharacters(in: deco)
            let selected = l.hasPrefix("❯") || l.hasPrefix("›") || l.hasPrefix("> ") && !l.hasPrefix("> /")
            out.append(selected ? tr("Đang chọn: \(body)", "Selected: \(body)") : body)
        }
        return out.suffix(n).joined(separator: "\n")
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

        if short, any(["stop", "dung", "im lang", "be quiet", "silence", "shut up"]) { speaker.stop(); return }
        if short, any(["tieng viet", "vietnamese"]) {
            lang = .vi; say("Đã chuyển sang tiếng Việt."); return
        }
        if short, any(["tieng anh", "english"]) {
            lang = .en; say("Switched to English."); return
        }
        if short, any(["doc lai", "nhac lai", "repeat", "read again", "say again"]) { repeatLast(); return }
        if short, any(["dong phien", "close session", "end session"]) { closeSession(); return }
        if words.count <= 2, session != nil {
            let w = Set(words)
            if !w.isDisjoint(with: ["up", "len"]) { key([27, 91, 65]); return }
            if !w.isDisjoint(with: ["down", "xuong"]) { key([27, 91, 66]); return }
            if !w.isDisjoint(with: ["left", "trai"]) { key([27, 91, 68]); return }
            if !w.isDisjoint(with: ["right", "phai"]) { key([27, 91, 67]); return }
            if !w.isDisjoint(with: ["tab"]) { key([9]); return }
            if !w.isDisjoint(with: ["escape", "esc", "huy"]) { key([27]); typed = 0; return }
            if !w.isDisjoint(with: ["enter", "ok"]) || n == "xac nhan" || n == "dong y" { key([13]); typed = 0; return }
        }
        if let a = openTarget(n) { launch(a); return }

        sendToCLI(text)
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
    }

    func recheckVoice() { voiceServer.refreshInstalled(); if ttsEngine == .local { voiceServer.start() } }

    func testVoice() { speaker.stop(); speaker.speak(tr("Xin chào, tôi là JarvisTerminal.", "Hello, I am JarvisTerminal.")) }
}
