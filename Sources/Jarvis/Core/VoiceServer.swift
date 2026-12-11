import Foundation

/// Quản lý tiến trình `voice_server.py` (VieNeu-TTS chạy cục bộ) và gọi API của nó.
final class VoiceServer {
    enum Status: Equatable { case notInstalled, installing(String), stopped, starting, ready, failed(String) }

    static let port = 8765
    /// Giọng VieNeu dùng để đọc (tên preset). Brain cập nhật từ Cài đặt.
    nonisolated(unsafe) static var voice = "Phạm Tuyên"
    /// Giọng nam VieNeu, xếp từ trầm nhất (đo cao độ trung bình trên cùng một câu mẫu).
    static let maleVoices: [(name: String, info: String)] = [
        ("Phạm Tuyên", "Bắc · ~96 Hz"), ("Thiện Minh", "Bắc · kể chuyện · ~99 Hz"),
        ("Thiền Tâm Đức", "Bắc · kể chuyện · ~105 Hz"), ("Xuân Vĩnh", "Bắc · ~106 Hz"),
        ("Adam", "Nam · ~91 Hz"), ("Đức Trí", "Nam · đọc truyện · ~97 Hz"), ("Thái Sơn", "Nam · kể chuyện · ~119 Hz"),
        ("Hải Đăng", "Bắc · ~147 Hz"),
    ]
    static var supportDir: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Jarvis/voice")
    }
    static var python: URL { supportDir.appendingPathComponent("venv/bin/python") }
    /// Chỉ coi là đã cài khi script cài đặt chạy xong (có file đánh dấu), kể cả đã tải model.
    static var installed: Bool {
        FileManager.default.isExecutableFile(atPath: python.path)
            && FileManager.default.fileExists(atPath: supportDir.appendingPathComponent(".installed").path)
    }

    private(set) var status: Status = VoiceServer.installed ? .stopped : .notInstalled {
        didSet { if status != oldValue { onStatus?(status) } }
    }
    var onStatus: ((Status) -> Void)?
    private var process: Process?

    private var script: URL? {
        if let r = Bundle.main.url(forResource: "voice_server", withExtension: "py") { return r }
        let dev = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("voice/voice_server.py")
        return FileManager.default.fileExists(atPath: dev.path) ? dev : nil
    }

    func refreshInstalled() {
        if case .installing = status { return }
        if !VoiceServer.installed { status = .notInstalled } else if status == .notInstalled { status = .stopped }
    }

    private var installer: Process?

    private var setupScript: URL? {
        if let r = Bundle.main.url(forResource: "setup-voice", withExtension: "sh") { return r }
        let dev = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("scripts/setup-voice.sh")
        return FileManager.default.fileExists(atPath: dev.path) ? dev : nil
    }

    /// Tải và cài giọng đọc (uv + Python + VieNeu-TTS + model) ngay trong app, hiện tiến trình.
    func install() {
        if case .installing = status { return }
        guard let script = setupScript else { status = .failed("setup-voice.sh not found"); return }
        status = .installing("…")
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/bash")
        p.arguments = [script.path]
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = pipe
        var last = ""
        pipe.fileHandleForReading.readabilityHandler = { [weak self] h in
            let data = h.availableData
            guard !data.isEmpty, let text = String(data: data, encoding: .utf8) else { return }
            // Thanh tiến trình dùng \r; lấy đoạn cuối có chữ.
            let line = text.components(separatedBy: CharacterSet(charactersIn: "\r\n"))
                .map { $0.trimmingCharacters(in: .whitespaces) }.last(where: { !$0.isEmpty }) ?? ""
            guard !line.isEmpty else { return }
            last = line
            DispatchQueue.main.async { if case .installing = self?.status { self?.status = .installing(String(line.suffix(70))) } }
        }
        p.terminationHandler = { [weak self] proc in
            pipe.fileHandleForReading.readabilityHandler = nil
            DispatchQueue.main.async {
                guard let self else { return }
                self.installer = nil
                if proc.terminationStatus == 0 && VoiceServer.installed {
                    self.status = .stopped
                    self.start()
                } else if proc.terminationReason == .uncaughtSignal {
                    self.status = .notInstalled          // người dùng huỷ
                } else {
                    self.status = .failed(String(last.suffix(120)))
                }
            }
        }
        do { try p.run(); installer = p } catch { status = .failed(error.localizedDescription) }
    }

    func cancelInstall() { installer?.terminate() }

    /// Khởi động (nếu chưa chạy) và chờ tới khi /health trả về ok.
    func start() {
        guard VoiceServer.installed, let script else { status = .notInstalled; return }
        guard status == .stopped || { if case .failed = status { return true } else { return false } }() else { return }
        status = .starting
        Task.detached { [weak self] in
            if await Self.healthy() { await MainActor.run { self?.status = .ready }; return }   // đã có server chạy sẵn
            let p = Process()
            p.executableURL = VoiceServer.python
            p.arguments = [script.path]
            p.standardOutput = FileHandle.nullDevice
            p.standardError = FileHandle.nullDevice
            do { try p.run() } catch {
                await MainActor.run { self?.status = .failed(error.localizedDescription) }
                return
            }
            await MainActor.run { self?.process = p }
            // Lần đầu tải/nạp model có thể mất vài chục giây.
            for _ in 0..<180 {
                try? await Task.sleep(for: .seconds(1))
                if !p.isRunning { await MainActor.run { self?.status = .failed("voice server exited") }; return }
                if await Self.healthy() { await MainActor.run { self?.status = .ready }; return }
            }
            await MainActor.run { self?.status = .failed("timeout") }
        }
    }

    /// Chạy lại nếu máy chủ (tiến trình cục bộ, chỉ nghe 127.0.0.1) đã tắt mà app vẫn tưởng đang chạy. Hay gặp khi mở lại
    /// app: app mới thấy máy chủ của app cũ còn sống nên không tự chạy máy chủ của mình, rồi app cũ thoát và tắt nó theo.
    func ensureRunning() {
        guard VoiceServer.installed else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            switch self.status {
            case .starting, .installing, .notInstalled: return
            default: break
            }
            if await Self.healthy() { if self.status != .ready { self.status = .ready }; return }
            self.process?.terminate()
            self.process = nil
            self.status = .stopped
            self.start()
        }
    }

    /// Chờ máy chủ trả lời (tối đa `seconds` giây).
    static func waitHealthy(_ seconds: Double) async -> Bool {
        for _ in 0..<Int(seconds * 2) {
            if await healthy() { return true }
            try? await Task.sleep(for: .milliseconds(500))
        }
        return false
    }

    func stop() {
        process?.terminate()
        process = nil
        if VoiceServer.installed { status = .stopped }
    }

    static func healthy() async -> Bool {
        var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/health")!)
        req.timeoutInterval = 1.5
        guard let (_, resp) = try? await URLSession.shared.data(for: req) else { return false }
        return (resp as? HTTPURLResponse)?.statusCode == 200
    }

    /// Tổng hợp giọng nói -> dữ liệu WAV.
    static func synthesize(_ text: String) async -> Data? {
        // Máy chủ đang nạp mô hình (vừa mở app) hoặc lỗi tạm: chờ nó sẵn sàng rồi thử lại, thay vì đọc bằng giọng hệ thống.
        for attempt in 0..<2 {
            if let d = await synthesizeOnce(text) { return d }
            if attempt == 0 {
                for _ in 0..<40 {
                    if Task.isCancelled { return nil }
                    if await healthy() { break }
                    try? await Task.sleep(for: .milliseconds(500))
                }
            }
        }
        return nil
    }

    private static func synthesizeOnce(_ text: String) async -> Data? {
        var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/tts")!)
        req.httpMethod = "POST"
        req.timeoutInterval = 60
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["text": text, "voice": voice])
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              (resp as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        return data
    }
}
