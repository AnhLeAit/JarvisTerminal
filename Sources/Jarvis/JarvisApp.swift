import SwiftUI

/// Đóng cửa sổ hoặc Cmd+Q là thoát hẳn: không chạy nền, dọn mic / terminal / server giọng nói.
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    private var trimming = false
    private var statusBar: StatusBarController?
    private var trimQueued = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        MainActor.assumeIsolated {
            Brain.shared.applyTheme()
            // Biểu tượng trên thanh menu: thấy ở mọi Desktop, xem trạng thái và đổi cài đặt nhanh.
            statusBar = StatusBarController(brain: Brain.shared)
        }
        // Luôn đặt cửa sổ chính ở giữa màn hình khi mở app (SwiftUI dựng cửa sổ hơi trễ nên thử vài lần).
        for t in [0.05, 0.3, 0.8] { DispatchQueue.main.asyncAfter(deadline: .now() + t) { Self.centerMainWindow() } }
        // SwiftUI dựng menu sau khi app khởi động và có thể dựng lại: cắt gọn lại mỗi lần.
        for t in [0.0, 0.3, 1.0] { DispatchQueue.main.asyncAfter(deadline: .now() + t) { [weak self] in self?.trimMenus() } }
        // Không sửa menu ngay trong notification: lúc đó SwiftUI đang cập nhật menu (vd khi đổi ngôn ngữ),
        // xoá item giữa chừng làm cửa sổ không nhận click nữa. Gom lại và chạy sau khi SwiftUI xong.
        NotificationCenter.default.addObserver(forName: NSMenu.didAddItemNotification, object: nil, queue: .main) { [weak self] _ in
            self?.scheduleTrim()
        }
        NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            self?.scheduleTrim()
        }
    }

    private static func centerMainWindow() {
        guard let win = NSApp.windows.first(where: { $0.canBecomeMain && $0.isVisible && !$0.isMiniaturized }),
              !win.styleMask.contains(.fullScreen) else { return }
        win.center()
    }

    private func scheduleTrim() {
        guard !trimming, !trimQueued else { return }
        trimQueued = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { [weak self] in
            self?.trimQueued = false
            self?.trimMenus()
        }
    }

    /// Chỉ giữ: menu app (Giới thiệu, Hide, Quit) và Edit tối giản (Cut/Copy/Paste/Select All) cho các ô nhập.
    private func trimMenus() {
        guard !trimming, let main = NSApp.mainMenu, main.items.count > 1 else { return }
        trimming = true
        defer { trimming = false }

        let editActions: Set<Selector> = [#selector(NSText.cut(_:)), #selector(NSText.copy(_:)), #selector(NSText.paste(_:)),
                                          #selector(NSText.selectAll(_:)), Selector(("undo:")), Selector(("redo:"))]
        func isEdit(_ m: NSMenu?) -> Bool { m?.items.contains { $0.action == #selector(NSText.paste(_:)) } ?? false }

        for item in Array(main.items.dropFirst()) where !isEdit(item.submenu) && !MainActor.assumeIsolated({ AppMenus.shared.owns(item) }) {
            main.removeItem(item)
        }
        MainActor.assumeIsolated { AppMenus.shared.install(into: main) }

        if let app = main.items.first?.submenu {
            for i in Array(app.items) {
                if i.submenu != nil || i.action == #selector(NSApplication.hideOtherApplications(_:))
                    || i.action == #selector(NSApplication.unhideAllApplications(_:)) { app.removeItem(i) }
            }
            tidy(app)
            MainActor.assumeIsolated { AppInfo.localizeMenu() }
        }
        if let edit = main.items.dropFirst().first(where: { isEdit($0.submenu) })?.submenu {
            for i in Array(edit.items) where !i.isSeparatorItem && !(i.action.map { editActions.contains($0) } ?? false) { edit.removeItem(i) }
            tidy(edit)
        }
    }

    /// Bỏ dải phân cách thừa ở đầu, cuối và liền nhau.
    private func tidy(_ menu: NSMenu) {
        var prevSep = true
        for i in Array(menu.items) {
            if i.isSeparatorItem { if prevSep { menu.removeItem(i) } else { prevSep = true } } else { prevSep = false }
        }
        while let last = menu.items.last, last.isSeparatorItem { menu.removeItem(last) }
    }

    func applicationWillTerminate(_ notification: Notification) {
        MainActor.assumeIsolated { Brain.shared.shutdown() }
    }
}

enum AppInfo {
    static var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.1.2" }
    static var build: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "2" }

    static func aboutTitle(_ lang: Lang) -> String { lang == .vi ? "Giới thiệu JarvisTerminal" : "About JarvisTerminal" }
    static func settingsTitle(_ lang: Lang) -> String { lang == .vi ? "Cài đặt…" : "Settings…" }
    static func newWindowTitle(_ lang: Lang) -> String { lang == .vi ? "Tab mới" : "New Tab" }

    /// Đổi tiêu đề mục About trực tiếp trên NSMenu (không qua SwiftUI để tránh dựng lại menu).
    @MainActor static func localizeMenu() {
        AppMenus.shared.localize()
        let lang = Brain.shared.lang
        for (titleFor, want) in [(aboutTitle, aboutTitle(lang)), (settingsTitle, settingsTitle(lang)), (newWindowTitle, newWindowTitle(lang))] {
            let titles = Set(Lang.allCases.map(titleFor))
            for item in NSApp.mainMenu?.items.first?.submenu?.items ?? [] where titles.contains(item.title) && item.title != want {
                item.title = want
            }
        }
    }

    private static var aboutWindow: NSWindow?

    /// Icon app để hiện trong giao diện. Với icon Liquid Glass (Assets.car) NSApp.applicationIconImage
    /// có lúc trả về icon trống, nên ưu tiên AppIcon.icns đóng kèm trong bundle.
    @MainActor static let iconImage: NSImage = {
        if let url = Bundle.main.url(forResource: "AppIcon", withExtension: "icns"), let img = NSImage(contentsOf: url) { return img }
        return NSApp.applicationIconImage
    }()

    /// Cửa sổ About: hình demo bên trái, logo vô-lăng + lời giới thiệu bên phải.
    @MainActor static func showAbout() {
        if let w = aboutWindow {
            NSApp.activate(ignoringOtherApps: true)
            w.makeKeyAndOrderFront(nil)
            return
        }
        let host = NSHostingController(rootView: AboutView(brain: Brain.shared))
        let w = NSWindow(contentViewController: host)
        w.title = aboutTitle(Brain.shared.lang)
        w.styleMask = [.titled, .closable]
        w.isReleasedWhenClosed = false
        host.view.layoutSubtreeIfNeeded()
        w.setContentSize(host.view.fittingSize)   // cao vừa đủ để hiện hết nội dung
        w.center()
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: w, queue: .main) { _ in
            MainActor.assumeIsolated { aboutWindow = nil }
        }
        aboutWindow = w
        NSApp.activate(ignoringOtherApps: true)
        w.makeKeyAndOrderFront(nil)
    }
}

struct AboutView: View {
    let brain: Brain

    struct Credit: Identifiable {
        let name: String
        let vi: String
        let en: String
        /// Giấy phép; rỗng thì không hiện nhãn.
        let license: String
        let url: String?
        var id: String { name }
    }
    struct CreditGroup: Identifiable {
        let vi: String
        let en: String
        let items: [Credit]
        var id: String { en }
    }

    /// Giữ khớp với core/Cargo.toml, voice/*.py và các gói mà màn hình "Cài đặt một lần" tải.
    private static let groups: [CreditGroup] = [
        CreditGroup(vi: "Mô hình AI", en: "AI models", items: [
            Credit(name: "PhoWhisper-medium (VinAI)", vi: "Nhận dạng tiếng Việt offline", en: "Offline Vietnamese speech recognition", license: "BSD-3-Clause", url: "https://github.com/VinAIResearch/PhoWhisper"),
            Credit(name: "Silero VAD", vi: "Lọc đoạn không có tiếng nói", en: "Filters out non-speech audio", license: "MIT", url: "https://github.com/snakers4/silero-vad"),
            Credit(name: "VieNeu-TTS", vi: "Giọng đọc tiếng Việt cục bộ (tuỳ chọn)", en: "Local Vietnamese text-to-speech (optional)", license: "", url: nil),
        ]),
        CreditGroup(vi: "Giọng nói (Python)", en: "Voice (Python)", items: [
            Credit(name: "faster-whisper", vi: "Chạy mô hình Whisper / PhoWhisper", en: "Runs Whisper / PhoWhisper models", license: "MIT", url: "https://github.com/SYSTRAN/faster-whisper"),
            Credit(name: "CTranslate2", vi: "Bộ suy luận nhanh cho mô hình", en: "Fast inference engine for the models", license: "MIT", url: "https://github.com/OpenNMT/CTranslate2"),
            Credit(name: "uv", vi: "Cài Python và thư viện", en: "Installs Python and packages", license: "MIT / Apache-2.0", url: "https://github.com/astral-sh/uv"),
        ]),
        CreditGroup(vi: "Lõi terminal (Rust)", en: "Terminal core (Rust)", items: [
            Credit(name: "portable-pty", vi: "Mở phiên terminal (PTY)", en: "Opens terminal sessions (PTY)", license: "MIT", url: "https://github.com/wezterm/wezterm"),
            Credit(name: "vt100", vi: "Dựng màn hình terminal", en: "Terminal screen emulation", license: "MIT", url: "https://github.com/doy/vt100-rust"),
            Credit(name: "Serde · serde_json", vi: "Đọc ghi dữ liệu JSON", en: "JSON serialization", license: "MIT / Apache-2.0", url: "https://serde.rs"),
            Credit(name: "unicode-normalization", vi: "Chuẩn hoá chữ tiếng Việt có dấu", en: "Normalizes accented Vietnamese text", license: "MIT / Apache-2.0", url: "https://github.com/unicode-rs/unicode-normalization"),
            Credit(name: "libc", vi: "Gọi hệ thống trên macOS / Linux", en: "System calls on macOS / Linux", license: "MIT / Apache-2.0", url: "https://github.com/rust-lang/libc"),
        ]),
    ]

    @ViewBuilder private func creditRow(_ c: Credit) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                Text(c.name).font(.caption.bold())
                Text(brain.tr(c.vi, c.en)).font(.caption).foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            if !c.license.isEmpty {
                Text(c.license)
                    .font(.system(size: 10, weight: .medium))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 7).padding(.vertical, 2)
                    .background(Color.primary.opacity(0.07), in: Capsule())
            }
            if let link = c.url, let url = URL(string: link) {
                Link(destination: url) { Image(systemName: "arrow.up.right.square") }
                    .help(link)
            }
        }
    }

    private var credits: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "heart.fill").foregroundStyle(.pink)
                Text(brain.tr("Cảm ơn cộng đồng mã nguồn mở", "Thanks to the open-source community")).font(.headline)
            }
            Text(brain.tr("JarvisTerminal đứng trên vai những dự án và mô hình AI mở dưới đây. Xin cảm ơn các tác giả và người đóng góp.",
                          "JarvisTerminal stands on the shoulders of the open projects and AI models below. Thank you to their authors and contributors."))
                .font(.callout).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            ForEach(Self.groups) { g in
                Text(brain.tr(g.vi, g.en)).font(.caption.bold()).foregroundStyle(Color.accentColor).padding(.top, 4)
                ForEach(g.items) { creditRow($0) }
            }
            Text(brain.tr("Mỗi dự án giữ giấy phép riêng của mình.",
                          "Each project keeps its own license."))
                .font(.caption2).foregroundStyle(.secondary).padding(.top, 4)
        }
    }
    /// Hiện trong mục Giới thiệu của Cài đặt: không padding / bề rộng cố định (Form lo phần đó).
    var embedded = false
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Hình minh hoạ tự vẽ (không dùng ảnh có bản quyền).
            HandsFreeIllustration(vi: brain.lang == .vi)
            HStack(spacing: 12) {
                Image(nsImage: AppInfo.iconImage)
                    .resizable().frame(width: 56, height: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text("JarvisTerminal").font(.title2.bold())
                    Text(brain.tr("Phiên bản", "Version") + " \(AppInfo.version) (\(AppInfo.build))")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            if embedded {
                HStack(spacing: 8) {
                    Image(systemName: "steeringwheel").font(.title2).foregroundStyle(Color.accentColor)
                    Text("Hands-free").font(.headline)
                }
                Text(brain.tr("Hands-free là khi đôi tay bận: đang nấu ăn, chăm con, lái xe… không thể chạm vào máy, nhưng ý tưởng cứ tuôn ra và bạn muốn làm ngay.",
                              "Hands-free is for when your hands are busy: cooking, looking after the kids, driving… you can't touch the computer, but ideas keep coming and you want to act on them right now."))
                    .font(.callout)
                    .lineLimit(nil)
                    .fixedSize(horizontal: false, vertical: true)
                Text(brain.tr("Chỉ cần gọi “Jarvis”, nói việc cần làm. Jarvis chuyển lệnh cho Kiro hoặc Claude (tiếng Việt / Anh) rồi đọc kết quả cho bạn nghe.",
                              "Just say “Jarvis” and tell it what to do. Jarvis passes your words to Kiro or Claude (Vietnamese / English) and reads the result back to you."))
                    .font(.callout).foregroundStyle(.secondary)
                    .lineLimit(nil)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "lock.shield").font(.title3).foregroundStyle(Color.accentColor)
                    Text(brain.tr("Riêng tư: nhận dạng giọng nói (speech to text) luôn chạy offline ngay trên máy của bạn, không gửi giọng nói ra ngoài, tránh lộ thông tin nhạy cảm.",
                                  "Privacy: speech to text always runs offline, on your own device. Your voice is never sent out, so sensitive information stays with you."))
                        .font(.callout).foregroundStyle(.secondary)
                        .lineLimit(nil)
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "arrow.down.circle").font(.title3).foregroundStyle(Color.accentColor)
                    Text(brain.tr("Cài một lần: lần đầu mở app, màn hình “Cài đặt một lần” tải mọi thứ cần dùng (tiếng Việt dùng PhoWhisper-medium của VinAI, miễn phí). Xong là dùng luôn, không cần vào System Settings.",
                                  "One-time setup: on first launch, the “One-time setup” screen downloads everything needed (Vietnamese uses VinAI's free PhoWhisper-medium). Then it just works, no System Settings needed."))
                        .font(.callout)
                        .lineLimit(nil)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Divider()
                credits
                Divider()
            } else {
                Text(brain.tr("Hands-free: gọi “Jarvis”, nói việc cần làm, Jarvis chuyển lệnh cho Kiro hoặc Claude rồi đọc kết quả cho bạn nghe.",
                              "Hands-free: say “Jarvis”, tell it what to do, and it passes your words to Kiro or Claude and reads the result back."))
                    .font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                Button {
                    SettingsWindow.show(.about)
                } label: {
                    Label(brain.tr("Xem thêm về JarvisTerminal", "More about JarvisTerminal"), systemImage: "info.circle")
                }
                .controlSize(.large)
                Divider()
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(brain.tr("Tác giả: ", "Author: ") + "LÊ NGỌC ANH").font(.caption.bold())
                HStack(spacing: 8) {
                    Text("anhle.ait@gmail.com").font(.caption).textSelection(.enabled)
                    Button {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString("anhle.ait@gmail.com", forType: .string)
                        copied = true
                        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { copied = false }
                    } label: {
                        Label(copied ? brain.tr("Đã chép", "Copied") : brain.tr("Chép", "Copy"),
                              systemImage: copied ? "checkmark" : "doc.on.doc")
                    }
                    Button {
                        if let url = URL(string: "mailto:anhle.ait@gmail.com") { NSWorkspace.shared.open(url) }
                    } label: {
                        Label(brain.tr("Gửi mail", "Send mail"), systemImage: "envelope")
                    }
                }
                .font(.caption)
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .padding(embedded ? 0 : 20)
        .padding(.vertical, embedded ? 8 : 0)
        .frame(width: embedded ? nil : 440)
        .frame(maxWidth: embedded ? 560 : nil, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
    }
}

@main
struct JarvisApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var brain = Brain.shared

    var body: some Scene {
        WindowGroup {
            ContentView(brain: brain)
        }
        .windowStyle(.hiddenTitleBar)
        .windowBackgroundDragBehavior(.enabled)
        .defaultSize(width: 720, height: 780)
        .commands {
            CommandGroup(replacing: .newItem) {}          // một cửa sổ duy nhất
            CommandGroup(replacing: .appInfo) {
                // Không đọc `brain` ở đây: commands phụ thuộc state sẽ dựng lại menu mỗi lần đổi,
                // đụng với trimMenus() thành vòng lặp làm treo UI. Tiêu đề được đổi qua AppInfo.localizeMenu().
                Button(AppInfo.aboutTitle(.en)) { AppInfo.showAbout() }
            }
            CommandGroup(replacing: .appSettings) {
                Button(AppInfo.settingsTitle(.en)) { Brain.shared.openSettings() }
                    .keyboardShortcut(",")
                // ⌘N: tab mới (⌘T và các menu Tab / Xem / Phiên / Giọng nói ở `AppMenus`).
                Button(AppInfo.newWindowTitle(.en)) { Brain.shared.newTab() }
                    .keyboardShortcut("n")
            }
        }

    }
}
