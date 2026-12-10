import SwiftUI

/// Nền cực quang chuyển động, đổi màu theo trạng thái; kính của cửa sổ sẽ khúc xạ nền này.
struct Aurora: View {
    let phase: Phase
    let level: Float
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        TimelineView(.animation) { tl in
            let t = tl.date.timeIntervalSinceReferenceDate
            GeometryReader { geo in
                let w = geo.size.width, h = geo.size.height
                ZStack {
                    (scheme == .dark ? Color.black.opacity(0.82) : Color.white.opacity(0.8))
                    ForEach(0..<3, id: \.self) { i in
                        let k = Double(i)
                        Circle()
                            .fill(phase.colors[i].gradient)
                            .frame(width: w * (0.9 + 0.1 * CGFloat(level)), height: w * 0.9)
                            .blur(radius: 90)
                            .opacity(0.55)
                            .offset(x: CGFloat(sin(t * 0.25 + k * 2.1)) * w * 0.35,
                                    y: CGFloat(cos(t * 0.21 + k * 1.7)) * h * 0.3)
                    }
                }
                .frame(width: w, height: h)
                .clipped()
            }
        }
        .animation(.easeInOut(duration: 1.2), value: phase)
        .ignoresSafeArea()
    }
}
