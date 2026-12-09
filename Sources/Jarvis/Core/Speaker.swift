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
    var preferMale = true      // ưu tiên giọng nam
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
    var isPaused: Bool { player.map { !$0.isPlaying } ?? synth.isPaused }

    func speak(_ text: String) {
        for chunk in Self.chunks(text) {
            let u = AVSpeechUtterance(string: chunk)
            u.voice = Self.voice(for: Lang.detect(chunk, fallback: fallback), male: preferMale)
            u.rate = rate
            u.volume = volume
            u.pitchMultiplier = preferMale ? pitch : 1.0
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
        guard useLocal() else { synth.speak(item.utterance); return }

        // Giọng cục bộ: tạo sẵn đoạn kế tiếp trong lúc đọc đoạn này để không bị ngắt quãng.
        if item.fetch == nil { item.fetch = Task { await VoiceServer.synthesize(item.text) } }
        if let n = queue.first, n.fetch == nil { n.fetch = Task { await VoiceServer.synthesize(n.text) } }
        Task { @MainActor [weak self] in
            let data = await item.fetch?.value
            guard let self, self.current === item else { return }
            if let data, let p = try? AVAudioPlayer(data: data) {
                p.delegate = self
                p.volume = self.volume
                self.player = p
                p.play()
                self.onStart?()
                self.pulse = Timer.scheduledTimer(withTimeInterval: 0.08, repeats: true) { [weak self] _ in self?.onPulse?() }
            } else {
                self.synth.speak(item.utterance)   // lỗi: quay về giọng hệ thống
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
        queue.forEach { $0.fetch?.cancel() }
        queue.removeAll()
        current?.fetch?.cancel()
        current = nil
        stopOutput()
        onFinish?()
    }

    /// Bỏ qua dòng đang đọc, đọc tiếp dòng kế.
    func skip() {
        guard current != nil else { return }
        if synth.isPaused { synth.continueSpeaking() }
        if player != nil { stopOutput(); next() } else { synth.stopSpeaking(at: .immediate) } // didCancel -> next()
    }

    func togglePause() {
        if let p = player {
            if p.isPlaying { p.pause() } else { p.play() }
        } else if synth.isPaused { synth.continueSpeaking() } else { synth.pauseSpeaking(at: .immediate) }
    }

    /// Chọn giọng: ưu tiên nam (nếu bật), rồi chất lượng cao nhất (Enhanced/Premium nếu đã tải).
    static func voice(for lang: Lang, male: Bool) -> AVSpeechSynthesisVoice? {
        let all = AVSpeechSynthesisVoice.speechVoices().filter { $0.language.lowercased().hasPrefix(lang.rawValue) }
        func best(_ list: [AVSpeechSynthesisVoice]) -> AVSpeechSynthesisVoice? {
            // Cùng chất lượng: ưu tiên đúng vùng (en-US / vi-VN).
            list.max { a, b in
                (a.quality.rawValue, a.language == lang.code ? 1 : 0) < (b.quality.rawValue, b.language == lang.code ? 1 : 0)
            }
        }
        if male, let v = best(all.filter { $0.gender == .male }) { return v }
        return best(all) ?? AVSpeechSynthesisVoice(language: lang.code)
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
