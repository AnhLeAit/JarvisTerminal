import Foundation

/// Quản lý tiến trình `stt_server.py` (PhoWhisper-medium chạy cục bộ, offline) và gọi API của nó.
final class STTServer {
    enum Status: Equatable { case notInstalled, installing(String), stopped, starting, ready, failed(String) }

    static let port = 8766
    static var supportDir: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Jarvis/stt")
    }
    static var python: URL { supportDir.appendingPathComponent("venv/bin/python") }
    /// Chỉ coi là đã cài khi script cài đặt chạy xong (có file đánh dấu).
    static var installed: Bool {
        FileManager.default.isExecutableFile(atPath: python.path)
            && FileManager.default.fileExists(atPath: supportDir.appendingPathComponent(".installed").path)
    }

    private(set) var status: Status = STTServer.installed ? .stopped : .notInstalled {
        didSet { if status != oldValue { onStatus?(status) } }
    }
    var onStatus: ((Status) -> Void)?
    private var process: Process?
    private var installer: Process?

    private static func resource(_ name: String, _ ext: String, dev: String) -> URL? {
        if let r = Bundle.main.url(forResource: name, withExtension: ext) { return r }
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let u = root.appendingPathComponent(dev)
        return FileManager.default.fileExists(atPath: u.path) ? u : nil
    }

    func refreshInstalled() {
        if case .installing = status { return }
        if !STTServer.installed { status = .notInstalled } else if status == .notInstalled { status = .stopped }
    }

    /// Chạy scripts/setup-stt.sh, báo dòng tiến trình mới nhất. `done(true)` khi cài xong.
    func install(done: ((Bool) -> Void)? = nil) {
        if case .installing = status { return }
        guard let script = Self.resource("setup-stt", "sh", dev: "scripts/setup-stt.sh") else {
            status = .failed("setup-stt.sh not found"); done?(false); return
        }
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
                if proc.terminationStatus == 0 && STTServer.installed {
                    self.status = .stopped
                    self.start()
                    done?(true)
                } else if proc.terminationReason == .uncaughtSignal {
                    self.status = .notInstalled          // người dùng huỷ
                    done?(false)
                } else {
                    self.status = .failed(String(last.suffix(120)))
                    done?(false)
                }
            }
        }
        do { try p.run(); installer = p } catch { status = .failed(error.localizedDescription); done?(false) }
    }

    func cancelInstall() { installer?.terminate() }

    /// Khởi động (nếu chưa chạy) và chờ tới khi /health trả về ok.
    func start() {
        guard STTServer.installed, let script = Self.resource("stt_server", "py", dev: "voice/stt_server.py") else {
            status = .notInstalled; return
        }
        guard status == .stopped || { if case .failed = status { return true } else { return false } }() else { return }
        status = .starting
        Task.detached { [weak self] in
            if await Self.healthy() { await MainActor.run { self?.status = .ready }; return }
            let p = Process()
            p.executableURL = STTServer.python
            p.arguments = [script.path]
            p.standardOutput = FileHandle.nullDevice
            p.standardError = FileHandle.nullDevice
            do { try p.run() } catch {
                await MainActor.run { self?.status = .failed(error.localizedDescription) }
                return
            }
            await MainActor.run { self?.process = p }
            for _ in 0..<120 {
                try? await Task.sleep(for: .seconds(1))
                if !p.isRunning { await MainActor.run { self?.status = .failed("stt server exited") }; return }
                if await Self.healthy() { await MainActor.run { self?.status = .ready }; return }
            }
            await MainActor.run { self?.status = .failed("timeout") }
        }
    }

    /// Chạy lại nếu máy chủ (tiến trình cục bộ, chỉ nghe 127.0.0.1) đã tắt mà app vẫn tưởng đang chạy. Hay gặp khi mở lại
    /// app: app mới thấy máy chủ của app cũ còn sống nên không tự chạy máy chủ của mình, rồi app cũ thoát và tắt nó theo.
    func ensureRunning() {
        guard STTServer.installed else { return }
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
        if STTServer.installed { status = .stopped }
    }

    static func healthy() async -> Bool {
        var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/health")!)
        req.timeoutInterval = 1.5
        guard let (_, resp) = try? await URLSession.shared.data(for: req) else { return false }
        return (resp as? HTTPURLResponse)?.statusCode == 200
    }

    /// PCM float32 mono 16 kHz -> văn bản tiếng Việt.
    static func transcribe(_ pcm: Data) async -> String? {
        var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/stt")!)
        req.httpMethod = "POST"
        req.timeoutInterval = 30
        req.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
        req.httpBody = pcm
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              (resp as? HTTPURLResponse)?.statusCode == 200,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return obj["text"] as? String
    }
}
