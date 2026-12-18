import SwiftUI

/// Ly cà phê đầy dần màu nâu caramel rồi cạn đi theo chu kỳ chậm (như MirrorTest),
/// kèm ba sợi khói bay lên. Đứng yên khi bật Reduce Motion.
struct CoffeeIcon: View {
    var body: some View {
        CoffeeCup()
            .offset(y: 2)
            .overlay(alignment: .top) { CoffeeSteam().offset(y: -3) }
    }
}

private struct CoffeeCup: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private static let coffee = Color(red: 0.80, green: 0.55, blue: 0.22)
    private static let period = 5.0

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: reduceMotion)) { ctx in
            let t = ctx.date.timeIntervalSinceReferenceDate
            let fill = reduceMotion ? 0 : (1 - cos(2 * .pi * t / Self.period)) / 2
            ZStack {
                Image(systemName: "cup.and.saucer.fill")
                    .foregroundStyle(Self.coffee.opacity(fill))
                Image(systemName: "cup.and.saucer")
                    .foregroundStyle(Color.secondary.opacity(1 - fill))
                Image(systemName: "cup.and.saucer")
                    .foregroundStyle(Self.coffee.opacity(fill))
            }
            .font(.system(size: 13, weight: .medium))
        }
    }
}

private struct CoffeeSteam: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: reduceMotion)) { ctx in
            let t = reduceMotion ? 0.35 : ctx.date.timeIntervalSinceReferenceDate
            Canvas { gc, size in
                for i in 0..<3 {
                    let period = 2.4 + Double(i) * 0.5
                    let p = ((t / period) + Double(i) * 0.33).truncatingRemainder(dividingBy: 1)
                    let x = size.width * (0.28 + 0.22 * Double(i))
                    let rise = size.height * p
                    let sway = sin((t * 2.2) + Double(i) * 1.7) * 1.4
                    var path = Path()
                    let top = size.height - rise
                    path.move(to: CGPoint(x: x + sway, y: top))
                    path.addCurve(to: CGPoint(x: x + sway, y: top - 5),
                                  control1: CGPoint(x: x + sway + 2.2, y: top - 1.5),
                                  control2: CGPoint(x: x + sway - 2.2, y: top - 3.5))
                    let alpha = sin(p * .pi) * 0.75
                    gc.stroke(path, with: .color(Color.secondary.opacity(alpha)),
                              style: StrokeStyle(lineWidth: 1.2, lineCap: .round))
                }
            }
        }
        .frame(width: 14, height: 11)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
