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
    static var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.1" }
    static var build: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "1" }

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
