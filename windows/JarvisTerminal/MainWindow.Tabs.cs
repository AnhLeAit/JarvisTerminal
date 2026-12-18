using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;

namespace JarvisTerminal;

// Phần MainWindow cho thanh tab: mỗi tab có phiên terminal riêng, panel file / mic / loa / cài đặt dùng chung.
public sealed partial class MainWindow
{
    string _tabSig = "";

    // Thanh tab kiểu Chrome (cùng thiết kế với TabStrip / ChromeTabShape của macOS): tab đang mở cùng màu nền với khung terminal
    // và liền với nó, tab khác không có nền, ngăn nhau bằng vạch mảnh. Tab chia đều chiều ngang, kéo để đổi chỗ (chỉ theo chiều ngang).
    const double TabHeight = 36, TabTop = 4, TabRadius = 9, TabFlare = 8, TabMinW = 110, TabMaxW = 230, TabPlus = 28;
    const double TabSwapAt = 0.75, TabDragStart = 6, TabSlideMs = 180;
    /// <summary>Kéo tab xuống quá 28 px (hoặc còn quá 14 px khi đã vào chế độ thả) thì chuyển từ đổi chỗ tab sang thả vào khung terminal.</summary>
    const double TabDockAway = 28, TabDockBack = 14;
    static int _tabUid;

    /// <summary>Một tab trên thanh. Tab thứ i của giao diện luôn là tab thứ i của engine (đổi chỗ thì đổi cả hai cùng lúc).</summary>
    sealed class TabItem
    {
        /// <summary>Số định danh ổn định (chỉ số trên thanh tab đổi khi kéo / đóng tab).</summary>
        public readonly int Uid = ++_tabUid;
        public Grid Root = new();
        public Microsoft.UI.Xaml.Shapes.Path Shape = new();
        public Border Hover = new();
        public Rectangle Divider = new();
        public Ellipse Dot = new();
        public TextBlock Title = new();
        public TextBlock Hint = new();
        public Button Close = new();
        public bool CloseHover;
        public TranslateTransform Move = new();
        public string Text = "";
        /// <summary>Vị trí Canvas.Left hiện tại; độ lệch còn lại (đang trượt về ô của tab) nằm trong Move.X.</summary>
        public double Left;
        public bool Anim;
        public double From;
        public DateTime T0;
    }

    /// <summary>Đang nhấn chuột trên một tab. Toạ độ đo theo TabBar (Canvas không dời theo tab đang kéo), không đo theo chính tab.</summary>
    sealed class TabDrag
    {
        public TabItem Item = null!;
        public double PressX, PressY, Base, Off;
        public bool Started;
        /// <summary>Đang kéo xuống khung terminal để thả vào một ô (không đổi chỗ tab).</summary>
        public bool Docking;
    }

    readonly List<TabItem> _tabItems = new();
    readonly SolidColorBrush _panelBrush = new();
    Button? _tabAdd;
    TabItem? _tabHover;
    TabDrag? _tabDrag;
    double _tabW = TabMinW;
    int _tabActive;
    bool _tabRendering;

    /// <summary>
    /// Ctrl+T tab mới, Ctrl+W đóng tab, Ctrl+1..9 chọn tab, Ctrl+Tab / Ctrl+Shift+Tab tab sau / trước.
    /// Chạy ở pha tunneling của gốc cửa sổ nên đến trước TerminalCanvas.
    /// </summary>
    void Root_PreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        bool Down(VirtualKey k) => InputKeyboardSource.GetKeyStateForCurrentThread(k).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        if (AppShortcut(e, Down)) { e.Handled = true; Refresh(); return; }
        if (!Down(VirtualKey.Control) || Down(VirtualKey.Menu)) return;
        bool shift = Down(VirtualKey.Shift);
        int n = Snap.Tabs.Count, cur = Snap.ActiveTab;
        if (n == 0) return;
        switch (e.Key)
        {
            case VirtualKey.Tab:
                // Đang chia màn hình: chuyển giữa các ô.
                if (!CyclePane(shift ? -1 : 1)) Native.jb_select_tab(E, (cur + (shift ? n - 1 : 1)) % n);
                break;
            case VirtualKey.T when !shift:
                // Đang chia: tab mới vào nhóm của ô đang mở (ngay sau tab đó).
                if (_layout != null) _newBeside = ActiveItem;
                Native.jb_new_tab(E);
                break;
            case VirtualKey.W when !shift:
                e.Handled = true;
                _ = ConfirmCloseTab(cur);
                return;
            case var k when !shift && k >= VirtualKey.Number1 && k <= VirtualKey.Number9:
                Native.jb_select_tab(E, (int)(k - VirtualKey.Number1));
                break;
            default:
                return;
        }
        e.Handled = true;
        Refresh();
        _newBeside = null;
    }

    /// <summary>
    /// Phím tắt của app (tương ứng menu Xem / Phiên / Giọng nói của bản macOS). Tránh Ctrl+chữ trơn vì CLI dùng làm mã điều khiển:
    /// F11 toàn màn hình, F1 cửa sổ Trợ giúp, Ctrl+Shift+H ẩn / hiện header và footer, Ctrl+Shift+E panel file, Ctrl+Shift+O chọn thư mục, Ctrl+Shift+W đóng phiên,
    /// Ctrl+Alt+K / L mở Kiro / Claude, Ctrl+Alt+A tự duyệt, Ctrl+Alt+M tắt tiếng, Ctrl+Alt+S chế độ vô lăng.
    /// </summary>
    bool AppShortcut(KeyRoutedEventArgs e, Func<VirtualKey, bool> down)
    {
        bool ctrl = down(VirtualKey.Control), shift = down(VirtualKey.Shift), alt = down(VirtualKey.Menu);
        if (!ctrl && !shift && !alt)
        {
            if (e.Key == VirtualKey.F11) { ToggleFullScreen(); return true; }
            if (e.Key == VirtualKey.F1) { HelpWindow.Show(this); return true; }
            return false;
        }
        var s = Snap.Settings;
        if (ctrl && shift && !alt)
        {
            switch (e.Key)
            {
                case VirtualKey.E:
                    FilesButton.IsChecked = FilesButton.IsChecked != true;
                    FilesButton_Click(FilesButton, null!);
                    return true;
                case VirtualKey.H: ToggleChrome(); return true;
                case VirtualKey.O: Native.jb_request_pick_folder(E); return true;
                case VirtualKey.W: Native.jb_close_session(E); return true;
            }
        }
        else if (ctrl && alt && !shift)
        {
            switch (e.Key)
            {
                case VirtualKey.K: Native.jb_open_agent(E, "kiro"); return true;
                case VirtualKey.L: Native.jb_open_agent(E, "claude"); return true;
                case VirtualKey.A: Native.jb_set_auto_approve(E, s.AutoApprove ? 0 : 1); return true;
                case VirtualKey.M: Native.jb_set_muted(E, s.Muted ? 0 : 1); return true;
                case VirtualKey.S: Native.jb_set_manual_mode(E, s.ManualMode ? 0 : 1); return true;
            }
        }
        return false;
    }

    bool _closeAsking;

    /// Đóng một tab (nút × trên tab, Ctrl+W): tab đang chạy trợ lý thì hỏi trước, không thì đóng luôn.
    async System.Threading.Tasks.Task ConfirmCloseTab(int i)
    {
        if (_closeAsking || i < 0 || i >= Snap.Tabs.Count) return;
        var t = Snap.Tabs[i];
        var item = i < _tabItems.Count ? _tabItems[i] : null;
        if (!t.Running) { CloseTabNow(i); Refresh(); return; }
        var dlg = new ContentDialog
        {
            XamlRoot = Content.XamlRoot,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = Tr($"Đóng tab “{t.Title}”?", $"Close tab “{t.Title}”?"),
            Content = Tr("Phiên trợ lý đang chạy trong tab này sẽ bị dừng.", "The assistant session running in this tab will be stopped."),
            PrimaryButtonText = Tr("Đóng tab", "Close Tab"),
            CloseButtonText = Tr("Huỷ", "Cancel"),
            // Chỉ chữ đỏ, không nền nhấn mạnh: không đặt nút mặc định (nút mặc định được tô màu accent).
            DefaultButton = ContentDialogButton.None,
        };
        var red = new Style(typeof(Button)) { BasedOn = (Style)Application.Current.Resources["DefaultButtonStyle"] };
        red.Setters.Add(new Setter(Control.ForegroundProperty, new SolidColorBrush(Microsoft.UI.ColorHelper.FromArgb(255, 0xE8, 0x11, 0x23))));
        dlg.PrimaryButtonStyle = red;
        _closeAsking = true;
        try
        {
            // Tab có thể đã đổi chỗ khi hộp thoại đang mở: tìm lại theo tab.
            if (await dlg.ShowAsync() == ContentDialogResult.Primary && item != null) CloseTabNow(_tabItems.IndexOf(item));
        }
        finally { _closeAsking = false; }
        Refresh();
    }

    static Geometry ChromeGeometry(double w, double h)
    {
        double f = TabFlare, r = TabRadius;
        var fig = new PathFigure { StartPoint = new Point(0, h), IsClosed = true, IsFilled = true };
        void Q(double cx, double cy, double x, double y) => fig.Segments.Add(new QuadraticBezierSegment { Point1 = new Point(cx, cy), Point2 = new Point(x, y) });
        void L(double x, double y) => fig.Segments.Add(new LineSegment { Point = new Point(x, y) });
        Q(f, h, f, h - f);
        L(f, r);
        Q(f, 0, f + r, 0);
        L(w - f - r, 0);
        Q(w - f, 0, w - f, r);
        L(w - f, h - f);
        Q(w - f, h, w, h);
        var g = new PathGeometry();
        g.Figures.Add(fig);
        return g;
    }

    TabItem MakeTabItem()
    {
        var it = new TabItem();
        it.Root.Width = _tabW;
        it.Root.Height = TabHeight;
        it.Root.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
        it.Root.RenderTransform = it.Move;

        it.Shape.Data = ChromeGeometry(_tabW, TabHeight);
        it.Shape.Fill = _panelBrush; // cùng brush với khung terminal: đổi độ trong suốt thì tab đổi theo
        it.Shape.HorizontalAlignment = HorizontalAlignment.Left;
        it.Shape.VerticalAlignment = VerticalAlignment.Top;
        it.Shape.IsHitTestVisible = false;
        it.Hover.CornerRadius = new CornerRadius(8);
        it.Hover.Margin = new Thickness(TabFlare + 2, TabTop, TabFlare + 2, TabTop);
        it.Hover.IsHitTestVisible = false;
        it.Divider.Width = 1;
        it.Divider.Height = 16;
        it.Divider.HorizontalAlignment = HorizontalAlignment.Right;
        it.Divider.Margin = new Thickness(0, TabTop, TabFlare / 2, 0);
        it.Divider.IsHitTestVisible = false;

        it.Dot.Width = it.Dot.Height = 7;
        it.Dot.VerticalAlignment = VerticalAlignment.Center;
        it.Title.FontSize = 12;
        it.Title.VerticalAlignment = VerticalAlignment.Center;
        it.Title.HorizontalAlignment = HorizontalAlignment.Left;
        it.Hint.FontSize = 10;
        it.Hint.FontWeight = Microsoft.UI.Text.FontWeights.Medium;
        it.Hint.Opacity = 0.7;
        it.Hint.HorizontalAlignment = HorizontalAlignment.Right;
        it.Hint.VerticalAlignment = VerticalAlignment.Center;
        it.Close.Content = new IconView { Icon = "xmark", Size = 8 };
        it.Close.Template = FlatButtonTemplate.Value;
        it.Close.Width = it.Close.Height = 18;
        it.Close.Padding = new Thickness(0);
        it.Close.CornerRadius = new CornerRadius(10);
        it.Close.HorizontalAlignment = HorizontalAlignment.Right;
        it.Close.VerticalAlignment = VerticalAlignment.Center;
        it.Close.IsTabStop = false;
        it.Close.PointerEntered += (_, _) => { it.CloseHover = true; StyleTabs(); };
        it.Close.PointerExited += (_, _) => { it.CloseHover = false; StyleTabs(); };
        it.Close.AllowFocusOnInteraction = false;
        it.Close.Click += (_, _) => _ = ConfirmCloseTab(_tabItems.IndexOf(it));

        // Gợi ý Ctrl+1…9 và nút đóng cùng một ô 24 px; tab đang mở hoặc rê chuột thì hiện nút đóng.
        var slot = new Grid { Width = 24 };
        slot.Children.Add(it.Hint);
        slot.Children.Add(it.Close);
        var content = new Grid { ColumnSpacing = 7, Margin = new Thickness(TabFlare + 12, TabTop, TabFlare + 7, 0) };
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(it.Title, 1);
        Grid.SetColumn(slot, 2);
        content.Children.Add(it.Dot);
        content.Children.Add(it.Title);
        content.Children.Add(slot);

        it.Root.Children.Add(it.Shape);
        it.Root.Children.Add(it.Hover);
        it.Root.Children.Add(it.Divider);
        it.Root.Children.Add(content);

        it.Root.PointerEntered += (_, _) => { _tabHover = it; StyleTabs(); };
        it.Root.PointerExited += (_, _) => { if (_tabHover == it) { _tabHover = null; StyleTabs(); } };
        it.Root.RightTapped += TabRightTapped;
        it.Root.PointerPressed += TabPressed;
        it.Root.PointerMoved += TabMoved;
        it.Root.PointerReleased += TabReleased;
        it.Root.PointerCaptureLost += (_, _) => EndTabDrag();
        return it;
    }

    /// <summary>Gọi mỗi lần Update(): đồng bộ thanh tab theo snapshot. Chấm xanh = đang chạy, chấm cam = cần chú ý.</summary>
    void UpdateTabs(Snapshot s)
    {
        var fg = s.Dark ? Microsoft.UI.Colors.White : Microsoft.UI.Colors.Black;
        var bg = s.Dark ? Microsoft.UI.Colors.Black : Microsoft.UI.Colors.White;
        _panelBrush.Color = Windows.UI.Color.FromArgb((byte)(s.Settings.TermAlpha * 255), bg.R, bg.G, bg.B);

        string sig = $"{s.Settings.Lang}|{s.Dark}|{s.ActiveTab}|" + string.Join(";", s.Tabs.Select(t => $"{t.Title}/{t.Running}/{t.Attention}"));
        if (sig == _tabSig) return;
        _tabSig = sig;
        _tabFg = fg;
        _tabDark = s.Dark;

        if (_tabAdd == null)
        {
            // Nút + kiểu kính (như macOS): nền mờ theo màu khung terminal, viền sáng mảnh; rê chuột thì đậm hơn.
            _tabAdd = new Button
            {
                Content = new IconView { Icon = "plus", Size = 13 },
                Template = FlatButtonTemplate.Value,
                Width = TabPlus - 2, Height = TabPlus - 2, Padding = new Thickness(0), CornerRadius = new CornerRadius((TabPlus - 2) / 2),
                BorderThickness = new Thickness(1),
                IsTabStop = false, AllowFocusOnInteraction = false,
            };
            _tabAdd.Click += (_, _) => { Native.jb_new_tab(E); Refresh(); };
            _tabAdd.PointerEntered += (_, _) => { _plusHover = true; StyleTabs(); };
            _tabAdd.PointerExited += (_, _) => { _plusHover = false; StyleTabs(); };
            TabBar.Children.Add(_tabAdd);
            TabBar.SizeChanged += (_, _) => LayoutTabs(false);
        }
        ToolTipService.SetToolTip(_tabAdd, Tr("Tab mới (Ctrl+T)", "New tab (Ctrl+T)"));

        bool countChanged = _tabItems.Count != s.Tabs.Count;
        if (countChanged)
        {
            _tabDrag = null;
            while (_tabItems.Count < s.Tabs.Count)
            {
                var it = MakeTabItem();
                _tabItems.Add(it);
                TabBar.Children.Add(it.Root);
            }
            while (_tabItems.Count > s.Tabs.Count)
            {
                TabBar.Children.Remove(_tabItems[^1].Root);
                if (_tabHover == _tabItems[^1]) _tabHover = null;
                _tabItems.RemoveAt(_tabItems.Count - 1);
            }
        }
        _tabActive = s.ActiveTab;
        for (int i = 0; i < _tabItems.Count; i++)
        {
            var it = _tabItems[i];
            var t = s.Tabs[i];
            it.Text = t.Title;
            ToolTipService.SetToolTip(it.Root, $"{t.DirLabel}\nCtrl+{i + 1}");
            ToolTipService.SetToolTip(it.Close, Tr("Đóng tab (Ctrl+W)", "Close tab (Ctrl+W)"));
            it.Hint.Text = i < 9 ? $"Ctrl+{i + 1}" : "";
            // Chấm: cam = cần chú ý, xanh = đang chạy, không thì xám nhạt.
            it.Dot.Fill = new SolidColorBrush(t.Attention ? Visuals.Hex(0xff9f0a) : t.Running ? Visuals.Hex(0x30d158) : Windows.UI.Color.FromArgb(0x40, fg.R, fg.G, fg.B));
        }
        StyleTabs();
        LayoutTabs(!countChanged);
    }

    Windows.UI.Color _tabFg = Microsoft.UI.Colors.White;
    bool _tabDark, _plusHover;

    /// <summary>Nút không có hiệu ứng rê chuột / nhấn của WinUI: màu nền, chữ do code đặt (StyleTabs).</summary>
    static readonly Lazy<ControlTemplate> FlatButtonTemplate = new(() => (ControlTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
        "<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='Button'>" +
        "<ContentPresenter Background='{TemplateBinding Background}' BorderBrush='{TemplateBinding BorderBrush}' " +
        "BorderThickness='{TemplateBinding BorderThickness}' CornerRadius='{TemplateBinding CornerRadius}' Padding='{TemplateBinding Padding}' " +
        "Foreground='{TemplateBinding Foreground}' Content='{TemplateBinding Content}' " +
        "HorizontalContentAlignment='Center' VerticalContentAlignment='Center' /></ControlTemplate>"));

    static SolidColorBrush Argb(byte a, Windows.UI.Color c) => new(Windows.UI.Color.FromArgb(a, c.R, c.G, c.B));

    /// <summary>Tab đã nằm trong một ô của màn hình chia: hiện ở góc trên trái của ô, không lặp lại trên thanh tab.</summary>
    bool IsPaneTab(TabItem it) => _layout != null && LeavesOf(_layout).Contains(it);

    /// <summary>Tab hiện kế bên vị trí `idx` theo chiều `dir` (+1 / -1), bỏ qua tab ẩn; -1 nếu không còn.</summary>
    int VisibleNeighbor(int idx, int dir)
    {
        for (int j = idx + dir; j >= 0 && j < _tabItems.Count; j += dir)
            if (!IsPaneTab(_tabItems[j])) return j;
        return -1;
    }

    string _paneTabSig = "";

    /// <summary>Gọi sau khi bố cục ô đổi: ẩn / hiện các tab trên thanh cho khớp.</summary>
    void SyncTabVisibility()
    {
        // Từ 2 ô trở lên: mỗi ô có thanh tab và nút + riêng, bỏ thanh tab trên cùng (như macOS).
        var barVis = _layout != null ? Visibility.Collapsed : Visibility.Visible;
        if (TabBar.Visibility != barVis) TabBar.Visibility = barVis;
        string sig = _layout == null ? "" : string.Join(",", LeavesOf(_layout).Select(x => x.Uid));
        if (sig == _paneTabSig) return;
        _paneTabSig = sig;
        StyleTabs();
        LayoutTabs(true);
    }

    /// <summary>Trạng thái hiển thị từng tab: đang mở / rê chuột / vạch ngăn / chữ.</summary>
    void StyleTabs()
    {
        int n = _tabItems.Count;
        var fg = _tabFg;
        if (_tabAdd != null)
        {
            var glass = _tabDark ? Microsoft.UI.Colors.Black : Microsoft.UI.Colors.White;
            _tabAdd.Background = Argb(_plusHover ? (byte)0xC0 : (byte)0x73, glass);
            _tabAdd.BorderBrush = Argb(_tabDark ? (byte)0x33 : (byte)0x80, Microsoft.UI.Colors.White);
            _tabAdd.Foreground = Argb(_plusHover ? (byte)0xFF : (byte)0xD9, fg);
        }
        for (int k = 0; k < n; k++)
        {
            var it = _tabItems[k];
            if (IsPaneTab(it)) continue;
            bool active = k == _tabActive, hovered = _tabHover == it;
            it.Shape.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            it.Hover.Visibility = hovered && !active ? Visibility.Visible : Visibility.Collapsed;
            it.Hover.Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0x1A, fg.R, fg.G, fg.B));
            // Vạch ngăn ẩn khi tab này hoặc tab kế bên đang mở / đang rê chuột.
            int next = VisibleNeighbor(k, 1);
            bool divider = !active && !hovered && next >= 0 && next != _tabActive && _tabHover != _tabItems[next];
            it.Divider.Visibility = divider ? Visibility.Visible : Visibility.Collapsed;
            it.Divider.Fill = new SolidColorBrush(Windows.UI.Color.FromArgb(0x4D, fg.R, fg.G, fg.B));
            // WinUI không có bóng chữ nên tab không mở không có quầng sáng như macOS: thay bằng độ tương phản cao hơn
            // (chữ tab không mở dùng đủ độ đậm 100% thay vì 90%, gợi ý phím 70% thay vì 55%).
            it.Title.FontWeight = active ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Medium;
            it.Hint.Visibility = active || hovered ? Visibility.Collapsed : Visibility.Visible;
            it.Close.Visibility = active || hovered ? Visibility.Visible : Visibility.Collapsed;
            // Nút đóng: tab đang mở màu đỏ, tab không mở màu xanh (viền sáng như kính vì nằm trên nền cực quang);
            // rê chuột vào nút thì nền đậm, dấu × trắng.
            // Đỏ / xanh theo theme sáng / tối, như màu hệ thống của macOS.
            var tint = active ? Visuals.Hex(_tabDark ? 0xff453au : 0xff3b30u) : Visuals.Hex(_tabDark ? 0x0a84ffu : 0x007affu);
            it.Close.Background = Argb(it.CloseHover ? (byte)0xE6 : (byte)0x24, tint);
            it.Close.Foreground = it.CloseHover ? new SolidColorBrush(Microsoft.UI.Colors.White) : Argb(0xFF, tint);
            it.Close.BorderThickness = new Thickness(active ? 0 : 1);
            it.Close.BorderBrush = Argb(_tabDark ? (byte)0x40 : (byte)0x80, Microsoft.UI.Colors.White);
            Canvas.SetZIndex(it.Root, _tabDrag is { Started: true } d && d.Item == it ? 2 : active ? 1 : 0);
            FitTitle(it);
        }
    }

    /// <summary>WinUI chỉ cắt chữ ở cuối, nên tự rút gọn ở giữa (“Kiro - Jarv…inal”) cho vừa chỗ của tên.</summary>
    void FitTitle(TabItem it)
    {
        double avail = Math.Max(8, _tabW - (TabFlare + 12) - (TabFlare + 7) - 7 - 14 - 24);
        var tb = it.Title;
        bool Fits(string text)
        {
            tb.Text = text;
            tb.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            return tb.DesiredSize.Width <= avail;
        }
        string Mid(string text, int keep) => keep >= text.Length ? text : keep <= 0 ? "…" : text[..((keep + 1) / 2)] + "…" + text[^(keep / 2)..];
        string full = it.Text;
        if (Fits(full)) return;
        int lo = 0, hi = full.Length;
        while (lo < hi)
        {
            int mid = (lo + hi + 1) / 2;
            if (Fits(Mid(full, mid))) lo = mid; else hi = mid - 1;
        }
        tb.Text = Mid(full, lo);
    }

    /// <summary>
    /// Xếp tab: chia đều chiều ngang (110…230 px), hai tab liền nhau chồng lên nhau đúng phần chân loe, nút + ngay sau tab cuối.
    /// Tab đổi ô thì trượt 180 ms từ chỗ cũ (Move.X giữ phần độ lệch còn lại); `animate` = false thì đặt thẳng vào ô.
    /// </summary>
    void LayoutTabs(bool animate)
    {
        int n = _tabItems.Count;
        double page = TabBar.ActualWidth;
        if (n == 0 || page <= 0 || _tabAdd == null) return;
        int nv = _tabItems.Count(x => !IsPaneTab(x));
        int nw = Math.Max(nv, 1);
        double w = Math.Clamp(Math.Floor((page - TabPlus - 4 + (nw - 1) * TabFlare) / nw), TabMinW, TabMaxW);
        bool resized = Math.Abs(w - _tabW) > 0.5;
        _tabW = w;
        double pitch = w - TabFlare;
        var drag = _tabDrag is { Started: true } d0 ? d0 : null;
        int slot = 0;
        for (int k = 0; k < n; k++)
        {
            var it = _tabItems[k];
            bool hide = IsPaneTab(it);
            it.Root.Visibility = hide ? Visibility.Collapsed : Visibility.Visible;
            if (resized)
            {
                it.Root.Width = w;
                it.Shape.Data = ChromeGeometry(w, TabHeight);
                FitTitle(it);
            }
            if (hide) continue;
            double left = slot++ * pitch;
            bool moved = Math.Abs(left - it.Left) > 0.01;
            double tx = it.Move.X;
            if (drag?.Item == it)
            {
                // Tab đang kéo đi theo chuột, không hiệu ứng.
                tx = drag.Off;
                it.Anim = false;
            }
            else
            {
                if (moved) tx += it.Left - left; // giữ nguyên vị trí đang thấy, rồi trượt về 0
                if (!animate || resized) { tx = 0; it.Anim = false; }
                else if (Math.Abs(tx) <= 0.5) { tx = 0; it.Anim = false; }
                else if (moved || !it.Anim)
                {
                    it.From = tx;
                    it.T0 = DateTime.UtcNow;
                    it.Anim = true;
                    if (!_tabRendering) { _tabRendering = true; CompositionTarget.Rendering += TabsRendering; }
                }
            }
            it.Left = left;
            it.Move.X = tx;
            Canvas.SetLeft(it.Root, left);
        }
        Canvas.SetLeft(_tabAdd, nv > 0 ? nv * pitch + TabFlare + 4 : 4);
        Canvas.SetTop(_tabAdd, TabTop);
    }

    /// <summary>Mỗi khung hình: đẩy các tab đang trượt về ô của chúng (ease in-out).</summary>
    void TabsRendering(object? sender, object e)
    {
        var now = DateTime.UtcNow;
        bool busy = false;
        foreach (var it in _tabItems.Where(x => x.Anim))
        {
            double t = Math.Min(1, (now - it.T0).TotalMilliseconds / TabSlideMs);
            it.Move.X = it.From * (1 - t * t * (3 - 2 * t));
            if (t >= 1) { it.Anim = false; it.Move.X = 0; } else busy = true;
        }
        if (!busy) { CompositionTarget.Rendering -= TabsRendering; _tabRendering = false; }
    }

    void TabPressed(object sender, PointerRoutedEventArgs e)
    {
        var it = _tabItems.Find(x => x.Root == sender);
        var p = e.GetCurrentPoint(TabBar);
        if (it == null || !p.Properties.IsLeftButtonPressed) return;
        _tabDrag = new TabDrag { Item = it, PressX = p.Position.X, PressY = p.Position.Y };
        it.Root.CapturePointer(e.Pointer);
    }

    /// <summary>
    /// Kéo tab theo chiều ngang: kéo qua 75% tab bên cạnh thì tab đó mới trượt sang chỗ cũ; không kéo ra ngoài hai đầu.
    /// Ngưỡng > 50% tạo khoảng đệm: vừa đổi chỗ xong thì phải kéo ngược lại khá xa mới đổi lại, nên không nhấp nháy qua lại.
    /// </summary>
    void TabMoved(object sender, PointerRoutedEventArgs e)
    {
        if (_tabDrag is not { } d) return;
        var p = e.GetCurrentPoint(TabBar).Position;
        double dx = p.X - d.PressX, dy = p.Y - d.PressY;
        int n = _tabItems.Count, idx = _tabItems.IndexOf(d.Item);
        if (idx < 0) return;
        bool changed = false;
        if (!d.Started)
        {
            if (Math.Sqrt(dx * dx + dy * dy) < TabDragStart) return;
            d.Started = true;
            d.Base = 0;
        }
        // Kéo xuống khỏi thanh tab: chuyển sang thả vào khung terminal để chia màn hình (kéo lại gần thì quay về đổi chỗ tab).
        double away = Math.Abs(dy);
        if (away > TabDockAway || (d.Docking && away > TabDockBack))
        {
            if (!d.Docking)
            {
                d.Docking = true;
                d.Off = 0;
                LayoutTabs(true);
            }
            ShowDock(d.Item, e.GetCurrentPoint(Root).Position);
            return;
        }
        if (d.Docking) { d.Docking = false; HideDock(); }
        double pitch = _tabW - TabFlare, off = dx - d.Base;
        // Chỉ đổi chỗ với tab đang hiện kế bên; đi qua các tab ẩn (đã nằm trong ô chia) bằng các bước đổi chỗ liền kề.
        while (off > pitch * TabSwapAt)
        {
            int to = VisibleNeighbor(idx, 1);
            if (to < 0) break;
            while (idx < to) { SwapTabs(idx, idx + 1); idx++; }
            d.Base += pitch; off -= pitch; changed = true;
            SelectWhenReordering(idx);
        }
        while (off < -pitch * TabSwapAt)
        {
            int to2 = VisibleNeighbor(idx, -1);
            if (to2 < 0) break;
            while (idx > to2) { SwapTabs(idx, idx - 1); idx--; }
            d.Base -= pitch; off += pitch; changed = true;
            SelectWhenReordering(idx);
        }
        if (VisibleNeighbor(idx, -1) < 0) off = Math.Max(off, 0);
        if (VisibleNeighbor(idx, 1) < 0) off = Math.Min(off, 0);
        d.Off = off;
        if (changed) StyleTabs();
        LayoutTabs(true);
        if (changed) Refresh();
    }

    /// <summary>Đổi chỗ hai tab liền nhau ở cả giao diện lẫn engine (tab đang mở vẫn là tab đó).</summary>
    void SwapTabs(int from, int to)
    {
        (_tabItems[from], _tabItems[to]) = (_tabItems[to], _tabItems[from]);
        Native.jb_move_tab(E, from, to);
        if (_tabActive == from) _tabActive = to;
        else if (_tabActive == to) _tabActive = from;
    }

    /// <summary>Không chia màn hình: kéo đổi chỗ tab nào thì chọn tab đó. Đang chia thì chỉ chọn khi thả (chọn tab chưa hiện sẽ thay tab của ô đang mở).</summary>
    void SelectWhenReordering(int index)
    {
        if (_layout != null) return;
        Native.jb_select_tab(E, index);
        _tabActive = index;
    }

    void TabReleased(object sender, PointerRoutedEventArgs e)
    {
        // Bấm (chưa kéo) hoặc kéo xong: tab đó thành tab đang mở, trừ khi đã thả vào một ô (DockTab đã chọn).
        var d = _tabDrag;
        bool docked = false;
        if (d is { Started: true, Docking: true }) docked = FinishDock(d.Item, e.GetCurrentPoint(Root).Position);
        if (d != null && !docked)
        {
            int i = _tabItems.IndexOf(d.Item);
            if (i >= 0) Native.jb_select_tab(E, i);
        }
        ((UIElement)sender).ReleasePointerCapture(e.Pointer);
        EndTabDrag();
        Refresh();
    }

    /// <summary>Kết thúc kéo: tab đang kéo trượt về ô của nó.</summary>
    void EndTabDrag()
    {
        if (_tabDrag == null) return;
        _tabDrag = null;
        HideDock();
        StyleTabs();
        LayoutTabs(true);
    }
}
