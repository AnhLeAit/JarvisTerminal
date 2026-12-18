using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Path = Microsoft.UI.Xaml.Shapes.Path;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.ViewManagement;

namespace JarvisTerminal;

/// <summary>
/// Ly cà phê động (như CoffeeButton của MirrorTest): ly đầy dần màu caramel rồi cạn đi (chu kỳ 5 giây),
/// kèm ba sợi khói bay lên, mờ dần và đung đưa. Đứng yên khi tắt hiệu ứng hoạt ảnh của Windows.
/// </summary>
public sealed class CoffeeIcon : Grid
{
    const double Period = 5.0;
    static readonly Color Caramel = Color.FromArgb(255, 204, 140, 56);   // (0.80, 0.55, 0.22)

    readonly PathIcon _cup = Icons.Element("coffee", 20);
    readonly Canvas _steam = new() { Width = 14, Height = 11, IsHitTestVisible = false };
    readonly Path[] _wisps = new Path[3];
    readonly SolidColorBrush _cupBrush = new(Colors.Gray);
    readonly UISettings _ui = new();
    readonly DateTime _t0 = DateTime.UtcNow;
    DateTime _last = DateTime.MinValue;

    public CoffeeIcon()
    {
        IsHitTestVisible = false;
        Width = 32; Height = 32;
        _cup.Foreground = _cupBrush;
        _cup.HorizontalAlignment = HorizontalAlignment.Center;
        _cup.VerticalAlignment = VerticalAlignment.Center;
        _cup.Margin = new Thickness(0, 2, 0, 0);
        _steam.HorizontalAlignment = HorizontalAlignment.Center;
        _steam.VerticalAlignment = VerticalAlignment.Center;
        _steam.Margin = new Thickness(0, 0, 0, 17);
        for (int i = 0; i < 3; i++)
        {
            _wisps[i] = new Path { StrokeThickness = 1.2, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round };
            _steam.Children.Add(_wisps[i]);
        }
        Children.Add(_cup);
        Children.Add(_steam);
        Loaded += (_, _) => { CompositionTarget.Rendering += OnRendering; Draw(); };
        Unloaded += (_, _) => CompositionTarget.Rendering -= OnRendering;
    }

    void OnRendering(object? sender, object e)
    {
        if (!_ui.AnimationsEnabled) return;
        var now = DateTime.UtcNow;
        if ((now - _last).TotalMilliseconds < 33) return;   // ~30 khung hình/giây
        _last = now;
        Draw();
    }

    static byte Mix(byte a, byte b, double f) => (byte)Math.Round(a * (1 - f) + b * f);

    void Draw()
    {
        bool anim = _ui.AnimationsEnabled;
        double t = anim ? (DateTime.UtcNow - _t0).TotalSeconds : 0.35;
        double fill = anim ? (1 - Math.Cos(2 * Math.PI * t / Period)) / 2 : 0;
        // Màu xám phụ (theo giao diện sáng / tối) chuyển dần sang caramel.
        var grey = ActualTheme == ElementTheme.Light ? Color.FromArgb(255, 96, 96, 96) : Color.FromArgb(255, 170, 170, 170);
        _cupBrush.Color = Color.FromArgb(255, Mix(grey.R, Caramel.R, fill), Mix(grey.G, Caramel.G, fill), Mix(grey.B, Caramel.B, fill));

        for (int i = 0; i < 3; i++)
        {
            double period = 2.4 + i * 0.5;
            double p = (t / period + i * 0.33) % 1.0;
            double x = 14 * (0.28 + 0.22 * i) + Math.Sin(t * 2.2 + i * 1.7) * 1.4;
            double top = 11 - 11 * p;
            var fig = new PathFigure { StartPoint = new Point(x, top) };
            fig.Segments.Add(new BezierSegment { Point1 = new Point(x + 2.2, top - 1.5), Point2 = new Point(x - 2.2, top - 3.5), Point3 = new Point(x, top - 5) });
            _wisps[i].Data = new PathGeometry { Figures = { fig } };
            var c = grey;
            _wisps[i].Stroke = new SolidColorBrush(Color.FromArgb((byte)(Math.Sin(p * Math.PI) * 0.6 * 255), c.R, c.G, c.B));
        }
    }
}
