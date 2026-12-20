import Foundation

/// Bố cục tab đã lưu (UserDefaults "tabLayout"): thứ tự tab, thư mục / trợ lý / cỡ chữ của từng tab, tab đang mở,
/// cây chia màn hình và nhóm tab của từng ô. Mở lại app thì dựng lại đúng như lúc tắt (phiên terminal chưa chạy).
struct SavedTabLayout: Codable, Equatable {
    struct Tab: Codable, Equatable {
        var dir: String
        var agent: String
        var zoom: Double
    }
    /// Cây chia màn hình; lá là chỉ số tab trong `tabs`.
    indirect enum Node: Codable, Equatable {
        case leaf(Int)
        case split(horizontal: Bool, ratio: Double, a: Node, b: Node)
    }
    var tabs: [Tab]
    var active: Int
    var root: Node?
    var groups: [[Int]]

    static let key = "tabLayout"
    /// Lần lưu gần nhất: không đổi thì không ghi lại.
    @MainActor static var lastSaved: Data?

    static func load() -> SavedTabLayout? {
        guard let d = UserDefaults.standard.data(forKey: key),
              let s = try? JSONDecoder().decode(SavedTabLayout.self, from: d), !s.tabs.isEmpty else { return nil }
        return s
    }
}

extension Brain {
    /// Ghi bố cục hiện tại (gọi mỗi giây và lúc thoát app); giống lần trước thì bỏ qua.
    func saveTabLayout() {
        let ids = tabs.map(\.id)
        func node(_ n: PaneNode) -> SavedTabLayout.Node? {
            switch n {
            case .leaf(let id): return ids.firstIndex(of: id).map { .leaf($0) }
            case .split(_, let ax, let r, let a, let b):
                guard let na = node(a), let nb = node(b) else { return nil }
                return .split(horizontal: ax == .horizontal, ratio: Double(r), a: na, b: nb)
            }
        }
        let s = SavedTabLayout(
            tabs: tabs.map { .init(dir: $0.workingDir, agent: $0.agent.id, zoom: $0.zoom) },
            active: tabs.firstIndex { $0.id == tab.id } ?? 0,
            root: paneRoot.flatMap(node),
            groups: paneGroups.map { $0.compactMap { ids.firstIndex(of: $0) } })
        guard let d = try? JSONEncoder().encode(s), d != SavedTabLayout.lastSaved else { return }
        SavedTabLayout.lastSaved = d
        UserDefaults.standard.set(d, forKey: SavedTabLayout.key)
    }

    /// Dựng lại tab và bố cục đã lưu. Thư mục không còn thì dùng thư mục nhà; trợ lý đã xoá thì dùng `fallback`.
    static func restoreTabLayout(agents: [Agent], fallback: Agent)
        -> (tabs: [TerminalTab], active: Int, root: PaneNode?, groups: [[UUID]])? {
        guard let s = SavedTabLayout.load() else { return nil }
        let fm = FileManager.default
        let tabs = s.tabs.map { t -> TerminalTab in
            var isDir: ObjCBool = false
            let dir = fm.fileExists(atPath: t.dir, isDirectory: &isDir) && isDir.boolValue ? t.dir : NSHomeDirectory()
            let tab = TerminalTab(agent: agents.first { $0.id == t.agent } ?? fallback, workingDir: dir)
            tab.zoom = min(4, max(0.5, t.zoom))
            return tab
        }
        let ids = tabs.map(\.id)
        func node(_ n: SavedTabLayout.Node) -> PaneNode? {
            switch n {
            case .leaf(let i): return ids.indices.contains(i) ? .leaf(ids[i]) : nil
            case .split(let h, let r, let a, let b):
                let na = node(a), nb = node(b)
                if let na, let nb {
                    return .split(id: UUID(), axis: h ? .horizontal : .vertical, ratio: CGFloat(min(0.9, max(0.1, r))), a: na, b: nb)
                }
                return na ?? nb
            }
        }
        var root = s.root.flatMap(node)
        // Bố cục hỏng (lá trùng, chỉ còn một ô): bỏ chia, chỉ giữ tab.
        if let r = root, r.leaves.count < 2 || Set(r.leaves).count != r.leaves.count { root = nil }
        let groups = root == nil ? [] : s.groups.map { $0.filter(ids.indices.contains).map { ids[$0] } }.filter { !$0.isEmpty }
        var active = ids.indices.contains(s.active) ? s.active : 0
        if let ls = root?.leaves, !ls.contains(ids[active]), let k = ids.firstIndex(of: ls[0]) { active = k }
        if let data = try? JSONEncoder().encode(s) { SavedTabLayout.lastSaved = data }
        return (tabs, active, root, groups)
    }
}
