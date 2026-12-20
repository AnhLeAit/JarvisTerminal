using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.Win32;
using Windows.Graphics;
using Windows.System;
using Color = Windows.UI.Color;

namespace JarvisTerminal;

/// <summary>
/// Cửa sổ Cài đặt đầy đủ (Ctrl+,), cùng cấu trúc với SettingsWindow.swift của bản macOS:
/// thanh bên có ô tìm kiếm, chia nhóm Ứng dụng / Tích hợp / Khác, bên phải là các nhóm cài đặt
/// với ô icon màu. Bảng ⚙ trong cửa sổ chính vẫn giữ các cài đặt hay dùng.
/// </summary>
public sealed class SettingsWindow : Window
{
    public enum Pane { General, Voice, Microphone, Agents, Offline, Advanced, About }

    static readonly Pane[] All = [Pane.General, Pane.Voice, Pane.Microphone, Pane.Agents, Pane.Offline, Pane.Advanced, Pane.About];
    static SettingsWindow? _open;

    readonly MainWindow _main;
    readonly Grid _root = new();
    readonly NavigationView _nav;
    readonly AutoSuggestBox _search;
    readonly TextBlock _titleText = new() { VerticalAlignment = VerticalAlignment.Center, Style = Res<Style>("CaptionTextBlockStyle") };
    Pane _pane;
    // Lịch sử điều hướng giữa các mục, cho nút ‹ › như System Settings của macOS.
    readonly Stack<Pane> _back = new(), _forward = new();
    const double HeaderHeight = 56;
    string _lang = "", _theme = "";
    bool _building, _refreshQueued;

    string Tr(string vi, string en) => _main.Tr(vi, en);
    IntPtr E => _main.E;
    static T Res<T>(string key) => (T)Application.Current.Resources[key];

    /// <summary>Mở (hoặc đưa lên) cửa sổ Cài đặt ở mục `pane`.</summary>
    public static void Show(MainWindow main, Pane pane = Pane.General)
    {
        if (_open != null)
        {
            _open.Select(pane);
            _open.Activate();
            return;
        }
        _open = new SettingsWindow(main, pane);
        _open.Activate();
    }

    /// <summary>Gọi khi cài đặt đổi ở nơi khác (vd nút VI / EN): dựng lại nếu ngôn ngữ hoặc giao diện đổi.</summary>
    public static void RefreshIfOpen()
    {
        var w = _open;
        if (w == null || w._refreshQueued) return;
        var s = w._main.Snap.Settings;
        if (w._theme == s.Theme && w._lang == s.Lang) return;
        // Dựng lại sau sự kiện hiện tại (vd SelectionChanged của chính ô chọn ngôn ngữ).
        w._refreshQueued = true;
        w.DispatcherQueue.TryEnqueue(() =>
        {
            w._refreshQueued = false;
            if (_open != w) return;
            var cur = w._main.Snap.Settings;
            bool themeChanged = w._theme != cur.Theme;
            if (themeChanged) w.ApplyTheme();
            if (w._lang != cur.Lang) w.BuildSidebar();
            if (themeChanged || w._lang != cur.Lang) w.Render();   // header kính đổi màu theo giao diện
        });
    }

    public static void CloseIfOpen() => _open?.Close();

    SettingsWindow(MainWindow main, Pane pane)
    {
        _main = main;
        _pane = pane;
        SystemBackdrop = new MicaBackdrop();
        ExtendsContentIntoTitleBar = true;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico"));
        AppWindow.Resize(new SizeInt32(Scale(860), Scale(600)));
        CenterOverMain();

        // Thanh tiêu đề tự vẽ: icon app + chữ "Cài đặt", kéo được.
        var titleBar = new Grid { Height = 40, Padding = new Thickness(14, 0, 0, 0), ColumnSpacing = 10 };
        titleBar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        titleBar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        titleBar.Children.Add(new Image
        {
            Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.png"))),
            Width = 16,
            Height = 16,
            VerticalAlignment = VerticalAlignment.Center,
        });
        Grid.SetColumn(_titleText, 1);
        titleBar.Children.Add(_titleText);

        _search = new AutoSuggestBox { QueryIcon = new SymbolIcon(Symbol.Find) };
        _search.TextChanged += (_, _) => BuildSidebar();
        _nav = new NavigationView
        {
            PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
            IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
            IsSettingsVisible = false,
            IsPaneToggleButtonVisible = false,
            OpenPaneLength = 260,
            AlwaysShowHeader = false,   // header tự vẽ (kính Acrylic) nằm đè lên nội dung, xem Render()
            AutoSuggestBox = _search,
        };
        _nav.SelectionChanged += (_, a) =>
        {
            if (_building || a.SelectedItemContainer?.Tag is not Pane p || p == _pane) return;
            Go(p);
            Render();
        };

        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        _root.Children.Add(titleBar);
        Grid.SetRow(_nav, 1);
        _root.Children.Add(_nav);
        Content = _root;
        SetTitleBar(titleBar);

        // Esc / Ctrl+W đóng cửa sổ như hộp thoại cài đặt thường thấy.
        foreach (var (mod, key) in new[] { (VirtualKeyModifiers.None, VirtualKey.Escape), (VirtualKeyModifiers.Control, VirtualKey.W) })
        {
            var acc = new KeyboardAccelerator { Modifiers = mod, Key = key };
            acc.Invoked += (_, e) => { e.Handled = true; Close(); };
            _root.KeyboardAccelerators.Add(acc);
        }
        // Alt+← / Alt+→ và nút Back / Forward của chuột: quay lại / tiếp.
        foreach (var (key, back) in new[] { (VirtualKey.Left, true), (VirtualKey.Right, false) })
        {
            var acc = new KeyboardAccelerator { Modifiers = VirtualKeyModifiers.Menu, Key = key };
            acc.Invoked += (_, e) => { e.Handled = true; Step(back); };
            _root.KeyboardAccelerators.Add(acc);
        }
        _root.AddHandler(UIElement.PointerPressedEvent, new PointerEventHandler((_, e) =>
        {
            var pt = e.GetCurrentPoint(_root).Properties;
            if (pt.IsXButton1Pressed) { e.Handled = true; Step(true); }
            else if (pt.IsXButton2Pressed) { e.Handled = true; Step(false); }
        }), true);

        Closed += (_, _) => { if (_open == this) _open = null; };
        ApplyTheme();
        BuildSidebar();
        Render();
    }

    int Scale(int px)
    {
        uint dpi = Native.GetDpiForWindow(_main.Hwnd);
        return (int)Math.Round(px * (dpi == 0 ? 96 : dpi) / 96.0);
    }

    void CenterOverMain()
    {
        var m = _main.AppWindow;
        var size = AppWindow.Size;
        AppWindow.Move(new PointInt32(m.Position.X + (m.Size.Width - size.Width) / 2, m.Position.Y + (m.Size.Height - size.Height) / 2));
    }

    void ApplyTheme()
    {
        _theme = _main.Snap.Settings.Theme;
        _root.RequestedTheme = _theme switch { "dark" => ElementTheme.Dark, "light" => ElementTheme.Light, _ => ElementTheme.Default };
    }

    // ---------- Thanh bên ----------
    static string PaneIcon(Pane p) => p switch
    {
        Pane.General => "gear",
        Pane.Voice => "speaker-2",
        Pane.Microphone => "mic",
        Pane.Agents => "wand",
        Pane.Offline => "download",
        Pane.Advanced => "gears",
        _ => "info",
    };

    static string PaneColor(Pane p) => p switch
    {
        Pane.General or Pane.Advanced => "gray",
        Pane.Voice => "pink",
        Pane.Microphone => "orange",
        Pane.Agents => "purple",
        Pane.Offline => "blue",
        _ => "teal",
    };

    string PaneTitle(Pane p) => p switch
    {
        Pane.General => Tr("Chung", "General"),
        Pane.Voice => Tr("Giọng đọc", "Voice"),
        Pane.Microphone => Tr("Micro", "Microphone"),
        Pane.Agents => Tr("Trợ lý AI", "AI Agents"),
        Pane.Offline => Tr("Thành phần offline", "Offline Components"),
        Pane.Advanced => Tr("Nâng cao", "Advanced"),
        _ => Tr("Giới thiệu", "About"),
    };

    /// <summary>Từ khoá cho ô tìm kiếm (cả Việt lẫn Anh).</summary>
    static string Keywords(Pane p) => p switch
    {
        Pane.General => "ngôn ngữ language giao diện theme dark light tối sáng login khởi động thư mục folder độ trong opacity báo alert phím key hiệu ứng animation flash",
        Pane.Voice => "giọng đọc voice tốc độ rate âm lượng volume tắt tiếng mute thử test",
        Pane.Microphone => "micro microphone mic quyền permission",
        Pane.Agents => "trợ lý agent kiro claude lệnh command",
        Pane.Offline => "offline phowhisper vieneu tải download cài install",
        Pane.Advanced => "nâng cao advanced lệnh commands phím tắt shortcuts",
        _ => "giới thiệu about phiên bản version",
    };

    static int Group(Pane p) => p switch
    {
        Pane.General or Pane.Voice or Pane.Microphone => 0,
        Pane.Agents or Pane.Offline => 1,
        _ => 2,
    };

    void BuildSidebar()
    {
        _building = true;
        _lang = _main.Snap.Settings.Lang;
        Title = Tr("Cài đặt", "Settings");
        _titleText.Text = Title;
        _search.PlaceholderText = Tr("Tìm kiếm", "Search");
        string q = (_search.Text ?? "").Trim().ToLowerInvariant();
        var shown = All.Where(p => q.Length == 0 || PaneTitle(p).ToLowerInvariant().Contains(q) || Keywords(p).Contains(q)).ToList();
        string[] groups = [Tr("Ứng dụng", "App"), Tr("Tích hợp", "Integrations"), Tr("Khác", "Other")];

        _nav.MenuItems.Clear();
        NavigationViewItem? selected = null, first = null;
        int lastGroup = -1;
        foreach (var p in shown)
        {
            if (Group(p) != lastGroup)
            {
                lastGroup = Group(p);
                _nav.MenuItems.Add(new NavigationViewItemHeader { Content = groups[lastGroup] });
            }
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
            row.Children.Add(Tile(PaneIcon(p), PaneColor(p), 22));
            row.Children.Add(new TextBlock { Text = PaneTitle(p), VerticalAlignment = VerticalAlignment.Center });
            var item = new NavigationViewItem { Content = row, Tag = p };
            _nav.MenuItems.Add(item);
            first ??= item;
            if (p == _pane) selected = item;
        }
        var pick = selected ?? first;
        if (pick != null)
        {
            _nav.SelectedItem = pick;
            if (pick.Tag is Pane p && p != _pane) { _pane = p; Render(); }
        }
        _building = false;
    }

    /// <summary>Chuyển sang mục `p` và ghi vào lịch sử (xoá nhánh "tiếp").</summary>
    void Go(Pane p)
    {
        if (p == _pane) return;
        _back.Push(_pane);
        _forward.Clear();
        _pane = p;
    }

    /// <summary>Nút ‹ (back = true) hoặc ›.</summary>
    void Step(bool back)
    {
        var (from, to) = back ? (_back, _forward) : (_forward, _back);
        if (from.Count == 0) return;
        to.Push(_pane);
        _pane = from.Pop();
        if (!string.IsNullOrEmpty(_search.Text)) _search.Text = "";
        BuildSidebar();
        Render();
    }

    void Select(Pane pane)
    {
        Go(pane);
        if (!string.IsNullOrEmpty(_search.Text)) _search.Text = "";
        BuildSidebar();
        Render();
    }

    void Render()
    {
        var page = new StackPanel { Spacing = 4, MaxWidth = 720, Padding = new Thickness(0, 0, 0, 24) };
        switch (_pane)
        {
            case Pane.General: General(page); break;
            case Pane.Voice: Voice(page); break;
            case Pane.Microphone: Microphone(page); break;
            case Pane.Agents: Agents(page); break;
            case Pane.Offline: Offline(page); break;
            case Pane.Advanced: Advanced(page); break;
            default: About(page); break;
        }
        // Nội dung bắt đầu dưới header; cuộn lên thì trượt xuống dưới lớp kính và bị làm mờ.
        page.Margin = new Thickness(0, HeaderHeight + 4, 0, 0);
        var area = new Grid();
        area.Children.Add(new ScrollViewer { Content = page, Padding = new Thickness(36, 0, 36, 0) });
        area.Children.Add(GlassHeader());
        _nav.Content = area;
    }

    /// <summary>Header kính (Acrylic trong app, như header Liquid Glass của macOS): nút ‹ › + tên mục.</summary>
    Grid GlassHeader()
    {
        bool dark = _theme == "dark" || (_theme != "light" && Application.Current.RequestedTheme == ApplicationTheme.Dark);
        var header = new Grid
        {
            Height = HeaderHeight,
            VerticalAlignment = VerticalAlignment.Top,
            Padding = new Thickness(28, 0, 28, 0),
            ColumnSpacing = 6,
            BorderThickness = new Thickness(0, 0, 0, 1),
            BorderBrush = Res<Brush>("DividerStrokeColorDefaultBrush"),
            Background = new AcrylicBrush
            {
                TintColor = dark ? Rgb(0x2c2c2c) : Rgb(0xfcfcfc),
                TintOpacity = dark ? 0.15 : 0.0,
                TintLuminosityOpacity = dark ? 0.8 : 0.7,
                FallbackColor = dark ? Rgb(0x2c2c2c) : Rgb(0xf9f9f9),
            },
        };
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var items = new (string glyph, bool back, string tip, bool enabled)[]
        {
            ("\uE76B", true, Tr("Quay lại (Alt+←)", "Back (Alt+←)"), _back.Count > 0),
            ("\uE76C", false, Tr("Tiếp (Alt+→)", "Forward (Alt+→)"), _forward.Count > 0),
        };
        for (int i = 0; i < items.Length; i++)
        {
            var (glyph, back, tip, enabled) = items[i];
            var b = new Button
            {
                Content = new FontIcon { Glyph = glyph, FontSize = 12 },
                Width = 32,
                Height = 32,
                Padding = new Thickness(0),
                IsEnabled = enabled,
                VerticalAlignment = VerticalAlignment.Center,
            };
            ToolTipService.SetToolTip(b, tip);
            // Để lúc rảnh mới dựng lại: Render() thay luôn header đang chứa nút vừa bấm.
            b.Click += (_, _) => DispatcherQueue.TryEnqueue(() => Step(back));
            Grid.SetColumn(b, i);
            header.Children.Add(b);
        }
        var title = new TextBlock
        {
            Text = PaneTitle(_pane),
            Style = Res<Style>("SubtitleTextBlockStyle"),
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(8, 0, 0, 0),
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        Grid.SetColumn(title, 2);
        header.Children.Add(title);
        return header;
    }

    // ---------- Khối dựng ----------
    static readonly Dictionary<string, (uint top, uint bottom)> Tiles = new()
    {
        ["gray"] = (0xa1a1a6, 0x7c7c82),
        ["blue"] = (0x3d9bff, 0x0a6cff),
        ["pink"] = (0xff5f8a, 0xff2d55),
        ["orange"] = (0xffb340, 0xff8c00),
        ["purple"] = (0xc77dff, 0xa64dff),
        ["teal"] = (0x5ad6e6, 0x2ab3c9),
        ["indigo"] = (0x7d7aff, 0x5856d6),
        ["cyan"] = (0x6ad8ff, 0x32ade6),
        ["green"] = (0x4cd964, 0x28b446),
        ["red"] = (0xff6961, 0xff3b30),
        ["yellow"] = (0xffd84d, 0xffbf00),
    };

    static Color Rgb(uint v) => ColorHelper.FromArgb(255, (byte)(v >> 16), (byte)(v >> 8), (byte)v);

    /// <summary>Ô vuông bo góc có màu + biểu tượng trắng, giống IconTile của bản macOS.</summary>
    public static Border Tile(string icon, string color, double size)
    {
        var (top, bottom) = Tiles.TryGetValue(color, out var c) ? c : Tiles["gray"];
        var brush = new LinearGradientBrush { StartPoint = new Windows.Foundation.Point(0, 0), EndPoint = new Windows.Foundation.Point(0, 1) };
        brush.GradientStops.Add(new GradientStop { Color = Rgb(top), Offset = 0 });
        brush.GradientStops.Add(new GradientStop { Color = Rgb(bottom), Offset = 1 });
        var glyph = Icons.Element(icon, Math.Round(size * 0.6));
        glyph.Foreground = new SolidColorBrush(Colors.White);
        return new Border
        {
            Width = size,
            Height = size,
            CornerRadius = new CornerRadius(size <= 22 ? 6 : 7),
            Background = brush,
            VerticalAlignment = VerticalAlignment.Center,
            Child = glyph,
        };
    }

    static TextBlock Header(string t) => new() { Text = t, Style = Res<Style>("BodyStrongTextBlockStyle"), Margin = new Thickness(2, 22, 0, 6) };

    static TextBlock Note(string t) => new() { Text = t, Style = Res<Style>("CaptionTextBlockStyle"), Opacity = 0.7, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(2, 0, 0, 6) };

    /// <summary>Một khối bo góc chứa nhiều dòng, có vạch ngăn giữa các dòng (như Form .grouped của macOS).</summary>
    static Border Card(params FrameworkElement[] rows)
    {
        var col = new StackPanel();
        for (int i = 0; i < rows.Length; i++)
        {
            if (i > 0) col.Children.Add(new Microsoft.UI.Xaml.Shapes.Rectangle { Height = 1, Fill = Res<Brush>("DividerStrokeColorDefaultBrush") });
            col.Children.Add(rows[i]);
        }
        return new Border
        {
            CornerRadius = new CornerRadius(8),
            Background = Res<Brush>("CardBackgroundFillColorDefaultBrush"),
            BorderBrush = Res<Brush>("CardStrokeColorDefaultBrush"),
            BorderThickness = new Thickness(1),
            Child = col,
        };
    }

    /// <summary>Một dòng cài đặt: icon, tiêu đề, mô tả ngắn, điều khiển bên phải.</summary>
    static Grid Row(string? icon, string color, string title, string? detail = null, FrameworkElement? control = null)
    {
        var g = new Grid { ColumnSpacing = 14, Padding = new Thickness(14, 10, 14, 10), MinHeight = 56 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        if (icon != null) g.Children.Add(Tile(icon, color, 28));
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 1 };
        text.Children.Add(new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap });
        if (!string.IsNullOrEmpty(detail)) text.Children.Add(new TextBlock { Text = detail, Style = Res<Style>("CaptionTextBlockStyle"), Opacity = 0.7, TextWrapping = TextWrapping.Wrap });
        Grid.SetColumn(text, 1);
        g.Children.Add(text);
        if (control != null)
        {
            control.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(control, 2);
            g.Children.Add(control);
        }
        return g;
    }

    static ToggleSwitch MakeSwitch(bool on, Action<ToggleSwitch> changed)
    {
        var t = new ToggleSwitch { IsOn = on, OnContent = "", OffContent = "", MinWidth = 0 };
        t.Toggled += (_, _) => changed(t);
        return t;
    }

    static Slider MakeSlider(double min, double max, double value, Action<double> on)
    {
        var s = new Slider { Minimum = min, Maximum = max, StepFrequency = 0.01, Value = value, Width = 180, IsThumbToolTipEnabled = false };
        s.ValueChanged += (_, e) => on(e.NewValue);
        return s;
    }

    static ComboBox Combo(IEnumerable<string> items, int selected, Action<int> on)
    {
        var c = new ComboBox { MinWidth = 160 };
        foreach (var i in items) c.Items.Add(i);
        c.SelectedIndex = Math.Max(0, selected);
        c.SelectionChanged += (_, _) => { if (c.SelectedIndex >= 0) on(c.SelectedIndex); };
        return c;
    }

    static Button Btn(string label, Action clicked)
    {
        var b = new Button { Content = label };
        b.Click += (_, _) => clicked();
        return b;
    }

    void Apply() => _main.Refresh();

    static string HomeTilde(string p)
    {
        string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        return home.Length > 0 && p.StartsWith(home, StringComparison.OrdinalIgnoreCase) ? "~" + p[home.Length..] : p;
    }

    // ---------- Mở khi đăng nhập (HKCU\…\Run) ----------
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    const string RunName = "JarvisTerminal";

    static bool AutostartOn()
    {
        using var k = Registry.CurrentUser.OpenSubKey(RunKey);
        return k?.GetValue(RunName) is string;
    }

    static void SetAutostart(bool on)
    {
        using var k = Registry.CurrentUser.CreateSubKey(RunKey, writable: true);
        if (on) k.SetValue(RunName, $"\"{Environment.ProcessPath}\"");
        else k.DeleteValue(RunName, throwOnMissingValue: false);
    }

    // ---------- Chung ----------
    void General(StackPanel page)
    {
        var s = _main.Snap.Settings;
        var lang = Combo(["Tiếng Việt", "English"], s.Lang == "en" ? 1 : 0, i =>
        {
            Native.jb_set_lang(E, i == 1 ? "en" : "vi");
            Apply();
        });
        string[] themes = ["system", "dark", "light"];
        var theme = Combo([Tr("Theo hệ thống", "System"), Tr("Tối", "Dark"), Tr("Sáng", "Light")], Array.IndexOf(themes, s.Theme), i =>
        {
            Native.jb_set_theme(E, themes[Math.Clamp(i, 0, 2)]);
            Apply();
            ApplyTheme();
        });
        var alpha = MakeSlider(0.1, 1, s.TermAlpha, v => { Native.jb_set_term_alpha(E, (float)v); Apply(); });

        string loginDetail = Tr("Tự mở JarvisTerminal khi bạn đăng nhập Windows.", "Start JarvisTerminal when you sign in to Windows.");
        var loginRow = Row("power", "green", Tr("Mở khi đăng nhập", "Open at Login"), loginDetail);
        var loginNote = (TextBlock)((StackPanel)loginRow.Children[1]).Children[1];
        var login = MakeSwitch(AutostartOn(), t =>
        {
            try { SetAutostart(t.IsOn); loginNote.Text = loginDetail; }
            catch (Exception ex) { loginNote.Text = $"{Tr("Không đổi được", "Couldn't change")}: {ex.Message}"; }
        });
        login.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(login, 2);
        loginRow.Children.Add(login);

        page.Children.Add(Card(
            Row("globe", "blue", Tr("Ngôn ngữ", "Language"), Tr("Ngôn ngữ nhận lệnh, đọc trả lời và giao diện.", "Language for commands, spoken replies and the interface."), lang),
            Row("contrast", "indigo", Tr("Giao diện", "Appearance"), null, theme),
            Row("layers", "cyan", Tr("Độ đậm nền terminal", "Terminal opacity"), Tr("Giảm để nhìn xuyên qua cửa sổ terminal.", "Lower it to see through the terminal window."), alpha),
            loginRow));

        page.Children.Add(Header(Tr("Hành vi", "Behavior")));
        page.Children.Add(Card(Row("bell", "red",
            Tr("Báo khi CLI hỏi hoặc làm xong", "Alert When the CLI Asks or Finishes"),
            Tr("Claude / Kiro hỏi quyền (y/n) hoặc xong việc dài: phát chuông và đọc các lựa chọn.", "When Claude / Kiro asks permission (y/n) or finishes a long task: chime and read the options."),
            MakeSwitch(s.AlertPrompts, t => { Native.jb_set_alert_prompts(E, t.IsOn ? 1 : 0); Apply(); })),
            Row("keyboard", "teal", Tr("Hiệu ứng phím vừa nhấn", "Key Press Animation"),
            Tr("Hiện phím vừa nhấn (↑ ↓ ⏎ ⌃…) giữa ô terminal đang gõ.", "Show the key you just pressed (↑ ↓ ⏎ ⌃…) in the middle of the terminal pane you're typing in."),
            MakeSwitch(s.ShowKeyFlash, t => { Native.jb_set_show_key_flash(E, t.IsOn ? 1 : 0); Apply(); }))));

        page.Children.Add(Header(Tr("Thư mục làm việc", "Working Folder")));
        page.Children.Add(Card(Row("folder", "blue", Tr("Thư mục", "Folder"), HomeTilde(s.WorkDir), Btn(Tr("Chọn…", "Choose…"), PickFolder))));
    }

    async void PickFolder()
    {
        var picker = new Windows.Storage.Pickers.FolderPicker { SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.DocumentsLibrary };
        picker.FileTypeFilter.Add("*");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
        var folder = await picker.PickSingleFolderAsync();
        if (folder == null) return;
        Native.jb_set_work_dir(E, folder.Path);
        Apply();
        Render();
    }

    // ---------- Giọng đọc ----------
    void Voice(StackPanel page)
    {
        var s = _main.Snap.Settings;
        var voice = Speech.VoiceFor(s.Lang);
        page.Children.Add(Card(
            Row("speaker-2", "pink", Tr("Bộ đọc", "Voice Engine"), voice != null
                ? Tr($"Giọng có sẵn của Windows: {voice.DisplayName}.", $"Built-in Windows voice: {voice.DisplayName}.")
                : Tr("Chưa có giọng cho ngôn ngữ này: Cài đặt Windows → Thời gian & ngôn ngữ → Ngôn ngữ → thêm ngôn ngữ có Giọng nói.", "No voice for this language: Windows Settings → Time & language → Language → add the language with Speech.")),
            Row("play", "green", Tr("Thử giọng đọc", "Test Voice"), null, Btn(Tr("Phát thử", "Play"), () =>
            {
                var cur = _main.Snap.Settings;
                _main.Speech.Speak(cur.Lang == "vi" ? "Xin chào, tôi là JarvisTerminal." : "Hello, I am JarvisTerminal.", cur.Lang, cur.Rate, cur.Volume);
            }))));

        page.Children.Add(Header(Tr("Âm thanh", "Sound")));
        page.Children.Add(Card(
            Row("gauge", "orange", Tr("Tốc độ đọc", "Speech Rate"), null, MakeSlider(0.2, 0.9, s.Rate, v => { Native.jb_set_rate(E, (float)v); Apply(); })),
            Row("speaker", "gray", Tr("Âm lượng", "Volume"), null, MakeSlider(0, 1, s.Volume, v => { Native.jb_set_volume(E, (float)v); Apply(); })),
            Row("speaker-slash", "red", Tr("Tắt tiếng giọng đọc", "Mute Voice"), null, MakeSwitch(s.Muted, t => { Native.jb_set_muted(E, t.IsOn ? 1 : 0); Apply(); }))));
    }

    // ---------- Micro ----------
    void Microphone(StackPanel page)
    {
        page.Children.Add(Card(Row("mic", "orange", Tr("Bật micro", "Microphone On"),
            Tr("Nhận dạng giọng nói trên Windows đang được phát triển. Hiện gõ lệnh ở ô dưới terminal.", "Voice input on Windows is in progress. Type commands in the box under the terminal for now."),
            new ToggleSwitch { IsOn = false, IsEnabled = false, OnContent = "", OffContent = "", MinWidth = 0 })));
    }

    // ---------- Trợ lý ----------
    void Agents(StackPanel page)
    {
        var s = _main.Snap;
        var ids = s.Agents.Select(a => a.Id).ToList();
        page.Children.Add(Card(Row("star", "yellow", Tr("Trợ lý mặc định", "Default Agent"),
            Tr("Mở khi bạn gõ “mở” mà không nói tên trợ lý.", "Opened when you type “open” without an agent name."),
            Combo(s.Agents.Select(a => a.Title), ids.IndexOf(s.Settings.DefaultAgent), i => { if (i < ids.Count) { Native.jb_set_default_agent(E, ids[i]); Apply(); } }))));

        page.Children.Add(Header(Tr("Danh sách trợ lý", "Agents")));
        var rows = new List<FrameworkElement>();
        foreach (var a in s.Agents)
        {
            FrameworkElement? ctl = null;
            if (!a.Builtin)
            {
                var agent = a;
                var bar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
                bar.Children.Add(Btn(Tr("Sửa", "Edit"), () => _ = Dialogs.EditAgent(_main, agent, _root.XamlRoot, Render)));
                var del = new Button { Content = Icons.Element("trash", 14) };
                ToolTipService.SetToolTip(del, Tr("Xoá", "Delete"));
                del.Click += (_, _) => { Native.jb_delete_agent(E, agent.Id); Apply(); Render(); };
                bar.Children.Add(del);
                ctl = bar;
            }
            rows.Add(Row(a.Builtin ? "wand" : "terminal", a.Builtin ? "purple" : "gray", a.Title, $"“{a.Voice}” → {a.Command}", ctl));
        }
        var addContent = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        addContent.Children.Add(Icons.Element("plus-circle", 16));
        addContent.Children.Add(new TextBlock { Text = Tr("Thêm trợ lý…", "Add Agent…") });
        var add = new HyperlinkButton { Content = addContent, Margin = new Thickness(6, 4, 6, 4) };
        add.Click += (_, _) => _ = Dialogs.EditAgent(_main, null, _root.XamlRoot, Render);
        rows.Add(add);
        page.Children.Add(Card([.. rows]));
    }

    // ---------- Offline ----------
    void Offline(StackPanel page)
    {
        page.Children.Add(Note(Tr("Trên Windows chưa dùng các thành phần này; sẽ có khi thêm nhận dạng giọng nói offline.", "Not used on Windows yet; they arrive with offline voice input.")));
        TextBlock Soon() => new() { Text = Tr("Sắp có", "Coming soon"), Opacity = 0.6 };
        page.Children.Add(Card(
            Row("mic", "blue", Tr("Nhận dạng tiếng Việt", "Vietnamese Recognition"), "PhoWhisper-medium · ~1 GB", Soon()),
            Row("speaker-3", "purple", Tr("Giọng đọc VieNeu (tuỳ chọn)", "VieNeu Voice (optional)"), "~1,5 GB", Soon())));
    }

    // ---------- Nâng cao ----------
    void Advanced(StackPanel page)
    {
        page.Children.Add(Header(Tr("Phím tắt", "Keyboard Shortcuts")));
        var keys = new List<FrameworkElement>();
        foreach (var (k, what) in new[]
        {
            ("Ctrl+,", Tr("Mở cài đặt", "Open settings")),
            ("Ctrl+Shift+C / V", Tr("Sao chép / dán trong terminal", "Copy / paste in the terminal")),
            ("Ctrl+T / W", Tr("Tab mới / đóng tab", "New tab / close tab")),
            ("Ctrl+Tab · Ctrl+1…9", Tr("Chuyển tab", "Switch tab")),
            ("Ctrl + / − / 0", Tr("Phóng to / thu nhỏ / cỡ chữ mặc định (cũng Ctrl+cuộn, chụm hai ngón)", "Bigger / smaller / actual text size (also Ctrl+scroll, pinch)")),
            ("Ctrl+Shift+E", Tr("Hiện / ẩn panel file", "Show / hide the file panel")),
            ("Ctrl+Shift+O", Tr("Chọn thư mục làm việc", "Choose working folder")),
            ("Ctrl+Shift+W", Tr("Đóng phiên", "Close session")),
            ("Ctrl+Alt+K / L", Tr("Mở Kiro / Claude", "Open Kiro / Claude")),
            ("Ctrl+Alt+A", Tr("Tự duyệt", "Auto approve")),
            ("Ctrl+Alt+M", Tr("Tắt tiếng giọng đọc", "Mute voice")),
            ("Ctrl+Alt+S", Tr("Vô lăng (tắt mic và loa)", "Steering wheel (mic and speaker off)")),
            ("Ctrl+Shift+H", Tr("Ẩn / hiện header và footer", "Hide / show header and footer")),
            ("F1", Tr("Trợ giúp", "Help")),
            ("F11", Tr("Toàn màn hình", "Full screen")),
            ("Esc", Tr("Đóng cửa sổ cài đặt", "Close the settings window")),
        })
            keys.Add(Row("keyboard", "gray", what, null, new TextBlock { Text = k, Opacity = 0.7, FontFamily = new FontFamily("Cascadia Mono, Consolas") }));
        page.Children.Add(Card([.. keys]));

        page.Children.Add(Header(Tr("Lệnh", "Commands")));
        page.Children.Add(Note(Tr("Gõ vào ô dưới terminal như khi nói với Jarvis.", "Type these in the box under the terminal, as you'd say them to Jarvis.")));
        page.Children.Add(Card([.. _main.Snap.Commands.Select(c => (FrameworkElement)Row(null, "gray", c.Say, c.What))]));
    }

    // ---------- Giới thiệu ----------
    void About(StackPanel page) => page.Children.Add(Card(AboutContent.Build(_main, true)));
}
