using System.Numerics;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Brushes;
using Microsoft.Graphics.Canvas.Geometry;
using Microsoft.Graphics.Canvas.Text;
using Windows.UI;

namespace JarvisTerminal;

/// <summary>Hình động vẽ bằng Win2D, cùng công thức với Orb.swift / Backdrop.swift / KeyBadge của bản macOS.</summary>
public static class Visuals
{
    public static Color Hex(uint v, byte a = 255) => Color.FromArgb(a, (byte)(v >> 16), (byte)(v >> 8), (byte)v);
    static Color WithAlpha(Color c, double a) => Color.FromArgb((byte)Math.Clamp(a * 255, 0, 255), c.R, c.G, c.B);

    /// <summary>Ba màu theo trạng thái (Phase.colors trong Theme.swift).</summary>
    public static Color[] PhaseColors(string phase) => phase switch
    {
        "off" => [Hex(0x8e8e93), Hex(0x636366), Hex(0xaeaeb2)],
        "listening" => [Hex(0x66d4cf), Hex(0x30d158), Hex(0x40c8e0)],
        "working" => [Hex(0xbf5af2), Hex(0xff9f0a), Hex(0xff375f)],
        "speaking" => [Hex(0xff375f), Hex(0xff9f0a), Hex(0xffd60a)],
        _ => [Hex(0x64d2ff), Hex(0x0a84ff), Hex(0x5e5ce6)],
    };

    static Color Lerp(Color a, Color b, double k) => Color.FromArgb(255,
        (byte)(a.R + (b.R - a.R) * k), (byte)(a.G + (b.G - a.G) * k), (byte)(a.B + (b.B - a.B) * k));

    /// <summary>Màu chuyển dần sang trạng thái mới (~0,8 giây), dùng chung cho quả cầu, sóng âm và nền.</summary>
    public sealed class Tint
    {
        public string Phase = "ready";
        public Color[] Colors = PhaseColors("ready");
        readonly System.Diagnostics.Stopwatch _clock = System.Diagnostics.Stopwatch.StartNew();
        double _last;
        public double Time => _clock.Elapsed.TotalSeconds;

        public void Step()
        {
            double now = Time, dt = Math.Min(0.1, now - _last);
            _last = now;
            double k = 1 - Math.Exp(-dt / 0.25);
            var target = PhaseColors(Phase);
            for (int i = 0; i < 3; i++) Colors[i] = Lerp(Colors[i], target[i], k);
        }
    }

    /// <summary>Mức âm giả lập khi đang đọc (chưa đo được mức âm của giọng hệ thống).</summary>
    public static double FakeLevel(string phase, double t) =>
        phase is "speaking" or "listening" ? 0.45 + 0.35 * Math.Abs(Math.Sin(t * 7.3)) * (0.6 + 0.4 * Math.Sin(t * 2.1)) : 0;

    public static void DrawOrb(CanvasDrawingSession ds, float w, float h, float size, Tint tint)
    {
        double t = tint.Time;
        var c = tint.Colors;
        string phase = tint.Phase;
        float s = size / 250f;
        var center = new Vector2(w / 2, h / 2);
        double level = FakeLevel(phase, t);
        bool active = phase is "listening" or "speaking";
        double breathe = 1 + 0.03 * Math.Sin(t * (phase == "working" ? 4 : 1.6));
        float scale = (float)(breathe + (active ? level * 0.14 : 0));

        // Sóng lan tỏa
        if (phase != "off")
            for (int i = 0; i < 3; i++)
            {
                double p = ((t * 0.55 + i / 3.0) % 1 + 1) % 1;
                float r = (float)(125 * s * (1 + p * 0.65)) - 1;
                if (r > Math.Min(w, h) / 2) continue;
                ds.DrawCircle(center, r, WithAlpha(c[0], (1 - p) * 0.5), Math.Max(1f, 2 * s));
            }

        float core = 95 * s * scale;
        using (var clip = CanvasGeometry.CreateCircle(ds, center, core))
        using (ds.CreateLayer(1f, clip))
        {
            ds.FillCircle(center, core, WithAlpha(c[1], 0.55));
            for (int i = 0; i < 3; i++)
            {
                double k = i;
                var o = center + new Vector2(
                    (float)(Math.Cos(t * (0.9 + k * 0.35) + k * 2.1) * 34 * s * scale),
                    (float)(Math.Sin(t * (0.8 + k * 0.3) + k * 1.3) * 34 * s * scale));
                float r = (60 + 26) * s * scale;
                using var g = new CanvasRadialGradientBrush(ds, [
                    new CanvasGradientStop { Position = 0, Color = c[i] },
                    new CanvasGradientStop { Position = 0.55f, Color = WithAlpha(c[i], 0.75) },
                    new CanvasGradientStop { Position = 1, Color = WithAlpha(c[i], 0) },
                ]) { Center = o, RadiusX = r, RadiusY = r };
                ds.FillCircle(o, r, g);
            }
            // Lớp kính
            using var glass = new CanvasLinearGradientBrush(ds, [
                new CanvasGradientStop { Position = 0, Color = Color.FromArgb(107, 255, 255, 255) },
                new CanvasGradientStop { Position = 0.45f, Color = Color.FromArgb(20, 255, 255, 255) },
                new CanvasGradientStop { Position = 1, Color = Color.FromArgb(31, 0, 0, 0) },
            ]) { StartPoint = center - new Vector2(core, core), EndPoint = center + new Vector2(core * 0.4f, core) };
            ds.FillCircle(center, core, glass);
        }
        ds.DrawCircle(center, core - 0.6f, Color.FromArgb(140, 255, 255, 255), 1.2f);
        DrawSymbol(ds, center, core, phase, t);
    }

    static void DrawSymbol(CanvasDrawingSession ds, Vector2 c, float core, string phase, double t)
    {
        float u = core / 95f * 22f;
        var white = Color.FromArgb(phase == "off" ? (byte)153 : (byte)242, 255, 255, 255);
        var round = new CanvasStrokeStyle { StartCap = CanvasCapStyle.Round, EndCap = CanvasCapStyle.Round };
        switch (phase)
        {
            case "working":
            {
                double a = 0.55 + 0.45 * Math.Abs(Math.Sin(t * 4));
                using var g1 = Sparkle(ds, c + new Vector2(-u * 0.12f, u * 0.08f), u * 0.85f);
                using var g2 = Sparkle(ds, c + new Vector2(u * 0.62f, -u * 0.58f), u * 0.36f);
                ds.FillGeometry(g1, WithAlpha(white, a));
                ds.FillGeometry(g2, WithAlpha(white, a));
                break;
            }
            case "speaking":
            {
                using var pb = new CanvasPathBuilder(ds);
                pb.BeginFigure(c + new Vector2(-u * 0.85f, -u * 0.32f));
                pb.AddLine(c + new Vector2(-u * 0.45f, -u * 0.32f));
                pb.AddLine(c + new Vector2(-u * 0.02f, -u * 0.78f));
                pb.AddLine(c + new Vector2(-u * 0.02f, u * 0.78f));
                pb.AddLine(c + new Vector2(-u * 0.45f, u * 0.32f));
                pb.AddLine(c + new Vector2(-u * 0.85f, u * 0.32f));
                pb.EndFigure(CanvasFigureLoop.Closed);
                using var g = CanvasGeometry.CreatePath(pb);
                ds.FillGeometry(g, white);
                float[] rs = [0.42f, 0.78f];
                for (int i = 0; i < 2; i++)
                {
                    double a = 0.5 + 0.5 * Math.Abs(Math.Sin(t * 6 - i));
                    using var arc = new CanvasPathBuilder(ds);
                    var cc = c + new Vector2(u * 0.1f, 0);
                    float r = u * rs[i];
                    arc.BeginFigure(cc + new Vector2((float)Math.Cos(-0.28 * Math.PI) * r, (float)Math.Sin(-0.28 * Math.PI) * r));
                    arc.AddArc(cc, r, r, (float)(-0.28 * Math.PI), (float)(0.56 * Math.PI));
                    arc.EndFigure(CanvasFigureLoop.Open);
                    using var ag = CanvasGeometry.CreatePath(arc);
                    ds.DrawGeometry(ag, WithAlpha(white, a), u * 0.14f, round);
                }
                break;
            }
            default:
            {
                float[] hs = [0.35f, 0.7f, 1f, 0.7f, 0.35f];
                for (int i = 0; i < 5; i++)
                {
                    float x = c.X + (i - 2) * u * 0.42f;
                    ds.DrawLine(x, c.Y - u * 0.8f * hs[i], x, c.Y + u * 0.8f * hs[i], white, u * 0.22f, round);
                }
                if (phase == "off") ds.DrawLine(c - new Vector2(u, u), c + new Vector2(u, u), white, u * 0.22f, round);
                break;
            }
        }
    }

    static CanvasGeometry Sparkle(ICanvasResourceCreator rc, Vector2 p, float r)
    {
        float k = r * 0.22f;
        using var pb = new CanvasPathBuilder(rc);
        pb.BeginFigure(p + new Vector2(0, -r));
        pb.AddCubicBezier(p + new Vector2(k * 0.3f, -k), p + new Vector2(k, -k * 0.3f), p + new Vector2(r, 0));
        pb.AddCubicBezier(p + new Vector2(k, k * 0.3f), p + new Vector2(k * 0.3f, k), p + new Vector2(0, r));
        pb.AddCubicBezier(p + new Vector2(-k * 0.3f, k), p + new Vector2(-k, k * 0.3f), p + new Vector2(-r, 0));
        pb.AddCubicBezier(p + new Vector2(-k, -k * 0.3f), p + new Vector2(-k * 0.3f, -k), p + new Vector2(0, -r));
        pb.EndFigure(CanvasFigureLoop.Closed);
        return CanvasGeometry.CreatePath(pb);
    }

    /// <summary>27 thanh sóng âm, cao ở giữa.</summary>
    public static void DrawBars(CanvasDrawingSession ds, float w, float h, Tint tint)
    {
        double t = tint.Time;
        string phase = tint.Phase;
        int n = 27;
        float bw = 3, gap = 3;
        bool live = phase is "listening" or "speaking";
        double amp = live ? FakeLevel(phase, t) : phase == "working" ? 0.35 : 0.08;
        double alpha = phase == "off" ? 0.3 : 0.9;
        using var g = new CanvasLinearGradientBrush(ds, WithAlpha(tint.Colors[0], alpha), WithAlpha(tint.Colors[1], alpha))
        { StartPoint = new Vector2(0, h), EndPoint = new Vector2(0, 0) };
        for (int i = 0; i < n; i++)
        {
            double x = i / (double)(n - 1);
            double env = Math.Sin(x * Math.PI);
            double wave = 0.5 + 0.5 * Math.Sin(t * 6 + i * 0.7);
            float bh = (float)Math.Clamp(3 + (h - 3) * env * amp * (0.35 + 0.65 * wave) * 1.6, 3, h);
            ds.FillRoundedRectangle(i * (bw + gap), (h - bh) / 2, bw, bh, bw / 2, bw / 2, g);
        }
    }

    /// <summary>Nền cực quang: ba quầng màu lớn trôi chậm, phủ mờ lên Mica của cửa sổ.</summary>
    public static void DrawAurora(CanvasDrawingSession ds, float w, float h, bool dark, Tint tint)
    {
        double t = tint.Time;
        ds.Clear(dark ? Color.FromArgb(209, 12, 12, 18) : Color.FromArgb(204, 242, 242, 247));
        for (int i = 0; i < 3; i++)
        {
            double k = i;
            var p = new Vector2((float)(w / 2 + Math.Sin(t * 0.25 + k * 2.1) * w * 0.35), (float)(h / 2 + Math.Cos(t * 0.21 + k * 1.7) * h * 0.3));
            float r = w * 0.45f + 90;
            double a = dark ? 0.5 : 0.42;
            var c = tint.Colors[i];
            using var g = new CanvasRadialGradientBrush(ds, [
                new CanvasGradientStop { Position = 0, Color = WithAlpha(c, a) },
                new CanvasGradientStop { Position = 0.5f, Color = WithAlpha(c, a * 0.45) },
                new CanvasGradientStop { Position = 1, Color = WithAlpha(c, 0) },
            ]) { Center = p, RadiusX = r, RadiusY = r };
            ds.FillRectangle(0, 0, w, h, g);
        }
    }

    /// <summary>Huy hiệu phím: bung ra (lò xo ~0,28 s), giữ, rồi nở thêm và mờ đi trong 0,65 s.</summary>
    public static void DrawBadge(CanvasDrawingSession ds, float w, float h, string label, bool wide, double age, bool dark)
    {
        double scale, alpha;
        if (age < 0.32)
        {
            double k = Math.Min(1, age / 0.28);
            double spring = 1 - Math.Exp(-6 * k) * Math.Cos(k * 9);
            scale = 0.4 + 0.6 * spring;
            alpha = k;
        }
        else
        {
            double k = Math.Min(1, (age - 0.32) / 0.65);
            double e = 1 - (1 - k) * (1 - k);
            scale = 1 + 0.4 * e;
            alpha = 1 - e;
        }
        if (alpha <= 0.01) return;
        int chars = new System.Globalization.StringInfo(label).LengthInTextElements;
        float pt = wide ? 22 : chars > 1 ? 36 : 56;
        using var fmt = new CanvasTextFormat
        {
            FontFamily = "Segoe UI Variable Display, Segoe UI",
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            FontSize = pt,
            HorizontalAlignment = CanvasHorizontalAlignment.Center,
            VerticalAlignment = CanvasVerticalAlignment.Center,
            WordWrapping = CanvasWordWrapping.NoWrap,
            TrimmingGranularity = CanvasTextTrimmingGranularity.Character,
        };
        float maxW = w - 40;
        using var layout = new CanvasTextLayout(ds, label, fmt, maxW - 24, 200);
        float tw = (float)layout.LayoutBounds.Width, th = (float)layout.LayoutBounds.Height;
        float bw = wide ? Math.Min(tw + 48, maxW) : Math.Max(tw + 40, 112);
        float bh = wide ? Math.Max(58, th + 16) : 112;
        float radius = wide ? 29 : 32;

        var old = ds.Transform;
        ds.Transform = Matrix3x2.CreateScale((float)scale, new Vector2(w / 2, h / 2)) * old;
        var rect = new Windows.Foundation.Rect(w / 2 - bw / 2, h / 2 - bh / 2, bw, bh);
        ds.FillRoundedRectangle(rect, radius, radius, dark ? Color.FromArgb((byte)(199 * alpha), 31, 31, 36) : Color.FromArgb((byte)(209 * alpha), 255, 255, 255));
        ds.DrawRoundedRectangle(rect, radius, radius, Color.FromArgb((byte)((dark ? 56 : 153) * alpha), 255, 255, 255), 1);
        var fg = dark ? Color.FromArgb((byte)(245 * alpha), 245, 245, 245) : Color.FromArgb((byte)(245 * alpha), 20, 20, 20);
        using var fitted = new CanvasTextLayout(ds, label, fmt, bw - 24, bh) { Options = CanvasDrawTextOptions.EnableColorFont };
        ds.DrawTextLayout(fitted, (float)rect.X + 12, (float)rect.Y, fg);
        ds.Transform = old;
    }
}
