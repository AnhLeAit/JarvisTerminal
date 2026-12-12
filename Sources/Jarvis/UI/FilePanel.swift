import SwiftUI
import QuickLookUI

/// Panel bên phải: liệt kê nội dung thư mục làm việc hiện tại (không đi vào thư mục con).
/// Mỗi mục có dung lượng, ngày sửa và trạng thái git. Bấm đúp hoặc kéo vào terminal để chèn đường dẫn.
struct FilePanel: View {
    @Bindable var brain: Brain
    @State private var items: [Item] = []
    @State private var git = GitInfo()
    @State private var selected: URL?
    @State private var backHover = false
    @State private var browse: URL?     // thư mục đang xem; nil = thư mục làm việc

    struct Item: Identifiable {
        let url: URL
        let isDir: Bool
        let size: Int64?        // nil với thư mục
        let modified: String?   // đã định dạng sẵn ("2 phút trước")
        let icon: NSImage       // lấy sẵn một lần, không gọi lại mỗi lần vẽ
        var id: URL { url }
    }

    /// Trạng thái git của thư mục: nhánh + thay đổi theo tên mục cấp một (thư mục con gộp lại).
    struct GitInfo {
        var branch: String?
        var changes: [String: (code: String, count: Int)] = [:]
        var total: Int { changes.values.reduce(0) { $0 + $1.count } }
    }

    private var root: URL { URL(fileURLWithPath: brain.workingDir, isDirectory: true).standardizedFileURL }
    private var dir: URL { browse ?? root }
    private var atRoot: Bool { dir.path == root.path }

    private func go(_ u: URL?) { selected = nil; browse = (u?.path == root.path) ? nil : u; reload() }

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider().opacity(0.3)
            if items.isEmpty {
                Text(brain.tr("Thư mục trống", "Empty folder"))
                    .font(.system(size: 13)).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(items) { row($0) }
                    }
                    .padding(.vertical, 4)
                }
            }
            Divider().opacity(0.3)
            Text(summary)
                .font(.system(size: 11)).foregroundStyle(.secondary)
                .padding(.horizontal, 12).padding(.vertical, 7)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(width: 270)
        .background(.black.opacity(0.18), in: RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(.primary.opacity(0.12)))
        .clipShape(RoundedRectangle(cornerRadius: 12))
        // Nền panel luôn tối (đen 18% trên aurora): giữ bộ màu dark mode cả khi app ở light mode để chữ dễ đọc.
        .environment(\.colorScheme, .dark)
        .onAppear { reload() }
        .onChange(of: brain.workingDir) { browse = nil; reload() }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Button { go(dir.deletingLastPathComponent()) } label: {
                    Image(systemName: "chevron.left").font(.system(size: 14, weight: .semibold))
                        .frame(width: 34, height: 30)
                        .background(Color.primary.opacity(atRoot ? 0.04 : backHover ? 0.2 : 0.1), in: RoundedRectangle(cornerRadius: 8))
                        .contentShape(RoundedRectangle(cornerRadius: 8))
                }
                .buttonStyle(PressStyle())
                .foregroundStyle(atRoot ? Color.secondary.opacity(0.35) : Color.primary)
                .disabled(atRoot)
                .onHover { backHover = $0 }
                .animation(.easeOut(duration: 0.12), value: backHover)
                .help(brain.tr("Quay lại thư mục cha", "Back to parent folder"))
                Image(systemName: "folder.fill").foregroundStyle(.secondary)
                Text(dir.lastPathComponent.isEmpty ? "/" : dir.lastPathComponent)
                    .font(.system(size: 13, weight: .semibold)).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
                Button { reload() } label: { Image(systemName: "arrow.clockwise").font(.system(size: 12)) }
                    .buttonStyle(.plain).foregroundStyle(.secondary)
                    .help(brain.tr("Làm mới", "Refresh"))
            }
            if let b = git.branch {
                HStack(spacing: 5) {
                    Image(systemName: "arrow.triangle.branch").font(.system(size: 10))
                    Text(b).lineLimit(1).truncationMode(.middle)
                    Text(git.total == 0 ? brain.tr("sạch", "clean") : brain.tr("\(git.total) thay đổi", "\(git.total) changed"))
                        .foregroundStyle(git.total == 0 ? Color.green : Color.orange)
                }
                .font(.system(size: 11)).foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
    }

    private var summary: String {
        let dirs = items.filter(\.isDir).count
        let files = items.count - dirs
        let bytes = items.reduce(Int64(0)) { $0 + ($1.size ?? 0) }
        return brain.tr("\(dirs) thư mục · \(files) file · \(Self.sizeText(bytes))",
                        "\(dirs) folders · \(files) files · \(Self.sizeText(bytes))")
    }

    private func row(_ it: Item) -> some View {
        FileRow(it: it, change: git.changes[it.url.lastPathComponent], selected: selected == it.url,
                tip: it.isDir ? brain.tr("Bấm đúp để mở thư mục · kéo vào terminal để chèn đường dẫn", "Double-click to open · drag into the terminal to insert the path")
                              : brain.tr("Bấm đúp để mở file (như Finder) · kéo vào terminal để chèn đường dẫn", "Double-click to open (like Finder) · drag into the terminal to insert the path"),
                select: { selected = it.url },
                open: { if it.isDir { go(it.url) } else { NSWorkspace.shared.open(it.url) } },
                insert: { brain.pasteFiles([it.url]) },
                insertLabel: brain.tr("Chèn đường dẫn vào terminal", "Insert path into terminal"),
                quickLabel: brain.tr("Xem nhanh", "Quick Look"),
                revealLabel: brain.tr("Hiện trong Finder", "Reveal in Finder"))
    }

    static let relative: RelativeDateTimeFormatter = {
        let f = RelativeDateTimeFormatter(); f.unitsStyle = .abbreviated; f.dateTimeStyle = .named; return f
    }()

    static func sizeText(_ b: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: b, countStyle: .file)
    }

    private func reload() {
        let d = dir
        Task.detached {
            let keys: [URLResourceKey] = [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey]
            let list = (try? FileManager.default.contentsOfDirectory(at: d, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles])) ?? []
            let its = list.map { u -> Item in
                let v = try? u.resourceValues(forKeys: Set(keys))
                let isDir = v?.isDirectory ?? false
                return Item(url: u, isDir: isDir, size: isDir ? nil : v?.fileSize.map(Int64.init), modified: v?.contentModificationDate.map { Self.relative.localizedString(for: $0, relativeTo: Date()) },
                            icon: NSWorkspace.shared.icon(forFile: u.path))
            }.sorted {
                $0.isDir != $1.isDir ? $0.isDir : $0.url.lastPathComponent.localizedStandardCompare($1.url.lastPathComponent) == .orderedAscending
            }
            let g = Self.readGit(d)
            await MainActor.run { items = its; git = g }
        }
    }

    private static func runGit(_ dir: URL, _ args: [String]) -> String? {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        p.arguments = ["-C", dir.path] + args
        let out = Pipe()
        p.standardOutput = out; p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { return nil }
        let data = out.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return p.terminationStatus == 0 ? String(decoding: data, as: UTF8.self) : nil
    }

    private static func readGit(_ dir: URL) -> GitInfo {
        var info = GitInfo()
        guard let top = runGit(dir, ["rev-parse", "--show-toplevel"])?.trimmingCharacters(in: .whitespacesAndNewlines), !top.isEmpty,
              let br = runGit(dir, ["rev-parse", "--abbrev-ref", "HEAD"]) else { return info }
        info.branch = br.trimmingCharacters(in: .whitespacesAndNewlines)
        // Đường dẫn trong `status` tính từ gốc repo; đổi sang tương đối với thư mục đang xem.
        let prefix = (runGit(dir, ["rev-parse", "--show-prefix"]) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard let st = runGit(dir, ["status", "--porcelain=v1", "-z", "--untracked-files=normal"]) else { return info }
        var parts = st.split(separator: "\0", omittingEmptySubsequences: true).map(String.init)
        while !parts.isEmpty {
            let e = parts.removeFirst()
            guard e.count > 3 else { continue }
            let xy = String(e.prefix(2)); var path = String(e.dropFirst(3))
            if xy.contains("R") || xy.contains("C"), !parts.isEmpty { path = parts.removeFirst() == "" ? path : path }  // bỏ đường dẫn gốc của rename
            guard path.hasPrefix(prefix) else { continue }
            let rel = String(path.dropFirst(prefix.count))
            let name = String(rel.split(separator: "/", maxSplits: 1).first ?? "").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            guard !name.isEmpty else { continue }
            let code = xy == "??" ? "?" : (xy.first == " " ? String(xy.last!) : String(xy.first!))
            let old = info.changes[name]
            info.changes[name] = (old?.code ?? code, (old?.count ?? 0) + 1)
        }
        return info
    }
}

/// Xem trước file bằng Quick Look, giống nhấn Space trong Finder.
final class QuickLook: NSObject, QLPreviewPanelDataSource {
    static let shared = QuickLook()
    private var url: URL?

    func show(_ u: URL) {
        url = u
        guard let panel = QLPreviewPanel.shared() else { return }
        panel.dataSource = self
        panel.reloadData()
        panel.makeKeyAndOrderFront(nil)
    }

    func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int { url == nil ? 0 : 1 }
    func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> QLPreviewItem! { url as NSURL? }
}

/// Nút nhấn có hiệu ứng thu nhỏ nhẹ khi đang bấm.
private struct PressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .animation(.easeOut(duration: 0.1), value: configuration.isPressed)
    }
}

/// Một dòng file. Trạng thái rê chuột nằm trong chính dòng này nên rê chuột chỉ vẽ lại đúng dòng đó.
private struct FileRow: View {
    let it: FilePanel.Item
    let change: (code: String, count: Int)?
    let selected: Bool
    let tip: String
    let select: () -> Void
    let open: () -> Void
    let insert: () -> Void
    let insertLabel: String
    let quickLabel: String
    let revealLabel: String
    @State private var hover = false

    var body: some View {
        HStack(spacing: 10) {
            Image(nsImage: it.icon).resizable().frame(width: 26, height: 26)
            VStack(alignment: .leading, spacing: 2) {
                Text(it.url.lastPathComponent).font(.system(size: 13, weight: .medium)).lineLimit(1).truncationMode(.middle)
                HStack(spacing: 6) {
                    if let s = it.size { Text(FilePanel.sizeText(s)) }
                    if let m = it.modified { Text(m) }
                }
                .font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
            if let change { badge(change.code, count: it.isDir ? change.count : 0) }
        }
        .padding(.horizontal, 12).padding(.vertical, 6)
        .background(
            RoundedRectangle(cornerRadius: 8)
                .fill(selected ? Color.accentColor.opacity(0.35) : hover ? Color.primary.opacity(0.09) : Color.clear)
                .padding(.horizontal, 4)
        )
        .contentShape(Rectangle())
        .onHover { hover = $0 }
        .onTapGesture(count: 2, perform: open)
        .onTapGesture(perform: select)
        .onDrag { NSItemProvider(object: it.url as NSURL) }
        .contextMenu {
            Button(insertLabel, action: insert)
            if !it.isDir { Button(quickLabel) { QuickLook.shared.show(it.url) } }
            Button(revealLabel) { NSWorkspace.shared.activateFileViewerSelecting([it.url]) }
        }
        .help(tip)
    }

    private func badge(_ code: String, count: Int) -> some View {
        let color: Color = switch code {
        case "?", "A": .green
        case "D": .red
        default: .orange
        }
        return Text(count > 1 ? "\(code) \(count)" : code)
            .font(.system(size: 10, weight: .bold, design: .monospaced))
            .foregroundStyle(color)
            .padding(.horizontal, 5).padding(.vertical, 2)
            .background(color.opacity(0.18), in: RoundedRectangle(cornerRadius: 4))
    }

}
