import AVFoundation
import Foundation

/// Đọc văn bản. Hai engine: giọng hệ thống (AVSpeechSynthesizer) hoặc giọng cục bộ VieNeu-TTS.
/// Hàng đợi riêng cho phép tạm dừng, bỏ qua từng dòng hoặc huỷ tất cả.
final class Speaker: NSObject, AVSpeechSynthesizerDelegate, AVAudioPlayerDelegate {
    enum Engine: String, CaseIterable { case system, local }

    private final class Item {
        let text: String
        let utterance: AVSpeechUtterance
        var fetch: Task<Data?, Never>?
        init(text: String, utterance: AVSpeechUtterance) { self.text = text; self.utterance = utterance }
    }

    private let synth = AVSpeechSynthesizer()
    private var queue: [Item] = []
    private var current: Item?
    private var player: AVAudioPlayer?
    private var pulse: Timer?

    var rate: Float = 0.5
    var volume: Float = 1 { didSet { player?.volume = volume } }
    var pitch: Float = 0.86    // < 1 = trầm hơn
    var fallback: Lang = .vi
    /// Engine cục bộ được dùng khi true và server đã sẵn sàng; nếu lỗi sẽ tự quay về giọng hệ thống.
    var useLocal: () -> Bool = { false }
    var onStart: (() -> Void)?
    var onFinish: (() -> Void)?
    var onPulse: (() -> Void)?

    override init() {
        super.init()
        synth.delegate = self
    }

    var isSpeaking: Bool { current != nil }
    /// Đang tạm dừng (do người dùng). Đoạn kế tiếp tải xong cũng không tự phát cho tới khi `resume()`.
    private(set) var isPaused = false
    /// Dòng đang đọc (để lọc tiếng vọng khi mic vẫn mở lúc đọc).
    var currentText: String? { current?.text }

    func speak(_ text: String) {
        ListenLog.write("speak: \(text.prefix(80).replacingOccurrences(of: "\n", with: " ⏎ "))")
        for chunk in Self.chunks(text) {
            let u = AVSpeechUtterance(string: chunk)
            u.voice = Self.voice(for: Lang.detect(chunk, fallback: fallback))
            u.rate = rate
            u.volume = volume
            u.pitchMultiplier = pitch
            u.postUtteranceDelay = 0.15
            queue.append(Item(text: chunk, utterance: u))
        }
        if current == nil { next() }
    }

    private func next() {
        guard !queue.isEmpty else {
            current = nil
            onFinish?()
            return
        }
        let item = queue.removeFirst()
        current = item
        guard useLocal() else {
            synth.speak(item.utterance)
            if isPaused { synth.pauseSpeaking(at: .immediate) }
            return
        }

        // Giọng cục bộ: tạo sẵn đoạn kế tiếp trong lúc đọc đoạn này để không bị ngắt quãng.
        if item.fetch == nil { item.fetch = Task { await VoiceServer.synthesize(item.text) } }
        if let n = queue.first, n.fetch == nil { n.fetch = Task { await VoiceServer.synthesize(n.text) } }
        Task { @MainActor [weak self] in
            let data = await item.fetch?.value
            guard let self, self.current === item else { return }
            ListenLog.write("speaker play \(data != nil ? "vieneu" : "SYSTEM"): \(item.text.prefix(50))")
            if let data, let p = try? AVAudioPlayer(data: data) {
                p.delegate = self
                p.volume = self.volume
                self.player = p
                if !self.isPaused { p.play() }
                self.onStart?()
                self.pulse = Timer.scheduledTimer(withTimeInterval: 0.08, repeats: true) { [weak self] _ in self?.onPulse?() }
            } else {
                self.synth.speak(item.utterance)   // lỗi: quay về giọng hệ thống
                if self.isPaused { self.synth.pauseSpeaking(at: .immediate) }
            }
        }
    }

    private func stopOutput() {
        pulse?.invalidate(); pulse = nil
        player?.delegate = nil
        player?.stop(); player = nil
        synth.stopSpeaking(at: .immediate)
    }

    /// Huỷ toàn bộ.
    func stop() {
        ListenLog.write("speaker stop (current=\(current != nil), queued=\(queue.count))")
        queue.forEach { $0.fetch?.cancel() }
        queue.removeAll()
        current?.fetch?.cancel()
        current = nil
        isPaused = false
        stopOutput()
        onFinish?()
    }

    /// Bỏ qua dòng đang đọc, đọc tiếp dòng kế.
    func skip() {
        guard current != nil else { return }
        if isPaused { resume() }
        if player != nil { stopOutput(); next() } else { synth.stopSpeaking(at: .immediate) } // didCancel -> next()
    }

    func togglePause() { if isPaused { resume() } else { pause() } }

    func pause() {
        guard current != nil, !isPaused else { return }
        ListenLog.write("speaker pause player=\(player != nil)")
        isPaused = true
        if let p = player { p.pause() } else { synth.pauseSpeaking(at: .immediate) }
    }

    func resume() {
        guard isPaused else { return }
        isPaused = false
        if let p = player { p.play() } else if synth.isPaused { synth.continueSpeaking() }
    }

    /// Chỉ dùng giọng nam (trầm nhờ `pitch`), chất lượng cao nhất (Enhanced/Premium nếu đã tải).
    /// Không bao giờ chọn giọng nữ: thiếu giọng nam thì dùng giọng không rõ giới tính, cuối cùng mới tới giọng mặc định.
    static func voice(for lang: Lang) -> AVSpeechSynthesisVoice? {
        let all = AVSpeechSynthesisVoice.speechVoices().filter { $0.language.lowercased().hasPrefix(lang.rawValue) }
        func best(_ list: [AVSpeechSynthesisVoice]) -> AVSpeechSynthesisVoice? {
            // Cùng chất lượng: ưu tiên đúng vùng (en-US / vi-VN).
            list.max { a, b in
                (a.quality.rawValue, a.language == lang.code ? 1 : 0) < (b.quality.rawValue, b.language == lang.code ? 1 : 0)
            }
        }
        if let v = best(all.filter { $0.gender == .male }) { return v }
        return best(all.filter { $0.gender != .female }) ?? AVSpeechSynthesisVoice(language: lang.code)
    }

    /// Tách theo dòng; dòng quá dài thì tách theo câu.
    static func chunks(_ text: String) -> [String] {
        var out: [String] = []
        for line in text.split(separator: "\n") {
            let l = line.trimmingCharacters(in: .whitespaces)
            if l.isEmpty { continue }
            if l.count <= 280 { out.append(l); continue }
            var cur = ""
            l.enumerateSubstrings(in: l.startIndex..., options: .bySentences) { s, _, _, _ in
                guard let s else { return }
                if cur.count + s.count > 280, !cur.isEmpty { out.append(cur); cur = "" }
                cur += s
            }
            if !cur.isEmpty { out.append(cur) }
        }
        return out
    }

    // MARK: AVSpeechSynthesizerDelegate
    func speechSynthesizer(_ s: AVSpeechSynthesizer, didStart u: AVSpeechUtterance) {
        DispatchQueue.main.async { [self] in if u === current?.utterance { onStart?() } }
    }
    func speechSynthesizer(_ s: AVSpeechSynthesizer, willSpeakRangeOfSpeechString r: NSRange, utterance u: AVSpeechUtterance) {
        DispatchQueue.main.async { [self] in onPulse?() }
    }
    func speechSynthesizer(_ s: AVSpeechSynthesizer, didFinish u: AVSpeechUtterance) { done(u) }
    func speechSynthesizer(_ s: AVSpeechSynthesizer, didCancel u: AVSpeechUtterance) { done(u) }

    private func done(_ u: AVSpeechUtterance) {
        DispatchQueue.main.async { [self] in
            guard u === current?.utterance else { return }   // đã bị stop() huỷ
            next()
        }
    }

    // MARK: AVAudioPlayerDelegate
    func audioPlayerDidFinishPlaying(_ p: AVAudioPlayer, successfully flag: Bool) {
        DispatchQueue.main.async { [self] in
            guard p === player else { return }
            pulse?.invalidate(); pulse = nil
            player = nil
            next()
        }
    }
}
