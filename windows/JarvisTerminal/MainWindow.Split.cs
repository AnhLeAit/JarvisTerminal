using Microsoft.UI;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.UI.ViewManagement;

namespace JarvisTerminal;

// Phần MainWindow cho chia màn hình kiểu VS Code (cùng thiết kế với SplitLayout.swift + phần "Chia màn hình" của Brain.swift):
// kéo một tab xuống khung terminal, thả vào cạnh của một ô để chia hoặc vào giữa để đổi tab của ô. Mỗi ô là một tab (một phiên PTY);
// ô đang gõ là tab đang chọn của engine. Lá của cây bố cục là TabItem của thanh tab (tab đổi chỗ thì lá đi theo), không phải chỉ số.
// Engine biết các tab đang hiện qua jb_set_visible_tabs và gửi màn hình của chúng trong Snapshot.Panes.
public sealed partial class MainWindow
{
    enum DockEdge { Left, Right, Top, Bottom, Center }

    abstract class PaneNode { }

    sealed class PaneLeaf : PaneNode
    {
        public TabItem Tab;
        public PaneLeaf(TabItem tab) { Tab = tab; }
    }

    /// <summary>Nút chia: Horizontal = hai ô cạnh nhau, ngược lại chồng lên nhau. Ratio là tỉ lệ của nhánh A.</summary>
    sealed class PaneSplit : PaneNode
    {
        public bool Horizontal;
        public double Ratio = 0.5;
        public PaneNode A, B;
        public PaneSplit(bool horizontal, PaneNode a, PaneNode b) { Horizontal = horizontal; A = a; B = b; }
    }

    /// <summary>Thanh ngăn: Grid có con trỏ đổi thành mũi tên hai chiều (ProtectedCursor chỉ đặt được từ lớp con).</summary>
    sealed class SplitDivider : Grid
    {
        public void SetCursor(InputSystemCursorShape shape) => ProtectedCursor = InputSystemCursor.Create(shape);
    }

    /// <summary>Giao diện một ô: khung viền bo + tiêu đề (chỉ khi chia) + khung terminal của tab.</summary>
    sealed class PaneUi
    {
        public TabItem Item = null!;
        public Border Frame = new();
        public Grid Header = new();
        /// <summary>Tab của ô, nằm ở góc trên trái của ô (kiểu tab Chrome, bo hai góc trên).</summary>
        public Border Chip = new();
        /// <summary>Phần thanh tiêu đề bên phải tab: hơi đậm hơn terminal (tab không tô nên liền một màu với terminal).</summary>
        public Border Fill = new();
        public Ellipse Dot = new();
        public TextBlock Title = new();
        public Button Close = new();
        public TerminalCanvas Term = null!;
        public bool HasData;
    }

    sealed class DockHit
    {
        public TabItem Target = null!;
        public DockEdge Edge;
        public Rect Preview;
    }

    const double DividerGap = 10, PaneMinW = 200, PaneMinH = 90;
    static readonly List<List<RunView>> NoRows = new();

    readonly Dictionary<TabItem, PaneUi> _panes = new();
    /// <summary>Cây bố cục; null = không chia (chỉ một ô là tab đang chọn). Không lưu khi thoát app.</summary>
    PaneNode? _layout;
    int _layoutVer;
    string _builtSig = "";
    TabItem? _lastActive;
    int[] _lastVisible = Array.Empty<int>();
    bool _noReconcile, _needFocus, _rebuilding;
    TerminalCanvas? _focusTerm;

    TabItem? ActiveItem => Snap.ActiveTab >= 0 && Snap.ActiveTab < _tabItems.Count ? _tabItems[Snap.ActiveTab] : null;

    TerminalCanvas? ActiveTerm => ActiveItem is { } it && _panes.TryGetValue(it, out var p) ? p.Term : null;

    Windows.UI.Color PaneFg => Snap.Dark ? Colors.White : Colors.Black;

    static SolidColorBrush WithAlpha(Windows.UI.Color c, byte a) => new(Windows.UI.Color.FromArgb(a, c.R, c.G, c.B));

    // ---------- Cây bố cục ----------
    static List<TabItem> LeavesOf(PaneNode? n)
    {
        var l = new List<TabItem>();
        void Walk(PaneNode x)
        {
            if (x is PaneLeaf leaf) l.Add(leaf.Tab);
            else if (x is PaneSplit s) { Walk(s.A); Walk(s.B); }
        }
        if (n != null) Walk(n);
        return l;
    }

    /// <summary>Bỏ lá `t` rồi gộp nhánh còn lại (giữ nguyên tỉ lệ các nút khác); null nếu hết lá.</summary>
    static PaneNode? Removing(PaneNode n, TabItem t)
    {
        if (n is PaneLeaf leaf) return leaf.Tab == t ? null : n;
        var s = (PaneSplit)n;
        var a = Removing(s.A, t);
        var b = Removing(s.B, t);
        if (a != null && b != null) { s.A = a; s.B = b; return s; }
        return a ?? b;
    }

    static PaneNode Replacing(PaneNode n, TabItem target, PaneNode with)
    {
        if (n is PaneLeaf leaf) return leaf.Tab == target ? with : n;
        var s = (PaneSplit)n;
        s.A = Replacing(s.A, target, with);
        s.B = Replacing(s.B, target, with);
        return s;
    }

    /// <summary>Đặt tab `tab` vào cạnh `edge` của ô `target` (tab đang ở ô khác thì được chuyển đi).</summary>
    static PaneNode Docking(PaneNode root, TabItem tab, TabItem target, DockEdge edge)
    {
        var leaves = LeavesOf(root);
        if (tab == target || !leaves.Contains(target)) return root;
        var baseNode = Removing(root, tab);
        if (baseNode == null) return root;
        var t = new PaneLeaf(tab);
        var g = new PaneLeaf(target);
        PaneNode node = edge switch
        {
            DockEdge.Left => new PaneSplit(true, t, g),
            DockEdge.Right => new PaneSplit(true, g, t),
            DockEdge.Top => new PaneSplit(false, t, g),
            DockEdge.Bottom => new PaneSplit(false, g, t),
            _ => t,
        };
        return Replacing(baseNode, target, node);
    }

    /// <summary>
    /// Giữ bố cục hợp lệ: bỏ ô của tab không còn, còn một ô thì thôi chia. Trả về các ô còn lại (trước khi thôi chia)
    /// để người gọi chọn lại tab nếu tab đang mở không còn nằm trong ô nào.
    /// </summary>
    List<TabItem> NormalizeLayout()
    {
        if (_layout == null) return new List<TabItem>();
        bool changed = false;
        foreach (var l in LeavesOf(_layout))
        {
            if (_tabItems.Contains(l)) continue;
            _layout = _layout == null ? null : Removing(_layout, l);
            changed = true;
            if (_layout == null) break;
        }
        var ls = LeavesOf(_layout);
        if (_layout != null && ls.Count < 2) { _layout = null; changed = true; }
        if (changed) _layoutVer++;
        return ls;
    }

    /// <summary>Tab đang mở không nằm trong ô nào thì chọn tab của ô đầu tiên.</summary>
    void ShowActiveOrFirst(List<TabItem> leaves)
    {
        var a = ActiveItem;
        if (leaves.Count > 0 && (a == null || !leaves.Contains(a)))
        {
            int i = _tabItems.IndexOf(leaves[0]);
            if (i >= 0) Native.jb_select_tab(E, i);
        }
    }

    // ---------- Thao tác (menu chuột phải, thả tab, nút × của ô) ----------
    /// <summary>Thả tab `item` vào cạnh `edge` của ô `target` (giữa = thay tab của ô đó), rồi chọn tab đó.</summary>
    void DockTab(TabItem item, TabItem target, DockEdge edge)
    {
        if (item == target || !_tabItems.Contains(item) || !_tabItems.Contains(target)) return;
        var root = _layout ?? new PaneLeaf(target);
        if (!LeavesOf(root).Contains(target)) return;
        _layout = Docking(root, item, target, edge);
        _layoutVer++;
        NormalizeLayout();
        int i = _tabItems.IndexOf(item);
        if (i >= 0) Native.jb_select_tab(E, i);
        _needFocus = true;
        LayoutChanged();
    }

    /// <summary>Chia: đặt tab `item` cạnh ô đang mở.</summary>
    void SplitTab(TabItem item, DockEdge edge)
    {
        if (ActiveItem is { } a) DockTab(item, a, edge);
    }

    /// <summary>Bỏ ô của tab `item` khỏi màn hình chia (tab vẫn còn).</summary>
    void RemovePane(TabItem item)
    {
        if (_layout == null) return;
        _layout = Removing(_layout, item);
        _layoutVer++;
        var ls = NormalizeLayout();
        ShowActiveOrFirst(ls);
        _needFocus = true;
        LayoutChanged();
    }

    void Unsplit()
    {
        _layout = null;
        _layoutVer++;
        _needFocus = true;
        LayoutChanged();
    }

    void LayoutChanged()
    {
        Refresh();
        Update();
    }

    /// <summary>Bấm hoặc gõ vào một ô: tab của ô đó thành tab đang mở.</summary>
    void FocusPane(TabItem item)
    {
        if (_rebuilding) return;
        int i = _tabItems.IndexOf(item);
        if (i < 0 || i == Snap.ActiveTab) return;
        Native.jb_select_tab(E, i);
        Refresh();
    }

    /// <summary>Ctrl+Tab / Ctrl+Shift+Tab khi đang chia: chuyển giữa các ô. Trả về false nếu không chia.</summary>
    bool CyclePane(int step)
    {
        if (_layout == null) return false;
        var ls = LeavesOf(_layout);
        int k = ls.IndexOf(ActiveItem!);
        if (k < 0 || ls.Count == 0) return false;
        int i = _tabItems.IndexOf(ls[((k + step) % ls.Count + ls.Count) % ls.Count]);
        if (i >= 0) Native.jb_select_tab(E, i);
        return true;
    }

    /// <summary>Đóng tab ở vị trí `i`: ô của nó biến mất; còn một ô thì thôi chia. Thanh tab bỏ đúng tab đó (không phải tab cuối).</summary>
    void CloseTabNow(int i)
    {
        if (i < 0 || i >= _tabItems.Count) return;
        if (_tabItems.Count == 1) { Native.jb_close_tab(E, i); Refresh(); return; }
        var it = _tabItems[i];
        _noReconcile = true;
        try
        {
            _tabItems.RemoveAt(i);
            TabBar.Children.Remove(it.Root);
            if (_tabHover == it) _tabHover = null;
            _tabDrag = null;
            DropPane(it);
            Native.jb_close_tab(E, i);
            var ls = NormalizeLayout();
            Refresh();
            Update();
            ShowActiveOrFirst(ls);
            Refresh();
            Update();
        }
        finally { _noReconcile = false; }
        _needFocus = true;
    }

    void DropPane(TabItem it)
    {
        if (_panes.Remove(it, out var p) && p.Frame.Parent is Microsoft.UI.Xaml.Controls.Panel pp) pp.Children.Remove(p.Frame);
    }

    // ---------- Dựng giao diện ----------
    TerminalCanvas MakeTerm()
    {
        var t = new TerminalCanvas();
        // Không Refresh ngay: vòng lặp 33 ms sẽ vẽ lại. Refresh đồng bộ mỗi lần lặp phím làm giữ mũi tên bị dựt.
        t.OnNamedKey = (code, shift) => Native.jb_key_named(E, code, shift ? 1 : 0) != 0;
        t.OnText = (text, ctrl, alt) =>
        {
            bool handled = Native.jb_key_text(E, text, ctrl ? 1 : 0, alt ? 1 : 0) != 0;
            // Chưa có phiên: chữ gõ trong khung terminal chuyển sang ô lệnh.
            if (!handled && !ctrl && !alt)
            {
                CmdBox.Focus(FocusState.Keyboard);
                CmdBox.Text += text;
                CmdBox.SelectionStart = CmdBox.Text.Length;
                handled = true;
            }
            return After(handled);
        };
        t.OnPaste = s => { Native.jb_paste(E, s); Refresh(); };
        t.OnClick = (r, c) => { Native.jb_terminal_click(E, r, c); Refresh(); };
        t.OnZoomBy = k => { Native.jb_zoom_by(E, k); Refresh(); };
        t.OnZoomReset = () => { Native.jb_set_term_zoom(E, 1f); Refresh(); };
        // Kéo thả file vào terminal: chèn đường dẫn.
        t.AllowDrop = true;
        t.DragOver += Term_DragOver;
        t.Drop += Term_Drop;
        t.OnPasteFiles = paths => PasteFiles(paths);
        return t;
    }

    PaneUi PaneFor(TabItem item)
    {
        if (_panes.TryGetValue(item, out var existing)) return existing;
        var p = new PaneUi { Item = item, Term = MakeTerm() };
        p.Term.OnFocused = () => FocusPane(item);

        p.Dot.Width = p.Dot.Height = 6;
        p.Dot.VerticalAlignment = VerticalAlignment.Center;
        p.Title.VerticalAlignment = VerticalAlignment.Center;
        p.Title.TextTrimming = TextTrimming.CharacterEllipsis;
        p.Title.MaxLines = 1;
        p.Close.Content = new IconView { Icon = "xmark", Size = 8 };
        p.Close.Template = FlatButtonTemplate.Value;
        p.Close.Background = new SolidColorBrush(Colors.Transparent);
        p.Close.Width = p.Close.Height = 16;
        p.Close.Padding = new Thickness(0);
        p.Close.IsTabStop = false;
        p.Close.AllowFocusOnInteraction = false;
        p.Close.VerticalAlignment = VerticalAlignment.Center;
        p.Close.Click += (_, _) => RemovePane(item);
        p.Close.Tapped += (_, e) => e.Handled = true;

        p.Title.FontSize = 12;
        p.Header.Height = 28;
        p.Header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        p.Header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var chipRow = new Grid { ColumnSpacing = 6 };
        chipRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        chipRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        chipRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(p.Title, 1);
        Grid.SetColumn(p.Close, 2);
        chipRow.Children.Add(p.Dot);
        chipRow.Children.Add(p.Title);
        chipRow.Children.Add(p.Close);
        p.Chip.Child = chipRow;
        p.Chip.MaxWidth = 230;
        p.Chip.Padding = new Thickness(10, 0, 6, 0);
        p.Chip.CornerRadius = new CornerRadius(8, 8, 0, 0);
        p.Chip.HorizontalAlignment = HorizontalAlignment.Left;
        p.Chip.VerticalAlignment = VerticalAlignment.Stretch;
        Grid.SetColumn(p.Fill, 1);
        p.Header.Children.Add(p.Fill);
        p.Header.Children.Add(p.Chip);
        p.Header.Tapped += (_, _) => FocusPane(item);

        var body = new Grid();
        body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        Grid.SetRow(p.Term, 1);
        body.Children.Add(p.Header);
        body.Children.Add(p.Term);
        p.Frame.Child = body;
        _panes[item] = p;
        return p;
    }

    /// <summary>Dựng lại cây giao diện của vùng terminal (khi bố cục, tab đang mở, ngôn ngữ hoặc theme đổi).</summary>
    void RebuildSplitHost()
    {
        _rebuilding = true;
        try
        {
            foreach (var p in _panes.Values)
                if (p.Frame.Parent is Microsoft.UI.Xaml.Controls.Panel pp) pp.Children.Remove(p.Frame);
            SplitHost.Children.Clear();
            if (_layout == null)
            {
                SplitHost.Margin = new Thickness(0);
                if (ActiveItem is { } a) SplitHost.Children.Add(PaneFor(a).Frame);
            }
            else
            {
                // Lùi vào 4: viền ô (bo 8) đồng tâm với góc ngoài (bo 12) của khung terminal nên không bị cắt.
                SplitHost.Margin = new Thickness(4);
                SplitHost.Children.Add(BuildNode(_layout));
            }
        }
        finally { _rebuilding = false; }
        _focusTerm = null;   // dựng lại làm mất focus: lấy lại ở Update()
    }

    UIElement BuildNode(PaneNode node)
    {
        if (node is PaneLeaf leaf) return PaneFor(leaf.Tab).Frame;
        var s = (PaneSplit)node;
        bool h = s.Horizontal;
        var first = (FrameworkElement)BuildNode(s.A);
        var second = (FrameworkElement)BuildNode(s.B);
        var div = BuildDivider(s, out var grid);
        if (h)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(s.Ratio, GridUnitType.Star), MinWidth = PaneMinW });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(DividerGap) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1 - s.Ratio, GridUnitType.Star), MinWidth = PaneMinW });
            Grid.SetColumn(div, 1);
            Grid.SetColumn(second, 2);
        }
        else
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(s.Ratio, GridUnitType.Star), MinHeight = PaneMinH });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(DividerGap) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1 - s.Ratio, GridUnitType.Star), MinHeight = PaneMinH });
            Grid.SetRow(div, 1);
            Grid.SetRow(second, 2);
        }
        grid.Children.Add(first);
        grid.Children.Add(div);
        grid.Children.Add(second);
        return grid;
    }

    /// <summary>
    /// Thanh ngăn ~10 px: vạch mảnh có ba chấm ở giữa (gợi ý kéo được); rê chuột hoặc đang kéo thì sáng màu nhấn.
    /// Kéo đổi tỉ lệ (0,1…0,9); kích thước tối thiểu của ô do MinWidth / MinHeight của cột / hàng giữ.
    /// </summary>
    SplitDivider BuildDivider(PaneSplit s, out Grid grid)
    {
        var g = new Grid();
        grid = g;
        bool h = s.Horizontal;
        var div = new SplitDivider { Background = new SolidColorBrush(Colors.Transparent) };
        div.SetCursor(h ? InputSystemCursorShape.SizeWestEast : InputSystemCursorShape.SizeNorthSouth);
        ToolTipService.SetToolTip(div, Tr("Kéo để đổi kích thước", "Drag to resize"));

        var bar = new Border { CornerRadius = new CornerRadius(3), IsHitTestVisible = false };
        var grip = new Border { CornerRadius = new CornerRadius(6), Padding = new Thickness(2), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false };
        var dots = new StackPanel { Orientation = h ? Orientation.Vertical : Orientation.Horizontal, Spacing = 3 };
        var dotList = new List<Ellipse>();
        for (int k = 0; k < 3; k++)
        {
            var d = new Ellipse { Width = 3, Height = 3 };
            dotList.Add(d);
            dots.Children.Add(d);
        }
        grip.Child = dots;
        if (h) { bar.Width = 4; bar.HorizontalAlignment = HorizontalAlignment.Center; bar.VerticalAlignment = VerticalAlignment.Stretch; }
        else { bar.Height = 4; bar.VerticalAlignment = VerticalAlignment.Center; bar.HorizontalAlignment = HorizontalAlignment.Stretch; }
        div.Children.Add(bar);
        div.Children.Add(grip);

        bool hover = false, dragging = false;
        double startRatio = s.Ratio;
        Point startPos = default;
        void Apply()
        {
            bool lit = hover || dragging;
            var fg = PaneFg;
            var accent = _uiSettings.GetColorValue(UIColorType.Accent);
            bar.Background = lit ? WithAlpha(accent, 0xBF) : WithAlpha(fg, 0x38);
            grip.Background = lit ? new SolidColorBrush(accent) : WithAlpha(fg, 0x73);
            var dotColor = lit ? new SolidColorBrush(Colors.White) : new SolidColorBrush(Snap.Dark ? Colors.Black : Colors.White);
            foreach (var d in dotList) d.Fill = dotColor;
        }
        Apply();
        div.PointerEntered += (_, _) => { hover = true; Apply(); };
        div.PointerExited += (_, _) => { hover = false; Apply(); };
        div.PointerPressed += (_, e) =>
        {
            var pt = e.GetCurrentPoint(g);
            if (!pt.Properties.IsLeftButtonPressed) return;
            dragging = true;
            startRatio = s.Ratio;
            startPos = pt.Position;
            div.CapturePointer(e.Pointer);
            Apply();
            e.Handled = true;
        };
        div.PointerMoved += (_, e) =>
        {
            if (!dragging) return;
            var pos = e.GetCurrentPoint(g).Position;
            double total = Math.Max(1, (h ? g.ActualWidth : g.ActualHeight) - DividerGap);
            double delta = h ? pos.X - startPos.X : pos.Y - startPos.Y;
            double r = Math.Clamp(startRatio + delta / total, 0.1, 0.9);
            s.Ratio = r;
            if (h)
            {
                g.ColumnDefinitions[0].Width = new GridLength(r, GridUnitType.Star);
                g.ColumnDefinitions[2].Width = new GridLength(1 - r, GridUnitType.Star);
            }
            else
            {
                g.RowDefinitions[0].Height = new GridLength(r, GridUnitType.Star);
                g.RowDefinitions[2].Height = new GridLength(1 - r, GridUnitType.Star);
            }
            e.Handled = true;
        };
        div.PointerReleased += (_, e) =>
        {
            if (!dragging) return;
            dragging = false;
            div.ReleasePointerCapture(e.Pointer);
            Apply();
            _needFocus = true;
            e.Handled = true;
        };
        div.PointerCaptureLost += (_, _) => { if (dragging) { dragging = false; Apply(); } };
        return div;
    }

    /// <summary>Viền, tiêu đề và màu của một ô theo trạng thái (chia hay không, đang mở hay không).</summary>
    void StylePane(PaneUi p, bool split, bool active, int tabIndex)
    {
        var fg = PaneFg;
        var accent = _uiSettings.GetColorValue(UIColorType.Accent);
        p.Header.Visibility = split ? Visibility.Visible : Visibility.Collapsed;
        if (!split)
        {
            p.Frame.CornerRadius = new CornerRadius(0);
            p.Frame.BorderThickness = new Thickness(0);
            p.Frame.Padding = new Thickness(0);
            return;
        }
        p.Frame.CornerRadius = new CornerRadius(8);
        // Ô đang mở viền nhấn dày 2 px, ô khác viền xám 1 px (đệm 1 px để nội dung không xê dịch).
        p.Frame.BorderThickness = new Thickness(active ? 2 : 1);
        p.Frame.Padding = new Thickness(active ? 0 : 1);
        p.Frame.BorderBrush = active ? WithAlpha(accent, 0xE6) : WithAlpha(fg, 0x4D);
        p.Header.Background = new SolidColorBrush(Colors.Transparent);   // Header cần nền để nhận Tapped
        p.Fill.Background = WithAlpha(fg, 0x10);
        p.Chip.Background = new SolidColorBrush(Colors.Transparent);
        var tab = tabIndex >= 0 && tabIndex < Snap.Tabs.Count ? Snap.Tabs[tabIndex] : null;
        p.Title.Text = tab?.Title ?? p.Item.Text;
        p.Title.FontWeight = active ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal;
        p.Title.Foreground = WithAlpha(fg, active ? (byte)0xF2 : (byte)0x99);
        p.Dot.Fill = new SolidColorBrush(tab?.Attention == true ? Visuals.Hex(0xff9f0a) : tab?.Running == true ? Visuals.Hex(0x30d158) : Windows.UI.Color.FromArgb(0x40, fg.R, fg.G, fg.B));
        p.Close.Foreground = WithAlpha(fg, 0x8C);
        ToolTipService.SetToolTip(p.Close, Tr("Bỏ ô này khỏi màn hình chia (tab vẫn còn)", "Remove this pane from the split (the tab stays open)"));
    }

    /// <summary>Gọi cuối mỗi lần Update(), sau UpdateTabs: giữ bố cục khớp với các tab, cập nhật nội dung từng ô, báo engine các tab đang hiện.</summary>
    void SyncLayout()
    {
        var s = Snap;
        if (s.Tabs.Count == 0 || _tabItems.Count != s.Tabs.Count) return;
        int ai = Math.Clamp(s.ActiveTab, 0, _tabItems.Count - 1);
        var active = _tabItems[ai];

        if (_panes.Count > _tabItems.Count || _panes.Keys.Any(k => !_tabItems.Contains(k)))
            foreach (var k in _panes.Keys.Where(k => !_tabItems.Contains(k)).ToList()) DropPane(k);

        if (_layout != null)
        {
            NormalizeLayout();
            // Tab đang mở (chọn bằng Ctrl+số, tab mới…) chưa hiện ở ô nào: nó thay tab ở ô trước đó đang mở.
            if (_layout != null && !_noReconcile && !LeavesOf(_layout).Contains(active))
            {
                var ls = LeavesOf(_layout);
                var old = _lastActive != null && ls.Contains(_lastActive) ? _lastActive : ls[0];
                _layout = Replacing(_layout, old, new PaneLeaf(active));
                _layoutVer++;
            }
        }
        _lastActive = active;

        bool split = _layout != null;
        string sig = (split ? "T" + _layoutVer : "S" + active.Uid) + "|" + s.Settings.Lang + "|" + s.Dark;
        if (sig != _builtSig)
        {
            _builtSig = sig;
            RebuildSplitHost();
        }

        var visible = split ? LeavesOf(_layout) : new List<TabItem> { active };
        var accentColor = Visuals.PhaseColors(s.Phase == "off" ? "ready" : s.Phase)[0];
        var indexes = new List<int>();
        foreach (var it in visible)
        {
            int i = _tabItems.IndexOf(it);
            if (i < 0) continue;
            indexes.Add(i);
            var p = PaneFor(it);
            p.Term.Accent = accentColor;
            if (i == s.ActiveTab) { p.Term.Update(s, s.Rows, s.Cursor); p.HasData = true; }
            else if (s.Panes.Find(x => x.Tab == i) is { } pv) { p.Term.Update(s, pv.Rows, pv.Cursor); p.HasData = true; }
            else if (!p.HasData) p.Term.Update(s, NoRows, null);
            StylePane(p, split, i == ai, i);
            // Số cột vừa khung: engine đổi cỡ PTY theo cỡ chữ / cỡ ô.
            Native.jb_set_tab_cols(E, i, p.Term.Cols);
        }

        SyncTabVisibility();

        // Không chia: danh sách rỗng (engine không phải gửi thêm màn hình nào).
        var vis = split ? indexes.ToArray() : Array.Empty<int>();
        if (!vis.SequenceEqual(_lastVisible))
        {
            _lastVisible = vis;
            Native.jb_set_visible_tabs(E, vis, vis.Length);
        }
    }

    /// <summary>Trả focus bàn phím cho ô đang mở khi cần (tab đang mở đổi, dựng lại ô, FocusTick của engine).</summary>
    void FocusActiveTerm(int focusTick)
    {
        if (focusTick != _lastFocusTick) { _lastFocusTick = focusTick; _needFocus = true; }
        var at = ActiveTerm;
        if (at != _focusTerm) { _focusTerm = at; _needFocus = true; }
        if (_needFocus && at != null) _needFocus = !at.Focus(FocusState.Programmatic);
    }

    // ---------- Kéo tab xuống terminal ----------
    /// <summary>Ô và cạnh dưới con trỏ (toạ độ Root); null nếu ngoài mọi ô hoặc ô đó chính là tab đang kéo.</summary>
    DockHit? HitDock(TabItem dragged, Point pt)
    {
        var visible = _layout != null ? LeavesOf(_layout) : (ActiveItem is { } a ? new List<TabItem> { a } : new List<TabItem>());
        foreach (var it in visible)
        {
            if (!_panes.TryGetValue(it, out var pane) || pane.Frame.Parent == null) continue;
            var origin = pane.Frame.TransformToVisual(Root).TransformPoint(new Point(0, 0));
            double w = pane.Frame.ActualWidth, h = pane.Frame.ActualHeight;
            if (w <= 0 || h <= 0) continue;
            if (pt.X < origin.X || pt.X > origin.X + w || pt.Y < origin.Y || pt.Y > origin.Y + h) continue;
            if (it == dragged) return null;
            double fx = (pt.X - origin.X) / w, fy = (pt.Y - origin.Y) / h;
            double m = Math.Min(Math.Min(fx, 1 - fx), Math.Min(fy, 1 - fy));
            DockEdge edge;
            // Thả lên thanh tiêu đề của ô (28 px trên cùng) = thay tab của ô đó, như thả vào giữa.
            if (m > 0.3 || (_layout != null && pt.Y - origin.Y < 28)) edge = DockEdge.Center;
            else if (m == fx) edge = DockEdge.Left;
            else if (m == 1 - fx) edge = DockEdge.Right;
            else if (m == fy) edge = DockEdge.Top;
            else edge = DockEdge.Bottom;
            var preview = edge switch
            {
                DockEdge.Left => new Rect(origin.X, origin.Y, w / 2, h),
                DockEdge.Right => new Rect(origin.X + w / 2, origin.Y, w / 2, h),
                DockEdge.Top => new Rect(origin.X, origin.Y, w, h / 2),
                DockEdge.Bottom => new Rect(origin.X, origin.Y + h / 2, w, h / 2),
                _ => new Rect(origin.X, origin.Y, w, h),
            };
            return new DockHit { Target = it, Edge = edge, Preview = preview };
        }
        return null;
    }

    /// <summary>Hiện vùng thả (nếu có) và nhãn tên tab đi theo con trỏ.</summary>
    void ShowDock(TabItem dragged, Point pt)
    {
        var hit = HitDock(dragged, pt);
        var accent = _uiSettings.GetColorValue(UIColorType.Accent);
        DockLayer.Visibility = Visibility.Visible;
        if (hit != null)
        {
            DockRect.Visibility = Visibility.Visible;
            DockRect.Fill = WithAlpha(accent, 0x38);
            DockRect.Stroke = WithAlpha(accent, 0xCC);
            DockRect.Width = Math.Max(1, hit.Preview.Width);
            DockRect.Height = Math.Max(1, hit.Preview.Height);
            Canvas.SetLeft(DockRect, hit.Preview.X);
            Canvas.SetTop(DockRect, hit.Preview.Y);
        }
        else DockRect.Visibility = Visibility.Collapsed;
        DockLabelText.Text = dragged.Text;
        DockLabel.Background = new SolidColorBrush(Snap.Dark ? Windows.UI.Color.FromArgb(0xE6, 0x2B, 0x2B, 0x2B) : Windows.UI.Color.FromArgb(0xE6, 0xF3, 0xF3, 0xF3));
        Canvas.SetLeft(DockLabel, pt.X + 12);
        Canvas.SetTop(DockLabel, pt.Y + 12);
    }

    void HideDock() => DockLayer.Visibility = Visibility.Collapsed;

    /// <summary>Thả tab đang kéo: true nếu đã thả vào một ô.</summary>
    bool FinishDock(TabItem dragged, Point pt)
    {
        var hit = HitDock(dragged, pt);
        HideDock();
        if (hit == null) return false;
        DockTab(dragged, hit.Target, hit.Edge);
        return true;
    }

    // ---------- Menu chuột phải của tab ----------
    void TabRightTapped(object sender, RightTappedRoutedEventArgs e)
    {
        var it = _tabItems.Find(x => x.Root == sender);
        if (it == null) return;
        e.Handled = true;
        bool isActive = _tabItems.IndexOf(it) == Snap.ActiveTab;
        var menu = new MenuFlyout();
        var right = new MenuFlyoutItem { Text = Tr("Chia sang phải", "Split Right"), IsEnabled = !isActive };
        right.Click += (_, _) => SplitTab(it, DockEdge.Right);
        var down = new MenuFlyoutItem { Text = Tr("Chia xuống dưới", "Split Down"), IsEnabled = !isActive };
        down.Click += (_, _) => SplitTab(it, DockEdge.Bottom);
        menu.Items.Add(right);
        menu.Items.Add(down);
        if (_layout != null)
        {
            menu.Items.Add(new MenuFlyoutSeparator());
            var un = new MenuFlyoutItem { Text = Tr("Bỏ chia màn hình", "Unsplit") };
            un.Click += (_, _) => Unsplit();
            menu.Items.Add(un);
        }
        menu.ShowAt(it.Root, e.GetPosition(it.Root));
    }
}
