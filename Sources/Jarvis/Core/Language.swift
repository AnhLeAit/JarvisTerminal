import Foundation
import NaturalLanguage
import Speech

enum Lang: String, CaseIterable, Identifiable {
    case vi, en
    var id: String { rawValue }
    var code: String { self == .vi ? "vi-VN" : "en-US" }
    var locale: Locale { Locale(identifier: code) }
    var label: String { self == .vi ? "Tiếng Việt" : "English" }
    var short: String { self == .vi ? "VI" : "EN" }

    /// Máy đã tải model nhận dạng giọng nói offline cho ngôn ngữ này chưa.
    /// Tiếng Việt: PhoWhisper đã cài hoặc model tiếng Việt của Apple. Tiếng Việt dùng PhoWhisper vẫn cần tiếng Anh của Apple để nghe "Jarvis".
    var offlineReady: Bool {
        let apple = { (l: Lang) in SFSpeechRecognizer(locale: l.locale)?.supportsOnDeviceRecognition ?? false }
        return self == .vi ? (STTServer.installed && apple(.en)) || apple(.vi) : apple(self)
    }

    /// Phát hiện ngôn ngữ của một đoạn văn bản (chỉ vi / en).
    static func detect(_ text: String, fallback: Lang) -> Lang {
        let r = NLLanguageRecognizer()
        r.languageConstraints = [.vietnamese, .english]
        r.processString(text)
        switch r.dominantLanguage {
        case .vietnamese: return .vi
        case .english: return .en
        default: return fallback
        }
    }
}

/// Chuẩn hoá để so khớp: thường, bỏ dấu, bỏ ký tự đặc biệt.
func fold(_ s: String) -> String {
    let lowered = s.lowercased().replacingOccurrences(of: "đ", with: "d")
    let folded = lowered.folding(options: [.diacriticInsensitive], locale: Locale(identifier: "en"))
    return String(folded.unicodeScalars.map { CharacterSet.alphanumerics.contains($0) ? Character($0) : " " })
        .split(separator: " ").joined(separator: " ")
}

enum WakeWord {
    /// Các cách bộ nhận dạng thường nghe "Jarvis" / "Javis" (kể cả giọng Việt).
    static let phrases: [[String]] = [
        ["jarvis"], ["javis"], ["jarvi"], ["jervis"], ["jarvus"], ["javi"],
        ["java", "vis"], ["gia", "vit"], ["ja", "vit"], ["da", "vit"],
        ["gia", "vis"], ["giavis"], ["gavit"], ["gar", "vis"], ["gia", "vi", "t"],
    ]

    /// Dạng gốc để so khớp gần đúng (phát âm lệch một chút vẫn nhận).
    static let keys = ["jarvis", "javis"]

    /// Tìm wake word. Trả về phần lệnh nằm sau wake word (giữ nguyên dấu tiếng Việt).
    /// Ưu tiên khớp chính xác các cách nghe quen thuộc; nếu không có thì khớp gần đúng (≥ 3 ký tự giống).
    static func split(_ text: String) -> (found: Bool, command: String) {
        let tokens = text.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        let norm = tokens.map { fold($0) }
        func rest(from i: Int) -> String {
            tokens[i...].joined(separator: " ").trimmingCharacters(in: CharacterSet(charactersIn: " ,.!?:;-"))
        }
        for i in 0..<tokens.count {
            for p in phrases where i + p.count <= tokens.count {
                if Array(norm[i..<(i + p.count)]) == p { return (true, rest(from: i + p.count)) }
            }
        }
        // Âm đầu phải gần “J” (j, g, d, z, y, ch) để "visual", "avi"… không đánh thức nhầm.
        func near(_ w: String) -> Bool {
            guard let c = w.first, "jgdzy".contains(c) || w.hasPrefix("ch") else { return false }
            // Chặt hơn so khớp thường (chỉ lệch 1 ký tự) để "david", "đã vì"… không đánh thức nhầm.
            return keys.contains { soundsLike(w, $0, minCommon: $0.count - 1) }
        }
        for i in 0..<tokens.count {
            if norm[i].count >= 4, near(norm[i]) { return (true, rest(from: i + 1)) }
            // Bị tách làm hai từ ngắn, vd "gia vít", "ja vis".
            if i + 1 < tokens.count, norm[i].count <= 4, norm[i + 1].count <= 4,
               near(norm[i] + norm[i + 1]) { return (true, rest(from: i + 2)) }
        }
        return (false, "")
    }
}

/// Gần đúng: độ dài chênh không quá 2, và có ít nhất `minCommon` ký tự giống nhau theo đúng thứ tự
/// (mặc định: thiếu tối đa 2 ký tự so với từ khoá, không dưới 3).
/// Dùng cho từ khoá đã chuẩn hoá bằng `fold` (vd "jarvis" ~ "javit", "kiro" ~ "kilo", "claude" ~ "cloud").
func soundsLike(_ word: String, _ key: String, minCommon: Int? = nil) -> Bool {
    let a = Array(word), b = Array(key)
    guard a.count >= 3, b.count >= 3, abs(a.count - b.count) <= 2 else { return false }
    if a == b { return true }
    let need = max(3, minCommon ?? (b.count - 2))
    // Dãy con chung dài nhất (LCS).
    var prev = [Int](repeating: 0, count: b.count + 1)
    for x in a {
        var cur = [Int](repeating: 0, count: b.count + 1)
        for (j, y) in b.enumerated() { cur[j + 1] = x == y ? prev[j] + 1 : max(prev[j + 1], cur[j]) }
        prev = cur
    }
    return prev[b.count] >= need
}
