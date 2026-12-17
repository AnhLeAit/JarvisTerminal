using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.Graphics;
using Windows.System;
using Color = Windows.UI.Color;

namespace JarvisTerminal;

/// <summary>
/// Cửa sổ Giới thiệu, cùng bố cục với AboutView của bản macOS: hình minh hoạ “rảnh tay” tự vẽ,
/// logo + phiên bản, lời giới thiệu Hands-free, riêng tư, cài đặt, tác giả và email.
/// </summary>
public sealed class AboutWindow : Window
{
    static AboutWindow? _open;
    const double ContentWidth = 440;

    readonly MainWindow _main;
    readonly Grid _root = new();
    string Tr(string vi, string en) => _main.Tr(vi, en);

    public static void Show(MainWindow main)
    {
        if (_open != null) { _open.Activate(); return; }
        _open = new AboutWindow(main);
        _open.Activate();
    }

    public static void CloseIfOpen() => _open?.Close();

    AboutWindow(MainWindow main)
    {
        _main = main;
        Title = Tr("Giới thiệu JarvisTerminal", "About JarvisTerminal");
        SystemBackdrop = new MicaBackdrop();
        ExtendsContentIntoTitleBar = true;
        AppWindow.SetIcon(System.IO.Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico"));
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.IsResizable = false;
            p.IsMaximizable = false;
            p.IsMinimizable = false;
        }

        var titleBar = new Grid { Height = 36 };
        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _root.Children.Add(titleBar);
        var body = AboutContent.Build(main, false);
        Grid.SetRow(body, 1);
        _root.Children.Add(body);
        _root.RequestedTheme = main.Snap.Settings.Theme switch { "dark" => ElementTheme.Dark, "light" => ElementTheme.Light, _ => ElementTheme.Default };
        Content = _root;
        SetTitleBar(titleBar);

        var esc = new KeyboardAccelerator { Key = VirtualKey.Escape };
        esc.Invoked += (_, e) => { e.Handled = true; Close(); };
        _root.KeyboardAccelerators.Add(esc);

        // Cao vừa đủ để hiện hết nội dung (như setContentSize(fittingSize) của bản macOS).
        FitToContent();
        _root.Loaded += (_, _) => FitToContent();

        Closed += (_, _) => { if (_open == this) _open = null; };
    }

    void FitToContent()
    {
        _root.Measure(new Size(ContentWidth, double.PositiveInfinity));
        double scale = Native.GetDpiForWindow(_main.Hwnd) / 96.0;
        if (scale <= 0) scale = 1;
        var size = new SizeInt32((int)Math.Round(ContentWidth * scale), (int)Math.Round((_root.DesiredSize.Height + 8) * scale));
        AppWindow.Resize(size);
        var m = _main.AppWindow;
        AppWindow.Move(new PointInt32(m.Position.X + (m.Size.Width - size.Width) / 2, m.Position.Y + (m.Size.Height - size.Height) / 2));
    }
}

/// <summary>Nội dung Giới thiệu, dùng cho cửa sổ Giới thiệu và mục Giới thiệu trong Cài đặt.</summary>
sealed class AboutContent
{
    const double ContentWidth = 440;
    readonly MainWindow _main;
    string Tr(string vi, string en) => _main.Tr(vi, en);
    AboutContent(MainWindow main) => _main = main;

    /// <summary>embedded: nằm trong thẻ của Cài đặt (padding đều, không cố định bề rộng).</summary>
    public static StackPanel Build(MainWindow main, bool embedded) => new AboutContent(main).Body(embedded);

    static T Res<T>(string key) => (T)Application.Current.Resources[key];
    static Color Rgb(double r, double g, double b, double a = 1) => ColorHelper.FromArgb((byte)(a * 255), (byte)(r * 255), (byte)(g * 255), (byte)(b * 255));
    static SolidColorBrush White(double a) => new(Rgb(1, 1, 1, a));

    static PathIcon Glyph(string name, double size, Brush? fg = null)
    {
        var i = Icons.Element(name, size);
        if (fg != null) i.Foreground = fg;
        return i;
    }

    static TextBlock Text(string t, double size = 14, double opacity = 1) => new() { Text = t, FontSize = size, Opacity = opacity, TextWrapping = TextWrapping.Wrap };

    StackPanel Body(bool embedded)
    {
        var col = embedded
            ? new StackPanel { Spacing = 14, Padding = new Thickness(16), MaxWidth = 600, HorizontalAlignment = HorizontalAlignment.Left }
            : new StackPanel { Spacing = 14, Padding = new Thickness(20, 0, 20, 20), Width = ContentWidth };
        col.Children.Add(Illustration());

        var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        head.Children.Add(new Image { Source = new BitmapImage(new Uri(System.IO.Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.png"))), Width = 56, Height = 56 });
        var ver = typeof(AboutContent).Assembly.GetName().Version?.ToString(3) ?? "0.1.0";
        var names = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 2 };
        names.Children.Add(new TextBlock { Text = "JarvisTerminal", Style = Res<Style>("SubtitleTextBlockStyle") });
        names.Children.Add(new TextBlock { Text = $"{Tr("Phiên bản", "Version")} {ver} · Windows Edition", Style = Res<Style>("CaptionTextBlockStyle"), Opacity = 0.7 });
        head.Children.Add(names);
        col.Children.Add(head);

        var accent = Res<Brush>("AccentTextFillColorPrimaryBrush");
        if (embedded)
        {
            var hf = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            hf.Children.Add(Glyph("steering-wheel", 22, accent));
            hf.Children.Add(new TextBlock { Text = "Hands-free", Style = Res<Style>("BodyStrongTextBlockStyle"), VerticalAlignment = VerticalAlignment.Center });
            col.Children.Add(hf);

            col.Children.Add(Text(Tr("Hands-free là khi đôi tay bận: đang nấu ăn, chăm con, lái xe… không thể chạm vào máy, nhưng ý tưởng cứ tuôn ra và bạn muốn làm ngay.",
                                     "Hands-free is for when your hands are busy: cooking, looking after the kids, driving… you can't touch the computer, but ideas keep coming and you want to act on them right now.")));
            col.Children.Add(Text(Tr("Chỉ cần gọi “Jarvis”, nói việc cần làm. Jarvis chuyển lệnh cho Kiro hoặc Claude (tiếng Việt / Anh) rồi đọc kết quả cho bạn nghe.",
                                     "Just say “Jarvis” and tell it what to do. Jarvis passes your words to Kiro or Claude (Vietnamese / English) and reads the result back to you."), 14, 0.65));
            col.Children.Add(Note("lock-shield", Tr("Riêng tư: nhận dạng giọng nói (speech to text) luôn chạy offline ngay trên máy của bạn, không gửi giọng nói ra ngoài, tránh lộ thông tin nhạy cảm.",
                                                    "Privacy: speech to text always runs offline, on your own device. Your voice is never sent out, so sensitive information stays with you."), 0.65, accent));
            col.Children.Add(Note("download", Tr("Bản Windows: hiện gõ lệnh ở ô dưới terminal. Nhận dạng giọng nói offline (PhoWhisper-medium của VinAI, miễn phí) sẽ có ở bản sau.",
                                                 "Windows edition: type commands in the box under the terminal for now. Offline voice input (VinAI's free PhoWhisper-medium) arrives in a later version."), 1, accent));

            col.Children.Add(new Rectangle { Height = 1, Fill = Res<Brush>("DividerStrokeColorDefaultBrush") });
            col.Children.Add(Credits(accent));
        }
        else
        {
            col.Children.Add(Text(Tr("Hands-free: gọi “Jarvis”, nói việc cần làm, Jarvis chuyển lệnh cho Kiro hoặc Claude rồi đọc kết quả cho bạn nghe.",
                                     "Hands-free: say “Jarvis”, tell it what to do, and it passes your words to Kiro or Claude and reads the result back."), 14, 0.65));
            var (more, _) = Small("info", Tr("Xem thêm về JarvisTerminal", "More about JarvisTerminal"));
            more.Click += (_, _) =>
            {
                AboutWindow.CloseIfOpen();
                SettingsWindow.Show(_main, SettingsWindow.Pane.About);
            };
            col.Children.Add(more);
        }
        col.Children.Add(new Rectangle { Height = 1, Fill = Res<Brush>("DividerStrokeColorDefaultBrush") });
        var author = new StackPanel { Spacing = 4 };
        author.Children.Add(new TextBlock { Text = Tr("Tác giả: ", "Author: ") + Dialogs.Name, FontSize = 12, FontWeight = FontWeights.SemiBold });
        var mail = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        mail.Children.Add(new TextBlock { Text = Dialogs.Email, FontSize = 12, IsTextSelectionEnabled = true, VerticalAlignment = VerticalAlignment.Center });
        var (copy, copyText) = Small("copy", Tr("Chép", "Copy"));
        copy.Click += async (_, _) =>
        {
            var dp = new DataPackage();
            dp.SetText(Dialogs.Email);
            Clipboard.SetContent(dp);
            copyText.Text = Tr("Đã chép", "Copied");
            await Task.Delay(1500);
            copyText.Text = Tr("Chép", "Copy");
        };
        var (send, _) = Small("envelope", Tr("Gửi mail", "Send mail"));
        send.Click += async (_, _) => await Launcher.LaunchUriAsync(new Uri($"mailto:{Dialogs.Email}?subject=JarvisTerminal%20feedback"));
        mail.Children.Add(copy);
        mail.Children.Add(send);
        author.Children.Add(mail);
        col.Children.Add(author);
        return col;
    }

    // (tên, vai trò VI, vai trò EN, giấy phép, liên kết)
    record Credit(string Name, string Vi, string En, string License, string? Link);
    record CreditGroup(string Vi, string En, Credit[] Items);

    // Giữ khớp với core/Cargo.toml, voice/*.py và các gói mà bước cài đặt tải.
    static readonly CreditGroup[] Groups =
    {
        new("Mô hình AI", "AI models", new Credit[]
        {
            new("PhoWhisper-medium (VinAI)", "Nhận dạng tiếng Việt offline", "Offline Vietnamese speech recognition", "BSD-3-Clause", "https://github.com/VinAIResearch/PhoWhisper"),
            new("Silero VAD", "Lọc đoạn không có tiếng nói", "Filters out non-speech audio", "MIT", "https://github.com/snakers4/silero-vad"),
            new("VieNeu-TTS", "Giọng đọc tiếng Việt cục bộ (tuỳ chọn)", "Local Vietnamese text-to-speech (optional)", "", null),
        }),
        new("Giọng nói (Python)", "Voice (Python)", new Credit[]
        {
            new("faster-whisper", "Chạy mô hình Whisper / PhoWhisper", "Runs Whisper / PhoWhisper models", "MIT", "https://github.com/SYSTRAN/faster-whisper"),
            new("CTranslate2", "Bộ suy luận nhanh cho mô hình", "Fast inference engine for the models", "MIT", "https://github.com/OpenNMT/CTranslate2"),
            new("uv", "Cài Python và thư viện", "Installs Python and packages", "MIT / Apache-2.0", "https://github.com/astral-sh/uv"),
        }),
        new("Lõi terminal (Rust)", "Terminal core (Rust)", new Credit[]
        {
            new("portable-pty", "Mở phiên terminal (PTY)", "Opens terminal sessions (PTY)", "MIT", "https://github.com/wezterm/wezterm"),
            new("vt100", "Dựng màn hình terminal", "Terminal screen emulation", "MIT", "https://github.com/doy/vt100-rust"),
            new("Serde · serde_json", "Đọc ghi dữ liệu JSON", "JSON serialization", "MIT / Apache-2.0", "https://serde.rs"),
            new("unicode-normalization", "Chuẩn hoá chữ tiếng Việt có dấu", "Normalizes accented Vietnamese text", "MIT / Apache-2.0", "https://github.com/unicode-rs/unicode-normalization"),
        }),
        new("Giao diện", "User interface", new Credit[]
        {
            new("Windows App SDK (WinUI 3)", "Giao diện bản Windows", "Windows user interface", "MIT", "https://github.com/microsoft/WindowsAppSDK"),
        }),
    };

    FrameworkElement CreditRow(Credit c)
    {
        var g = new Grid { ColumnSpacing = 8 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var text = new StackPanel { Spacing = 1 };
        text.Children.Add(new TextBlock { Text = c.Name, FontSize = 12, FontWeight = FontWeights.SemiBold });
        text.Children.Add(new TextBlock { Text = Tr(c.Vi, c.En), FontSize = 12, Opacity = 0.65, TextWrapping = TextWrapping.Wrap });
        g.Children.Add(text);
        if (c.License.Length > 0)
        {
            var lic = new TextBlock { Text = c.License, FontSize = 11, Opacity = 0.65, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(lic, 1);
            g.Children.Add(lic);
        }
        if (c.Link != null)
        {
            var link = new HyperlinkButton { Content = "↗", NavigateUri = new Uri(c.Link), Padding = new Thickness(4, 0, 4, 0), VerticalAlignment = VerticalAlignment.Center };
            ToolTipService.SetToolTip(link, c.Link);
            Grid.SetColumn(link, 2);
            g.Children.Add(link);
        }
        return g;
    }

    /// <summary>Lời cảm ơn cộng đồng mã nguồn mở: mô hình AI và thư viện đang dùng.</summary>
    FrameworkElement Credits(Brush accent)
    {
        var col = new StackPanel { Spacing = 6 };
        col.Children.Add(new TextBlock { Text = "♥ " + Tr("Cảm ơn cộng đồng mã nguồn mở", "Thanks to the open-source community"), Style = Res<Style>("BodyStrongTextBlockStyle") });
        col.Children.Add(Text(Tr("JarvisTerminal đứng trên vai những dự án và mô hình AI mở dưới đây. Xin cảm ơn các tác giả và người đóng góp.",
                                 "JarvisTerminal stands on the shoulders of the open projects and AI models below. Thank you to their authors and contributors."), 14, 0.65));
        foreach (var grp in Groups)
        {
            col.Children.Add(new TextBlock { Text = Tr(grp.Vi, grp.En), FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = accent, Margin = new Thickness(0, 4, 0, 0) });
            foreach (var c in grp.Items) col.Children.Add(CreditRow(c));
        }
        col.Children.Add(new TextBlock { Text = Tr("Mỗi dự án giữ giấy phép riêng của mình.", "Each project keeps its own license."), FontSize = 11, Opacity = 0.65, Margin = new Thickness(0, 4, 0, 0) });
        return col;
    }

    static FrameworkElement Note(string icon, string text, double opacity, Brush accent)
    {
        var g = new Grid { ColumnSpacing = 8 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var i = Glyph(icon, 18, accent);
        i.VerticalAlignment = VerticalAlignment.Top;
        i.Margin = new Thickness(0, 1, 0, 0);
        g.Children.Add(i);
        var t = Text(text, 14, opacity);
        Grid.SetColumn(t, 1);
        g.Children.Add(t);
        return g;
    }

    static (Button, TextBlock) Small(string icon, string text)
    {
        var t = new TextBlock { Text = text, FontSize = 12 };
        var c = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        c.Children.Add(Glyph(icon, 12));
        c.Children.Add(t);
        return (new Button { Content = c, Padding = new Thickness(8, 3, 8, 4) }, t);
    }

    // ---------- Hình minh hoạ (như HandsFreeIllustration.swift) ----------
    FrameworkElement Illustration()
    {
        const double w = ContentWidth - 40, h = w / 2.35;
        var bg = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 1) };
        bg.GradientStops.Add(new GradientStop { Color = Rgb(0.05, 0.35, 0.5), Offset = 0 });
        bg.GradientStops.Add(new GradientStop { Color = Rgb(0.22, 0.16, 0.62), Offset = 0.5 });
        bg.GradientStops.Add(new GradientStop { Color = Rgb(0.12, 0.32, 0.78), Offset = 1 });

        var layers = new Grid { Width = w, Height = h };
        // Quầng sáng giữa + vài đốm sáng nhỏ cho có chiều sâu.
        var glow = new RadialGradientBrush { RadiusX = 0.5, RadiusY = 0.5 * w / h * 0.8 };
        glow.GradientStops.Add(new GradientStop { Color = Rgb(1, 1, 1, 0.18), Offset = 0 });
        glow.GradientStops.Add(new GradientStop { Color = Rgb(1, 1, 1, 0), Offset = 1 });
        layers.Children.Add(new Rectangle { Fill = glow });
        var dots = new Canvas();
        foreach (var (x, y, r) in new[] { (0.08, 0.15, 2.0), (0.3, 0.85, 1.5), (0.45, 0.12, 1.5), (0.62, 0.9, 2.0), (0.78, 0.1, 1.5), (0.95, 0.8, 2.0), (0.2, 0.5, 1.0), (0.88, 0.45, 1.0) })
        {
            var e = new Ellipse { Width = r * 2, Height = r * 2, Fill = White(0.5) };
            Canvas.SetLeft(e, x * w);
            Canvas.SetTop(e, y * h);
            dots.Children.Add(e);
        }
        layers.Children.Add(dots);

        var row = new Grid { Padding = new Thickness(12, 0, 12, 0) };
        foreach (var width in new[] { GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto })
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = width });

        var uses = new StackPanel { Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        foreach (var (icon, title) in new[] { ("frying-pan", Tr("Nấu ăn", "Cooking")), ("family", Tr("Chăm con", "Kids")), ("steering-wheel", Tr("Lái xe", "Driving")) })
        {
            var u = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            u.Children.Add(new Border
            {
                Width = 26,
                Height = 26,
                CornerRadius = new CornerRadius(13),
                Background = White(0.16),
                BorderBrush = White(0.3),
                BorderThickness = new Thickness(1),
                Child = Glyph(icon, 13, White(1)),
            });
            u.Children.Add(new TextBlock { Text = title, FontSize = 10.5, FontWeight = FontWeights.SemiBold, Foreground = White(0.95), VerticalAlignment = VerticalAlignment.Center });
            uses.Children.Add(u);
        }
        row.Children.Add(uses);

        var mid = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        mid.Children.Add(Waves(false));
        mid.Children.Add(Orb());
        mid.Children.Add(Waves(true));
        Grid.SetColumn(mid, 1);
        row.Children.Add(mid);

        var term = Terminal();
        Grid.SetColumn(term, 2);
        row.Children.Add(term);
        layers.Children.Add(row);

        return new Border { CornerRadius = new CornerRadius(14), Background = bg, Child = layers, HorizontalAlignment = HorizontalAlignment.Left };
    }

    static StackPanel Waves(bool flip)
    {
        var s = new StackPanel { Orientation = Orientation.Horizontal, Width = 20, VerticalAlignment = VerticalAlignment.Center };
        for (int i = 0; i < 2; i++)
        {
            var g = Glyph("chevron-right", 11, White(1));
            g.Opacity = 0.4 + 0.3 * (flip ? i : 1 - i);
            s.Children.Add(g);
        }
        return s;
    }

    StackPanel Orb()
    {
        var s = new StackPanel { Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        s.Children.Add(new Border
        {
            CornerRadius = new CornerRadius(12),
            Background = White(0.92),
            Padding = new Thickness(8, 3, 8, 4),
            HorizontalAlignment = HorizontalAlignment.Center,
            Child = new TextBlock { Text = "“Jarvis, " + Tr("mở Kiro", "open Kiro") + "”", FontSize = 10, FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(Rgb(0.15, 0.15, 0.35)) },
        });
        var halo = new RadialGradientBrush();
        halo.GradientStops.Add(new GradientStop { Color = Rgb(0, 1, 1, 0.45), Offset = 0.55 });
        halo.GradientStops.Add(new GradientStop { Color = Rgb(0, 1, 1, 0), Offset = 1 });
        var ball = new RadialGradientBrush { GradientOrigin = new Point(0.35, 0.3), Center = new Point(0.35, 0.3), RadiusX = 0.8, RadiusY = 0.8 };
        ball.GradientStops.Add(new GradientStop { Color = Colors.White, Offset = 0 });
        ball.GradientStops.Add(new GradientStop { Color = Rgb(0.55, 0.85, 1), Offset = 0.45 });
        ball.GradientStops.Add(new GradientStop { Color = Rgb(0.35, 0.4, 0.95), Offset = 1 });
        var orb = new Grid { Width = 78, Height = 70, HorizontalAlignment = HorizontalAlignment.Center };
        orb.Children.Add(new Ellipse { Width = 78, Height = 78, Fill = halo, Margin = new Thickness(0, -4, 0, -4) });
        orb.Children.Add(new Ellipse { Width = 56, Height = 56, Fill = ball, Stroke = White(0.6), StrokeThickness = 1 });
        orb.Children.Add(Glyph("waveform", 20, new SolidColorBrush(Rgb(0.2, 0.2, 0.55))));
        s.Children.Add(orb);
        s.Children.Add(new TextBlock { Text = Tr("Rảnh tay", "Hands-free"), FontSize = 10, FontWeight = FontWeights.Bold, Foreground = White(0.9), HorizontalAlignment = HorizontalAlignment.Center });
        return s;
    }

    Border Terminal()
    {
        var col = new StackPanel();
        var bar = new Grid { Margin = new Thickness(0, 0, 0, 6) };
        var lights = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        foreach (var c in new[] { Rgb(1, 0.37, 0.34, 0.85), Rgb(1, 0.74, 0.18, 0.85), Rgb(0.16, 0.78, 0.25, 0.85) })
            lights.Children.Add(new Ellipse { Width = 6, Height = 6, Fill = new SolidColorBrush(c) });
        bar.Children.Add(lights);
        var sp = Glyph("speaker-2", 8, White(0.7));
        sp.HorizontalAlignment = HorizontalAlignment.Right;
        bar.Children.Add(sp);
        col.Children.Add(bar);
        var mono = new FontFamily("Cascadia Mono, Consolas");
        foreach (var (t, c) in new[]
        {
            ("$ kiro-cli chat", Rgb(1, 1, 1, 0.85)),
            ("> " + Tr("tạo file README", "create a README"), Rgb(0.55, 0.85, 1)),
            ("✓ " + Tr("Đã tạo README.md", "README.md created"), Rgb(0.5, 0.95, 0.6)),
            ("> ▮", Rgb(1, 1, 1, 0.85)),
        })
            col.Children.Add(new TextBlock { Text = t, FontFamily = mono, FontSize = 8, Foreground = new SolidColorBrush(c), TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(0, 1.5, 0, 1.5) });
        return new Border
        {
            Width = 122,
            Padding = new Thickness(8),
            CornerRadius = new CornerRadius(9),
            Background = new SolidColorBrush(Rgb(0, 0, 0, 0.72)),
            BorderBrush = White(0.18),
            BorderThickness = new Thickness(1),
            VerticalAlignment = VerticalAlignment.Center,
            Child = col,
        };
    }
}
