using System.Globalization;
using System.Text;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.System;

namespace JarvisTerminal;

/// <summary>
/// Cửa sổ Trợ giúp (F1 hoặc Cài đặt ⚙ › Trợ giúp), cùng cấu trúc với HelpView.swift của bản macOS: thanh bên gom chủ đề theo nhóm
/// có ô tìm kiếm, bên phải là trang chi tiết của chủ đề. Nội dung ở HelpContent.cs; ngôn ngữ và giao diện theo cài đặt của app.
/// </summary>
public sealed class HelpWindow : Window
{
    static HelpWindow? _open;

    readonly MainWindow _main;
    readonly Grid _root = new();
    readonly NavigationView _nav;
    readonly AutoSuggestBox _search;
    readonly TextBlock _titleText = new() { VerticalAlignment = VerticalAlignment.Center, Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"] };
    string _topic;
    string _lang = "", _theme = "";
    bool _building, _refreshQueued;

    string Tr(string vi, string en) => _main.Tr(vi, en);
    bool Vi => _main.Snap.Settings.Lang != "en";
    static Brush Res(string key) => (Brush)Application.Current.Resources[key];

    /// <summary>Mở (hoặc đưa lên) cửa sổ Trợ giúp, ở chủ đề `topic` nếu có.</summary>
    internal static void Show(MainWindow main, string? topic = null)
    {
        if (_open != null)
        {
            _open.Select(topic);
            _open.Activate();
            return;
        }
        _open = new HelpWindow(main, topic ?? "start");
        _open.Activate();
    }

    internal static void CloseIfOpen() => _open?.Close();

    /// <summary>Gọi khi cài đặt đổi ở nơi khác (vd nút VI / EN): dựng lại nếu ngôn ngữ hoặc giao diện đổi.</summary>
    internal static void RefreshIfOpen()
    {
        var w = _open;
        if (w == null || w._refreshQueued) return;
        var s = w._main.Snap.Settings;
        if (w._theme == s.Theme && w._lang == s.Lang) return;
        w._refreshQueued = true;
        w.DispatcherQueue.TryEnqueue(() =>
        {
            w._refreshQueued = false;
            if (_open != w) return;
            w.ApplyTheme();
            w.BuildSidebar();
            w.Render();
        });
    }

    HelpWindow(MainWindow main, string topic)
    {
        _main = main;
        _topic = HelpContent.Find(topic) != null ? topic : "start";
        SystemBackdrop = new MicaBackdrop();
        ExtendsContentIntoTitleBar = true;
        AppWindow.SetIcon(System.IO.Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico"));
        AppWindow.Resize(new SizeInt32(Scale(920), Scale(660)));
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.PreferredMinimumWidth = Scale(760);
            p.PreferredMinimumHeight = Scale(520);
        }
        CenterOverMain();

        // Thanh tiêu đề tự vẽ: icon app + chữ "Trợ giúp", kéo được.
        var titleBar = new Grid { Height = 40, Padding = new Thickness(14, 0, 0, 0), ColumnSpacing = 10 };
        titleBar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        titleBar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        titleBar.Children.Add(new Image
        {
            Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri(System.IO.Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.png"))),
            Width = 16,
            Height = 16,
            VerticalAlignment = VerticalAlignment.Center,
        });
        Grid.SetColumn(_titleText, 1);
        titleBar.Children.Add(_titleText);

        _search = new AutoSuggestBox { QueryIcon = new SymbolIcon(Symbol.Find) };
        _search.TextChanged += (_, _) => { if (!_building) { BuildSidebar(); Render(); } };
        _nav = new NavigationView
        {
            PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
            IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
            IsSettingsVisible = false,
            IsPaneToggleButtonVisible = false,
            OpenPaneLength = 250,
            AlwaysShowHeader = false,
            AutoSuggestBox = _search,
        };
        _nav.SelectionChanged += (_, a) =>
        {
            if (_building || a.SelectedItemContainer?.Tag is not string id || id == _topic) return;
            _topic = id;
            Render();
        };

        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        _root.Children.Add(titleBar);
        Grid.SetRow(_nav, 1);
        _root.Children.Add(_nav);
        Content = _root;
        SetTitleBar(titleBar);

        // Esc / Ctrl+W đóng cửa sổ.
        foreach (var (mod, key) in new[] { (VirtualKeyModifiers.None, VirtualKey.Escape), (VirtualKeyModifiers.Control, VirtualKey.W) })
        {
            var acc = new KeyboardAccelerator { Modifiers = mod, Key = key };
            acc.Invoked += (_, e) => { e.Handled = true; Close(); };
            _root.KeyboardAccelerators.Add(acc);
        }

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

    void Select(string? topic)
    {
        if (topic != null && HelpContent.Find(topic) != null) _topic = topic;
        if (!string.IsNullOrEmpty(_search.Text)) { _building = true; _search.Text = ""; _building = false; }
        BuildSidebar();
        Render();
    }

    // ---------- Tìm kiếm ----------
    /// <summary>Bỏ dấu và hoa thường để “dung” khớp “dừng”.</summary>
    static string Fold(string s)
    {
        var sb = new StringBuilder();
        foreach (char ch in s.Normalize(NormalizationForm.FormD))
            if (CharUnicodeInfo.GetUnicodeCategory(ch) != UnicodeCategory.NonSpacingMark) sb.Append(ch);
        return sb.ToString().Replace('đ', 'd').Replace('Đ', 'D').ToLowerInvariant();
    }

    List<HelpContent.Topic> Matching()
    {
        string q = (_search.Text ?? "").Trim();
        if (q.Length == 0) return HelpContent.All.ToList();
        string fq = Fold(q);
        return HelpContent.All.Where(t => t.SearchText.Contains(q, StringComparison.CurrentCultureIgnoreCase) || Fold(t.SearchText).Contains(fq)).ToList();
    }

    // ---------- Thanh bên ----------
    void BuildSidebar()
    {
        _building = true;
        _lang = _main.Snap.Settings.Lang;
        Title = Tr("Trợ giúp JarvisTerminal", "JarvisTerminal Help");
        _titleText.Text = Title;
        _search.PlaceholderText = Tr("Tìm trong Trợ giúp", "Search Help");
        var shown = Matching();

        _nav.MenuItems.Clear();
        NavigationViewItem? selected = null, first = null;
        foreach (var g in HelpContent.GroupList)
        {
            var items = shown.Where(t => t.Group.Vi == g.Vi).ToList();
            if (items.Count == 0) continue;
            _nav.MenuItems.Add(new NavigationViewItemHeader { Content = g.Text(Vi) });
            foreach (var t in items)
            {
                var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
                row.Children.Add(Icons.Element(t.Icon, 16));
                row.Children.Add(new TextBlock { Text = t.Title.Text(Vi), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis });
                var item = new NavigationViewItem { Content = row, Tag = t.Id };
                _nav.MenuItems.Add(item);
                first ??= item;
                if (t.Id == _topic) selected = item;
            }
        }
        var pick = selected ?? first;
        if (pick != null)
        {
            _nav.SelectedItem = pick;
            if (pick.Tag is string id) _topic = id;
        }
        _building = false;
    }

    // ---------- Trang chi tiết ----------
    void Render()
    {
        var topic = Matching().FirstOrDefault(t => t.Id == _topic) ?? Matching().FirstOrDefault();
        if (topic == null)
        {
            _nav.Content = new StackPanel
            {
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Spacing = 6,
                Children =
                {
                    new TextBlock { Text = Tr("Không có kết quả", "No Results"), Style = (Style)Application.Current.Resources["SubtitleTextBlockStyle"], HorizontalAlignment = HorizontalAlignment.Center },
                    new TextBlock { Text = Tr("Thử từ khoá khác.", "Try another keyword."), Opacity = 0.7, HorizontalAlignment = HorizontalAlignment.Center },
                },
            };
            return;
        }
        var page = new StackPanel { Spacing = 22, MaxWidth = 720, HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(0, 0, 0, 24) };

        // Đầu trang: ô icon màu nhấn + tên + tóm tắt.
        var head = new Grid { ColumnSpacing = 14 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var tile = new Border
        {
            Width = 52,
            Height = 52,
            CornerRadius = new CornerRadius(13),
            Background = Res("AccentFillColorDefaultBrush"),
            VerticalAlignment = VerticalAlignment.Top,
            Child = Icons.Element(topic.Icon, 26),
        };
        ((PathIcon)tile.Child).Foreground = new SolidColorBrush(Colors.White);
        head.Children.Add(tile);
        var titles = new StackPanel { Spacing = 3, VerticalAlignment = VerticalAlignment.Center };
        titles.Children.Add(new TextBlock { Text = topic.Title.Text(Vi), FontSize = 26, FontWeight = FontWeights.Bold, TextWrapping = TextWrapping.Wrap });
        titles.Children.Add(new TextBlock { Text = topic.Summary.Text(Vi), Opacity = 0.7, TextWrapping = TextWrapping.Wrap });
        Grid.SetColumn(titles, 1);
        head.Children.Add(titles);
        page.Children.Add(head);

        foreach (var sec in topic.Sections)
        {
            var box = new StackPanel { Spacing = 10 };
            box.Children.Add(new TextBlock { Text = sec.Title.Text(Vi), FontSize = 18, FontWeight = FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap });
            foreach (var b in sec.Blocks) box.Children.Add(BlockView(b));
            page.Children.Add(box);
        }
        _nav.Content = new ScrollViewer { Content = page, Padding = new Thickness(28, 12, 28, 0), VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
    }

    /// <summary>Chữ có **đậm**, *nghiêng*, `mã` (cú pháp Markdown nội dòng như bản macOS).</summary>
    static TextBlock Rich(string s, bool selectable = true)
    {
        var tb = new TextBlock { TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = selectable };
        var plain = new StringBuilder();
        void Flush()
        {
            if (plain.Length == 0) return;
            tb.Inlines.Add(new Run { Text = plain.ToString() });
            plain.Clear();
        }
        int i = 0;
        while (i < s.Length)
        {
            if (string.CompareOrdinal(s, i, "**", 0, 2) == 0)
            {
                int end = s.IndexOf("**", i + 2, StringComparison.Ordinal);
                if (end > i + 2)
                {
                    Flush();
                    tb.Inlines.Add(new Run { Text = s.Substring(i + 2, end - i - 2), FontWeight = FontWeights.SemiBold });
                    i = end + 2;
                    continue;
                }
            }
            else if (s[i] == '`')
            {
                int end = s.IndexOf('`', i + 1);
                if (end > i + 1)
                {
                    Flush();
                    tb.Inlines.Add(new Run { Text = s.Substring(i + 1, end - i - 1), FontFamily = new FontFamily("Cascadia Mono, Consolas") });
                    i = end + 1;
                    continue;
                }
            }
            else if (s[i] == '*')
            {
                int end = s.IndexOf('*', i + 1);
                if (end > i + 1)
                {
                    Flush();
                    tb.Inlines.Add(new Run { Text = s.Substring(i + 1, end - i - 1), FontStyle = Windows.UI.Text.FontStyle.Italic });
                    i = end + 1;
                    continue;
                }
            }
            plain.Append(s[i]);
            i++;
        }
        Flush();
        return tb;
    }

    UIElement BlockView(HelpContent.Block b)
    {
        switch (b)
        {
            case HelpContent.TextBlockItem t:
                return Rich(t.T.Text(Vi));

            case HelpContent.Bullets l:
            {
                var col = new StackPanel { Spacing = 7 };
                foreach (var item in l.Items)
                {
                    var row = new Grid { ColumnSpacing = 8 };
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    row.Children.Add(new TextBlock { Text = "•", Foreground = Res("AccentFillColorDefaultBrush"), VerticalAlignment = VerticalAlignment.Top });
                    var text = Rich(item.Text(Vi));
                    Grid.SetColumn(text, 1);
                    row.Children.Add(text);
                    col.Children.Add(row);
                }
                return col;
            }

            case HelpContent.Steps l:
            {
                var col = new StackPanel { Spacing = 8 };
                int n = 0;
                foreach (var item in l.Items)
                {
                    n++;
                    var row = new Grid { ColumnSpacing = 10 };
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    var badge = new Border
                    {
                        Width = 20,
                        Height = 20,
                        CornerRadius = new CornerRadius(10),
                        Background = Res("AccentFillColorDefaultBrush"),
                        VerticalAlignment = VerticalAlignment.Top,
                        Child = new TextBlock
                        {
                            Text = n.ToString(CultureInfo.InvariantCulture),
                            FontSize = 11,
                            FontWeight = FontWeights.Bold,
                            Foreground = new SolidColorBrush(Colors.White),
                            HorizontalAlignment = HorizontalAlignment.Center,
                            VerticalAlignment = VerticalAlignment.Center,
                        },
                    };
                    row.Children.Add(badge);
                    var text = Rich(item.Text(Vi));
                    Grid.SetColumn(text, 1);
                    row.Children.Add(text);
                    col.Children.Add(row);
                }
                return col;
            }

            case HelpContent.Terms l:
            {
                var rows = new List<(UIElement, UIElement)>();
                foreach (var (name, what) in l.Items)
                {
                    var left = Rich("**" + name.Text(Vi) + "**");
                    var right = Rich(what.Text(Vi));
                    right.Opacity = 0.75;
                    rows.Add((left, right));
                }
                return Card(rows, 200);
            }

            case HelpContent.Keys l:
            {
                var rows = new List<(UIElement, UIElement)>();
                foreach (var (key, what) in l.Items)
                {
                    var chip = new Border
                    {
                        CornerRadius = new CornerRadius(5),
                        Padding = new Thickness(7, 2, 7, 2),
                        HorizontalAlignment = HorizontalAlignment.Left,
                        VerticalAlignment = VerticalAlignment.Top,
                        Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0x22, 0x80, 0x80, 0x80)),
                        Child = new TextBlock { Text = key, FontFamily = new FontFamily("Cascadia Mono, Consolas"), FontSize = 12.5, FontWeight = FontWeights.Medium, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true },
                    };
                    var right = Rich(what.Text(Vi));
                    right.Opacity = 0.75;
                    rows.Add((chip, right));
                }
                return Card(rows, 200);
            }
        }
        return new Border();
    }

    /// <summary>Thẻ nền nhẹ, mỗi dòng hai cột (tên / phím và giải thích), ngăn nhau bằng vạch mảnh.</summary>
    static Border Card(List<(UIElement Left, UIElement Right)> rows, double leftWidth)
    {
        var col = new StackPanel { Spacing = 6 };
        for (int k = 0; k < rows.Count; k++)
        {
            if (k > 0)
                col.Children.Add(new Microsoft.UI.Xaml.Shapes.Rectangle { Height = 1, Fill = Res("DividerStrokeColorDefaultBrush"), Opacity = 0.6 });
            var row = new Grid { ColumnSpacing = 14, Padding = new Thickness(0, 2, 0, 2) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(leftWidth) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            Grid.SetColumn((FrameworkElement)rows[k].Right, 1);
            row.Children.Add(rows[k].Left);
            row.Children.Add(rows[k].Right);
            col.Children.Add(row);
        }
        return new Border
        {
            CornerRadius = new CornerRadius(12),
            Padding = new Thickness(14, 10, 14, 10),
            Background = Res("CardBackgroundFillColorDefaultBrush"),
            BorderBrush = Res("CardStrokeColorDefaultBrush"),
            BorderThickness = new Thickness(1),
            Child = col,
        };
    }
}
