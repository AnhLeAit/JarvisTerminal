import SwiftUI
import AVFoundation
import Speech

/// Cài đặt lần đầu: tải mọi thứ một lần trong app, xong là dùng luôn (không phải mở System Settings).
struct SetupView: View {
    @Bindable var brain: Brain

    private var permsOK: Bool {
        SFSpeechRecognizer.authorizationStatus() == .authorized && AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
    }
    private var englishOK: Bool { Lang.en.offlineReady }
    private var viOK: Bool { STTServer.installed }
    private var voiceOK: Bool { VoiceServer.installed }
    private var allOK: Bool { permsOK && englishOK && viOK && (!brain.setupWithVoice || voiceOK) }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 48, height: 48)
                VStack(alignment: .leading, spacing: 2) {
                    Text(brain.tr("Cài đặt một lần", "One-time setup")).font(.title2.bold())
                    Text(brain.tr("Tải mọi thứ một lần, sau đó JarvisTerminal chạy offline hoàn toàn trên máy.",
                                  "Download everything once, then JarvisTerminal runs fully offline on your Mac."))
                        .font(.callout).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            VStack(alignment: .leading, spacing: 12) {
                row(ok: permsOK, icon: "mic",
                    title: brain.tr("Quyền Micro và Nhận dạng giọng nói", "Microphone and Speech Recognition access"),
                    detail: brain.tr("macOS sẽ hỏi, bấm Cho phép (Allow).", "macOS will ask, click Allow."))
                row(ok: englishOK, icon: "character.bubble",
                    title: brain.tr("Tiếng Anh và từ khoá “Jarvis”", "English and the “Jarvis” wake word"),
                    detail: englishOK ? brain.tr("Có sẵn trong macOS, nghe liên tục và rất nhẹ.", "Built into macOS, always listening, very light.")
                                      : brain.tr("Thiếu model tiếng Anh của macOS.", "macOS English model is missing."),
                    action: englishOK ? nil : (brain.tr("Mở Dictation", "Open Dictation"), { brain.openDictationSettings() }))
                row(ok: viOK, icon: "waveform", busy: stage == .vi,
                    title: brain.tr("Nhận dạng tiếng Việt: PhoWhisper-medium (VinAI)", "Vietnamese recognition: PhoWhisper-medium (VinAI)"),
                    detail: brain.tr("Miễn phí. Tải ~3 GB lần đầu, sau khi cài chỉ còn ~1 GB.", "Free. ~3 GB download once, ~1 GB on disk after setup."))
                HStack(alignment: .top, spacing: 10) {
                    Toggle("", isOn: $brain.setupWithVoice).labelsHidden().toggleStyle(.checkbox).disabled(brain.setupRunning || voiceOK)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(brain.tr("Giọng đọc tiếng Việt tự nhiên VieNeu (tuỳ chọn)", "Natural Vietnamese voice VieNeu (optional)"))
                            .font(.callout.weight(.medium))
                        Text(voiceOK ? brain.tr("Đã cài.", "Installed.")
                                     : brain.tr("~1,5 GB. Không chọn thì dùng giọng có sẵn của macOS (cũng offline).",
                                                "~1.5 GB. Without it, the built-in macOS voice is used (also offline)."))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 0)
                    if voiceOK { Image(systemName: "checkmark.circle.fill").foregroundStyle(.green) }
                }
            }
            .padding(14)
            .background(Color.primary.opacity(0.06), in: .rect(cornerRadius: 12))

            if !brain.setupLine.isEmpty || brain.setupRunning {
                SetupProgressCard(running: brain.setupRunning, stage: stageTitle, line: progressLine,
                                  fraction: brain.setupRunning ? Self.percent(in: progressLine) : nil)
                    .transition(.blurReplace.combined(with: .scale(0.96)))
            }
            if brain.setupRunning {
                Text(brain.tr("Giữ app mở và có mạng trong lúc tải. Có thể mất 5–15 phút tuỳ tốc độ mạng.",
                              "Keep the app open and online while downloading. It may take 5–15 minutes depending on your connection."))
                    .font(.caption).foregroundStyle(.secondary)
            }

            HStack {
                if brain.setupRunning {
                    Button(brain.tr("Huỷ", "Cancel")) { brain.cancelSetup() }
                } else if !allOK {
                    Button(brain.tr("Để sau, chỉ dùng tiếng Anh", "Later, English only")) { brain.closeSetup() }
                }
                if brain.deniedPane != nil || (!permsOK && !brain.setupRunning && !brain.setupLine.isEmpty) {
                    Button(brain.tr("Cấp quyền", "Grant access")) { brain.openPrivacySettings() }
                }
                Spacer()
                if allOK && !brain.setupRunning {
                    Button(brain.tr("Bắt đầu dùng", "Start")) { brain.closeSetup() }
                        .keyboardShortcut(.defaultAction)
                } else {
                    Button(brain.tr("Cài đặt tất cả", "Install everything")) { brain.installAll() }
                        .keyboardShortcut(.defaultAction)
                        .disabled(brain.setupRunning)
                }
            }
        }
        .padding(22)
        .frame(width: 500)
        .animation(.spring(duration: 0.45), value: brain.setupRunning)
        .animation(.spring(duration: 0.45), value: brain.setupLine.isEmpty)
    }

    /// Đang cài phần nào (để ghi trên thẻ tiến trình và cho dòng tương ứng nhấp nháy).
    private enum Stage { case perms, vi, voice }
    private var stage: Stage? {
        guard brain.setupRunning else { return nil }
        if case .installing = brain.sttStatus { return .vi }
        if case .installing = brain.voiceStatus { return .voice }
        return permsOK ? (viOK ? .voice : .vi) : .perms
    }
    private var stageTitle: String {
        switch stage {
        case .perms: brain.tr("Xin quyền truy cập", "Requesting access")
        case .vi: brain.tr("Đang tải PhoWhisper tiếng Việt", "Downloading Vietnamese PhoWhisper")
        case .voice: brain.tr("Đang tải giọng đọc VieNeu", "Downloading VieNeu voice")
        case nil: brain.tr("Cài đặt", "Setup")
        }
    }

    /// Lấy phần trăm cuối cùng trong dòng log (vd. "… 61.1%"), 0…1.
    static func percent(in line: String) -> Double? {
        guard let m = line.matches(of: #/(\d{1,3}(?:[.,]\d+)?)\s*%/#).last,
              let v = Double(m.output.1.replacingOccurrences(of: ",", with: ".")), v <= 100 else { return nil }
        return v / 100
    }

    private var progressLine: String {
        if case .installing(let l) = brain.sttStatus { return l }
        if case .installing(let l) = brain.voiceStatus { return l }
        return brain.setupLine
    }

    @ViewBuilder
    private func row(ok: Bool, icon: String, busy: Bool = false, title: String, detail: String, action: (String, () -> Void)? = nil) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: icon).frame(width: 20).foregroundStyle(Color.accentColor)
                .symbolEffect(.variableColor.iterative, isActive: busy)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.callout.weight(.medium))
                Text(detail).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            if let action, !ok { Button(action.0, action: action.1).controlSize(.small) }
            Group {
                if busy {
                    Image(systemName: "arrow.down.circle.dotted").foregroundStyle(Color.accentColor)
                        .symbolEffect(.pulse, isActive: true)
                } else {
                    Image(systemName: ok ? "checkmark.circle.fill" : "circle").foregroundStyle(ok ? .green : .secondary)
                        .contentTransition(.symbolEffect(.replace))
                }
            }
        }
    }
}

/// Thẻ tiến trình kính lỏng: thanh tiến trình gradient có vệt sáng chạy, phần trăm lăn số.
private struct SetupProgressCard: View {
    let running: Bool
    let stage: String
    let line: String
    let fraction: Double?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Label {
                    Text(running ? stage : line).font(.callout.weight(.semibold))
                        .contentTransition(.opacity)
                } icon: {
                    Image(systemName: running ? "arrow.down.circle.fill" : "checkmark.seal.fill")
                        .foregroundStyle(running ? Color.accentColor : .green)
                        .symbolEffect(.bounce, options: .repeat(.periodic(delay: 1.2)), isActive: running)
                        .contentTransition(.symbolEffect(.replace))
                }
                Spacer()
                if let fraction {
                    Text(fraction, format: .percent.precision(.fractionLength(1)))
                        .font(.system(.title3, design: .rounded).weight(.semibold)).monospacedDigit()
                        .contentTransition(.numericText(value: fraction))
                }
            }
            if running {
                GlassProgressBar(fraction: fraction)
                Text(line).font(.system(size: 10, design: .monospaced)).foregroundStyle(.tertiary)
                    .lineLimit(1).truncationMode(.head)
            }
        }
        .padding(14)
        .glassEffect(.regular.tint(Color.accentColor.opacity(running ? 0.08 : 0.03)), in: .rect(cornerRadius: 16))
        .animation(.smooth(duration: 0.5), value: fraction)
        .animation(.smooth, value: running)
    }
}

/// Thanh tiến trình: rãnh kính + phần đã tải gradient phát sáng, có vệt sáng quét liên tục.
/// Không biết phần trăm thì chạy dải sáng qua lại (indeterminate).
private struct GlassProgressBar: View {
    let fraction: Double?
    private let gradient = LinearGradient(colors: [.cyan, .blue, .purple], startPoint: .leading, endPoint: .trailing)

    var body: some View {
        TimelineView(.animation) { tl in
            let t = tl.date.timeIntervalSinceReferenceDate
            GeometryReader { geo in
                let w = geo.size.width
                let fill = fraction.map { max(10, w * $0) }
                ZStack(alignment: .leading) {
                    Capsule().fill(.primary.opacity(0.08))
                    if let fill {
                        Capsule().fill(gradient)
                            .frame(width: fill)
                            .overlay(shine(t: t, width: fill).clipShape(Capsule()))
                            .shadow(color: .blue.opacity(0.45), radius: 6)
                    } else {
                        let seg = w * 0.35
                        let p = (sin(t * 2.2) + 1) / 2
                        Capsule().fill(gradient)
                            .frame(width: seg)
                            .offset(x: (w - seg) * p)
                            .shadow(color: .blue.opacity(0.45), radius: 6)
                    }
                }
            }
        }
        .frame(height: 10)
        .glassEffect(.clear, in: .capsule)
    }

    /// Vệt sáng trắng quét từ trái sang phải mỗi ~1,6 giây.
    private func shine(t: Double, width: CGFloat) -> some View {
        let p = (t.truncatingRemainder(dividingBy: 1.6)) / 1.6
        return LinearGradient(colors: [.clear, .white.opacity(0.55), .clear], startPoint: .leading, endPoint: .trailing)
            .frame(width: 60)
            .offset(x: -60 + (width + 60) * p)
            .frame(width: width, alignment: .leading)
            .blendMode(.plusLighter)
    }
}
