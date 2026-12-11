import Foundation
import CJarvis

// Cầu nối tới "bộ não" dùng chung viết bằng Rust (core/src/brain): bản macOS, Windows và Linux
// cùng hiểu lệnh, cùng đọc hiểu màn hình theo một chỗ. Sửa logic ở core là cả ba bản cùng đổi.

/// Lấy chuỗi do lõi trả về rồi giải phóng. nil nếu lõi trả NULL.
func coreString(_ p: UnsafeMutablePointer<CChar>?) -> String? {
    guard let p else { return nil }
    defer { jv_free(p) }
    return String(cString: p)
}

private func coreJSON<T: Decodable>(_ p: UnsafeMutablePointer<CChar>?, as: T.Type) -> T? {
    coreString(p).flatMap { try? JSONDecoder().decode(T.self, from: Data($0.utf8)) }
}

/// Chuẩn hoá để so khớp: thường, bỏ dấu, bỏ ký tự đặc biệt.
func fold(_ s: String) -> String { coreString(jv_fold(s)) ?? "" }

/// Gần đúng: độ dài chênh không quá 2 và đủ ký tự giống nhau theo đúng thứ tự (vd "kiro" ~ "kilo", "claude" ~ "cloud").
func soundsLike(_ word: String, _ key: String, minCommon: Int? = nil) -> Bool {
    jv_sounds_like(word, key, Int32(minCommon ?? -1)) != 0
}

enum WakeWord {
    private struct Split: Decodable { let found: Bool; let command: String }
    /// Tìm wake word "Jarvis". Trả về phần lệnh nằm sau wake word (giữ nguyên dấu tiếng Việt).
    /// Tên gọi người dùng đã dạy (câu PhoWhisper nghe ra khi họ nói "Jarvis"). Brain cập nhật từ mục "Dạy tên gọi".
    nonisolated(unsafe) static var learned: [String] = []
    static func split(_ text: String) -> (found: Bool, command: String) {
        let extra = (try? JSONEncoder().encode(learned)).flatMap { String(data: $0, encoding: .utf8) } ?? "[]"
        let r = coreJSON(jv_wake_split_with(text, extra), as: Split.self)
        return (r?.found ?? false, r?.command ?? "")
    }
}

// MARK: - Phân loại lệnh

struct RouteAgent: Encodable {
    let id: String
    let title: String
    let voice: String
}

struct RouteContext: Encodable {
    /// Câu nói: phải có "gõ / type" mới gửi cho trợ lý. false = chữ gõ tay ở ô lệnh (gửi thẳng).
    var spoken = false
    /// Chế độ gõ: câu nói không khớp lệnh nào cũng gửi cho trợ lý (không cần "gõ").
    var typing = false
    var hasSession = false
    var agentAsking = false
    var confirmPending = false
    var dirChoices = 0
    var agents: [RouteAgent] = []
    var personal: [String: [String]] = [:]

    enum CodingKeys: String, CodingKey {
        case spoken, typing, hasSession = "has_session", agentAsking = "agent_asking", confirmPending = "confirm_pending"
        case dirChoices = "dir_choices", agents, personal
    }
}

/// Kết quả phân loại (xem `router::Route` trong core).
enum Route: Equatable {
    case none
    case confirm(Bool)
    case chooseDir(Int)
    case cancelDir
    case personal(String)
    case keys([String])
    case moveDir(String)
    case command(String)
    case answer(Bool)
    case open(String)
    case enterMisheard
    case send(String)
    case unknown(String)    // câu nói không có "gõ / type" và không khớp lệnh nào: không gửi
}

/// Cách trả lời "có / không" cho hộp hỏi của trợ lý.
enum AnswerAction {
    case text(String)   // gõ chữ rồi Enter ([y/n])
    case key(String)    // id phím: "digit:1", "esc", "enter"
}

/// Danh sách lệnh trong bảng "Lệnh giọng nói".
struct CatalogEntry: Decodable {
    let id: String
    let vi: String
    let en: String
    let what_vi: String
    let what_en: String
}

enum Core {
    private struct RawRoute: Decodable {
        let kind: String
        var yes: Bool?
        var index: Int?
        var id: String?
        var text: String?
        var ids: [String]?
        var name: String?
    }

    private static func ctxJSON(_ ctx: RouteContext) -> String {
        (try? JSONEncoder().encode(ctx)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
    }

    static func route(_ text: String, _ ctx: RouteContext) -> Route {
        guard let r = coreJSON(jv_route(ctxJSON(ctx), text), as: RawRoute.self) else { return .send(text) }
        switch r.kind {
        case "none": return .none
        case "confirm": return .confirm(r.yes ?? false)
        case "choose_dir": return .chooseDir(r.index ?? 1)
        case "cancel_dir": return .cancelDir
        case "personal": return .personal(r.id ?? "")
        case "keys": return .keys(r.ids ?? [])
        case "move_dir": return .moveDir(r.name ?? "")
        case "command": return .command(r.id ?? "")
        case "answer": return .answer(r.yes ?? false)
        case "open": return .open(r.id ?? "")
        case "enter_misheard": return .enterMisheard
        case "unknown": return .unknown(r.text ?? text)
        default: return .send(r.text ?? text)
        }
    }

    /// Câu nghe được mà không có "Jarvis" vẫn chạy ngay (cả đoạn là "mở Claude", "đọc trạng thái"…).
    /// Lệnh không cần "Jarvis" ở cuối đoạn nghe được: trả về đúng cụm lệnh, nil nếu không có.
    static func direct(_ text: String, _ ctx: RouteContext) -> String? { coreString(jv_is_direct(ctxJSON(ctx), text)) }

    /// Lệnh nói lúc đang đọc: "resume" | "pause" | "skip" | "mute" | "louder" | "quieter" | "stop" | "other".
    static func barge(_ text: String) -> String { coreString(jv_barge(text)) ?? "other" }

    // MARK: Màn hình trợ lý
    static func cleanLines(_ text: String, keepAuto: Bool = false, vi: Bool) -> [String] {
        coreJSON(jv_clean_lines(text, keepAuto ? 1 : 0, vi ? 1 : 0), as: [String].self) ?? []
    }
    static func screenTail(_ screen: String, _ n: Int, vi: Bool) -> String { coreString(jv_screen_tail(screen, Int32(n), vi ? 1 : 0)) ?? "" }
    static func statusTail(_ screen: String, _ n: Int, vi: Bool) -> String { coreString(jv_status_tail(screen, Int32(n), vi ? 1 : 0)) ?? "" }
    static func cliBusy(_ screen: String) -> Bool { jv_cli_busy(screen) != 0 }
    static func cliQuestion(_ screen: String, vi: Bool) -> String? { coreString(jv_cli_question(screen, vi ? 1 : 0)) }
    static func isBorder(_ line: String) -> Bool { jv_is_border(line) != 0 }

    static func answer(_ question: String, yes: Bool) -> AnswerAction {
        struct A: Decodable { let kind: String; var text: String?; var id: String? }
        let a = coreJSON(jv_answer(question, yes ? 1 : 0), as: A.self)
        if a?.kind == "text" { return .text(a?.text ?? (yes ? "y" : "n")) }
        return .key(a?.id ?? (yes ? "enter" : "esc"))
    }

    // MARK: Phím và gõ chữ
    /// Mã phím theo id ("up", "enter", "digit:3"…). nil nếu id không phải phím.
    static func keyBytes(_ id: String) -> [UInt8]? {
        var buf = [UInt8](repeating: 0, count: 16)
        let n = jv_key_bytes(id, &buf, buf.count)
        return n < 0 ? nil : Array(buf.prefix(Int(n)))
    }
    static func keyLabel(_ bytes: [UInt8]) -> String? { coreString(jv_key_label(bytes, bytes.count)) }
    /// Câu gửi cho trợ lý sau "gõ / type". nil nếu câu không mở đầu như vậy.
    static func sendText(_ text: String) -> String? { coreString(jv_send_text(text)) }

    static let catalog: [CatalogEntry] = coreJSON(jv_catalog(), as: [CatalogEntry].self) ?? []
}
