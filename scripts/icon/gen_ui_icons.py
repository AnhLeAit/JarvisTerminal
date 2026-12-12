#!/usr/bin/env python3
"""Sinh bộ icon giao diện dùng chung cho bản Windows và Linux.

Bản macOS dùng SF Symbols; giấy phép của Apple không cho dùng SF Symbols ngoài nền tảng Apple, nên đây là
bộ icon tự vẽ, cùng hình dáng với các SF Symbols bản macOS dùng (mic.fill, folder.fill, speaker.wave.2.fill…).
Mỗi icon là MỘT đường path tô kín trên lưới 24×24, quy tắc tô nonzero (lỗ thủng vẽ ngược chiều), để dùng được
nguyên văn ở cả hai nơi:
  - Linux (GTK4): file SVG "-symbolic" (tự đổi màu theo theme)  -> linux/src/icons.rs
  - Windows (WinUI 3): PathIcon.Data                             -> windows/JarvisTerminal/Icons.cs
Chạy lại sau khi sửa: python3 scripts/icon/gen_ui_icons.py
"""
import math
import os

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))


def f(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def poly(pts, hole=False):
    """Đa giác kín. Hình đặc theo chiều kim đồng hồ (toạ độ y hướng xuống), lỗ ngược chiều."""
    area = sum(pts[i][0] * pts[(i + 1) % len(pts)][1] - pts[(i + 1) % len(pts)][0] * pts[i][1] for i in range(len(pts)))
    if (area < 0) != hole:
        pts = pts[::-1]
    return "M" + " L".join(f"{f(x)},{f(y)}" for x, y in pts) + " Z"


def arc_pts(cx, cy, r, a0, a1, n=None):
    n = n or max(6, int(abs(a1 - a0) / 8))
    return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)), cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]


def circle(cx, cy, r, hole=False):
    return poly(arc_pts(cx, cy, r, 0, 360, 48)[:-1], hole)


def ring(cx, cy, r, w):
    return circle(cx, cy, r) + " " + circle(cx, cy, r - w, hole=True)


def rrect(x, y, w, h, r, hole=False):
    r = min(r, w / 2, h / 2)
    pts = []
    for cx, cy, a in ((x + w - r, y + r, -90), (x + w - r, y + h - r, 0), (x + r, y + h - r, 90), (x + r, y + r, 180)):
        pts += arc_pts(cx, cy, r, a, a + 90, 6)
    return poly(pts, hole)


def ellipse(cx, cy, rx, ry, hole=False):
    return poly([(cx + rx * math.cos(math.radians(a)), cy + ry * math.sin(math.radians(a))) for a in range(0, 360, 8)], hole)


def frame(x, y, w, h, r, t):
    return rrect(x, y, w, h, r) + " " + rrect(x + t, y + t, w - 2 * t, h - 2 * t, max(0.1, r - t), hole=True)


def capsule(x0, y0, x1, y1, t):
    """Nét thẳng đầu tròn từ (x0,y0) đến (x1,y1), dày t."""
    a = math.degrees(math.atan2(y1 - y0, x1 - x0))
    return poly(arc_pts(x1, y1, t / 2, a - 90, a + 90, 8) + arc_pts(x0, y0, t / 2, a + 90, a + 270, 8))


def band(cx, cy, r, t, a0, a1):
    """Cung tròn dày t, đầu tròn (sóng loa, quai cốc…)."""
    outer = arc_pts(cx, cy, r + t / 2, a0, a1)
    inner = arc_pts(cx, cy, r - t / 2, a1, a0)
    e1 = (cx + r * math.cos(math.radians(a1)), cy + r * math.sin(math.radians(a1)))
    e0 = (cx + r * math.cos(math.radians(a0)), cy + r * math.sin(math.radians(a0)))
    cap1 = arc_pts(e1[0], e1[1], t / 2, a1, a1 + 180, 6)
    cap0 = arc_pts(e0[0], e0[1], t / 2, a0 + 180, a0 + 360, 6)
    return poly(outer + cap1[1:-1] + inner + cap0[1:-1])


def star4(cx, cy, r, k=0.28):
    """Ngôi sao bốn cánh (lấp lánh)."""
    pts = []
    for i in range(8):
        a = math.radians(-90 + i * 45)
        rr = r if i % 2 == 0 else r * k
        pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a)))
    return poly(pts)


def gear(cx, cy, ro, ri, teeth, hole):
    pts = []
    step = 360 / teeth
    for i in range(teeth):
        a = i * step
        pts += arc_pts(cx, cy, ri, a - step * 0.5, a - step * 0.22, 3)
        pts += arc_pts(cx, cy, ro, a - step * 0.16, a + step * 0.16, 3)
        pts += arc_pts(cx, cy, ri, a + step * 0.22, a + step * 0.5, 3)[:-1]
    return poly(pts) + " " + circle(cx, cy, hole, hole=True)


# ---------- Icon ----------
def mic_body():
    return " ".join([
        rrect(8.5, 1.5, 7, 13, 3.5),
        band(12, 11, 6.6, 1.8, 0, 180),
        rrect(11.1, 17.4, 1.8, 3.4, 0.4),
        rrect(7.8, 19.6, 8.4, 1.9, 0.95),
    ])


def speaker():
    return poly([(2.5, 8.6), (6.6, 8.6), (11.6, 4.2), (11.6, 19.8), (6.6, 15.4), (2.5, 15.4)])


def waves(n):
    out = []
    for i in range(n):
        out.append(band(10.6, 12, 4.4 + i * 3.6, 1.8, -42, 42))
    return out


ICONS = {
    # Cho cửa sổ Cài đặt (power, arrow.down.circle.fill, star.fill, rectangle.on.rectangle, keyboard.fill,
    # checkmark.circle.fill, gearshape.2.fill, speaker.fill, hand.raised)
    "power": band(12, 13, 8, 2.2, -50, 230) + " " + rrect(10.9, 2, 2.2, 10, 1.1),
    "download": ring(12, 12, 9.6, 1.9) + " " + rrect(11.05, 6.4, 1.9, 8.4, 0.95) + " " + capsule(8.2, 12.2, 12, 16, 1.9) + " " + capsule(15.8, 12.2, 12, 16, 1.9),
    "star": poly([(12 + (9.8 if i % 2 == 0 else 4.2) * math.cos(math.radians(-90 + i * 36)), 12.6 + (9.8 if i % 2 == 0 else 4.2) * math.sin(math.radians(-90 + i * 36))) for i in range(10)]),
    "layers": frame(6.6, 2.6, 15, 12, 2.4, 1.8) + " " + frame(2.4, 8.2, 15, 12, 2.4, 1.8),
    "keyboard": frame(1.6, 5.4, 20.8, 13.2, 2.6, 1.8) + " " + " ".join(rrect(4.6 + i * 3.2, 8.4, 2, 2, 0.5) for i in range(5)) + " " + " ".join(rrect(4.6 + i * 3.2, 11.4, 2, 2, 0.5) for i in range(5)) + " " + rrect(7.6, 14.4, 8.8, 1.8, 0.9),
    "check-circle": circle(12, 12, 10) + " " + poly([(6.6, 12.2), (8.1, 10.7), (10.6, 13.2), (15.9, 7.9), (17.4, 9.4), (10.6, 16.2)], hole=True),
    "gears": gear(9.2, 9.2, 7.6, 5.7, 8, 2.4) + " " + gear(17.6, 17.6, 5, 3.8, 7, 1.6),
    "speaker": speaker(),
    # Cho màn hình Giới thiệu (frying.pan.fill, figure.and.child.holdinghands, steeringwheel, waveform,
    # chevron.compact.right, lock.shield, arrow.down.circle, doc.on.doc, envelope, checkmark)
    "frying-pan": circle(9.2, 12, 7.4) + " " + rrect(15, 10.7, 7.6, 2.6, 1.3),
    "family": " ".join([
        circle(7, 3.9, 2.4), rrect(4.4, 7.2, 5.2, 8.2, 2.6), rrect(4.7, 13.6, 1.9, 8.4, 0.95), rrect(7.4, 13.6, 1.9, 8.4, 0.95),
        circle(17.2, 9.8, 2), rrect(15.1, 12.6, 4.2, 5.4, 2.1), rrect(15.3, 16.6, 1.6, 5.4, 0.8), rrect(17.5, 16.6, 1.6, 5.4, 0.8),
        capsule(9, 10, 15.6, 14.2, 1.6),
    ]),
    "steering-wheel": " ".join([
        ring(12, 12, 10, 2.1), circle(12, 12.6, 2.8),
        capsule(3, 10.6, 9.6, 12, 2.4), capsule(21, 10.6, 14.4, 12, 2.4), capsule(12, 15, 12, 20.6, 2.4),
    ]),
    "waveform": " ".join(rrect(2.6 + i * 4, 12 - h / 2, 2.2, h, 1.1) for i, h in enumerate([6, 13, 19, 11, 15])),
    "chevron-right": capsule(9, 5, 15.4, 12, 2.6) + " " + capsule(15.4, 12, 9, 19, 2.6),
    "lock-shield": " ".join([
        poly([(12, 1.6), (20.6, 4.8), (20.6, 11.4), (19.6, 15.4), (16.4, 19.2), (12, 22.4), (7.6, 19.2), (4.4, 15.4), (3.4, 11.4), (3.4, 4.8)]),
        poly([(12, 3.7), (18.7, 6.2), (18.7, 11.3), (17.9, 14.6), (15.2, 17.8), (12, 20.1), (8.8, 17.8), (6.1, 14.6), (5.3, 11.3), (5.3, 6.2)], hole=True),
        rrect(8.6, 11, 6.8, 5.4, 1.2), band(12, 11, 2.1, 1.4, 180, 360),
    ]),
    "envelope": frame(2, 5, 20, 14, 2.4, 1.8) + " " + capsule(4.2, 7.6, 12, 13.2, 1.8) + " " + capsule(19.8, 7.6, 12, 13.2, 1.8),
    "copy": frame(8, 7, 13.4, 15, 2.2, 1.8) + " " + rrect(3, 2, 11.4, 1.8, 0.9) + " " + rrect(3, 2, 1.8, 13.4, 0.9),
    "checkmark": capsule(4.6, 12.6, 9.4, 17.4, 2.4) + " " + capsule(9.4, 17.4, 19.4, 6.6, 2.4),
    # Logo hệ điều hành cho nhãn "… Edition" (macOS dùng SF Symbol apple.logo).
    "os-windows": " ".join(rrect(x, y, 9.4, 9.4, 0.6) for x in (2.2, 12.4) for y in (2.2, 12.4)),
    "os-linux": " ".join([
        circle(12, 6.6, 4.4),
        ellipse(12, 14.8, 6.6, 7.2),
        ellipse(12, 15.6, 4.1, 5.0, hole=True),
        circle(10.3, 6.1, 1.05, hole=True),
        circle(13.7, 6.1, 1.05, hole=True),
        ellipse(8.2, 21.9, 3.3, 1.5),
        ellipse(15.8, 21.9, 3.3, 1.5),
    ]),
    "mic": mic_body(),
    "mic-slash": mic_body() + " " + capsule(4, 3, 20, 21, 2.2),
    "folder": rrect(1.8, 4.2, 8.6, 5, 1.6) + " " + rrect(1.8, 6.4, 20.4, 14, 2.4),
    "speaker-slash": speaker() + " " + capsule(14.6, 9, 20.6, 15, 2) + " " + capsule(20.6, 9, 14.6, 15, 2),
    "speaker-1": " ".join([speaker()] + waves(1)),
    "speaker-2": " ".join([speaker()] + waves(2)),
    "speaker-3": " ".join([speaker()] + waves(3)),
    # text.line.first.and.arrowtriangle.forward
    "commands": " ".join([
        poly([(2.4, 4.4), (8, 7.2), (2.4, 10)]),
        rrect(10, 6.1, 11.6, 2.2, 1.1),
        rrect(2.4, 11.6, 19.2, 2.2, 1.1),
        rrect(2.4, 16.8, 19.2, 2.2, 1.1),
    ]),
    # wand.and.sparkles
    "wand": " ".join([
        capsule(3.4, 20.6, 14.6, 9.4, 2.6),
        star4(18.4, 5, 3.6),
        star4(9.4, 4.2, 2.2),
        star4(20, 13.6, 2.2),
    ]),
    "gear": gear(12, 12, 10.6, 7.9, 8, 3.4),
    # cup.and.saucer
    "coffee": " ".join([
        poly([(4, 6.4), (16, 6.4), (16, 12.4)] + arc_pts(10, 12.4, 6, 0, 180, 18)[1:-1] + [(4, 12.4)]),
        band(16, 10.6, 2.6, 1.7, -80, 80),
        rrect(1.8, 19.4, 19.4, 2, 1),
    ]),
    # ear: vành tai hình chữ C + dái tai
    "ear": " ".join([
        band(12.6, 9, 6, 2, 160, 395),
        capsule(17.9, 12.6, 12.4, 20.4, 2),
        band(11.6, 20.2, 1.8, 2, 0, 160),
        band(12.6, 9.4, 2.6, 1.8, 180, 330),
    ]),
    "terminal": " ".join([
        frame(1.8, 3.6, 20.4, 16.8, 3.2, 1.9),
        capsule(6.4, 8.6, 9.6, 11.6, 1.9),
        capsule(9.6, 11.6, 6.4, 14.6, 1.9),
        rrect(11.6, 14, 6.2, 1.9, 0.95),
    ]),
    # circle.lefthalf.filled
    "contrast": ring(12, 12, 9.6, 1.9) + " " + poly(arc_pts(12, 12, 7.7, 90, 270, 24)),
    "xmark": capsule(5.4, 5.4, 18.6, 18.6, 2.3) + " " + capsule(18.6, 5.4, 5.4, 18.6, 2.3),
    "xmark-circle": ring(12, 12, 9.6, 1.9) + " " + capsule(8.4, 8.4, 15.6, 15.6, 1.9) + " " + capsule(15.6, 8.4, 8.4, 15.6, 1.9),
    "plus": rrect(11.05, 4.5, 1.9, 15, 0.95) + " " + rrect(4.5, 11.05, 15, 1.9, 0.95),
    "plus-circle": ring(12, 12, 9.6, 1.9) + " " + rrect(11.05, 7, 1.9, 10, 0.95) + " " + rrect(7, 11.05, 10, 1.9, 0.95),
    "info": ring(12, 12, 9.6, 1.9) + " " + rrect(11, 10.4, 2, 7, 1) + " " + circle(12, 7.6, 1.3),
    "play": poly([(7, 4.2), (19.4, 12), (7, 19.8)]),
    "pencil": poly([(15.2, 3.8), (20.2, 8.8), (9, 20), (3.4, 20.6), (4, 15)]) + " " + capsule(16.6, 2.6, 21.4, 7.4, 1.2),
    "trash": " ".join([
        rrect(3, 5, 18, 2, 1),
        rrect(9, 2.4, 6, 2.2, 1),
        poly([(5, 8), (19, 8), (17.8, 21.6), (6.2, 21.6)]),
    ]),
    "globe": " ".join([
        ring(12, 12, 9.6, 1.7),
        rrect(2.8, 11.15, 18.4, 1.7, 0.85),
        # kinh tuyến: elip đi qua đỉnh, đáy và cách tâm 4,5 (hai cung tròn)
        band(19.99, 12, 12.49, 1.6, 129.8, 230.2),
        band(4.01, 12, 12.49, 1.6, -50.2, 50.2),
    ]),
    "bell": " ".join([
        poly(arc_pts(12, 10, 6, 180, 360, 20) + [(18, 15.6), (20.2, 18), (3.8, 18), (6, 15.6)]),
        rrect(10.8, 1.8, 2.4, 2.8, 1.2),
        poly(arc_pts(12, 19.4, 2.4, 0, 180, 12)),
    ]),
    "gauge": " ".join([
        band(12, 14, 8.4, 2, 180, 360),
        capsule(12, 14, 16.4, 8.8, 2),
        circle(12, 14, 2.2),
    ]),
}


def svg(d):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">'
            f'<path fill="#2e3436" d="{d}"/></svg>')


def main():
    names = sorted(ICONS)
    # Linux: icons.rs
    rs = ["// Sinh bởi scripts/icon/gen_ui_icons.py, đừng sửa tay.",
          "//! Bộ icon giao diện (cùng hình dáng với SF Symbols của bản macOS), dạng SVG symbolic của GTK.",
          "",
          "pub const ICONS: &[(&str, &str)] = &["]
    for n in names:
        rs.append(f'    ("jarvis-{n}-symbolic", r##"{svg(ICONS[n])}"##),')
    rs.append("];")
    open(os.path.join(ROOT, "linux", "src", "icons.rs"), "w").write("\n".join(rs) + "\n")

    # Windows: Icons.cs
    cs = ["// Sinh bởi scripts/icon/gen_ui_icons.py, đừng sửa tay.",
          "namespace JarvisTerminal;",
          "",
          "/// <summary>Bộ icon giao diện (cùng hình dáng với SF Symbols của bản macOS): path 24×24 cho PathIcon.</summary>",
          "public static partial class Icons",
          "{",
          "    public static readonly Dictionary<string, string> Paths = new()",
          "    {"]
    for n in names:
        cs.append(f'        ["{n}"] = "F1 {ICONS[n]}",')
    cs += ["    };", "}"]
    open(os.path.join(ROOT, "windows", "JarvisTerminal", "Icons.cs"), "w").write("\n".join(cs) + "\n")

    # Bảng xem thử
    cols = 8
    rows = (len(names) + cols - 1) // cols
    cell = 56
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{cols * cell}" height="{rows * (cell + 14)}">',
             '<rect width="100%" height="100%" fill="white"/>']
    for i, n in enumerate(names):
        x, y = (i % cols) * cell, (i // cols) * (cell + 14)
        parts.append(f'<g transform="translate({x + 8},{y + 4}) scale(1.6)"><path fill="#222" d="{ICONS[n]}"/></g>')
        parts.append(f'<text x="{x + cell / 2}" y="{y + cell + 8}" font-size="9" text-anchor="middle" font-family="sans-serif">{n}</text>')
    parts.append("</svg>")
    os.makedirs("/tmp/jarvis-icons", exist_ok=True)
    open("/tmp/jarvis-icons/sheet.svg", "w").write("\n".join(parts))
    print(f"{len(names)} icon -> linux/src/icons.rs, windows/JarvisTerminal/Icons.cs")


if __name__ == "__main__":
    main()
