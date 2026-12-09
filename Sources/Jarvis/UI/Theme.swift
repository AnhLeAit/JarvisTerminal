import SwiftUI

extension Phase {
    var colors: [Color] {
        switch self {
        case .off: return [.gray, .gray.opacity(0.6), .white.opacity(0.5)]
        case .listening: return [.cyan, .blue, .indigo]
        case .capturing: return [.mint, .green, .teal]
        case .working: return [.purple, .orange, .pink]
        case .speaking: return [.pink, .orange, .yellow]
        }
    }

    @MainActor func title(_ b: Brain) -> String {
        switch self {
        case .off: return b.tr("Đang tắt mic", "Mic is off")
        case .listening: return b.tr("Nói “Jarvis” để đánh thức", "Say “Jarvis” to wake me")
        case .capturing: return b.tr("Đang nghe…", "Listening…")
        case .working: return b.tr("Đang xử lý…", "Working…")
        case .speaking: return b.tr("Đang đọc…", "Speaking…")
        }
    }

    var symbol: String {
        switch self {
        case .off: return "mic.slash"
        case .listening: return "waveform"
        case .capturing: return "mic.fill"
        case .working: return "sparkles"
        case .speaking: return "speaker.wave.2.fill"
        }
    }
}
