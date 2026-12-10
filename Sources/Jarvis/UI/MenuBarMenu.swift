import SwiftUI

/// Biểu tượng trên thanh menu (hiện ở mọi Desktop): trạng thái và các cài đặt hay dùng, thao tác nhanh không cần mở cửa sổ.
struct MenuBarMenu: View {
    @Bindable var brain: Brain

    var body: some View {
        // Trạng thái (chỉ đọc).
        Text(brain.phase.title(brain))
        Text(brain.tr("Micro: ", "Mic: ") + (brain.micInUse.map { "\($0.name) · \($0.kindLabel(brain.lang == .vi))" } ?? brain.tr("không có", "none")))
        Text(brain.tr("Ngôn ngữ: ", "Language: ") + brain.lang.label)
        Text(brain.sessionRunning ? brain.tr("Phiên: \(brain.agent.title) đang chạy", "Session: \(brain.agent.title) running")
                                  : brain.tr("Chưa có phiên", "No session"))
        if let e = brain.errorText { Text("⚠︎ " + e) }

        Divider()
        Button(brain.tr("Hiện JarvisTerminal", "Show JarvisTerminal")) { brain.bringToFront() }
            .keyboardShortcut("j")
        Toggle(brain.tr("Bật micro", "Microphone on"), isOn: Binding(get: { brain.listeningEnabled }, set: { _ in brain.toggleListening() }))
        Toggle(brain.tr("Tắt tiếng giọng đọc", "Mute voice"), isOn: $brain.muted)
        Button(brain.tr("Đọc lại câu trả lời", "Repeat last answer")) { brain.repeatLast() }
        Button(brain.tr("Dừng đọc", "Stop speaking")) { brain.stopSpeaking() }

        Divider()
        Menu(brain.tr("Ngôn ngữ", "Language")) {
            ForEach(Lang.allCases) { l in
                Toggle(l.label, isOn: Binding(get: { brain.lang == l }, set: { if $0 { brain.lang = l } }))
                    .disabled(!brain.offlineLangs.contains(l))
            }
        }
        Menu(brain.tr("Micro", "Microphone")) {
            Toggle(brain.tr("Tự động (theo macOS)", "Automatic (macOS default)"),
                   isOn: Binding(get: { brain.micUID.isEmpty }, set: { if $0 { brain.micUID = "" } }))
            ForEach(brain.micInputs) { d in
                Toggle("\(d.name) (\(d.kindLabel(brain.lang == .vi)))",
                       isOn: Binding(get: { brain.micUID == d.uid }, set: { if $0 { brain.micUID = d.uid } }))
            }
        }
        Menu(brain.tr("Giọng đọc", "Voice engine")) {
            Toggle(brain.tr("Hệ thống macOS", "macOS system"),
                   isOn: Binding(get: { brain.ttsEngine == .system }, set: { if $0 { brain.ttsEngine = .system } }))
            Toggle(brain.tr("VieNeu (cục bộ, tự nhiên)", "VieNeu (local, natural)"),
                   isOn: Binding(get: { brain.ttsEngine == .local }, set: { if $0 { brain.ttsEngine = .local } }))
                .disabled(!VoiceServer.installed)
        }
        Menu(brain.tr("Giao diện", "Theme")) {
            ForEach(Brain.Theme.allCases) { t in
                Toggle(themeName(t), isOn: Binding(get: { brain.theme == t }, set: { if $0 { brain.theme = t } }))
            }
        }
        Toggle(brain.tr("Ngắt lời bằng giọng nói", "Interrupt by voice"), isOn: $brain.bargeIn)
        Toggle(brain.tr("Báo khi CLI hỏi xác nhận / làm xong", "Alert when the CLI asks or finishes"), isOn: $brain.alertPrompts)

        Divider()
        Button(brain.tr("Cài đặt…", "Settings…")) { brain.openSettings() }
            .keyboardShortcut(",")
        Button(brain.tr("Cài đặt thành phần offline…", "Offline components…")) { brain.bringToFront(); brain.openSetup() }
        Button(brain.tr("Giới thiệu JarvisTerminal", "About JarvisTerminal")) { AppInfo.showAbout() }
        Divider()
        Button(brain.tr("Thoát JarvisTerminal", "Quit JarvisTerminal")) { NSApp.terminate(nil) }
            .keyboardShortcut("q")
    }

    private func themeName(_ t: Brain.Theme) -> String {
        switch t {
        case .system: return brain.tr("Theo hệ thống", "System")
        case .dark: return brain.tr("Tối", "Dark")
        case .light: return brain.tr("Sáng", "Light")
        }
    }
}

/// Biểu tượng trên thanh menu: đổi theo trạng thái (tắt mic / đang chờ "Jarvis" / đang nghe / xử lý / đang đọc).
struct MenuBarIcon: View {
    let brain: Brain
    var body: some View { Image(systemName: brain.phase.symbol) }
}
