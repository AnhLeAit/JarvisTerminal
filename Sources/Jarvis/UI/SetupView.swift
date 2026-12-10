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
                row(ok: viOK, icon: "waveform",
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
                HStack(spacing: 8) {
                    if brain.setupRunning { ProgressView().controlSize(.small) }
                    Text(progressLine)
                        .font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
                        .lineLimit(2).truncationMode(.head)
                }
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
    }

    private var progressLine: String {
        if case .installing(let l) = brain.sttStatus { return l }
        if case .installing(let l) = brain.voiceStatus { return l }
        return brain.setupLine
    }

    @ViewBuilder
    private func row(ok: Bool, icon: String, title: String, detail: String, action: (String, () -> Void)? = nil) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: icon).frame(width: 20).foregroundStyle(Color.accentColor)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.callout.weight(.medium))
                Text(detail).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            if let action, !ok { Button(action.0, action: action.1).controlSize(.small) }
            Image(systemName: ok ? "checkmark.circle.fill" : "circle").foregroundStyle(ok ? .green : .secondary)
        }
    }
}
