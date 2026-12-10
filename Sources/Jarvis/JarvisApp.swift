import SwiftUI

/// Đóng cửa sổ hoặc Cmd+Q là thoát hẳn: không chạy nền, dọn mic / terminal / server giọng nói.
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    private var trimming = false
    private var trimQueued = false

    func applicationDidFinishLaunching(_ notification: Notification) {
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

        for item in Array(main.items.dropFirst()) where !isEdit(item.submenu) { main.removeItem(item) }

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

    /// Đổi tiêu đề mục About trực tiếp trên NSMenu (không qua SwiftUI để tránh dựng lại menu).
    @MainActor static func localizeMenu() {
        let titles = Set(Lang.allCases.map(aboutTitle))
        let want = aboutTitle(Brain.shared.lang)
        for item in NSApp.mainMenu?.items.first?.submenu?.items ?? [] where titles.contains(item.title) && item.title != want {
            item.title = want
        }
    }

    /// Hộp thoại About chuẩn của macOS, kèm lời giới thiệu và liên hệ.
    @MainActor static func showAbout() {
        let vi = Brain.shared.lang == .vi
        let credits = NSMutableAttributedString()
        let body = NSMutableParagraphStyle(); body.alignment = .center
        func add(_ s: String, bold: Bool = false, link: String? = nil) {
            var attrs: [NSAttributedString.Key: Any] = [
                .font: bold ? NSFont.boldSystemFont(ofSize: 11) : NSFont.systemFont(ofSize: 11),
                .foregroundColor: NSColor.labelColor, .paragraphStyle: body,
            ]
            if let link { attrs[.link] = URL(string: link) }
            credits.append(NSAttributedString(string: s, attributes: attrs))
        }
        add(vi ? "Điều khiển Kiro và Claude bằng giọng nói (Việt / Anh), nghe kết quả đọc lên. Dùng được khi lái xe.\n\n"
               : "Control Kiro and Claude by voice (Vietnamese / English) and hear the results read aloud. Hands-free for driving.\n\n")
        add(vi ? "Tác giả: " : "Author: ", bold: true); add("LÊ NGỌC ANH\n")
        add("anhle.ait@gmail.com\n", link: "mailto:anhle.ait@gmail.com")
        add(vi ? "\nNếu bạn thích JarvisTerminal, hãy mời mình ly cà phê ☕ (nút Coffee trong app)." : "\nIf you like JarvisTerminal, buy me a coffee ☕ (Coffee button in the app).")
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(options: [
            .applicationName: "JarvisTerminal",
            .applicationVersion: AppInfo.version,
            .version: AppInfo.build,
            .credits: credits,
        ])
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
        .defaultSize(width: 460, height: 780)
        .commands {
            CommandGroup(replacing: .newItem) {}          // một cửa sổ duy nhất
            CommandGroup(replacing: .appInfo) {
                // Không đọc `brain` ở đây: commands phụ thuộc state sẽ dựng lại menu mỗi lần đổi,
                // đụng với trimMenus() thành vòng lặp làm treo UI. Tiêu đề được đổi qua AppInfo.localizeMenu().
                Button(AppInfo.aboutTitle(.en)) { AppInfo.showAbout() }
            }
        }
    }
}
