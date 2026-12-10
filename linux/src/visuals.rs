//! Hình động vẽ bằng Cairo: quả cầu, thanh sóng âm, nền cực quang và huy hiệu phím.
//! Cổng từ Orb.swift / Backdrop.swift / KeyBadge của bản macOS, cùng công thức chuyển động.

use gtk::cairo::{self, Context};
use gtk::pango;
use jarvis_backend::Phase;
use std::f64::consts::PI;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub f64, pub f64, pub f64);

impl Rgb {
    const fn hex(v: u32) -> Rgb {
        Rgb(((v >> 16) & 255) as f64 / 255.0, ((v >> 8) & 255) as f64 / 255.0, (v & 255) as f64 / 255.0)
    }
    fn lerp(self, o: Rgb, k: f64) -> Rgb {
        Rgb(self.0 + (o.0 - self.0) * k, self.1 + (o.1 - self.1) * k, self.2 + (o.2 - self.2) * k)
    }
}

/// Ba màu theo trạng thái (như `Phase.colors` trong Theme.swift).
pub fn phase_colors(p: Phase) -> [Rgb; 3] {
    match p {
        Phase::Off => [Rgb::hex(0x8e8e93), Rgb::hex(0x636366), Rgb::hex(0xaeaeb2)],
        Phase::Ready => [Rgb::hex(0x64d2ff), Rgb::hex(0x0a84ff), Rgb::hex(0x5e5ce6)],
        Phase::Listening => [Rgb::hex(0x66d4cf), Rgb::hex(0x30d158), Rgb::hex(0x40c8e0)],
        Phase::Working => [Rgb::hex(0xbf5af2), Rgb::hex(0xff9f0a), Rgb::hex(0xff375f)],
        Phase::Speaking => [Rgb::hex(0xff375f), Rgb::hex(0xff9f0a), Rgb::hex(0xffd60a)],
    }
}

/// Màu chuyển dần sang trạng thái mới (~0,8 giây), dùng chung cho quả cầu, sóng âm và nền.
pub struct Tint {
    pub phase: Phase,
    cur: [Rgb; 3],
    last: Instant,
    pub start: Instant,
}

impl Tint {
    pub fn new() -> Tint {
        Tint { phase: Phase::Ready, cur: phase_colors(Phase::Ready), last: Instant::now(), start: Instant::now() }
    }

    /// Gọi mỗi khung hình; trả về (thời gian tính bằng giây, màu hiện tại).
    pub fn step(&mut self) -> (f64, [Rgb; 3]) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().min(0.1);
        self.last = now;
        let k = 1.0 - (-dt / 0.25).exp();
        let target = phase_colors(self.phase);
        for i in 0..3 {
            self.cur[i] = self.cur[i].lerp(target[i], k);
        }
        (now.duration_since(self.start).as_secs_f64(), self.cur)
    }

    pub fn colors(&self) -> [Rgb; 3] {
        self.cur
    }
}

fn rgba(cr: &Context, c: Rgb, a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
}

/// Mức âm giả lập khi đang đọc (Linux / Windows chưa đo được mức âm của giọng hệ thống).
pub fn fake_level(phase: Phase, t: f64) -> f64 {
    match phase {
        Phase::Speaking | Phase::Listening => 0.45 + 0.35 * (t * 7.3).sin().abs() * (0.6 + 0.4 * (t * 2.1).sin()),
        _ => 0.0,
    }
}

/// Quả cầu: sóng lan tỏa, lõi chuyển màu và lớp kính, như Orb.swift (khung 250 được thu theo `size`).
pub fn draw_orb(cr: &Context, w: f64, h: f64, size: f64, phase: Phase, colors: [Rgb; 3], t: f64) {
    let s = size / 250.0;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let level = fake_level(phase, t);
    let active = matches!(phase, Phase::Listening | Phase::Speaking);
    let breathe = 1.0 + 0.03 * (t * if phase == Phase::Working { 4.0 } else { 1.6 }).sin();
    let scale = breathe + if active { level * 0.14 } else { 0.0 };

    // Sóng lan tỏa
    if phase != Phase::Off {
        for i in 0..3 {
            let p = (t * 0.55 + i as f64 / 3.0).rem_euclid(1.0);
            let r = 125.0 * s * (1.0 + p * 0.65) - 1.0;
            if r > w.min(h) / 2.0 {
                continue;
            }
            rgba(cr, colors[0], (1.0 - p) * 0.5);
            cr.set_line_width(2.0 * s.max(0.5));
            cr.arc(cx, cy, r, 0.0, 2.0 * PI);
            let _ = cr.stroke();
        }
    }

    let core = 95.0 * s * scale;
    // Lõi màu xoay: ba đốm màu mờ trôi trong vòng tròn.
    let _ = cr.save();
    cr.arc(cx, cy, core, 0.0, 2.0 * PI);
    cr.clip();
    rgba(cr, colors[1], 0.55);
    let _ = cr.paint();
    for i in 0..3 {
        let k = i as f64;
        let ox = (t * (0.9 + k * 0.35) + k * 2.1).cos() * 34.0 * s * scale;
        let oy = (t * (0.8 + k * 0.3) + k * 1.3).sin() * 34.0 * s * scale;
        let r = (60.0 + 26.0) * s * scale;
        let g = cairo::RadialGradient::new(cx + ox, cy + oy, 0.0, cx + ox, cy + oy, r);
        let c = colors[i];
        g.add_color_stop_rgba(0.0, c.0, c.1, c.2, 1.0);
        g.add_color_stop_rgba(0.55, c.0, c.1, c.2, 0.75);
        g.add_color_stop_rgba(1.0, c.0, c.1, c.2, 0.0);
        let _ = cr.set_source(&g);
        let _ = cr.paint();
    }
    // Lớp kính: vệt sáng phía trên, tối dần phía dưới.
    let glass = cairo::LinearGradient::new(cx - core, cy - core, cx + core * 0.4, cy + core);
    glass.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.42);
    glass.add_color_stop_rgba(0.45, 1.0, 1.0, 1.0, 0.08);
    glass.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.12);
    let _ = cr.set_source(&glass);
    let _ = cr.paint();
    let _ = cr.restore();

    cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
    cr.set_line_width(1.2);
    cr.arc(cx, cy, core - 0.6, 0.0, 2.0 * PI);
    let _ = cr.stroke();

    draw_symbol(cr, cx, cy, core, phase, t);
}

/// Biểu tượng giữa quả cầu theo trạng thái (sóng âm / mic / lấp lánh / loa).
fn draw_symbol(cr: &Context, cx: f64, cy: f64, core: f64, phase: Phase, t: f64) {
    let u = core / 95.0 * 44.0 / 2.0; // nửa cỡ biểu tượng 44pt của bản macOS
    cr.set_source_rgba(1.0, 1.0, 1.0, if phase == Phase::Off { 0.6 } else { 0.95 });
    cr.set_line_cap(cairo::LineCap::Round);
    match phase {
        Phase::Ready | Phase::Off => {
            let hs = [0.35, 0.7, 1.0, 0.7, 0.35];
            cr.set_line_width(u * 0.22);
            for (i, k) in hs.iter().enumerate() {
                let x = cx + (i as f64 - 2.0) * u * 0.42;
                cr.move_to(x, cy - u * 0.8 * k);
                cr.line_to(x, cy + u * 0.8 * k);
            }
            let _ = cr.stroke();
            if phase == Phase::Off {
                cr.move_to(cx - u, cy - u);
                cr.line_to(cx + u, cy + u);
                let _ = cr.stroke();
            }
        }
        Phase::Listening => {
            cr.set_line_width(u * 0.16);
            rounded_rect(cr, cx - u * 0.32, cy - u * 0.95, u * 0.64, u * 1.25, u * 0.32);
            let _ = cr.fill();
            cr.arc(cx, cy - u * 0.05, u * 0.62, 0.15 * PI, 0.85 * PI);
            let _ = cr.stroke();
            cr.move_to(cx, cy + u * 0.6);
            cr.line_to(cx, cy + u * 0.92);
            let _ = cr.stroke();
        }
        Phase::Working => {
            // Lấp lánh, nhấp nháy như .symbolEffect(.pulse).
            let a = 0.55 + 0.45 * (t * 4.0).sin().abs();
            cr.set_source_rgba(1.0, 1.0, 1.0, a);
            sparkle(cr, cx - u * 0.12, cy + u * 0.08, u * 0.85);
            sparkle(cr, cx + u * 0.62, cy - u * 0.58, u * 0.36);
            let _ = cr.fill();
        }
        Phase::Speaking => {
            cr.move_to(cx - u * 0.85, cy - u * 0.32);
            cr.line_to(cx - u * 0.45, cy - u * 0.32);
            cr.line_to(cx - u * 0.02, cy - u * 0.78);
            cr.line_to(cx - u * 0.02, cy + u * 0.78);
            cr.line_to(cx - u * 0.45, cy + u * 0.32);
            cr.line_to(cx - u * 0.85, cy + u * 0.32);
            cr.close_path();
            let _ = cr.fill();
            cr.set_line_width(u * 0.14);
            for (i, r) in [0.42, 0.78].iter().enumerate() {
                let a = 0.5 + 0.5 * (t * 6.0 - i as f64).sin().abs();
                cr.set_source_rgba(1.0, 1.0, 1.0, a);
                cr.arc(cx + u * 0.1, cy, u * r, -0.28 * PI, 0.28 * PI);
                let _ = cr.stroke();
            }
        }
    }
}

fn sparkle(cr: &Context, x: f64, y: f64, r: f64) {
    let k = r * 0.22;
    cr.move_to(x, y - r);
    cr.curve_to(x + k * 0.3, y - k, x + k, y - k * 0.3, x + r, y);
    cr.curve_to(x + k, y + k * 0.3, x + k * 0.3, y + k, x, y + r);
    cr.curve_to(x - k * 0.3, y + k, x - k, y + k * 0.3, x - r, y);
    cr.curve_to(x - k, y - k * 0.3, x - k * 0.3, y - k, x, y - r);
    cr.close_path();
}

pub fn rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

/// 27 thanh sóng âm, cao ở giữa (Bars trong Orb.swift).
pub fn draw_bars(cr: &Context, w: f64, h: f64, phase: Phase, colors: [Rgb; 3], t: f64) {
    let n = 27;
    let (bw, gap) = (3.0, 3.0);
    let total = n as f64 * bw + (n - 1) as f64 * gap;
    let x0 = 0.0_f64.max((w - total) / 2.0).min(4.0);
    let live = matches!(phase, Phase::Listening | Phase::Speaking);
    let amp = if live { fake_level(phase, t) } else if phase == Phase::Working { 0.35 } else { 0.08 };
    for i in 0..n {
        let x = i as f64 / (n - 1) as f64;
        let env = (x * PI).sin();
        let wave = 0.5 + 0.5 * (t * 6.0 + i as f64 * 0.7).sin();
        let bh = (3.0 + (h - 3.0) * env * amp * (0.35 + 0.65 * wave) * 1.6).min(h).max(3.0);
        let bx = x0 + i as f64 * (bw + gap);
        let by = (h - bh) / 2.0;
        let a = if phase == Phase::Off { 0.3 } else { 0.9 };
        let g = cairo::LinearGradient::new(0.0, by + bh, 0.0, by);
        g.add_color_stop_rgba(0.0, colors[0].0, colors[0].1, colors[0].2, a);
        g.add_color_stop_rgba(1.0, colors[1].0, colors[1].1, colors[1].2, a);
        let _ = cr.set_source(&g);
        rounded_rect(cr, bx, by, bw, bh, bw / 2.0);
        let _ = cr.fill();
    }
}

/// Nền cực quang (Aurora trong Backdrop.swift): ba quầng màu lớn trôi chậm trên nền tối / sáng.
pub fn draw_aurora(cr: &Context, w: f64, h: f64, dark: bool, colors: [Rgb; 3], t: f64) {
    if dark {
        cr.set_source_rgb(0.05, 0.05, 0.07);
    } else {
        cr.set_source_rgb(0.95, 0.95, 0.97);
    }
    let _ = cr.paint();
    for i in 0..3 {
        let k = i as f64;
        let x = w / 2.0 + (t * 0.25 + k * 2.1).sin() * w * 0.35;
        let y = h / 2.0 + (t * 0.21 + k * 1.7).cos() * h * 0.3;
        let r = w * 0.45 + 90.0;
        let c = colors[i];
        let g = cairo::RadialGradient::new(x, y, 0.0, x, y, r);
        let a = if dark { 0.5 } else { 0.42 };
        g.add_color_stop_rgba(0.0, c.0, c.1, c.2, a);
        g.add_color_stop_rgba(0.5, c.0, c.1, c.2, a * 0.45);
        g.add_color_stop_rgba(1.0, c.0, c.1, c.2, 0.0);
        let _ = cr.set_source(&g);
        let _ = cr.paint();
    }
}

/// Huy hiệu phím giữa màn hình: bung ra (lò xo ~0,28 s), giữ, rồi nở thêm và mờ đi trong 0,65 s.
pub fn draw_badge(cr: &Context, w: f64, h: f64, label: &str, wide: bool, age: f64, dark: bool, layout: &pango::Layout) {
    let (scale, alpha) = if age < 0.32 {
        let k = (age / 0.28).min(1.0);
        // lò xo nhún nhẹ (damping 0,55)
        let spring = 1.0 - (-6.0 * k).exp() * (k * 9.0).cos();
        (0.4 + 0.6 * spring, k.min(1.0))
    } else {
        let k = ((age - 0.32) / 0.65).min(1.0);
        let e = 1.0 - (1.0 - k).powi(2);
        (1.0 + 0.4 * e, 1.0 - e)
    };
    if alpha <= 0.01 {
        return;
    }
    let chars = label.chars().count();
    let pt = if wide { 22.0 } else if chars > 1 { 36.0 } else { 56.0 };
    let mut fd = pango::FontDescription::from_string("Sans Semi-Bold");
    fd.set_absolute_size(pt * pango::SCALE as f64);
    layout.set_font_description(Some(&fd));
    layout.set_text(label);
    let (tw, th) = layout.pixel_size();
    let (tw, th) = (tw as f64, th as f64);
    let bw = if wide { (tw + 48.0).min(w - 40.0) } else { (tw + 40.0).max(112.0) };
    let bh = if wide { 58.0_f64.max(th + 16.0) } else { 112.0 };
    let radius = if wide { 29.0 } else { 32.0 };

    let _ = cr.save();
    cr.translate(w / 2.0, h / 2.0);
    cr.scale(scale, scale);
    rounded_rect(cr, -bw / 2.0, -bh / 2.0, bw, bh, radius);
    if dark {
        cr.set_source_rgba(0.12, 0.12, 0.14, 0.78 * alpha);
    } else {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.82 * alpha);
    }
    let _ = cr.fill_preserve();
    cr.set_source_rgba(1.0, 1.0, 1.0, (if dark { 0.22 } else { 0.6 }) * alpha);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
    let fg = if dark { 0.96 } else { 0.08 };
    cr.set_source_rgba(fg, fg, fg, alpha);
    layout.set_width(((bw - 24.0) * pango::SCALE as f64) as i32);
    layout.set_ellipsize(pango::EllipsizeMode::End);
    layout.set_alignment(pango::Alignment::Center);
    let (lw, lh) = layout.pixel_size();
    cr.move_to(-(lw as f64) / 2.0, -(lh as f64) / 2.0);
    pangocairo::functions::show_layout(cr, layout);
    let _ = cr.restore();
}
