//! Biểu tượng ly cà phê động (như CoffeeButton của MirrorTest): ly đầy dần màu caramel rồi cạn đi
//! (chu kỳ 5 giây) kèm ba sợi khói bay lên. Đứng yên khi tắt hoạt ảnh hệ thống.

use gtk::prelude::*;
use gtk::{glib, cairo};
use std::f64::consts::PI;

const COFFEE: (f64, f64, f64) = (0.80, 0.55, 0.22);
const PERIOD: f64 = 5.0;

fn animations_enabled() -> bool {
    gtk::Settings::default().map_or(true, |s| s.is_gtk_enable_animations())
}

pub fn new() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(32).content_height(32).halign(gtk::Align::Center).valign(gtk::Align::Center).can_target(false).build();
    area.set_draw_func(|a, cr, w, h| {
        let t = glib::monotonic_time() as f64 / 1e6;
        let anim = animations_enabled();
        let fill = if anim { (1.0 - (2.0 * PI * t / PERIOD).cos()) / 2.0 } else { 0.0 };
        let grey = a.color();
        let (gr, gg, gb, ga) = (grey.red() as f64, grey.green() as f64, grey.blue() as f64, 0.65);
        let mix = |x: f64, y: f64| x * (1.0 - fill) + y * fill;
        let (r, g, b, al) = (mix(gr, COFFEE.0), mix(gg, COFFEE.1), mix(gb, COFFEE.2), mix(ga, 1.0));
        draw(cr, w as f64, h as f64, t, anim, (r, g, b, al), (gr, gg, gb));
    });
    // ~30 khung hình/giây; dừng vẽ lại khi tắt hoạt ảnh.
    let last = std::cell::Cell::new(0i64);
    area.add_tick_callback(move |a, clock| {
        let now = clock.frame_time();
        if animations_enabled() && now - last.get() >= 33_000 {
            last.set(now);
            a.queue_draw();
        }
        glib::ControlFlow::Continue
    });
    area
}

fn draw(cr: &cairo::Context, w: f64, h: f64, t: f64, anim: bool, col: (f64, f64, f64, f64), steam_rgb: (f64, f64, f64)) {
    // Ly vẽ trong hệ 24×24 của icon, thu 0.85: thân ly rộng hơn cao (như cup.and.saucer của SF Symbols), quai tròn, đĩa dài.
    let s = 0.85;
    cr.save().ok();
    cr.translate((w - 24.0 * s) / 2.0, (h - 24.0 * s) / 2.0 - 0.5);
    cr.scale(s, s);
    cr.set_source_rgba(col.0, col.1, col.2, col.3);
    // Thân ly: nửa trên vuông, đáy bán elip.
    cr.new_path();
    cr.move_to(3.0, 7.0);
    cr.line_to(17.0, 7.0);
    cr.line_to(17.0, 11.0);
    cr.save().ok();
    cr.translate(10.0, 11.0);
    cr.scale(7.0, 6.0);
    cr.arc(0.0, 0.0, 1.0, 0.0, PI);
    cr.restore().ok();
    cr.close_path();
    cr.fill().ok();
    // Quai.
    cr.set_line_width(1.5);
    cr.new_path();
    cr.arc(17.0, 10.6, 2.75, -PI / 2.0, PI / 2.0);
    cr.stroke().ok();
    // Đĩa.
    cr.set_line_width(1.6);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.move_to(2.3, 20.0);
    cr.line_to(20.7, 20.0);
    cr.stroke().ok();
    cr.restore().ok();

    // Khói: ba sợi lặp theo chu kỳ và pha riêng, mờ dần khi lên cao, đung đưa.
    let (sw, sh) = (14.0, 11.0);
    let (ox, oy) = ((w - sw) / 2.0, (h - 24.0 * s) / 2.0 - 0.5 + 7.0 * s - sh);
    let t = if anim { t } else { 0.35 };
    cr.set_line_width(1.2);
    cr.set_line_cap(cairo::LineCap::Round);
    for i in 0..3 {
        let fi = i as f64;
        let period = 2.4 + fi * 0.5;
        let p = (t / period + fi * 0.33).rem_euclid(1.0);
        let x = ox + sw * (0.28 + 0.22 * fi) + (t * 2.2 + fi * 1.7).sin() * 1.4;
        let top = oy + sh - sh * p;
        cr.set_source_rgba(steam_rgb.0, steam_rgb.1, steam_rgb.2, (p * PI).sin() * 0.55);
        cr.new_path();
        cr.move_to(x, top);
        cr.curve_to(x + 2.2, top - 1.5, x - 2.2, top - 3.5, x, top - 5.0);
        cr.stroke().ok();
    }
}
