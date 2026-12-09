// swift-tools-version:5.9
import PackageDescription
import Foundation

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path

let package = Package(
    name: "Jarvis",
    platforms: [.macOS("26.0")],
    targets: [
        .target(name: "CJarvis"),
        .executableTarget(
            name: "Jarvis",
            dependencies: ["CJarvis"],
            linkerSettings: [
                .unsafeFlags(["-L", "\(root)/core/target/release"]),
                .linkedLibrary("jarvis_core"),
            ]
        ),
    ]
)
