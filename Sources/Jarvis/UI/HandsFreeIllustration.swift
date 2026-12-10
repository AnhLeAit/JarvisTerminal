import SwiftUI

/// Hình minh hoạ tự vẽ cho màn hình Giới thiệu (không dùng ảnh có bản quyền):
/// tay đang bận (nấu ăn, chăm con, lái xe) → gọi "Jarvis" → Kiro / Claude làm việc trong terminal.
struct HandsFreeIllustration: View {
    let vi: Bool
    private func tr(_ v: String, _ e: String) -> String { vi ? v : e }

    var body: some View {
        ZStack {
            background
            HStack(spacing: 0) {
                useCases
                Spacer(minLength: 6)
                waves(flip: false)
                orb
                waves(flip: true)
                Spacer(minLength: 6)
                terminal
            }
            .padding(.horizontal, 12)
        }
        .aspectRatio(2.35, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
    }

    private var background: some View {
        ZStack {
            LinearGradient(colors: [Color(red: 0.05, green: 0.35, blue: 0.5), Color(red: 0.22, green: 0.16, blue: 0.62), Color(red: 0.12, green: 0.32, blue: 0.78)],
                           startPoint: .topLeading, endPoint: .bottomTrailing)
            // Vài đốm sáng nhỏ cho có chiều sâu.
            Canvas { ctx, size in
                let dots: [(CGFloat, CGFloat, CGFloat)] = [(0.08, 0.15, 2), (0.3, 0.85, 1.5), (0.45, 0.12, 1.5), (0.62, 0.9, 2),
                                                           (0.78, 0.1, 1.5), (0.95, 0.8, 2), (0.2, 0.5, 1), (0.88, 0.45, 1)]
                for (x, y, r) in dots {
                    ctx.fill(Path(ellipseIn: CGRect(x: x * size.width, y: y * size.height, width: r * 2, height: r * 2)),
                             with: .color(.white.opacity(0.5)))
                }
            }
            RadialGradient(colors: [.white.opacity(0.18), .clear], center: .center, startRadius: 0, endRadius: 160)
        }
    }

    private var useCases: some View {
        VStack(alignment: .leading, spacing: 8) {
            useCase("frying.pan.fill", tr("Nấu ăn", "Cooking"))
            useCase("figure.and.child.holdinghands", tr("Chăm con", "Kids"))
            useCase("steeringwheel", tr("Lái xe", "Driving"))
        }
    }

    private func useCase(_ symbol: String, _ title: String) -> some View {
        HStack(spacing: 6) {
            Image(systemName: symbol)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.white)
                .frame(width: 26, height: 26)
                .background(Circle().fill(.white.opacity(0.16)))
                .overlay(Circle().strokeBorder(.white.opacity(0.3)))
            Text(title).font(.system(size: 10.5, weight: .semibold)).foregroundStyle(.white.opacity(0.95)).fixedSize()
        }
    }

    private var orb: some View {
        VStack(spacing: 6) {
            Text("“Jarvis, " + tr("mở Kiro", "open Kiro") + "”")
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(Color(red: 0.15, green: 0.15, blue: 0.35))
                .padding(.horizontal, 8).padding(.vertical, 4)
                .background(Capsule().fill(.white.opacity(0.92)))
                .fixedSize()
            ZStack {
                Circle().fill(Color.cyan.opacity(0.35)).frame(width: 74, height: 74).blur(radius: 10)
                Circle()
                    .fill(RadialGradient(colors: [.white, Color(red: 0.55, green: 0.85, blue: 1), Color(red: 0.35, green: 0.4, blue: 0.95)],
                                         center: UnitPoint(x: 0.35, y: 0.3), startRadius: 2, endRadius: 34))
                    .frame(width: 56, height: 56)
                    .overlay(Circle().strokeBorder(.white.opacity(0.6), lineWidth: 1))
                    .shadow(color: .cyan.opacity(0.6), radius: 8)
                Image(systemName: "waveform")
                    .font(.system(size: 20, weight: .bold))
                    .foregroundStyle(Color(red: 0.2, green: 0.2, blue: 0.55))
            }
            Text(tr("Rảnh tay", "Hands-free")).font(.system(size: 10, weight: .bold)).foregroundStyle(.white.opacity(0.9))
        }
    }

    private func waves(flip: Bool) -> some View {
        HStack(spacing: 1) {
            ForEach(0..<2) { i in
                Image(systemName: "chevron.compact.right")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(.white.opacity(0.4 + 0.3 * Double(flip ? i : 1 - i)))
            }
        }
        .frame(width: 20)
    }

    private var terminal: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 4) {
                ForEach([Color.red, .yellow, .green], id: \.self) { Circle().fill($0.opacity(0.85)).frame(width: 6, height: 6) }
                Spacer()
                Image(systemName: "speaker.wave.2.fill").font(.system(size: 8)).foregroundStyle(.white.opacity(0.7))
            }
            .padding(.bottom, 6)
            Group {
                Text("$ kiro-cli chat").foregroundStyle(.white.opacity(0.85))
                Text("> " + tr("tạo file README", "create a README")).foregroundStyle(Color(red: 0.55, green: 0.85, blue: 1))
                Text("✓ " + tr("Đã tạo README.md", "README.md created")).foregroundStyle(Color(red: 0.5, green: 0.95, blue: 0.6))
                HStack(spacing: 2) {
                    Text(">").foregroundStyle(.white.opacity(0.85))
                    Rectangle().fill(.white.opacity(0.8)).frame(width: 5, height: 9)
                }
            }
            .font(.system(size: 8, weight: .medium, design: .monospaced))
            .lineLimit(1)
            .padding(.vertical, 1.5)
        }
        .padding(8)
        .frame(width: 122, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(Color.black.opacity(0.72)))
        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(.white.opacity(0.18)))
    }
}
