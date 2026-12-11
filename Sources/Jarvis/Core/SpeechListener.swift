import AVFoundation
import AppKit
import Speech
import Foundation

/// Nhật ký chẩn đoán mic (~/Library/Logs/JarvisTerminal/listener.log): mức âm, lúc ghi / chốt lệnh, kết quả nhận dạng.
enum ListenLog {
    private static let q = DispatchQueue(label: "listener.log")
    static let url: URL = {
        let d = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Logs/JarvisTerminal")
        try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        return d.appendingPathComponent("listener.log")
    }()
    static func write(_ s: String) {
        let line = "\(Date().formatted(.iso8601.time(includingFractionalSeconds: true))) \(s)\n"
        q.async {
            if let h = try? FileHandle(forWritingTo: url) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
            else { try? Data(line.utf8).write(to: url) }
        }
    }
}

/// Nghe liên tục: chờ wake word "Jarvis/Javis", sau đó thu lệnh đến khi im lặng.
/// Không gắn với MainActor; mọi trạng thái chỉ chạm trên main queue (trừ `request`).
final class SpeechListener {
    var locale: Locale = Lang.vi.locale
    var onLevel: ((Float) -> Void)?
    var onWake: (() -> Void)?
    var onPartial: ((String) -> Void)?
    var onCommand: ((String) -> Void)?
    var onError: ((String) -> Void)?
    var onHeard: ((String) -> Void)?      // mọi thứ nghe được (kể cả chưa có wake word)
    var onInfo: ((String) -> Void)?       // thông tin thiết bị / bộ nhận dạng
    /// Lệnh rõ ràng được chạy cả khi không nói "Jarvis" (vd "Open Kiro"). Trả về câu lệnh nếu khớp.
    var directCommand: ((String) -> String?)?
    /// Đang đọc mà mic vẫn mở (ngắt lời bằng giọng): mic nghe cả tiếng loa, nên wake word phải qua bộ lọc tiếng vọng.
    var bargeIn = false
    /// Trả về false nếu câu nghe được chỉ là tiếng vọng của chính giọng đọc.
    var acceptBargeIn: ((String) -> Bool)?
    /// Tiếng Việt qua PhoWhisper (offline): wake word vẫn nghe liên tục bằng bộ nhận dạng offline của Apple,
    /// còn câu lệnh sau "Jarvis" được ghi âm (PCM float32, 16 kHz, mono) rồi giao cho hàm này. nil = dùng Apple cho cả câu lệnh.
    var transcribe: ((Data) async -> String?)?
    /// Câu đã là một lệnh trọn vẹn (vd "phóng to", "lại đây")? Có thì chạy luôn, không chờ người dùng im lặng.
    var isComplete: ((String) -> Bool)?
    private var earlyBusy = false
    /// Tiếng Việt (PhoWhisper): nghe cả tên gọi "Jarvis" bằng PhoWhisper, không dùng bộ nhận dạng tiếng Anh của Apple.
    /// Mic chia tiếng nói thành từng đoạn (ngắt khi im ~0,7 giây), mỗi đoạn gửi PhoWhisper; đoạn có tên gọi thì đánh thức.
    private var phoWake: Bool { transcribe != nil }
    private var segFrom: Int?            // mẫu (16 kHz) bắt đầu đoạn đang nói (main)
    private var segBusy = false
    /// Jarvis đang đọc? Đoạn thu trong lúc đọc (cả 0,8 giây sau) là tiếng vọng: không chạy làm lệnh không cần "Jarvis".
    var isSpeaking: (() -> Bool)?
    private var speakingAt = Date.distantPast
    private var segEcho = false
    private var segTimer: Timer?
    /// Phần lệnh đã nghe trong đoạn có tên gọi (vd "Jarvis phóng…" rồi ngừng): ghép vào trước câu lệnh ghi tiếp.
    private var recordPrefix = ""
    private var earlyAt = Date.distantPast
    /// UID micro người dùng chọn trong Cài đặt; nil = theo micro mặc định của macOS.
    var preferredMicUID: String?
    /// Micro đang dùng (gọi mỗi lần mở mic).
    var onDevice: ((AudioInput?) -> Void)?

    private let pcmFormat = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false)!
    private var converter: AVAudioConverter?
    private var ring: [Float] = []          // ~1,5 giây gần nhất (lock): giữ phần lệnh nói liền sau "Jarvis"
    private var recording: [Float]?         // đang ghi câu lệnh (lock)
    private var totalSamples = 0            // tổng số mẫu 16 kHz đã thu (lock)
    private var requestStart = 0            // totalSamples lúc mở phiên nhận dạng hiện tại (lock): mốc thời gian của Apple
    private var recordStart = Date()
    private var recordTimer: Timer?

    private var engine = AVAudioEngine()
    private var configObserver: NSObjectProtocol?
    private var recognizer: SFSpeechRecognizer?
    private var task: SFSpeechRecognitionTask?
    private let lock = NSLock()
    private var request: SFSpeechAudioBufferRecognitionRequest?

    private var gen = 0
    private var running = false
    private(set) var capturing = false
    private var lastCmd = ""
    private var lastLogged = ""
    private var manual = false
    private var hold = false      // nhấn-giữ-để-nói: không tự chốt khi im lặng
    private var holdPrefix = ""   // giữ Space: phần lệnh của các lượt nhận dạng trước (bộ nhận dạng tự kết thúc lượt khi ngừng nói)
    private var silenceTimer: Timer?
    private var restartTimer: Timer?
    /// Tự phục hồi: bộ nhận dạng (nhất là on-device) đôi khi báo lỗi liên tục (vd 209) hoặc treo không trả kết quả.
    var onRecovered: (() -> Void)?
    /// Bộ nhận dạng của Apple báo 201 "Siri and Dictation are disabled": phải bật Đọc chính tả trong Cài đặt hệ thống.
    /// true = đang chờ người dùng bật; false = đã bật lại (nghe được bình thường).
    var onDictationOff: ((Bool) -> Void)?
    private var dictationOff = false
    private var errorStreak = 0          // số lỗi liên tiếp chưa có kết quả nào xen giữa
    private var lastActivity = Date()    // lần cuối bộ nhận dạng trả về gì đó (main queue)
    private var loudAt = Date.distantPast   // lần cuối mic nghe thấy tiếng đủ lớn (ghi từ audio thread, có lock)
    /// Mức tiếng ồn nền (chỉ đọc / ghi trên audio thread). Ngưỡng "có tiếng nói" đặt cao hơn mức này: phòng có quạt,
    /// điều hoà, màn hình rè… thì lượt ghi lệnh vẫn biết lúc người dùng đã nói xong (trước đây ngưỡng cố định 0,2
    /// khiến tiếng ồn bị coi là đang nói, lượt ghi kéo tới 20 giây và lệnh không chạy).
    private var noiseFloor: Float = 0.05
    /// Độ to trung bình ngắn (~0,3 giây) để biết lúc người dùng nói xong khi phòng có tiếng nền (lock).
    private var shortAvg: Float = 0
    private var statMax: Float = 0, statSum: Float = 0, statN = 0, statAt = Date()   // thống kê mức âm mỗi giây (audio thread)
    private var watchdog: Timer?
    /// false khi đang lỗi liên tục hoặc có tiếng nói mà bộ nhận dạng im lặng quá lâu (treo).
    var healthy: Bool { errorStreak == 0 && !stalled }
    private var stalled: Bool {
        lock.lock(); let loud = loudAt; let rec = recording != nil; lock.unlock()
        if rec || phoWake { return false }   // PhoWhisper: không dùng bộ nhận dạng của Apple
        return Date().timeIntervalSince(loud) < 6 && Date().timeIntervalSince(lastActivity) > 8
    }

    /// Xin quyền Nhận dạng giọng nói rồi Micro. macOS chỉ hiện hộp thoại khi chưa từng hỏi (notDetermined):
    /// đã cho phép thì trả về ngay, đã từ chối thì báo để app hiện nút "Cấp quyền" (không hỏi lại).
    static func requestAuthorization(_ done: @escaping (Bool, String?) -> Void) {
        func mic() {
            switch AVCaptureDevice.authorizationStatus(for: .audio) {
            case .authorized: DispatchQueue.main.async { done(true, nil) }
            case .notDetermined:
                AVCaptureDevice.requestAccess(for: .audio) { ok in
                    DispatchQueue.main.async { done(ok, ok ? nil : "microphone") }
                }
            default: DispatchQueue.main.async { done(false, "microphone") }
            }
        }
        switch SFSpeechRecognizer.authorizationStatus() {
        case .authorized: mic()
        case .notDetermined:
            SFSpeechRecognizer.requestAuthorization { status in
                if status == .authorized { mic() } else { DispatchQueue.main.async { done(false, "speech") } }
            }
        default: DispatchQueue.main.async { done(false, "speech") }
        }
    }

    // MARK: Điều khiển
    func start() {
        guard !running else { return }
        running = true
        // Dựng engine mới mỗi lần mở mic: đổi micro (Bluetooth / jack / USB / có sẵn) không bị dính định dạng của micro cũ.
        if let configObserver { NotificationCenter.default.removeObserver(configObserver) }
        configObserver = nil
        engine = AVAudioEngine()
        let input = engine.inputNode
        let device = AudioDevices.resolve(uid: preferredMicUID)
        if let device, preferredMicUID?.isEmpty == false, let unit = input.audioUnit {
            AudioDevices.use(device.id, on: unit)
        }
        onDevice?(device)
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            running = false
            onError?("Không tìm thấy micro / No input device")
            return
        }
        ListenLog.write("start mic=\(device?.name ?? "default") \(Int(format.sampleRate))Hz ch=\(format.channelCount) locale=\(locale.identifier) phowhisper=\(transcribe != nil)")
        onInfo?([device.map { "\($0.name) · \($0.kindLabel(true))" }, "\(Int(format.sampleRate)) Hz", locale.identifier]
                    .compactMap { $0 }.joined(separator: " · "))
        configObserver = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
            guard let self, self.running else { return }
            // macOS báo "đổi cấu hình" cả ngay sau khi chính engine vừa chạy (đặt micro, bật tap). Dựng lại mỗi lần
            // như vậy tạo vòng lặp tắt / bật mic liên tục (đèn báo micro nhấp nháy). Chỉ dựng lại khi micro hoặc
            // định dạng thật sự đổi; nếu không, engine dừng thì chạy tiếp, còn chạy thì bỏ qua.
            let now = AudioDevices.resolve(uid: self.preferredMicUID)
            let fmt = self.engine.inputNode.outputFormat(forBus: 0)
            let same = now?.uid == device?.uid && fmt.sampleRate == format.sampleRate && fmt.channelCount == format.channelCount
            if same {
                if !self.engine.isRunning { try? self.engine.start() }
                return
            }
            self.stop()
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.start() }
        }
        converter = AVAudioConverter(from: format, to: pcmFormat)
        input.removeTap(onBus: 0)
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buf, _ in
            guard let self else { return }
            self.lock.lock(); self.request?.append(buf); self.lock.unlock()
            if self.transcribe != nil { self.collect(buf) }
            if let ch = buf.floatChannelData?[0] {
                let n = Int(buf.frameLength)
                var sum: Float = 0
                for i in 0..<n { sum += ch[i] * ch[i] }
                let rms = n > 0 ? (sum / Float(n)).squareRoot() : 0
                let lvl = min(1, rms * 9)
                // Nền ồn: hạ nhanh theo khoảng lặng giữa các từ, tăng rất chậm (~10 giây) khi ồn kéo dài.
                let floor = self.noiseFloor
                self.noiseFloor = lvl < floor ? floor * 0.8 + lvl * 0.2 : floor * 0.998 + lvl * 0.002
                let gate = max(0.2, min(0.6, floor * 1.8 + 0.06))
                self.lock.lock(); self.shortAvg = self.shortAvg * 0.93 + lvl * 0.07; self.lock.unlock()
                if lvl > gate { self.lock.lock(); self.loudAt = Date(); self.lock.unlock() }
                self.statMax = max(self.statMax, lvl); self.statSum += lvl; self.statN += 1
                if Date().timeIntervalSince(self.statAt) >= 1 {
                    ListenLog.write(String(format: "level max %.2f avg %.2f floor %.2f gate %.2f", self.statMax, self.statSum / Float(max(1, self.statN)), self.noiseFloor, gate))
                    self.statMax = 0; self.statSum = 0; self.statN = 0; self.statAt = Date()
                }
                DispatchQueue.main.async { self.onLevel?(lvl) }
            }
        }
        engine.prepare()
        do { try engine.start() } catch {
            running = false
            onError?("Mic: \(error.localizedDescription)")
            return
        }
        beginRecognition()
        watchdog?.invalidate()
        watchdog = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in
            guard let self, self.running, !self.capturing, self.stalled else { return }
            // Có tiếng (cả tiếng ồn nền) mà bộ nhận dạng không trả gì: chỉ mở lại phiên nhận dạng.
            // Không dựng lại audio engine: tắt / bật mic làm đèn báo micro của macOS nhấp nháy, và mic vẫn đang chạy tốt
            // (có tiếng thu được nghĩa là tap vẫn nhận âm thanh).
            self.beginRecognition()
        }
    }

    /// Dựng lại toàn bộ (audio engine + phiên nhận dạng). `capture`: xong thì nghe lệnh ngay, không cần "Jarvis".
    func reset(capture: Bool = false) {
        guard running else { return }
        stop()
        let g = gen
        lastActivity = Date()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
            guard let self, self.gen == g, !self.running else { return }     // người dùng đã tắt / bật mic trong lúc chờ
            self.start()
            if capture { self.forceCapture() }
        }
    }

    func stop() {
        running = false
        segTimer?.invalidate(); segTimer = nil
        segFrom = nil
        watchdog?.invalidate(); watchdog = nil
        capturing = false
        silenceTimer?.invalidate(); restartTimer?.invalidate(); recordTimer?.invalidate()
        lock.lock(); recording = nil; ring = []; lock.unlock()
        gen += 1
        task?.cancel(); task = nil
        lock.lock(); request?.endAudio(); request = nil; lock.unlock()
        if engine.isRunning { engine.stop() }
        engine.inputNode.removeTap(onBus: 0)
        onLevel?(0)
    }

    func restart() {
        guard running else { return }
        capturing = false
        manual = false
        silenceTimer?.invalidate(); recordTimer?.invalidate()
        lock.lock(); recording = nil; lock.unlock()
        beginRecognition()
    }

    /// Bắt đầu thu lệnh ngay (nhấn vào quả cầu), không cần wake word.
    func forceCapture(hold: Bool = false) {
        guard running else { return }
        self.hold = hold
        holdPrefix = ""
        if transcribe != nil { startRecording(keepRecent: false); return }
        beginRecognition()
        capturing = true
        manual = true
        lastCmd = ""
        onWake?()
        armSilence(6)
    }

    func finishNow() { if capturing { finishCapture() } }

    /// Thả phím: chờ một chút cho từ cuối được nhận dạng rồi chốt lệnh.
    func endHold() {
        hold = false
        silenceTimer?.invalidate()
        silenceTimer = Timer.scheduledTimer(withTimeInterval: 0.7, repeats: false) { [weak self] _ in self?.finishNow() }
    }

    // MARK: Nhận dạng
    private func beginRecognition() {
        gen += 1
        let g = gen
        task?.cancel(); task = nil
        lock.lock(); request?.endAudio(); request = nil; lock.unlock()
        restartTimer?.invalidate()
        guard running else { return }
        if phoWake { startSegments(); return }
        segTimer?.invalidate(); segTimer = nil

        guard let rec = SFSpeechRecognizer(locale: locale), rec.isAvailable else {
            onError?("Speech recognizer not available for \(locale.identifier)")
            return
        }
        // Chỉ nhận dạng trên máy (offline), không bao giờ gửi giọng nói lên máy chủ Apple.
        guard rec.supportsOnDeviceRecognition else {
            onError?("Chưa tải ngôn ngữ nhận dạng offline: System Settings → Keyboard → Dictation → Languages (\(locale.identifier)) / Offline speech language not installed")
            return
        }
        recognizer = rec
        let req = SFSpeechAudioBufferRecognitionRequest()
        req.shouldReportPartialResults = true
        req.contextualStrings = ["Jarvis", "Javis", "Kiro", "Claude", "Enter", "Escape", "Tab"]
        if #available(macOS 13, *) { req.addsPunctuation = true }
        req.requiresOnDeviceRecognition = true
        lastActivity = Date()
        lock.lock(); request = req; requestStart = totalSamples; lock.unlock()

        task = rec.recognitionTask(with: req) { [weak self] result, error in
            let text = result?.bestTranscription.formattedString
            let final = result?.isFinal ?? false
            // Thời điểm kết thúc từ "Jarvis" (giây, tính từ đầu phiên) để cắt bỏ nó khỏi bản ghi gửi PhoWhisper.
            var wakeEnd: TimeInterval?
            if let segs = result?.bestTranscription.segments {
                var acc = ""
                for sg in segs {
                    acc += (acc.isEmpty ? "" : " ") + sg.substring
                    if WakeWord.split(acc).found { if sg.timestamp + sg.duration > 0 { wakeEnd = sg.timestamp + sg.duration }; break }
                }
            }
            let ns = error as NSError?
            let failed = error != nil
            // 1110: không có tiếng nói; 301/216: bị huỷ / làm mới; 209: lỗi tạm của kAFAssistantErrorDomain; đều bình thường.
            let benign: Set<Int> = [1110, 301, 216, 203, 209]
            let off = ns?.code == 201
            let errText = (ns != nil && !off && !benign.contains(ns!.code)) ? "\(ns!.localizedDescription) (\(ns!.code))" : nil
            DispatchQueue.main.async {
                guard let self else { return }
                self.lastActivity = Date()
                if off {
                    if !self.dictationOff { self.dictationOff = true; ListenLog.write("apple: Siri and Dictation are disabled (201)"); self.onDictationOff?(true) }
                } else if let text, !text.isEmpty, self.dictationOff {
                    self.dictationOff = false; self.onDictationOff?(false)
                }
                if errText != nil {
                    self.errorStreak += 1
                } else if let text, !text.isEmpty, self.errorStreak > 0 {
                    self.errorStreak = 0
                    self.onRecovered?()
                }
            }
            DispatchQueue.main.async {
                if let errText { self?.onError?(errText) }
                self?.handle(text: text, final: final, failed: failed, gen: g, wakeEnd: wakeEnd)
            }
        }
        // Phiên nhận dạng có giới hạn thời gian: làm mới định kỳ khi đang chờ wake word.
        restartTimer = Timer.scheduledTimer(withTimeInterval: 50, repeats: true) { [weak self] _ in
            guard let self, self.running, !self.capturing else { return }
            self.beginRecognition()
        }
    }

    private func handle(text: String?, final: Bool, failed: Bool, gen g: Int, wakeEnd: TimeInterval? = nil) {
        guard g == gen, running else { return }
        if let text {
            let (foundWake, wakeCmd) = WakeWord.split(text)
            // Tiếng Việt qua PhoWhisper: bộ nhận dạng tiếng Anh của Apple chỉ dùng để bắt chữ "Jarvis"; câu tiếng Việt
            // nó ghi ra thành chữ tiếng Anh vô nghĩa ("Chocolate", "Koi Chowk"…), nên không hiện lên màn hình.
            if !text.isEmpty, transcribe == nil || foundWake || capturing { onHeard?(transcribe == nil ? text : "Jarvis") }
            if !capturing, text != lastLogged { lastLogged = text; ListenLog.write("apple hears: \(text.suffix(80))") }
            if final || foundWake { ListenLog.write("apple\(final ? " final" : "") wake=\(foundWake) capturing=\(capturing): \(text)") }
            if !capturing, !foundWake, !manual, let cmd = directCommand?(text) {
                capturing = true
                lastCmd = cmd
                finishCapture()
                return
            }
            let found = foundWake || manual
            var cmd = manual ? (foundWake ? wakeCmd : text.trimmingCharacters(in: .whitespaces)) : wakeCmd
            if !holdPrefix.isEmpty { cmd = cmd.isEmpty ? holdPrefix : holdPrefix + " " + cmd }
            if !capturing, found, bargeIn, !manual, acceptBargeIn?(text) == false {
                beginRecognition()      // tiếng vọng: bỏ transcript này, nghe lại từ đầu
                return
            }
            if !capturing, found, transcribe != nil {
                startRecording(keepRecent: true, wakeEnd: wakeEnd)   // câu lệnh tiếng Việt: ghi âm cho PhoWhisper
                return
            }
            if !capturing, found {
                capturing = true
                lastCmd = ""
                onWake?()
            }
            if capturing, found {
                if cmd != lastCmd { lastCmd = cmd; onPartial?(cmd) }
                // Đã nghe ra một lệnh trọn vẹn: chạy luôn (giữ ⌘ để nói thì chờ thả phím).
                if !hold, !cmd.isEmpty, isComplete?(cmd) == true {
                    ListenLog.write("early (apple): \(cmd)")
                    finishCapture()
                    return
                }
                armSilence(cmd.isEmpty ? 6 : 1.7)
            }
            if final {
                if capturing, hold { continueHold(); return }
                if capturing { finishCapture() } else { beginRecognition() }
                return
            }
        }
        if failed, dictationOff, !capturing {
            // Đọc chính tả đang tắt: không dựng lại audio engine liên tục (làm đèn mic nhấp nháy), chỉ thử lại thưa
            // để tự chạy tiếp ngay khi người dùng bật Đọc chính tả.
            DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in
                guard let self, self.gen == g, self.running, !self.capturing else { return }
                self.beginRecognition()
            }
            return
        }
        if failed {
            if capturing, hold {
                // Đang giữ Space mà bộ nhận dạng báo lỗi / hết lượt (vd im lặng): nghe tiếp, chưa chốt.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
                    guard let self, self.gen == g, self.running, self.capturing, self.hold else { return }
                    self.continueHold()
                }
            } else if capturing { finishCapture() } else if errorStreak >= 2 {
                reset()         // lỗi lặp lại: dựng lại cả audio engine
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                    guard let self, self.gen == g, self.running, !self.capturing else { return }
                    self.beginRecognition()
                }
            }
        }
    }

    /// Giữ Space: lượt nhận dạng vừa kết thúc nhưng phím vẫn đang giữ. Giữ phần đã nghe, mở lượt mới nghe tiếp.
    private func continueHold() {
        holdPrefix = lastCmd
        beginRecognition()
    }

    private func armSilence(_ seconds: TimeInterval) {
        silenceTimer?.invalidate()
        if hold { return }
        silenceTimer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in
            self?.finishCapture()
        }
    }

    private func finishCapture() {
        silenceTimer?.invalidate()
        guard capturing else { return }
        lock.lock(); let isRecording = recording != nil; lock.unlock()
        if isRecording {
            lock.lock(); let loud = loudAt; lock.unlock()
            finishRecording(spoke: loud > recordStart.addingTimeInterval(-1.5)); return
        }
        capturing = false
        manual = false
        hold = false
        holdPrefix = ""
        let cmd = lastCmd
        lastCmd = ""
        ListenLog.write("command (apple): \(cmd)")
        beginRecognition()      // phiên mới, xoá sạch transcript cũ
        onCommand?(cmd)
    }

    // MARK: Ghi câu lệnh cho PhoWhisper

    /// Chuyển buffer mic sang 16 kHz mono, giữ ~1,5 giây gần nhất và nối vào bản ghi nếu đang ghi (audio thread).
    private func collect(_ buf: AVAudioPCMBuffer) {
        guard let converter else { return }
        let cap = AVAudioFrameCount(Double(buf.frameLength) * 16000 / buf.format.sampleRate) + 32
        guard let out = AVAudioPCMBuffer(pcmFormat: pcmFormat, frameCapacity: cap) else { return }
        var fed = false
        var err: NSError?
        converter.convert(to: out, error: &err) { _, st in
            if fed { st.pointee = .noDataNow; return nil }
            fed = true; st.pointee = .haveData; return buf
        }
        guard err == nil, let ch = out.floatChannelData?[0], out.frameLength > 0 else { return }
        let samples = UnsafeBufferPointer(start: ch, count: Int(out.frameLength))
        lock.lock()
        ring.append(contentsOf: samples)
        totalSamples += samples.count
        // ~12 giây gần nhất: đủ cho một đoạn nói (chế độ PhoWhisper nghe tên gọi) và phần nói liền sau "Jarvis".
        if ring.count > 192000 { ring.removeFirst(ring.count - 192000) }
        recording?.append(contentsOf: samples)
        lock.unlock()
    }

    /// Bắt đầu ghi câu lệnh. `keepRecent`: lấy cả phần vừa nói liền sau "Jarvis" (vd "Jarvis, mở Kiro") từ bộ đệm.
    /// Cắt ngay sau từ "Jarvis" theo mốc thời gian của Apple; không có mốc thì lấy 0,5 giây gần nhất
    /// (PhoWhisper không biết chữ "Jarvis" và hay nghe thành chữ khác, nên không được để nó lọt vào bản ghi).
    private func startRecording(keepRecent: Bool, wakeEnd: TimeInterval? = nil, fromSample: Int? = nil) {
        task?.cancel(); task = nil                    // tạm nghỉ bộ nhận dạng wake word trong lúc ghi
        lock.lock(); request?.endAudio(); request = nil
        if keepRecent {
            let ringStart = totalSamples - ring.count
            // Không có mốc: lấy 0,25 giây trước lúc nghe ra "Jarvis" (0,5 giây thì lọt đuôi chữ, PhoWhisper nghe thành "hãy nói").
            let cut = wakeEnd.map { requestStart + Int($0 * 16000) } ?? (totalSamples - 4000)
            let from = min(ring.count, max(0, cut - ringStart))
            recording = Array(ring[from...])
        } else if let fromSample {
            let ringStart = totalSamples - ring.count
            recording = Array(ring[min(ring.count, max(0, fromSample - ringStart))...])
        } else {
            recording = []
        }
        lock.unlock()
        restartTimer?.invalidate()
        gen += 1
        capturing = true
        lastCmd = ""
        recordStart = Date()
        if let fromSample {
            // Bản ghi bắt đầu từ trước (phần đã nói sau "Jarvis"): lùi mốc thời gian cho khớp.
            lock.lock(); let back = Double(totalSamples - fromSample) / 16000; lock.unlock()
            recordStart = recordStart.addingTimeInterval(-max(0, back))
        }
        ListenLog.write("record start keepRecent=\(keepRecent) hold=\(hold) wakeEnd=\(wakeEnd.map { String($0) } ?? "nil")")
        onWake?()
        onPartial?("…")
        // Chốt khi đã nói rồi im ~1,2 giây; chưa nói gì sau 6 giây thì thôi; tối đa 20 giây. Giữ phím thì chờ thả phím.
        recordTimer?.invalidate()
        var released: Date?
        var peak: Float = 0              // độ to trung bình lớn nhất của giọng người dùng trong lượt này
        var voiceAt = Date()             // lần cuối giọng còn to (≥ một nửa đỉnh)
        recordTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
            guard let self, self.capturing else { return }
            if self.hold {
                // Giữ ⌘ để nói: nếu sự kiện thả phím bị lỡ (cửa sổ mất focus đúng lúc thả), tự chốt khi ⌘ đã thả thật.
                if NSEvent.modifierFlags.contains(.command) { released = nil; if Date().timeIntervalSince(self.recordStart) < 60 { return } }
                else if released == nil { released = Date(); return }
                else if Date().timeIntervalSince(released!) < 0.6 { return }
                self.hold = false
                self.finishRecording(spoke: true)
                return
            }
            self.lock.lock(); let loud = self.loudAt; self.lock.unlock()
            let now = Date()
            let elapsed = now.timeIntervalSince(self.recordStart)
            // Bỏ qua 0,7 giây đầu: tiếng "ting" báo bắt đầu nghe và đuôi chữ "Jarvis" không phải là lệnh (trước đây chúng
            // bị coi là đã nói, nên nói "Jarvis", ngừng một nhịp rồi mới nói lệnh thì app đã chốt, gửi PhoWhisper đoạn trống).
            let started = loud > self.recordStart.addingTimeInterval(0.7)
            self.lock.lock(); let avg = self.shortAvg; self.lock.unlock()
            if elapsed > 0.9 { self.checkEarly(now) }
            if started, elapsed > 0.7 {
                peak = max(peak, avg)
                if avg >= max(0.12, peak * 0.5) { voiceAt = now }
            }
            if started {
                // Giọng đã tụt dưới một nửa mức to nhất 1 giây (còn lại chỉ là tiếng nền): đã nói xong.
                if peak > 0.15, now.timeIntervalSince(voiceAt) > 1.0, elapsed > 1.2 { self.finishRecording(spoke: true); return }
                // Phòng có tiếng nền liên tục (video, nhạc, người nói chuyện) thì không biết lúc nào nói xong: tối đa 12 giây (giữ ⌘ để nói dài hơn).
                if (now.timeIntervalSince(loud) > 1.2 && elapsed > 0.8) || elapsed > 12 { self.finishRecording(spoke: true) }
            } else if keepRecent {
                // Không nói thêm sau "Jarvis": lệnh ngắn nói liền một hơi đã nằm trọn trong phần đã ghi ("Jarvis dừng").
                if elapsed > 2 { self.finishRecording(spoke: loud > self.recordStart.addingTimeInterval(-1.5)) }
            } else if elapsed > 6 {
                self.finishRecording(spoke: false)
            }
        }
    }

    // MARK: Tên gọi qua PhoWhisper

    private func startSegments() {
        segFrom = nil
        lastActivity = Date()
        guard segTimer == nil else { return }
        segTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in self?.segmentTick() }
    }

    /// Mỗi 0,1 giây: bắt đầu một đoạn khi có tiếng nói, kết thúc khi im ~0,7 giây (tối đa 8 giây) rồi gửi PhoWhisper.
    private func segmentTick() {
        guard running, phoWake, !capturing else { segFrom = nil; return }
        lastActivity = Date()
        if isSpeaking?() == true { speakingAt = Date() }
        let echo = Date().timeIntervalSince(speakingAt) < 0.8
        lock.lock(); let loud = loudAt; let total = totalSamples; let ringCount = ring.count; lock.unlock()
        let now = Date()
        let voice = now.timeIntervalSince(loud) < 0.2
        guard let from = segFrom else {
            if voice { segFrom = max(total - 6400, total - ringCount); segEcho = echo }   // lấy cả 0,4 giây trước khi to tiếng
            return
        }
        if echo { segEcho = true }
        let len = total - from
        guard (now.timeIntervalSince(loud) > 0.7 && len > 8000) || len > 16000 * 8 else {
            if !voice, len > 8000, now.timeIntervalSince(loud) > 0.7 { segFrom = nil }
            return
        }
        segFrom = nil
        let tainted = segEcho
        guard !segBusy, let transcribe else { return }      // đoạn trước còn đang nhận dạng: bỏ đoạn này
        lock.lock()
        let ringStart = totalSamples - ring.count
        let a = min(ring.count, max(0, from - ringStart))
        let samples = Array(ring[a...])
        lock.unlock()
        guard samples.count > 4800 else { return }
        segBusy = true
        let g = gen
        let data = samples.withUnsafeBufferPointer { Data(buffer: $0) }
        Task { [weak self] in
            let text = await transcribe(data)
            await MainActor.run {
                guard let self else { return }
                self.segBusy = false
                guard g == self.gen, self.running, !self.capturing, let text, !text.isEmpty else { return }
                self.handleSegment(text, end: total, echo: tainted)
            }
        }
    }

    /// `end`: mẫu cuối của đoạn vừa nhận dạng. Câu lệnh nói tiếp sau "Jarvis" được ghi từ đó (lấy lại từ bộ đệm),
    /// vì lúc nhận dạng xong đoạn có tên gọi thì người dùng đã nói được vài chữ của lệnh.
    private func handleSegment(_ text: String, end: Int, echo: Bool) {
        ListenLog.write("pho hears\(echo ? " (lúc Jarvis đọc)" : ""): \(text)")
        let (found, cmd) = WakeWord.split(text)
        let command = cmd.trimmingCharacters(in: CharacterSet(charactersIn: " ,.!?:;-").union(.whitespacesAndNewlines))
        if found {
            if bargeIn || echo, acceptBargeIn?(text) == false { return }   // tiếng vọng của chính giọng đọc
            onHeard?(text)
            // Nói liền một hơi "Jarvis phóng to lên": chạy luôn. Chỉ có tên gọi, hoặc lệnh chưa trọn (ngừng giữa câu):
            // nghe tiếp phần còn lại rồi ghép lại.
            if !command.isEmpty, isComplete?(command) == true || Core.sendText(command) != nil {
                ListenLog.write("wake+command: \(command)")
                onWake?()
                onCommand?(command)
                return
            }
            recordPrefix = command
            startRecording(keepRecent: false, fromSample: end)
            if !command.isEmpty { onPartial?(command + " …") }
            return
        }
        if !bargeIn, !echo, let d = directCommand?(text) {
            onHeard?(d)
            onCommand?(d)
        }
    }

    /// Trong lúc ghi: gửi phần đã ghi cho PhoWhisper (~0,7 giây một lần). Nếu đã là một lệnh trọn vẹn thì chạy luôn.
    private func checkEarly(_ now: Date) {
        guard !earlyBusy, !hold, now.timeIntervalSince(earlyAt) > 0.6, let transcribe, let isComplete else { return }
        lock.lock(); let snap = recording ?? []; lock.unlock()
        guard snap.count > 8000 else { return }
        earlyBusy = true
        earlyAt = now
        let g = gen
        let data = snap.withUnsafeBufferPointer { Data(buffer: $0) }
        Task { [weak self] in
            let text = await transcribe(data)
            await MainActor.run {
                guard let self else { return }
                self.earlyBusy = false
                guard g == self.gen, self.capturing, let text, !text.isEmpty else { return }
                let w = WakeWord.split(text)
                let said = (w.found ? w.command : text).trimmingCharacters(in: .whitespacesAndNewlines)
                let cmd = [self.recordPrefix, said].filter { !$0.isEmpty }.joined(separator: " ")
                guard !cmd.isEmpty, isComplete(cmd) else { return }
                self.recordPrefix = ""
                ListenLog.write("early (phowhisper): \(cmd)")
                self.recordTimer?.invalidate()
                self.lock.lock(); self.recording = nil; self.lock.unlock()
                self.capturing = false
                self.manual = false
                self.hold = false
                self.holdPrefix = ""
                self.lastCmd = ""
                self.beginRecognition()
                self.onHeard?(cmd)
                self.onCommand?(cmd)
            }
        }
    }

    private func finishRecording(spoke: Bool = true) {
        recordTimer?.invalidate()
        lock.lock(); let samples = recording ?? []; recording = nil; lock.unlock()
        ListenLog.write(String(format: "record end spoke=%@ after %.1fs, %.1fs audio", spoke ? "yes" : "no", Date().timeIntervalSince(recordStart), Double(samples.count) / 16000))
        capturing = false
        manual = false
        hold = false
        holdPrefix = ""
        lastCmd = ""
        beginRecognition()          // nghe lại wake word ngay
        // Không nói gì thì không gửi: Whisper hay "bịa" câu khi chỉ có tiếng ồn.
        guard let transcribe, spoke, samples.count > 4800 else { let p = recordPrefix; recordPrefix = ""; onCommand?(p); return }
        let data = samples.withUnsafeBufferPointer { Data(buffer: $0) }
        Task { [weak self] in
            let text = await transcribe(data)
            ListenLog.write("phowhisper: \(text ?? "<error>")")
            await MainActor.run {
                guard let self else { return }
                guard let text else {
                    self.onError?("Bộ nhận dạng tiếng Việt chưa sẵn sàng / Vietnamese recognizer not ready")
                    self.onCommand?("")
                    return
                }
                if !text.isEmpty { self.onHeard?(text) }
                let w = WakeWord.split(text)
                let said = w.found ? w.command : text.trimmingCharacters(in: .whitespacesAndNewlines)
                let prefix = self.recordPrefix
                self.recordPrefix = ""
                self.onCommand?([prefix, said].filter { !$0.isEmpty }.joined(separator: " "))
            }
        }
    }
}

