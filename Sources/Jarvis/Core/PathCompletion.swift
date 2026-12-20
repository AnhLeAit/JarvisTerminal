import Foundation

/// Tab gợi ý tên file / thư mục (và tên lệnh ở từ đầu tiên) cho ô gõ lệnh khi chưa mở terminal, giống zsh:
/// một kết quả thì điền luôn, nhiều kết quả thì điền phần chung, nhấn Tab tiếp để lần lượt qua từng kết quả.
enum PathCompletion {
    struct Result {
        /// Các lựa chọn đã escape sẵn để chèn vào dòng lệnh (thư mục có "/" ở cuối).
        var options: [String]
        /// Phần chung dài nhất của các lựa chọn (đã escape).
        var common: String
        /// Chỉ một kết quả và là file / lệnh (không phải thư mục): thêm dấu cách sau khi điền.
        var finished: Bool
    }

    /// Từ đang gõ ngay trước con trỏ: vị trí bắt đầu (UTF-16) và chữ gốc (còn escape). Dấu cách có "\" đứng trước không tách từ.
    static func token(in s: NSString, cursor: Int) -> (start: Int, raw: String) {
        var i = cursor
        while i > 0 {
            let c = s.character(at: i - 1)
            if c == 32 || c == 9 {
                var slashes = 0, j = i - 1
                while j > 0, s.character(at: j - 1) == 92 { slashes += 1; j -= 1 }
                if slashes % 2 == 0 { break }
            }
            i -= 1
        }
        return (i, s.substring(with: NSRange(location: i, length: cursor - i)))
    }

    static func unescape(_ s: String) -> String {
        var out = "", esc = false
        for ch in s {
            if esc { out.append(ch); esc = false } else if ch == "\\" { esc = true } else { out.append(ch) }
        }
        return out
    }

    static func escape(_ s: String) -> String {
        let special = Set(" \t\\'\"()[]{}&;|<>$`!*?#")
        var out = ""
        for ch in s {
            if special.contains(ch) { out.append("\\") }
            out.append(ch)
        }
        return out
    }

    /// `firstWord`: từ đầu tiên của dòng lệnh, không có "/" thì gợi ý thêm tên lệnh trong $PATH.
    static func complete(_ raw: String, cwd: String, firstWord: Bool) -> Result? {
        let text = unescape(raw)
        if text == "~" { return Result(options: ["~/"], common: "~/", finished: false) }
        let dirPart: String, prefix: String
        if let slash = text.lastIndex(of: "/") {
            dirPart = String(text[...slash]); prefix = String(text[text.index(after: slash)...])
        } else {
            dirPart = ""; prefix = text
        }
        let fm = FileManager.default
        let dir = (dirPart.isEmpty ? cwd : (dirPart.hasPrefix("/") || dirPart.hasPrefix("~") ? (dirPart as NSString).expandingTildeInPath
                                           : (cwd as NSString).appendingPathComponent(dirPart)))
        let showHidden = prefix.hasPrefix(".")

        var entries: [(name: String, isDir: Bool)] = []
        for name in (try? fm.contentsOfDirectory(atPath: dir)) ?? [] {
            if !showHidden, name.hasPrefix(".") { continue }
            var isDir: ObjCBool = false
            fm.fileExists(atPath: (dir as NSString).appendingPathComponent(name), isDirectory: &isDir)
            entries.append((name, isDir.boolValue))
        }
        if firstWord, dirPart.isEmpty, !prefix.isEmpty {
            // Từ đầu tiên: lệnh trong $PATH và thư mục ở thư mục hiện tại (để cd); bỏ file thường.
            entries = entries.filter(\.isDir)
            var seen = Set(entries.map(\.name))
            let path = ProcessInfo.processInfo.environment["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin"
            for p in path.split(separator: ":").map(String.init) + ["/opt/homebrew/bin", "/usr/local/bin"] {
                for name in (try? fm.contentsOfDirectory(atPath: p)) ?? [] where name.hasPrefix(prefix) && !seen.contains(name) {
                    let full = (p as NSString).appendingPathComponent(name)
                    if fm.isExecutableFile(atPath: full) { seen.insert(name); entries.append((name, false)) }
                }
            }
        }

        // Khớp đúng hoa / thường trước, không có thì khớp không phân biệt hoa thường.
        var matches = entries.filter { $0.name.hasPrefix(prefix) }
        if matches.isEmpty { matches = entries.filter { $0.name.lowercased().hasPrefix(prefix.lowercased()) } }
        guard !matches.isEmpty else { return nil }
        matches.sort { $0.name.localizedStandardCompare($1.name) == .orderedAscending }

        let names = matches.map(\.name)
        var common = names[0]
        for n in names.dropFirst() {
            common = String(zip(common, n).prefix { $0.lowercased() == $1.lowercased() }.map(\.0))
        }
        let base = escape(dirPart)
        let options = matches.map { base + escape($0.name) + ($0.isDir ? "/" : "") }
        if options.count == 1 { return Result(options: options, common: options[0], finished: !matches[0].isDir) }
        // Khớp không phân biệt hoa thường mà phần chung ngắn hơn chữ đang gõ: giữ chữ đang gõ.
        let commonText = common.count >= prefix.count ? base + escape(common) : raw
        return Result(options: options, common: commonText, finished: false)
    }
}
