import AVFoundation
import Speech
import Foundation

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

    private let engine = AVAudioEngine()
    private var recognizer: SFSpeechRecognizer?
    private var task: SFSpeechRecognitionTask?
    private let lock = NSLock()
    private var request: SFSpeechAudioBufferRecognitionRequest?

    private var gen = 0
    private var running = false
    private(set) var capturing = false
    private var lastCmd = ""
    private var manual = false
    private var hold = false      // nhấn-giữ-để-nói: không tự chốt khi im lặng
    private var holdPrefix = ""   // giữ Space: phần lệnh của các lượt nhận dạng trước (bộ nhận dạng tự kết thúc lượt khi ngừng nói)
    private var silenceTimer: Timer?
    private var restartTimer: Timer?
    /// Tự phục hồi: bộ nhận dạng (nhất là on-device) đôi khi báo lỗi liên tục (vd 209) hoặc treo không trả kết quả.
    var onRecovered: (() -> Void)?
    private var errorStreak = 0          // số lỗi liên tiếp chưa có kết quả nào xen giữa
    private var useServer = false        // on-device lỗi nhiều lần: chuyển sang nhận dạng qua máy chủ Apple
    private var lastActivity = Date()    // lần cuối bộ nhận dạng trả về gì đó (main queue)
    private var loudAt = Date.distantPast   // lần cuối mic nghe thấy tiếng đủ lớn (ghi từ audio thread, có lock)
    private var watchdog: Timer?
    /// false khi đang lỗi liên tục hoặc có tiếng nói mà bộ nhận dạng im lặng quá lâu (treo).
    var healthy: Bool { errorStreak == 0 && !stalled }
    private var stalled: Bool {
        lock.lock(); let loud = loudAt; lock.unlock()
        return Date().timeIntervalSince(loud) < 6 && Date().timeIntervalSince(lastActivity) > 8
    }

    static func requestAuthorization(_ done: @escaping (Bool, String?) -> Void) {
        SFSpeechRecognizer.requestAuthorization { status in
            guard status == .authorized else {
                DispatchQueue.main.async { done(false, "speech") }
                return
            }
            AVCaptureDevice.requestAccess(for: .audio) { ok in
                DispatchQueue.main.async { done(ok, ok ? nil : "microphone") }
            }
        }
    }

    // MARK: Điều khiển
    func start() {
        guard !running else { return }
        running = true
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            running = false
            onError?("Không tìm thấy micro / No input device")
            return
        }
        onInfo?("\(Int(format.sampleRate)) Hz · \(locale.identifier)")
        NotificationCenter.default.removeObserver(self, name: .AVAudioEngineConfigurationChange, object: engine)
        NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
            guard let self, self.running else { return }
            self.stop()
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.start() }
        }
        input.removeTap(onBus: 0)
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buf, _ in
            guard let self else { return }
            self.lock.lock(); self.request?.append(buf); self.lock.unlock()
            if let ch = buf.floatChannelData?[0] {
                let n = Int(buf.frameLength)
                var sum: Float = 0
                for i in 0..<n { sum += ch[i] * ch[i] }
                let rms = n > 0 ? (sum / Float(n)).squareRoot() : 0
                let lvl = min(1, rms * 9)
                if lvl > 0.2 { self.lock.lock(); self.loudAt = Date(); self.lock.unlock() }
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
            guard let self, self.running, self.stalled else { return }
            self.reset()        // có tiếng nói mà không có kết quả nào: bộ nhận dạng treo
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
        watchdog?.invalidate(); watchdog = nil
        capturing = false
        silenceTimer?.invalidate(); restartTimer?.invalidate()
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
        silenceTimer?.invalidate()
        beginRecognition()
    }

    /// Bắt đầu thu lệnh ngay (nhấn vào quả cầu), không cần wake word.
    func forceCapture(hold: Bool = false) {
        guard running else { return }
        self.hold = hold
        holdPrefix = ""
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

        guard let rec = SFSpeechRecognizer(locale: locale), rec.isAvailable else {
            onError?("Speech recognizer not available for \(locale.identifier)")
            return
        }
        recognizer = rec
        let req = SFSpeechAudioBufferRecognitionRequest()
        req.shouldReportPartialResults = true
        req.contextualStrings = ["Jarvis", "Javis", "Kiro", "Claude", "Enter", "Escape", "Tab"]
        if #available(macOS 13, *) { req.addsPunctuation = true }
        if rec.supportsOnDeviceRecognition, !useServer { req.requiresOnDeviceRecognition = true }
        lastActivity = Date()
        lock.lock(); request = req; lock.unlock()

        task = rec.recognitionTask(with: req) { [weak self] result, error in
            let text = result?.bestTranscription.formattedString
            let final = result?.isFinal ?? false
            let ns = error as NSError?
            let failed = error != nil
            // 1110: không có tiếng nói; 301/216: bị huỷ / làm mới; 209: lỗi tạm của kAFAssistantErrorDomain; đều bình thường.
            let benign: Set<Int> = [1110, 301, 216, 203, 209]
            let errText = (ns != nil && !benign.contains(ns!.code)) ? "\(ns!.localizedDescription) (\(ns!.code))" : nil
            DispatchQueue.main.async {
                guard let self else { return }
                self.lastActivity = Date()
                if errText != nil {
                    self.errorStreak += 1
                    if self.errorStreak >= 3 { self.useServer = true }
                } else if let text, !text.isEmpty, self.errorStreak > 0 {
                    self.errorStreak = 0
                    self.onRecovered?()
                }
            }
            DispatchQueue.main.async {
                if let errText { self?.onError?(errText) }
                self?.handle(text: text, final: final, failed: failed, gen: g)
            }
        }
        // Phiên nhận dạng có giới hạn thời gian: làm mới định kỳ khi đang chờ wake word.
        restartTimer = Timer.scheduledTimer(withTimeInterval: 50, repeats: true) { [weak self] _ in
            guard let self, self.running, !self.capturing else { return }
            self.beginRecognition()
        }
    }

    private func handle(text: String?, final: Bool, failed: Bool, gen g: Int) {
        guard g == gen, running else { return }
        if let text {
            if !text.isEmpty { onHeard?(text) }
            let (foundWake, wakeCmd) = WakeWord.split(text)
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
            if !capturing, found {
                capturing = true
                lastCmd = ""
                onWake?()
            }
            if capturing, found {
                if cmd != lastCmd { lastCmd = cmd; onPartial?(cmd) }
                armSilence(cmd.isEmpty ? 6 : 1.7)
            }
            if final {
                if capturing, hold { continueHold(); return }
                if capturing { finishCapture() } else { beginRecognition() }
                return
            }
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
        capturing = false
        manual = false
        hold = false
        holdPrefix = ""
        let cmd = lastCmd
        lastCmd = ""
        beginRecognition()      // phiên mới, xoá sạch transcript cũ
        onCommand?(cmd)
    }
}
