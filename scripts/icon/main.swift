// Vẽ icon Jarvis Terminal bằng CoreGraphics: nền gradient + quả cầu kính + dấu nhắc ">_".
// Dùng:  swiftc main.swift -o /tmp/mkicon && /tmp/mkicon <thư mục ra>
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "."
try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)
let cs = CGColorSpace(name: CGColorSpace.displayP3)!

func col(_ hex: Int, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: cs, components: [CGFloat((hex >> 16) & 255) / 255, CGFloat((hex >> 8) & 255) / 255, CGFloat(hex & 255) / 255, a])!
}
func grad(_ stops: [(CGFloat, CGColor)]) -> CGGradient {
    CGGradient(colorsSpace: cs, colors: stops.map { $0.1 } as CFArray, locations: stops.map { $0.0 })!
}

func render(size: Int, _ draw: (CGContext, CGFloat) -> Void) -> NSBitmapImageRep {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4,
                               hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let ctx = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.current = ctx
    let g = ctx.cgContext
    g.setShouldAntialias(true); g.interpolationQuality = .high
    draw(g, CGFloat(size))
    NSGraphicsContext.current = nil
    return rep
}
func save(_ rep: NSBitmapImageRep, _ name: String) {
    try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(out)/\(name)"))
}

/// Nền: gradient xanh-tím-lơ + vài quầng sáng, phủ kín khung.
func background(_ g: CGContext, _ s: CGFloat) {
    g.drawLinearGradient(grad([(0, col(0x0B1E5B)), (0.45, col(0x4A3BD0)), (1, col(0x1FB5FF))]),
                         start: CGPoint(x: 0, y: s), end: CGPoint(x: s, y: 0), options: [])
    g.drawRadialGradient(grad([(0, col(0xFF5FD2, 0.55)), (1, col(0xFF5FD2, 0))]),
                         startCenter: CGPoint(x: s * 0.82, y: s * 0.2), startRadius: 0,
                         endCenter: CGPoint(x: s * 0.82, y: s * 0.2), endRadius: s * 0.55, options: [])
    g.drawRadialGradient(grad([(0, col(0x38F0D0, 0.45)), (1, col(0x38F0D0, 0))]),
                         startCenter: CGPoint(x: s * 0.15, y: s * 0.85), startRadius: 0,
                         endCenter: CGPoint(x: s * 0.15, y: s * 0.85), endRadius: s * 0.5, options: [])
}

/// Quả cầu kính + ký hiệu ">_" (lớp nổi phía trước).
func foreground(_ g: CGContext, _ s: CGFloat) {
    let c = CGPoint(x: s / 2, y: s / 2)
    let r = s * 0.31
    let orb = CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)

    // bóng đổ mềm dưới quả cầu
    g.saveGState()
    g.setShadow(offset: CGSize(width: 0, height: -s * 0.018), blur: s * 0.05, color: col(0x050A30, 0.55))
    g.setFillColor(col(0x6C7BFF, 1)); g.fillEllipse(in: orb)
    g.restoreGState()

    // thân kính: lõi màu bên trong
    g.saveGState()
    g.addEllipse(in: orb); g.clip()
    g.drawLinearGradient(grad([(0, col(0x9FE9FF)), (0.5, col(0x6F8CFF)), (1, col(0xB36BFF))]),
                         start: CGPoint(x: orb.minX, y: orb.maxY), end: CGPoint(x: orb.maxX, y: orb.minY), options: [])
    g.drawRadialGradient(grad([(0, col(0xFFFFFF, 0.0)), (0.7, col(0x1C2A9A, 0.0)), (1, col(0x0B1E5B, 0.45))]),
                         startCenter: c, startRadius: 0, endCenter: c, endRadius: r, options: [])
    // ánh sáng đáy (bounce light)
    g.drawRadialGradient(grad([(0, col(0xFFFFFF, 0.5)), (1, col(0xFFFFFF, 0))]),
                         startCenter: CGPoint(x: c.x, y: orb.minY + r * 0.12), startRadius: 0,
                         endCenter: CGPoint(x: c.x, y: orb.minY + r * 0.12), endRadius: r * 0.9, options: [])
    g.restoreGState()

    // vành kính
    g.saveGState()
    g.addEllipse(in: orb.insetBy(dx: s * 0.004, dy: s * 0.004))
    g.setLineWidth(s * 0.012)
    g.replacePathWithStrokedPath(); g.clip()
    g.drawLinearGradient(grad([(0, col(0xFFFFFF, 0.95)), (0.5, col(0xFFFFFF, 0.15)), (1, col(0xFFFFFF, 0.6))]),
                         start: CGPoint(x: orb.minX, y: orb.maxY), end: CGPoint(x: orb.maxX, y: orb.minY), options: [])
    g.restoreGState()

    // vệt phản chiếu phía trên
    g.saveGState()
    let hl = CGRect(x: c.x - r * 0.72, y: c.y + r * 0.28, width: r * 1.44, height: r * 0.68)
    g.addEllipse(in: hl); g.clip()
    g.drawLinearGradient(grad([(0, col(0xFFFFFF, 0.75)), (1, col(0xFFFFFF, 0.02))]),
                         start: CGPoint(x: c.x, y: hl.maxY), end: CGPoint(x: c.x, y: hl.minY), options: [])
    g.restoreGState()

    // dấu nhắc terminal ">_"
    g.saveGState()
    g.setShadow(offset: CGSize(width: 0, height: -s * 0.008), blur: s * 0.02, color: col(0x0B1E5B, 0.5))
    g.setStrokeColor(col(0xFFFFFF)); g.setLineCap(.round); g.setLineJoin(.round)
    g.setLineWidth(s * 0.052)
    let cx = c.x - r * 0.16, cy = c.y - r * 0.02, h = r * 0.34, w = r * 0.30
    g.move(to: CGPoint(x: cx - w, y: cy + h)); g.addLine(to: CGPoint(x: cx + w * 0.35, y: cy)); g.addLine(to: CGPoint(x: cx - w, y: cy - h))
    g.strokePath()
    g.move(to: CGPoint(x: cx + w * 0.75, y: cy - h)); g.addLine(to: CGPoint(x: cx + w * 1.75, y: cy - h))
    g.strokePath()
    g.restoreGState()
}

// ---- Lớp cho Icon Composer (.icon): nền + lớp nổi trong suốt
save(render(size: 1024) { g, s in background(g, s) }, "background.png")
save(render(size: 1024) { g, s in foreground(g, s) }, "foreground.png")

// ---- Icon đã ghép sẵn (icns): hình squircle 824px trong khung 1024, có bóng
func composed(_ g: CGContext, _ s: CGFloat) {
    let body = s * 0.805
    let rect = CGRect(x: (s - body) / 2, y: (s - body) / 2, width: body, height: body)
    let path = CGPath(roundedRect: rect, cornerWidth: body * 0.2237, cornerHeight: body * 0.2237, transform: nil)
    g.saveGState()
    g.setShadow(offset: CGSize(width: 0, height: -s * 0.012), blur: s * 0.03, color: col(0x000000, 0.4))
    g.addPath(path); g.setFillColor(col(0x1B2A8A)); g.fillPath()
    g.restoreGState()
    g.saveGState()
    g.addPath(path); g.clip()
    g.translateBy(x: rect.minX, y: rect.minY)
    background(g, body)
    g.restoreGState()
    // viền sáng bên trong
    g.saveGState()
    g.addPath(path); g.setLineWidth(s * 0.006); g.replacePathWithStrokedPath(); g.clip()
    g.drawLinearGradient(grad([(0, col(0xFFFFFF, 0.7)), (0.5, col(0xFFFFFF, 0.05)), (1, col(0xFFFFFF, 0.3))]),
                         start: CGPoint(x: 0, y: s), end: CGPoint(x: s, y: 0), options: [])
    g.restoreGState()
    g.saveGState()
    g.translateBy(x: rect.minX, y: rect.minY)
    foreground(g, body)
    g.restoreGState()
}

let iconset = "\(out)/AppIcon.iconset"
try? FileManager.default.createDirectory(atPath: iconset, withIntermediateDirectories: true)
for base in [16, 32, 128, 256, 512] {
    save(render(size: base, composed), "AppIcon.iconset/icon_\(base)x\(base).png")
    save(render(size: base * 2, composed), "AppIcon.iconset/icon_\(base)x\(base)@2x.png")
}
save(render(size: 1024, composed), "preview.png")
print("ok")
