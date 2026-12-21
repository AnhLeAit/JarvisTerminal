import SwiftUI

/// Phân tích mã màu SGR (ESC[...m) thành các đoạn chữ có kiểu, và dựng AttributedString theo theme.
enum ANSI {
    enum Color256: Equatable {
        case idx(Int)
        case rgb(Int, Int, Int)
    }

    struct Run {
        var text: String
        var fg: Color256?
        var bg: Color256?
        var bold = false, italic = false, underline = false, inverse = false
    }

    /// Vị trí con trỏ đang soạn (dòng trong `runs`, cột UTF-16): con trỏ thật nếu đang hiện; Claude Code / Kiro ẩn con trỏ
    /// thật và tự vẽ một ô đảo màu, nên khi con trỏ bị ẩn thì lấy ô đảo màu 1 ký tự cuối cùng trên màn hình.
    static func editCursor(runs: [Run], cursor: (line: Int, col: Int, visible: Bool)?) -> (line: Int, col: Int)? {
        if let c = cursor, c.visible { return (c.line, c.col) }
        var line = 0, col = 0
        var found: (Int, Int)?
        for r in runs {
            let parts = r.text.components(separatedBy: "\n")
            for (i, p) in parts.enumerated() {
                if i > 0 { line += 1; col = 0 }
                if r.inverse, p.count == 1, parts.count == 1 { found = (line, col) }
                col += (p as NSString).length
            }
        }
        if let found { return found }
        return cursor.map { ($0.line, $0.col) }
    }

    static func parse(_ s: String) -> [Run] {
        var runs: [Run] = []
        var cur = Run(text: "")
        var buf = ""
        func flush() {
            if !buf.isEmpty { var r = cur; r.text = buf; runs.append(r); buf = "" }
        }
        let chars = Array(s.unicodeScalars)
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c == "\u{1B}", i + 1 < chars.count, chars[i + 1] == "[" {
                var j = i + 2
                var params = ""
                while j < chars.count, !(chars[j].value >= 0x40 && chars[j].value <= 0x7E) { params.unicodeScalars.append(chars[j]); j += 1 }
                if j < chars.count, chars[j] == "m" {
                    flush()
                    apply(params, &cur)
                }
                i = j + 1
                continue
            }
            buf.unicodeScalars.append(c)
            i += 1
        }
        flush()
        return runs
    }

    private static func apply(_ params: String, _ r: inout Run) {
        let p = params.isEmpty ? [0] : params.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
        var i = 0
        while i < p.count {
            let n = p[i]
            switch n {
            case 0: r = Run(text: "")
            case 1: r.bold = true
            case 3: r.italic = true
            case 4: r.underline = true
            case 7: r.inverse = true
            case 22: r.bold = false
            case 23: r.italic = false
            case 24: r.underline = false
            case 27: r.inverse = false
            case 30...37: r.fg = .idx(n - 30)
            case 90...97: r.fg = .idx(n - 90 + 8)
            case 39: r.fg = nil
            case 40...47: r.bg = .idx(n - 40)
            case 100...107: r.bg = .idx(n - 100 + 8)
            case 49: r.bg = nil
            case 38, 48:
                var col: Color256?
                if i + 2 < p.count, p[i + 1] == 5 { col = .idx(p[i + 2]); i += 2 }
                else if i + 4 < p.count, p[i + 1] == 2 { col = .rgb(p[i + 2], p[i + 3], p[i + 4]); i += 4 }
                if n == 38 { r.fg = col } else { r.bg = col }
            default: break
            }
            i += 1
        }
    }

    // MARK: Màu
    private static func hex(_ v: Int) -> (Double, Double, Double) {
        (Double((v >> 16) & 255) / 255, Double((v >> 8) & 255) / 255, Double(v & 255) / 255)
    }

    private static let darkPalette = [0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
                                      0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff]
    private static let lightPalette = [0x000000, 0xcd3131, 0x107c10, 0x949800, 0x0451a5, 0xbc05bc, 0x0598bc, 0x555555,
                                       0x666666, 0xcd3131, 0x13a10e, 0xb5ba00, 0x0451a5, 0xbc05bc, 0x0598bc, 0xa5a5a5]

    /// Chữ xám (palette 8, dải xám 232-255, rgb xám) hay bị mờ khó đọc: sáng thêm 50% trên nền tối, đậm thêm 50% trên nền sáng.
    private static func readable(_ v: (Double, Double, Double), dark: Bool) -> (Double, Double, Double) {
        guard max(v.0, v.1, v.2) - min(v.0, v.1, v.2) < 0.06 else { return v }
        let lum = (v.0 + v.1 + v.2) / 3
        if dark, lum > 0.05, lum < 0.75 { return (min(1, v.0 * 1.5), min(1, v.1 * 1.5), min(1, v.2 * 1.5)) }
        if !dark, lum > 0.3, lum < 0.88 { return (v.0 * 0.5, v.1 * 0.5, v.2 * 0.5) }
        return v
    }

    private static func rgb(_ c: Color256, dark: Bool) -> (Double, Double, Double) {
        readable(rawRGB(c, dark: dark), dark: dark)
    }

    private static func rawRGB(_ c: Color256, dark: Bool) -> (Double, Double, Double) {
        switch c {
        case .rgb(let r, let g, let b): return (Double(r) / 255, Double(g) / 255, Double(b) / 255)
        case .idx(let n):
            if n < 16 { return hex((dark ? darkPalette : lightPalette)[n]) }
            if n < 232 {
                let k = n - 16
                func lv(_ x: Int) -> Double { x == 0 ? 0 : Double(55 + 40 * x) / 255 }
                return (lv(k / 36), lv((k / 6) % 6), lv(k % 6))
            }
            let g = Double(8 + 10 * (n - 232)) / 255
            return (g, g, g)
        }
    }

    /// Dựng chữ có màu; chữ quá sáng/tối so với nền của theme được kéo về màu mặc định để luôn đọc được.
    static func attributed(_ runs: [Run], dark: Bool, fg: SwiftUI.Color, bg: SwiftUI.Color, size: CGFloat) -> AttributedString {
        var out = AttributedString()
        for r in runs {
            var a = AttributedString(r.text)
            var f: SwiftUI.Color? = r.fg.map { c in let v = rgb(c, dark: dark); return SwiftUI.Color(red: v.0, green: v.1, blue: v.2) }
            var b: SwiftUI.Color? = r.bg.map { c in let v = rgb(c, dark: dark); return SwiftUI.Color(red: v.0, green: v.1, blue: v.2) }
            if let c = r.fg {
                let v = rgb(c, dark: dark)
                let lum = 0.2126 * v.0 + 0.7152 * v.1 + 0.0722 * v.2
                if b == nil, (dark && lum < 0.12) || (!dark && lum > 0.88) { f = nil }   // gần trùng màu nền
            }
            if r.inverse { swap(&f, &b); if f == nil { f = bg }; if b == nil { b = fg } }
            a.foregroundColor = f ?? fg
            if let b { a.backgroundColor = b }
            if r.bold || r.italic {
                var font = Font.system(size: size, weight: r.bold ? .bold : .regular, design: .monospaced)
                if r.italic { font = font.italic() }
                a.font = font
            }
            if r.underline { a.underlineStyle = .single }
            out += a
        }
        return out
    }

    /// Bản AppKit của `attributed` cho NSTextView (chọn và copy được).
    static func attributed(ns runs: [Run], dark: Bool, fg: NSColor, bg: NSColor, size: CGFloat) -> NSAttributedString {
        let out = NSMutableAttributedString()
        let regular = NSFont.monospacedSystemFont(ofSize: size, weight: .regular)
        let bold = NSFont.monospacedSystemFont(ofSize: size, weight: .bold)
        func ns(_ c: Color256) -> NSColor { let v = rgb(c, dark: dark); return NSColor(srgbRed: v.0, green: v.1, blue: v.2, alpha: 1) }
        for r in runs {
            var f: NSColor? = r.fg.map(ns)
            var b: NSColor? = r.bg.map(ns)
            if let c = r.fg {
                let v = rgb(c, dark: dark)
                let lum = 0.2126 * v.0 + 0.7152 * v.1 + 0.0722 * v.2
                if b == nil, (dark && lum < 0.12) || (!dark && lum > 0.88) { f = nil }
            }
            if r.inverse { swap(&f, &b); if f == nil { f = bg }; if b == nil { b = fg } }
            var attrs: [NSAttributedString.Key: Any] = [.foregroundColor: f ?? fg, .font: r.bold ? bold : regular]
            if let b { attrs[.backgroundColor] = b }
            if r.underline { attrs[.underlineStyle] = NSUnderlineStyle.single.rawValue }
            if r.italic { attrs[.obliqueness] = 0.15 }
            out.append(NSAttributedString(string: r.text, attributes: attrs))
        }
        return out
    }
}
