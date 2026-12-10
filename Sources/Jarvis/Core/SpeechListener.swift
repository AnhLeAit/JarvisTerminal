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
    private var silenceTimer: Timer?
    private var restartTimer: Timer?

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
    }

    func stop() {
        running = false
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
        req.contextualStrings = ["Jarvis", "Javis", "Kiro", "Claude"]
        if #available(macOS 13, *) { req.addsPunctuation = true }
        if rec.supportsOnDeviceRecognition { req.requiresOnDeviceRecognition = true }
        lock.lock(); request = req; lock.unlock()

        task = rec.recognitionTask(with: req) { [weak self] result, error in
            let text = result?.bestTranscription.formattedString
            let final = result?.isFinal ?? false
            let ns = error as NSError?
            let failed = error != nil
            // 1110: không có tiếng nói; 301/216: bị huỷ / làm mới; đều bình thường.
            let benign: Set<Int> = [1110, 301, 216, 203]
            let errText = (ns != nil && !benign.contains(ns!.code)) ? "\(ns!.localizedDescription) (\(ns!.code))" : nil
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
            let cmd = manual ? (foundWake ? wakeCmd : text.trimmingCharacters(in: .whitespaces)) : wakeCmd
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
                if capturing { finishCapture() } else { beginRecognition() }
                return
            }
        }
        if failed {
            if capturing { finishCapture() } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                    guard let self, self.gen == g, self.running, !self.capturing else { return }
                    self.beginRecognition()
                }
            }
        }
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
        let cmd = lastCmd
        lastCmd = ""
        beginRecognition()      // phiên mới, xoá sạch transcript cũ
        onCommand?(cmd)
    }
}
