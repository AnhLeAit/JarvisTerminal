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
