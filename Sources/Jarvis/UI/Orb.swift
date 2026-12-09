import SwiftUI

/// Quả cầu kính Liquid Glass: sóng lan tỏa, lõi chuyển màu và thanh sóng âm.
struct Orb: View {
    let phase: Phase
    let level: Float
    var size: CGFloat = 76
    var action: () -> Void

    var body: some View {
        Button(action: action) { sphere }
            .buttonStyle(.plain)
            .scaleEffect(size / 250)
            .frame(width: size, height: size)
    }

    private var sphere: some View {
        TimelineView(.animation) { tl in
            let t = tl.date.timeIntervalSinceReferenceDate
            let active = phase == .capturing || phase == .speaking
            let breathe = 1 + 0.03 * sin(t * (phase == .working ? 4 : 1.6))
            let scale = breathe + (active ? CGFloat(level) * 0.14 : 0)
            ZStack {
                // Sóng lan tỏa
                ForEach(0..<3, id: \.self) { i in
                    let p = ((t * 0.55) + Double(i) / 3).truncatingRemainder(dividingBy: 1)
                    Circle()
                        .strokeBorder(phase.colors[0].opacity((1 - p) * (phase == .off ? 0 : 0.5)), lineWidth: 2)
                        .scaleEffect(1 + p * 0.65)
                }
                // Lõi màu xoay
                ZStack {
                    ForEach(0..<3, id: \.self) { i in
                        let k = Double(i)
                        Circle()
                            .fill(phase.colors[i].gradient)
                            .frame(width: 120, height: 120)
                            .blur(radius: 26)
                            .offset(x: CGFloat(cos(t * (0.9 + k * 0.35) + k * 2.1)) * 34,
                                    y: CGFloat(sin(t * (0.8 + k * 0.3) + k * 1.3)) * 34)
                    }
                }
                .frame(width: 190, height: 190)
                .clipShape(Circle())
                .scaleEffect(scale)
                // Lớp kính
                Image(systemName: phase.symbol)
                    .font(.system(size: 44, weight: .light))
                    .foregroundStyle(.white)
                    .symbolEffect(.pulse, isActive: phase == .working)
                    .frame(width: 190, height: 190)
                    .glassEffect(.clear.interactive(), in: .circle)
                    .scaleEffect(scale)
            }
            .frame(width: 250, height: 250)
        }
        .frame(width: 250, height: 250)
        .animation(.easeInOut(duration: 0.8), value: phase)
    }
}

struct Bars: View {
    let phase: Phase
    let level: Float
    private let n = 27

    var body: some View {
        TimelineView(.animation) { tl in
            let t = tl.date.timeIntervalSinceReferenceDate
            HStack(spacing: 4) {
                ForEach(0..<n, id: \.self) { i in
                    let x = Double(i) / Double(n - 1)
                    let env = sin(x * .pi)                               // cao ở giữa
                    let live = phase == .capturing || phase == .speaking
                    let amp = live ? Double(level) : (phase == .working ? 0.35 : 0.08)
                    let wave = 0.5 + 0.5 * sin(t * 6 + Double(i) * 0.7)
                    let hgt = 4 + 34 * env * amp * (0.35 + 0.65 * wave)
                    Capsule()
                        .fill(LinearGradient(colors: [phase.colors[0], phase.colors[1]], startPoint: .bottom, endPoint: .top))
                        .frame(width: 4, height: max(4, hgt))
                        .opacity(phase == .off ? 0.3 : 0.9)
                }
            }
            .frame(maxWidth: .infinity)
        }
    }
}
