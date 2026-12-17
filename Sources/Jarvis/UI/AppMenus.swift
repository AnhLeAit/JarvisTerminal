import AppKit

/// Thanh menu của app (dựng bằng AppKit, không qua SwiftUI `commands`: commands phụ thuộc state làm SwiftUI dựng lại menu,
/// đụng `trimMenus()` thành vòng lặp). Tiêu đề theo ngôn ngữ và dấu ✓ được cập nhật mỗi lần mở menu (`menuNeedsUpdate`).
@MainActor final class AppMenus: NSObject, NSMenuDelegate {
    static let shared = AppMenus()
    private var brain: Brain { Brain.shared }
    private var menus: [NSMenuItem] = []

    /// Một mục menu chạy closure; tiêu đề hai thứ tiếng, trạng thái ✓ / bật-tắt tính lúc mở menu.
    final class Item: NSMenuItem {
        var vi = "", en = ""
        var run: () -> Void = {}
        var isOn: (() -> Bool)?
        var enabledIf: (() -> Bool)?
        @objc func fire(_ sender: Any?) { run() }
    }

    private func item(_ vi: String, _ en: String, _ key: String = "", _ mods: NSEvent.ModifierFlags = .command,
                      on: (() -> Bool)? = nil, enabled: (() -> Bool)? = nil, _ run: @escaping () -> Void) -> Item {
        let i = Item(title: en, action: #selector(Item.fire(_:)), keyEquivalent: key)
        i.target = i
        i.keyEquivalentModifierMask = key.isEmpty ? [] : mods
        i.vi = vi; i.en = en; i.run = run; i.isOn = on; i.enabledIf = enabled
        return i
    }

    private func menu(_ vi: String, _ en: String, _ items: [NSMenuItem]) -> NSMenuItem {
        let m = NSMenu(title: en)
        m.delegate = self
        m.autoenablesItems = false
        items.forEach(m.addItem)
        let top = Item(title: en, action: nil, keyEquivalent: "")
        top.vi = vi; top.en = en
        top.submenu = m
        return top
    }

    private func sub(_ vi: String, _ en: String, _ items: [NSMenuItem]) -> NSMenuItem { menu(vi, en, items) }

    func owns(_ item: NSMenuItem) -> Bool { menus.contains { $0 === item } }

    /// Chèn các menu vào sau menu app (và quanh menu Edit). Gọi lại nhiều lần cũng chỉ chèn một lần.
    func install(into main: NSMenu) {
        if menus.isEmpty { menus = build() }
        guard !menus.contains(where: { main.items.contains($0) }) else { return }
        // Thứ tự: App, Tab, Edit, Xem, Phiên, Giọng nói.
        main.insertItem(menus[0], at: min(1, main.items.count))
        for m in menus.dropFirst() { main.addItem(m) }
        localize(main)
        // Menu Trợ giúp của hệ thống (ô tìm menu).
        if let h = menus.last?.submenu { NSApp.helpMenu = h }
    }

    private func build() -> [NSMenuItem] {
        let b = { Brain.shared }
        let tab = menu("Tab", "Tab", [
            item("Tab mới", "New Tab", "t") { b().newTab() },
            item("Đóng tab", "Close Tab", "w") { b().confirmCloseTab() },
            .separator(),
            item("Tab sau", "Next Tab", "\t", .control) { b().nextTab(1) },
            item("Tab trước", "Previous Tab", "\t", [.control, .shift]) { b().nextTab(-1) },
            .separator(),
            // Danh sách tab: dựng lại mỗi lần mở menu (`menuNeedsUpdate`).
        ])
        tab.submenu?.identifier = NSUserInterfaceItemIdentifier("tabs")

        let view = menu("Xem", "View", [
            item("Ẩn header & footer", "Hide Header & Footer", "h", [.command, .shift], on: { b().hideChrome }) { b().hideChrome.toggle(); b().focusTick += 1 },
            item("Panel file", "File Panel", "e", [.command, .shift], on: { b().showFiles }) { b().showFiles.toggle(); b().focusTick += 1 },
            .separator(),
            item("Phóng to chữ", "Bigger Text", "=") { b().zoom(by: 1.1) },
            item("Thu nhỏ chữ", "Smaller Text", "-") { b().zoom(by: 1 / 1.1) },
            item("Cỡ chữ mặc định", "Actual Size", "0") { b().terminalZoom = 1 },
            .separator(),
            item("Terminal đậm hơn", "Less Transparent", "]", [.command, .option]) { b().terminalAlpha = min(1, b().terminalAlpha + 0.1) },
            item("Terminal trong hơn", "More Transparent", "[", [.command, .option]) { b().terminalAlpha = max(0.1, b().terminalAlpha - 0.1) },
            .separator(),
            sub("Giao diện", "Appearance", Brain.Theme.allCases.map { t in
                item(t == .system ? "Theo hệ thống" : (t == .dark ? "Tối" : "Sáng"), t == .system ? "System" : (t == .dark ? "Dark" : "Light"),
                     on: { b().theme == t }) { b().theme = t }
            }),
            item("Hiệu ứng phím vừa nhấn", "Key Press Animation", on: { b().showKeyFlash }) { b().showKeyFlash.toggle() },
            .separator(),
            item("Toàn màn hình", "Enter Full Screen", "f", [.command, .control]) { (b().mainWindow ?? NSApp.keyWindow)?.toggleFullScreen(nil) },
        ])

        let session = menu("Phiên", "Session", [
            // Trợ lý: dựng lại mỗi lần mở menu.
            .separator(),
            item("Đóng phiên", "Close Session", "w", [.command, .shift], enabled: { b().sessionRunning }) { b().closeSession() },
            item("Chọn thư mục làm việc…", "Choose Working Folder…", "o") { b().chooseFolder() },
            .separator(),
            item("Tự duyệt", "Auto Approve", "a", [.command, .option], on: { b().autoApprove }) { b().autoApprove.toggle() },
            item("Báo khi CLI hỏi / xong việc", "Alert on Prompts", on: { b().alertPrompts }) { b().alertPrompts.toggle() },
        ])
        session.submenu?.identifier = NSUserInterfaceItemIdentifier("session")

        let voice = menu("Giọng nói", "Voice", [
            item("Bật micro", "Microphone On", "m", [.command, .shift], on: { b().listeningEnabled }) { b().toggleListening() },
            item("Tắt tiếng giọng đọc", "Mute Voice", "m", [.command, .option], on: { b().muted }) { b().muted.toggle() },
            item("Vô lăng (tắt mic và loa)", "Steering Wheel (mic and speaker off)", "s", [.command, .option], on: { b().manualMode }) { b().toggleManualMode() },
            .separator(),
            item("Đọc vài dòng cuối", "Read Last Lines", "r", [.command, .option]) { b().toggleRead() },
            item("Đọc lại câu vừa rồi", "Repeat Last", "r", [.command, .option, .shift]) { b().repeatLast() },
            item("Ngừng đọc", "Stop Speaking", ".", [.command]) { b().stopSpeaking() },
            .separator(),
            sub("Ngôn ngữ", "Language", Lang.allCases.map { l in
                item(l == .vi ? "Tiếng Việt" : "English", l == .vi ? "Tiếng Việt" : "English",
                     on: { b().lang == l }, enabled: { b().offlineLangs.contains(l) }) { b().lang = l }
            }),
            item("Ngắt lời khi đang đọc", "Barge-in While Speaking", on: { b().bargeIn }) { b().bargeIn.toggle() },
            .separator(),
            item("Phím tắt giọng nói và bàn phím…", "Voice and Keyboard Shortcuts…", "/", [.command]) { b().showHelp = true },
        ])
        let help = menu("Trợ giúp", "Help", [
            item("Trợ giúp JarvisTerminal", "JarvisTerminal Help", "/", [.command, .shift]) { HelpWindow.show() },
            .separator(),
            item("Bắt đầu", "Getting Started") { HelpWindow.show("start") },
            item("Giọng nói và phím ⌘", "Voice and the ⌘ Key") { HelpWindow.show("voice") },
            item("Danh sách lệnh giọng nói", "Voice Command List") { HelpWindow.show("commands") },
            item("Đọc kết quả và thông báo", "Reading Results and Alerts") { HelpWindow.show("reading") },
            item("Dùng terminal", "Using the Terminal") { HelpWindow.show("terminal") },
            item("Tab và chia màn hình", "Tabs and Split Panes") { HelpWindow.show("tabs") },
            item("Tự duyệt và thư mục tin tưởng", "Auto Approve and Trusted Folders") { HelpWindow.show("approve") },
            item("Trợ lý (Kiro, Claude, tuỳ chỉnh)", "Agents (Kiro, Claude, custom)") { HelpWindow.show("agents") },
            item("Panel file", "File Panel") { HelpWindow.show("files") },
            item("Giao diện và cửa sổ", "Interface and Window") { HelpWindow.show("layout") },
            item("Cài đặt", "Settings") { HelpWindow.show("settings") },
            item("Biểu tượng thanh menu", "Menu Bar Icon") { HelpWindow.show("menubar") },
            .separator(),
            item("Phím tắt", "Keyboard Shortcuts") { HelpWindow.show("shortcuts") },
            item("Xử lý sự cố", "Troubleshooting") { HelpWindow.show("troubleshooting") },
        ])
        return [tab, view, session, voice, help]
    }

    // MARK: NSMenuDelegate
    func menuNeedsUpdate(_ menu: NSMenu) {
        let b = brain
        if menu.identifier?.rawValue == "tabs" {
            // Bỏ danh sách cũ (sau dải phân cách cuối) rồi dựng lại theo tab hiện có.
            if let last = menu.items.lastIndex(where: \.isSeparatorItem) {
                while menu.items.count > last + 1 { menu.removeItem(at: last + 1) }
            }
            for (i, t) in b.tabs.enumerated() {
                let it = item(t.title, t.title, i < 9 ? String(i + 1) : "", on: { i == Brain.shared.activeTab }) { Brain.shared.selectTab(i) }
                it.toolTip = t.workingDir
                menu.addItem(it)
            }
        }
        if menu.identifier?.rawValue == "session" {
            while let first = menu.items.first, !first.isSeparatorItem { menu.removeItem(first) }
            for (i, a) in b.agents.enumerated().reversed() {
                let it = item("Mở \(a.title)", "Open \(a.title)", i < 2 ? (a.id == "kiro" ? "k" : "l") : "", [.command, .option]) { Brain.shared.launch(a) }
                menu.insertItem(it, at: 0)
            }
        }
        for case let i as Item in menu.items {
            i.title = b.lang == .vi ? i.vi : i.en
            if let on = i.isOn { i.state = on() ? .on : .off }
            i.isEnabled = i.enabledIf.map { $0() } ?? true
        }
    }

    /// Đổi tiêu đề các menu trên cùng theo ngôn ngữ (gọi từ `AppInfo.localizeMenu`).
    func localize(_ main: NSMenu? = NSApp.mainMenu) {
        let vi = brain.lang == .vi
        for case let m as Item in menus {
            m.title = vi ? m.vi : m.en
            m.submenu?.title = m.title
        }
        _ = main
    }
}
