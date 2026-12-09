import Foundation
import NaturalLanguage

enum Lang: String, CaseIterable, Identifiable {
    case vi, en
    var id: String { rawValue }
    var code: String { self == .vi ? "vi-VN" : "en-US" }
    var locale: Locale { Locale(identifier: code) }
    var label: String { self == .vi ? "Tiếng Việt" : "English" }
    var short: String { self == .vi ? "VI" : "EN" }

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

    /// Tìm wake word. Trả về phần lệnh nằm sau wake word (giữ nguyên dấu tiếng Việt).
    static func split(_ text: String) -> (found: Bool, command: String) {
        let tokens = text.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        let norm = tokens.map { fold($0) }
        for i in 0..<tokens.count {
            for p in phrases where i + p.count <= tokens.count {
                if Array(norm[i..<(i + p.count)]) == p {
                    let rest = tokens[(i + p.count)...].joined(separator: " ")
                    let cmd = rest.trimmingCharacters(in: CharacterSet(charactersIn: " ,.!?:;-"))
                    return (true, cmd)
                }
            }
        }
        return (false, "")
    }
}
