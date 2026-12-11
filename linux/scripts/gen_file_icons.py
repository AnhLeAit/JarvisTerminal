#!/usr/bin/env python3
"""Sinh các icon bổ sung của bản Linux (tự duyệt, panel file) -> linux/src/icons_extra.rs.

Dùng lại hàm vẽ của scripts/icon/gen_ui_icons.py nhưng KHÔNG đụng tới icons.rs / Icons.cs của Windows.
Chạy: python3 linux/scripts/gen_file_icons.py
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "scripts", "icon"))
from gen_ui_icons import band, capsule, circle, frame, poly, ring, rrect, svg  # noqa: E402


def refresh():
    cx, cy, r = 12, 12, 7.4
    a1 = 305
    px, py = cx + r * math.cos(math.radians(a1)), cy + r * math.sin(math.radians(a1))
    t = math.radians(a1 + 90)  # hướng tiếp tuyến (theo chiều kim đồng hồ)
    tx, ty = math.cos(t), math.sin(t)
    nx, ny = -ty, tx
    tip = (px + tx * 4.2, py + ty * 4.2)
    return band(cx, cy, r, 2.2, 25, a1) + " " + poly([tip, (px + nx * 3.6, py + ny * 3.6), (px - nx * 3.6, py - ny * 3.6)])


ICONS = {
    "shield-check": poly([(12, 1.6), (20.6, 4.8), (20.6, 11.4), (19.6, 15.4), (16.4, 19.2), (12, 22.4), (7.6, 19.2), (4.4, 15.4), (3.4, 11.4), (3.4, 4.8)])
    + " " + poly([(7.2, 12.2), (8.7, 10.7), (10.9, 12.9), (15.3, 8.5), (16.8, 10), (10.9, 15.9)], hole=True),
    "sidebar-right": frame(2.4, 4, 19.2, 16, 3, 1.8) + " " + rrect(14.2, 5.8, 5.6, 12.4, 1),
    "chevron-left": capsule(15, 5, 8.6, 12, 2.6) + " " + capsule(8.6, 12, 15, 19, 2.6),
    "refresh": refresh(),
    "git-branch": " ".join([
        capsule(6.6, 7, 6.6, 17, 1.8), ring(6.6, 4.8, 2.6, 1.8), ring(6.6, 19.2, 2.6, 1.8), ring(17.4, 8, 2.6, 1.8),
        capsule(17.4, 10.6, 8, 15.6, 1.8),
    ]),
    "doc": rrect(4.6, 2, 14.8, 20, 2.4) + " " + rrect(8, 11.4, 8, 1.7, 0.85, hole=True) + " " + rrect(8, 15.4, 5.6, 1.7, 0.85, hole=True),
}

rs = ["// Sinh bởi linux/scripts/gen_file_icons.py, đừng sửa tay.",
      "//! Icon bổ sung của bản Linux (tự duyệt, panel file), cùng dạng với icons.rs.",
      "",
      "pub const ICONS: &[(&str, &str)] = &["]
for n in sorted(ICONS):
    rs.append(f'    ("jarvis-{n}-symbolic", r##"{svg(ICONS[n])}"##),')
rs.append("];")
open(os.path.join(ROOT, "linux", "src", "icons_extra.rs"), "w").write("\n".join(rs) + "\n")
print(len(ICONS), "icon -> linux/src/icons_extra.rs")
