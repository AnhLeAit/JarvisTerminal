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
// kéo một tab xuống khung terminal, thả vào cạnh của một ô để chia hoặc vào giữa để đưa tab vào nhóm của ô đó. Mỗi ô là một nhóm tab
// với thanh tab riêng (_groups, như paneGroups của Brain.swift); lá của cây bố cục là tab đang hiện trong ô (một phiên PTY);
// ô đang gõ là tab đang chọn của engine. Lá và nhóm giữ TabItem của thanh tab (tab đổi chỗ thì đi theo), không phải chỉ số.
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

    /// <summary>Giao diện một ô: khung viền bo + thanh tab của nhóm (chỉ khi chia) + khung terminal của tab đang hiện.</summary>
    sealed class PaneUi
    {
        public TabItem Item = null!;
        public Border Frame = new();
        public Grid Header = new();
        /// <summary>Nền phần thanh tab bên phải tab cuối: hơi đậm hơn terminal (tab đang hiện không tô nên liền một màu với terminal).</summary>
        public Border Fill = new();
        /// <summary>Các tab của nhóm (PaneChip) và nút +, xếp tay theo Canvas.Left.</summary>
        public Canvas Bar = new();
        public Button Plus = new();
        public TerminalCanvas Term = null!;
        /// <summary>Ô nhập lệnh của tab lúc chưa có phiên, nằm dưới terminal trong khung của ô (mỗi tab một ô riêng, giữ chữ đang gõ).</summary>
        public StackPanel ManualRow = new();
        public TextBox Manual = new();
        public Rectangle ManualLine = new() { Height = 1 };
        public bool HasData;
    }

    /// <summary>Một tab trên thanh tab của ô. Mỗi TabItem có một PaneChip dùng lại mãi, chuyển sang thanh của ô khác khi tab đổi ô.</summary>
    sealed class PaneChip
    {
        public TabItem Item = null!;
        public Grid Root = new();
        public Border Bg = new();
        public Ellipse Dot = new();
        public TextBlock Title = new();
        public TextBlock Hint = new();
        public Button Close = new();
        public bool Hover, CloseHover;
        public double Left, Width;
    }

    /// <summary>Đang nhấn chuột trên một tab của thanh tab ô. Toạ độ đo theo Root (không dời khi tab đổi chỗ).</summary>
    sealed class PaneChipDrag
    {
        public PaneChip Chip = null!;
        public double PressX, PressY;
        public bool Started, Docking;
    }

    sealed class DockHit
    {
        public TabItem Target = null!;
        public DockEdge Edge;
        public Rect Preview;
    }

    const double DividerGap = 10, PaneMinW = 200, PaneMinH = 90;
    /// <summary>Thanh tab của ô: cao 28, mỗi tab rộng 80…200, nút + rộng 30.</summary>
    const double PaneBarH = 28, PaneChipMinW = 80, PaneChipMaxW = 200, PanePlusW = 30;
    static readonly List<List<RunView>> NoRows = new();

    readonly Dictionary<TabItem, PaneUi> _panes = new();
    /// <summary>Cây bố cục; null = không chia (chỉ một ô là tab đang chọn). Lưu khi thoát app (MainWindow.Session.cs).</summary>
    PaneNode? _layout;
    /// <summary>Nhóm tab của từng ô (khi chia): mỗi nhóm chứa tab đang hiện của ô, theo thứ tự trên thanh tab của ô. Rỗng khi không chia.</summary>
    readonly List<List<TabItem>> _groups = new();
    /// <summary>Nút + của một ô vừa tạo tab mới: tab mới vào nhóm của ô này (ngay sau tab đó) thay vì ô đang mở.</summary>
    TabItem? _newBeside;
    readonly Dictionary<TabItem, PaneChip> _chips = new();
    PaneChipDrag? _chipDrag;
    string _barSig = "";
    int _layoutVer;
    string _builtSig = "";
    TabItem? _lastActive;
    int[] _lastVisible = Array.Empty<int>();
    bool _noReconcile, _needFocus, _rebuilding;
    TerminalCanvas? _focusTerm;
    bool _focusIdle;

    TabItem? ActiveItem => Snap.ActiveTab >= 0 && Snap.ActiveTab < _tabItems.Count ? _tabItems[Snap.ActiveTab] : null;

    /// <summary>Ô nhập đang dùng: ô lệnh cho Jarvis ở hàng dưới khi có phiên, không thì ô nhập trong khung của tab đang mở.</summary>
    TextBox ManualBox() => !Snap.SessionRunning && ActiveItem is { } it && _panes.TryGetValue(it, out var p) ? p.Manual : CmdBox;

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
    /// Giữ bố cục hợp lệ: bỏ ô của tab không còn, còn một ô thì thôi chia (bỏ luôn các nhóm). Đang chia thì nhóm chỉ giữ tab còn mở,
    /// mỗi ô có một nhóm, tab chưa thuộc nhóm nào vào nhóm của ô đang mở. Trả về các ô còn lại (trước khi thôi chia)
    /// để người gọi chọn lại tab nếu tab đang mở không còn nằm trong ô nào.
    /// </summary>
    List<TabItem> NormalizeLayout()
    {
        if (_layout == null) { _groups.Clear(); return new List<TabItem>(); }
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
        if (_layout == null) _groups.Clear();
        else
        {
            foreach (var g in _groups) g.RemoveAll(x => !_tabItems.Contains(x));
            _groups.RemoveAll(g => g.Count == 0);
            foreach (var l in ls)
                if (!_groups.Exists(g => g.Contains(l))) _groups.Add(new List<TabItem> { l });
            var a = ActiveItem;
            var home = a != null && ls.Contains(a) ? a : ls[0];
            var homeGroup = _groups.Find(g => g.Contains(home));
            if (homeGroup != null)
                foreach (var t in _tabItems)
                    if (!_groups.Exists(g => g.Contains(t))) homeGroup.Add(t);
        }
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

    /// <summary>Chọn tab `item` làm tab đang mở của engine.</summary>
    void SelectItem(TabItem item)
    {
        int i = _tabItems.IndexOf(item);
        if (i >= 0) Native.jb_select_tab(E, i);
    }

    /// <summary>Các tab cùng ô với `item` (theo thứ tự trên thanh tab của ô); không thuộc nhóm nào thì chỉ có nó.</summary>
    List<TabItem> GroupOf(TabItem item) => _groups.Find(g => g.Contains(item)) ?? new List<TabItem> { item };

    /// <summary>
    /// Đưa tab `item` ra khỏi nhóm của nó. Ô đang hiện nó mà nhóm còn tab khác thì hiện tab kế bên (trả về tab đó):
    /// tab bên trái, không có thì bên phải.
    /// </summary>
    TabItem? LeaveGroup(TabItem item)
    {
        var g = _groups.Find(x => x.Contains(item));
        if (g == null) return null;
        TabItem? next = null;
        if (_layout != null && LeavesOf(_layout).Contains(item) && g.Count > 1)
        {
            int k = g.IndexOf(item);
            next = g[k > 0 ? k - 1 : k + 1];
            _layout = Replacing(_layout, item, new PaneLeaf(next));
            _layoutVer++;
        }
        g.Remove(item);
        _groups.RemoveAll(x => x.Count == 0);
        return next;
    }

    /// <summary>Kéo tab `item` trên thanh tab của ô tới chỗ tab `other` (cùng nhóm): đổi thứ tự trong nhóm.</summary>
    void MoveInGroup(TabItem item, TabItem other)
    {
        if (item == other) return;
        var g = _groups.Find(x => x.Contains(item) && x.Contains(other));
        if (g == null) return;
        int k = g.IndexOf(other);
        g.Remove(item);
        g.Insert(k, item);
    }

    /// <summary>
    /// Tab ở lại khi kéo chính tab đang hiện ra một cạnh: tab bên trái nó, không có thì bên phải
    /// (đang chia: trong nhóm của ô nó; nhóm chỉ có nó thì null).
    /// </summary>
    TabItem? SplitPartner(TabItem item)
    {
        if (_layout != null)
        {
            var m = _groups.Find(g => g.Contains(item));
            if (m == null || m.Count < 2) return null;
            int k = m.IndexOf(item);
            return m[k > 0 ? k - 1 : k + 1];
        }
        int i = _tabItems.IndexOf(item);
        if (i < 0 || _tabItems.Count < 2) return null;
        return _tabItems[i > 0 ? i - 1 : i + 1];
    }

    // ---------- Thao tác (menu chuột phải, thả tab, nút + / × của ô) ----------
    /// <summary>
    /// Thả tab `item` vào cạnh `edge` của ô `target` (giữa = vào nhóm của ô đó và hiện ra), rồi chọn tab đó.
    /// Chia lần đầu: tab kéo ra thành ô riêng, các tab còn lại chung một nhóm ở ô kia.
    /// </summary>
    void DockTab(TabItem item, TabItem target, DockEdge edge)
    {
        if (item == target || !_tabItems.Contains(item) || !_tabItems.Contains(target)) return;
        if (_layout == null)
        {
            _groups.Clear();
            _groups.Add(_tabItems.Where(x => x != item).ToList());
            _layout = new PaneLeaf(target);
        }
        else LeaveGroup(item);
        var root = _layout;
        if (root == null || !LeavesOf(root).Contains(target)) return;
        if (edge == DockEdge.Center)
        {
            // Tab đang là ô riêng (nhóm của nó chỉ có nó, đã bị xoá ở trên): bỏ luôn ô đó, không để lá trùng.
            if (LeavesOf(root).Contains(item))
            {
                var rest = Removing(root, item);
                if (rest == null || !LeavesOf(rest).Contains(target)) return;
                root = rest;
            }
            var tg = _groups.Find(g => g.Contains(target));
            if (tg != null) tg.Add(item); else _groups.Add(new List<TabItem> { target, item });
            _layout = Replacing(root, target, new PaneLeaf(item));
        }
        else
        {
            _groups.Add(new List<TabItem> { item });
            _layout = Docking(root, item, target, edge);
        }
        _layoutVer++;
        NormalizeLayout();
        SelectItem(item);
        _needFocus = true;
        LayoutChanged();
    }

    /// <summary>Chia: đặt tab `item` cạnh ô đang mở. Chính tab đang mở (chưa chia): đặt nó cạnh tab kế bên.</summary>
    void SplitTab(TabItem item, DockEdge edge)
    {
        if (ActiveItem is not { } a) return;
        if (item == a)
        {
            if (SplitPartner(item) is { } partner) DockTab(item, partner, edge);
        }
        else DockTab(item, a, edge);
    }

    /// <summary>Nút + của một ô: tab mới vào nhóm của ô `beside` (ngay sau tab hiện ở đó) và hiện trong chính ô đó, không chia ô mới.</summary>
    void NewTabInPane(TabItem beside)
    {
        _newBeside = beside;
        Native.jb_new_tab(E);
        LayoutChanged();
        _newBeside = null;
        _needFocus = true;
    }

    void Unsplit()
    {
        _layout = null;
        _groups.Clear();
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

    /// <summary>
    /// Đóng tab ở vị trí `i`. Đang chia: ô của nó chuyển sang tab kế bên trong nhóm; nhóm hết tab thì ô biến mất,
    /// còn một ô thì thôi chia. Thanh tab bỏ đúng tab đó (không phải tab cuối).
    /// </summary>
    void CloseTabNow(int i)
    {
        if (i < 0 || i >= _tabItems.Count) return;
        if (_tabItems.Count == 1) { Native.jb_close_tab(E, i); Refresh(); return; }
        var it = _tabItems[i];
        bool wasActive = i == Snap.ActiveTab;
        var next = _layout != null ? LeaveGroup(it) : null;
        _noReconcile = true;
        try
        {
            _tabItems.RemoveAt(i);
            TabBar.Children.Remove(it.Root);
            if (_tabHover == it) _tabHover = null;
            _tabDrag = null;
            _chipDrag = null;
            DropPane(it);
            DropChip(it);
            Native.jb_close_tab(E, i);
            var ls = NormalizeLayout();
            Refresh();
            Update();
            if (wasActive && next != null) SelectItem(next); else ShowActiveOrFirst(ls);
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

    /// <summary>Bỏ tab của thanh tab ô khi tab đóng.</summary>
    void DropChip(TabItem it)
    {
        if (_chips.Remove(it, out var c) && c.Root.Parent is Canvas bar) bar.Children.Remove(c.Root);
        _barSig = "";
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
                var box = ManualBox();
                box.Focus(FocusState.Keyboard);
                box.Text += text;
                box.SelectionStart = box.Text.Length;
                handled = true;
            }
            return After(handled);
        };
        t.OnPaste = s => { Native.jb_paste(E, s); Refresh(); };
        t.OnClick = (r, c) => { Native.jb_terminal_click(E, r, c); Refresh(); };
        t.OnCut = (r, f, to) => { Native.jb_terminal_cut(E, r, f, to); Refresh(); };
        t.OnCutRange = (r1, c1, r2, c2) => { Native.jb_terminal_cut_range(E, r1, c1, r2, c2); Refresh(); };
        t.OnZoomBy = k => { Native.jb_zoom_by(E, k); Refresh(); };
        t.OnWheel = n => Native.jb_wheel(E, n) != 0;
        t.OnZoomReset = () => { Native.jb_set_term_zoom(E, 1f); Refresh(); };
        // Kéo thả file vào terminal: chèn đường dẫn.
        t.AllowDrop = true;
        t.DragOver += Term_DragOver;
        t.Drop += Term_Drop;
        t.OnPasteFiles = paths => PasteFiles(paths);
        return t;
    }

    /// <summary>Vùng terminal của ô đang hiện tab `tab`, theo toạ độ của lớp huy hiệu phím. null khi chưa chia màn hình
    /// hoặc tab không hiện trong ô nào (huy hiệu khi đó hiện giữa cả vùng terminal).</summary>
    Windows.Foundation.Rect? BadgeRect(int tab)
    {
        if (_layout == null || tab < 0 || tab >= _tabItems.Count) return null;
        var item = _tabItems[tab];
        if (!LeavesOf(_layout).Contains(item) || !_panes.TryGetValue(item, out var p) || p.Term.ActualWidth <= 0) return null;
        var pt = p.Term.TransformToVisual(Badges).TransformPoint(new Windows.Foundation.Point(0, 0));
        return new Windows.Foundation.Rect(pt.X, pt.Y, p.Term.ActualWidth, p.Term.ActualHeight);
    }

    PaneUi PaneFor(TabItem item)
    {
        if (_panes.TryGetValue(item, out var existing)) return existing;
        var p = new PaneUi { Item = item, Term = MakeTerm() };
        p.Term.OnFocused = () => FocusPane(item);

        // Thanh tab của ô: Canvas xếp tay các tab (không đổi cha khi đổi thứ tự nên kéo không mất con trỏ), nền phần thừa, nút + ở cuối.
        p.Header.Height = PaneBarH;
        p.Bar.Height = PaneBarH;
        p.Bar.HorizontalAlignment = HorizontalAlignment.Stretch;
        p.Fill.Height = PaneBarH;
        p.Bar.Children.Add(p.Fill);
        p.Plus.Content = new IconView { Icon = "plus", Size = 10 };
        p.Plus.Template = FlatButtonTemplate.Value;
        p.Plus.Width = p.Plus.Height = 22;
        p.Plus.Padding = new Thickness(0);
        p.Plus.CornerRadius = new CornerRadius(11);
        p.Plus.IsTabStop = false;
        p.Plus.AllowFocusOnInteraction = false;
        // Tab mới vào nhóm của ô này (ô mà nút + đang nằm: tab đang hiện của ô lúc bấm).
        p.Plus.Click += (_, _) => { if (_layout != null && LeavesOf(_layout).Count > 0) NewTabInPane(PaneShown(p)); };
        p.Plus.Tapped += (_, e) => e.Handled = true;
        p.Bar.Children.Add(p.Plus);
        p.Bar.SizeChanged += (_, e) =>
        {
            p.Bar.Clip = new RectangleGeometry { Rect = new Rect(0, 0, e.NewSize.Width, e.NewSize.Height) };
            SyncPaneBars();
        };
        p.Header.Children.Add(p.Bar);
        p.Header.Tapped += (_, _) => FocusPane(PaneShown(p));
        p.Header.RightTapped += (_, e) =>
        {
            if (_layout == null) return;
            e.Handled = true;
            var menu = new MenuFlyout();
            var un = new MenuFlyoutItem { Text = Tr("Bỏ chia màn hình", "Unsplit") };
            un.Click += (_, _) => Unsplit();
            menu.Items.Add(un);
            menu.ShowAt(p.Header, e.GetPosition(p.Header));
        };

        var body = new Grid();
        body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        Grid.SetRow(p.Term, 1);
        body.Children.Add(p.Header);
        body.Children.Add(p.Term);

        // Ô nhập lệnh của tab (hiện khi chưa có phiên): Enter chạy lệnh, Tab gợi ý, bấm vào thì ô thành tab đang mở.
        var mono = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas");
        p.Manual.FontFamily = mono;
        p.Manual.FontSize = 12.5;
        p.Manual.BorderThickness = new Thickness(0);
        p.Manual.Background = new SolidColorBrush(Colors.Transparent);
        var mrow = new Grid { Padding = new Thickness(14, 6, 14, 6), ColumnSpacing = 8 };
        mrow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        mrow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        mrow.Children.Add(new TextBlock { Text = "›", FontFamily = mono, FontSize = 14, Opacity = 0.5, VerticalAlignment = VerticalAlignment.Center });
        Grid.SetColumn(p.Manual, 1);
        mrow.Children.Add(p.Manual);
        p.ManualRow.Children.Add(p.ManualLine);
        p.ManualRow.Children.Add(mrow);
        p.ManualRow.Visibility = Visibility.Collapsed;
        Grid.SetRow(p.ManualRow, 2);
        body.Children.Add(p.ManualRow);
        p.Manual.GotFocus += (_, _) => FocusPane(item);
        p.Manual.PreviewKeyDown += (_, e) => TabComplete(p.Manual, e);
        p.Manual.KeyDown += (_, e) =>
        {
            if (e.Key != Windows.System.VirtualKey.Enter) return;
            e.Handled = true;
            FocusPane(item);
            string t = p.Manual.Text;
            p.Manual.Text = "";
            Native.jb_submit(E, t);
            Refresh();
        };
        p.Frame.Child = body;
        _panes[item] = p;
        return p;
    }

    /// <summary>Tab đang hiện trong ô `p` (lá của ô); ô đã bị bỏ khỏi bố cục thì trả về chính tab khoá của ô.</summary>
    TabItem PaneShown(PaneUi p) => p.Item;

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

    /// <summary>Viền, thanh tab và màu của một ô theo trạng thái (chia hay không, đang mở hay không). Các tab trên thanh: SyncPaneBars.</summary>
    void StylePane(PaneUi p, bool split, bool active)
    {
        var fg = PaneFg;
        var accent = _uiSettings.GetColorValue(UIColorType.Accent);
        p.ManualLine.Fill = WithAlpha(fg, 0x26);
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
        p.Fill.Background = WithAlpha(fg, 0x0F);
        p.Plus.Background = WithAlpha(fg, 0x14);
        p.Plus.Foreground = WithAlpha(fg, 0xB3);
        ToolTipService.SetToolTip(p.Plus, Tr("Tab mới trong ô này", "New tab in this pane"));
    }

    // ---------- Thanh tab của ô ----------
    PaneChip ChipFor(TabItem item)
    {
        if (_chips.TryGetValue(item, out var existing)) return existing;
        var c = new PaneChip { Item = item };
        c.Root.Height = PaneBarH;
        c.Root.Background = new SolidColorBrush(Colors.Transparent);   // cả tab nhận chuột
        c.Bg.IsHitTestVisible = false;
        c.Dot.Width = c.Dot.Height = 7;
        c.Dot.VerticalAlignment = VerticalAlignment.Center;
        c.Title.FontSize = 12;
        c.Title.VerticalAlignment = VerticalAlignment.Center;
        c.Title.HorizontalAlignment = HorizontalAlignment.Left;
        c.Title.TextTrimming = TextTrimming.CharacterEllipsis;
        c.Title.MaxLines = 1;
        c.Hint.FontSize = 10;
        c.Hint.FontWeight = Microsoft.UI.Text.FontWeights.Medium;
        c.Hint.HorizontalAlignment = HorizontalAlignment.Right;
        c.Hint.VerticalAlignment = VerticalAlignment.Center;
        c.Close.Content = new IconView { Icon = "xmark", Size = 8 };
        c.Close.Template = FlatButtonTemplate.Value;
        c.Close.Width = c.Close.Height = 18;
        c.Close.Padding = new Thickness(0);
        c.Close.CornerRadius = new CornerRadius(9);
        c.Close.HorizontalAlignment = HorizontalAlignment.Right;
        c.Close.VerticalAlignment = VerticalAlignment.Center;
        c.Close.IsTabStop = false;
        c.Close.AllowFocusOnInteraction = false;
        c.Close.PointerEntered += (_, _) => { c.CloseHover = true; SyncPaneBars(); };
        c.Close.PointerExited += (_, _) => { c.CloseHover = false; SyncPaneBars(); };
        // Nút × đóng tab (không chỉ bỏ ô); tab đang chạy trợ lý thì hỏi trước.
        c.Close.Click += (_, _) => _ = ConfirmCloseTab(_tabItems.IndexOf(item));
        c.Close.Tapped += (_, e) => e.Handled = true;

        // Gợi ý Ctrl+1…9 và nút đóng cùng một ô 24 px; tab đang hiện hoặc rê chuột thì hiện nút đóng.
        var slot = new Grid { Width = 24 };
        slot.Children.Add(c.Hint);
        slot.Children.Add(c.Close);
        var content = new Grid { ColumnSpacing = 7, Margin = new Thickness(12, 0, 5, 0) };
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(c.Title, 1);
        Grid.SetColumn(slot, 2);
        content.Children.Add(c.Dot);
        content.Children.Add(c.Title);
        content.Children.Add(slot);
        c.Root.Children.Add(c.Bg);
        c.Root.Children.Add(content);

        c.Root.PointerEntered += (_, _) => { c.Hover = true; SyncPaneBars(); };
        c.Root.PointerExited += (_, _) => { c.Hover = false; SyncPaneBars(); };
        c.Root.Tapped += (_, e) => e.Handled = true;   // không để Header.Tapped chọn lại tab cũ của ô
        c.Root.PointerPressed += ChipPressed;
        c.Root.PointerMoved += ChipMoved;
        c.Root.PointerReleased += ChipReleased;
        c.Root.PointerCaptureLost += (_, _) => EndChipDrag();
        _chips[item] = c;
        return c;
    }

    /// <summary>
    /// Đồng bộ thanh tab của mọi ô: mỗi tab của nhóm một PaneChip (chuyển sang thanh của ô chứa nó), xếp đều chiều ngang,
    /// nút + ngay sau tab cuối, chấm trạng thái / tên / gợi ý Ctrl+số / nút ×, tab đang hiện liền một màu với terminal.
    /// </summary>
    void SyncPaneBars()
    {
        var s = Snap;
        if (_tabItems.Count == 0 || _tabItems.Count != s.Tabs.Count) return;
        var fg = PaneFg;
        var leaves = _layout != null ? LeavesOf(_layout) : new List<TabItem>();
        int ai = Math.Clamp(s.ActiveTab, 0, _tabItems.Count - 1);

        var sb = new System.Text.StringBuilder();
        if (_layout != null)
        {
            sb.Append(s.Settings.Lang).Append(s.Dark).Append('|').Append(ai);
            foreach (var leaf in leaves)
            {
                sb.Append('#').Append(leaf.Uid).Append(':').Append(_panes.TryGetValue(leaf, out var pp) ? (int)pp.Bar.ActualWidth : -1);
                foreach (var m in GroupOf(leaf))
                {
                    int k = _tabItems.IndexOf(m);
                    var t = k >= 0 ? s.Tabs[k] : null;
                    var ch = _chips.TryGetValue(m, out var cc) ? cc : null;
                    sb.Append(';').Append(m.Uid).Append('/').Append(k).Append('/').Append(t?.Title).Append('/').Append(t?.Running).Append('/').Append(t?.Attention)
                      .Append('/').Append(ch?.Hover).Append('/').Append(ch?.CloseHover);
                }
            }
        }
        string sig = sb.ToString();
        if (sig == _barSig) return;
        _barSig = sig;

        var live = new HashSet<TabItem>();
        foreach (var leaf in leaves)
        {
            if (!_panes.TryGetValue(leaf, out var p)) continue;
            var members = GroupOf(leaf);
            int n = members.Count;
            double barW = p.Bar.ActualWidth;
            double w = barW > 0 ? Math.Clamp(Math.Floor((barW - PanePlusW) / n), PaneChipMinW, PaneChipMaxW) : PaneChipMaxW;
            for (int k = 0; k < n; k++)
            {
                var m = members[k];
                int idx = _tabItems.IndexOf(m);
                if (idx < 0) continue;
                live.Add(m);
                var c = ChipFor(m);
                if (!ReferenceEquals(c.Root.Parent, p.Bar))
                {
                    if (c.Root.Parent is Canvas old) old.Children.Remove(c.Root);
                    p.Bar.Children.Add(c.Root);
                }
                c.Left = k * w;
                c.Width = w;
                c.Root.Width = w;
                Canvas.SetLeft(c.Root, c.Left);
                Canvas.SetTop(c.Root, 0);
                StyleChip(c, s.Tabs[idx], idx, m == leaf, leaf == _tabItems[ai], fg);
            }
            double end = n * w;
            p.Fill.Width = Math.Max(0, barW - end);
            Canvas.SetLeft(p.Fill, end);
            Canvas.SetTop(p.Fill, 0);
            Canvas.SetLeft(p.Plus, end + 4);
            Canvas.SetTop(p.Plus, (PaneBarH - 22) / 2);
        }
        // Tab không còn nằm trong ô nào (hết chia, hoặc đã đóng): bỏ khỏi thanh.
        foreach (var kv in _chips.ToList())
        {
            if (live.Contains(kv.Key)) continue;
            if (kv.Value.Root.Parent is Canvas bar) bar.Children.Remove(kv.Value.Root);
            if (!_tabItems.Contains(kv.Key)) _chips.Remove(kv.Key);
        }
    }

    /// <summary>Một tab trên thanh tab của ô. `shown` = tab đang hiện trong ô; `paneActive` = ô đang gõ.</summary>
    void StyleChip(PaneChip c, TabView t, int index, bool shown, bool paneActive, Windows.UI.Color fg)
    {
        bool lit = shown && paneActive;
        // Tab đang hiện không tô nên cùng màu với terminal bên dưới; tab khác tô nền thanh (đậm hơn khi rê chuột).
        c.Bg.Background = shown ? new SolidColorBrush(Colors.Transparent) : WithAlpha(fg, c.Hover ? (byte)0x24 : (byte)0x0F);
        c.Title.Text = t.Title;
        c.Title.FontWeight = lit ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Medium;
        c.Title.Foreground = WithAlpha(fg, lit ? (byte)0xFF : shown ? (byte)0xCC : (byte)0x99);
        // Chấm: cam = cần chú ý, xanh = đang chạy, không thì xám nhạt.
        c.Dot.Fill = new SolidColorBrush(t.Attention ? Visuals.Hex(0xff9f0a) : t.Running ? Visuals.Hex(0x30d158) : Windows.UI.Color.FromArgb(0x40, fg.R, fg.G, fg.B));
        c.Hint.Text = index < 9 ? $"Ctrl+{index + 1}" : "";
        c.Hint.Foreground = WithAlpha(fg, 0x80);
        bool showClose = shown || c.Hover;
        c.Hint.Visibility = showClose ? Visibility.Collapsed : Visibility.Visible;
        c.Close.Visibility = showClose ? Visibility.Visible : Visibility.Collapsed;
        // Nút ×: rê chuột vào thì nền đỏ, dấu × trắng (như bản macOS).
        c.Close.Background = c.CloseHover ? Argb(0xE6, Visuals.Hex(Snap.Dark ? 0xff453au : 0xff3b30u)) : new SolidColorBrush(Colors.Transparent);
        c.Close.Foreground = c.CloseHover ? new SolidColorBrush(Colors.White) : WithAlpha(fg, 0xB3);
        ToolTipService.SetToolTip(c.Root, $"{t.DirLabel}\nCtrl+{index + 1}");
        ToolTipService.SetToolTip(c.Close, Tr("Đóng tab (Ctrl+W)", "Close tab (Ctrl+W)"));
    }


    /// <summary>
    /// Tab đang mở `active` chưa hiện ở ô nào (như Brain.selectTab): nó thay tab đang hiện trong ô của nhóm nó;
    /// không thuộc nhóm nào thì thay tab ở ô trước đó đang mở (hoặc ô của nút + vừa bấm) và vào nhóm của ô đó.
    /// </summary>
    void ReconcileActive(TabItem active)
    {
        if (_layout == null) return;
        var ls = LeavesOf(_layout).Where(x => _tabItems.Contains(x)).ToList();
        if (ls.Count == 0) return;
        var grp = _groups.Find(g => g.Contains(active));
        var shown = grp?.Find(x => ls.Contains(x));
        if (shown != null)
        {
            _layout = Replacing(_layout, shown, new PaneLeaf(active));
            _layoutVer++;
            _newBeside = null;
            return;
        }
        foreach (var g in _groups) g.Remove(active);
        bool beside = _newBeside != null && ls.Contains(_newBeside);
        var old = beside ? _newBeside! : _lastActive != null && ls.Contains(_lastActive) ? _lastActive : ls[0];
        _layout = Replacing(_layout, old, new PaneLeaf(active));
        var og = _groups.Find(g => g.Contains(old));
        if (og == null) _groups.Add(new List<TabItem> { old, active });
        else if (beside) og.Insert(og.IndexOf(old) + 1, active);
        else og.Add(active);
        _layoutVer++;
        _newBeside = null;
    }

    /// <summary>Gọi cuối mỗi lần Update(), sau UpdateTabs: giữ bố cục khớp với các tab, cập nhật nội dung từng ô, báo engine các tab đang hiện.</summary>
    void SyncLayout()
    {
        var s = Snap;
        if (s.Tabs.Count == 0 || _tabItems.Count != s.Tabs.Count) return;
        RestoreLayoutOnce();
        int ai = Math.Clamp(s.ActiveTab, 0, _tabItems.Count - 1);
        var active = _tabItems[ai];

        if (_panes.Count > _tabItems.Count || _panes.Keys.Any(k => !_tabItems.Contains(k)))
            foreach (var k in _panes.Keys.Where(k => !_tabItems.Contains(k)).ToList()) DropPane(k);

        if (_layout != null)
        {
            // Tab đang mở (chọn bằng Ctrl+số, tab mới…) chưa hiện ở ô nào: thay tab đang hiện trong ô của nhóm nó (như Brain.selectTab).
            if (!_noReconcile && !LeavesOf(_layout).Contains(active)) ReconcileActive(active);
            NormalizeLayout();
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
            StylePane(p, split, i == ai);
            bool idle = i < s.Tabs.Count && !s.Tabs[i].Running;
            p.ManualRow.Visibility = idle ? Visibility.Visible : Visibility.Collapsed;
            p.Manual.PlaceholderText = Tr("Enter để mở terminal, gõ lệnh bất kỳ rồi Enter để chạy, hoặc “open claude” / “open kiro”…", "Press Enter to open a terminal, type any command and Enter to run it, or “open claude” / “open kiro”…");
            // Số cột, số hàng vừa khung: engine đổi cỡ PTY theo cỡ chữ / cỡ ô.
            Native.jb_set_tab_size(E, i, p.Term.Cols, p.Term.Rows);
        }

        SyncPaneBars();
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
        // Chưa có phiên: focus vào ô nhập của tab (con trỏ nháy ở đó), không vào vùng chữ.
        bool idle = !Snap.SessionRunning;
        if (at != _focusTerm || idle != _focusIdle) { _focusTerm = at; _focusIdle = idle; _needFocus = true; }
        if (_needFocus && at != null)
        {
            UIElement target = idle && ActiveItem is { } it && _panes.TryGetValue(it, out var p) ? p.Manual : at;
            _needFocus = !target.Focus(FocusState.Programmatic);
        }
    }

    // ---------- Kéo tab trên thanh tab của ô ----------
    void ChipPressed(object sender, PointerRoutedEventArgs e)
    {
        var c = _chips.Values.FirstOrDefault(x => ReferenceEquals(x.Root, sender));
        var pt = e.GetCurrentPoint(Root);
        if (c == null || !pt.Properties.IsLeftButtonPressed) return;
        _chipDrag = new PaneChipDrag { Chip = c, PressX = pt.Position.X, PressY = pt.Position.Y };
        c.Root.CapturePointer(e.Pointer);
    }

    /// <summary>
    /// Kéo ngang trên thanh tab của ô: đổi chỗ trong nhóm (qua giữa tab bên cạnh thì đổi, không lắc qua lại ở mép).
    /// Kéo xuống / ra xa (hơn 28 px, hoặc còn hơn 14 px khi đã vào chế độ thả): thả vào ô để chia lại hoặc chuyển ô.
    /// </summary>
    void ChipMoved(object sender, PointerRoutedEventArgs e)
    {
        if (_chipDrag is not { } d) return;
        var pt = e.GetCurrentPoint(Root).Position;
        double dx = pt.X - d.PressX, dy = pt.Y - d.PressY;
        if (!d.Started)
        {
            if (Math.Sqrt(dx * dx + dy * dy) < TabDragStart) return;
            d.Started = true;
        }
        double away = Math.Abs(dy);
        if (away > TabDockAway || (d.Docking && away > TabDockBack))
        {
            d.Docking = true;
            ShowDock(d.Chip.Item, pt);
            return;
        }
        if (d.Docking) { d.Docking = false; HideDock(); }
        if (d.Chip.Root.Parent is not Canvas bar) return;
        double x = e.GetCurrentPoint(bar).Position.X;
        foreach (var other in GroupOf(d.Chip.Item).ToList())
        {
            if (other == d.Chip.Item || !_chips.TryGetValue(other, out var oc)) continue;
            if (x > oc.Left + oc.Width * 0.25 && x < oc.Left + oc.Width * 0.75)
            {
                MoveInGroup(d.Chip.Item, other);
                SyncPaneBars();
                break;
            }
        }
    }

    void ChipReleased(object sender, PointerRoutedEventArgs e)
    {
        // Bấm (chưa kéo) hoặc kéo xong: tab đó thành tab đang mở của ô, trừ khi đã thả vào một ô (DockTab đã chọn).
        var d = _chipDrag;
        _chipDrag = null;
        ((UIElement)sender).ReleasePointerCapture(e.Pointer);
        HideDock();
        if (d == null) return;
        bool docked = false;
        if (d is { Started: true, Docking: true }) docked = FinishDock(d.Chip.Item, e.GetCurrentPoint(Root).Position);
        if (!docked)
        {
            SelectItem(d.Chip.Item);
            LayoutChanged();
        }
        _needFocus = true;
    }

    void EndChipDrag()
    {
        if (_chipDrag == null) return;
        _chipDrag = null;
        HideDock();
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
            // Chính tab đang kéo đang hiện ở ô này: thả vào một cạnh thì nó sang cạnh đó, tab kế bên trong nhóm (hoặc cạnh thanh tab) lấp phần còn lại.
            var target = it;
            if (it == dragged)
            {
                if (SplitPartner(dragged) is not { } partner) return null;
                target = partner;
            }
            double fx = (pt.X - origin.X) / w, fy = (pt.Y - origin.Y) / h;
            double m = Math.Min(Math.Min(fx, 1 - fx), Math.Min(fy, 1 - fy));
            DockEdge edge;
            // Thả lên thanh tab của ô (28 px trên cùng) = vào nhóm của ô đó, như thả vào giữa.
            if (m > 0.3 || (_layout != null && pt.Y - origin.Y < PaneBarH)) edge = DockEdge.Center;
            else if (m == fx) edge = DockEdge.Left;
            else if (m == 1 - fx) edge = DockEdge.Right;
            else if (m == fy) edge = DockEdge.Top;
            else edge = DockEdge.Bottom;
            if (it == dragged && edge == DockEdge.Center) return null;   // thả giữa: vẫn như cũ
            var preview = edge switch
            {
                DockEdge.Left => new Rect(origin.X, origin.Y, w / 2, h),
                DockEdge.Right => new Rect(origin.X + w / 2, origin.Y, w / 2, h),
                DockEdge.Top => new Rect(origin.X, origin.Y, w, h / 2),
                DockEdge.Bottom => new Rect(origin.X, origin.Y + h / 2, w, h / 2),
                _ => new Rect(origin.X, origin.Y, w, h),
            };
            return new DockHit { Target = target, Edge = edge, Preview = preview };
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
        // Chính tab đang mở chỉ chia được khi có tab kế bên để lấp phần còn lại.
        bool canSplit = _tabItems.IndexOf(it) != Snap.ActiveTab || SplitPartner(it) != null;
        var menu = new MenuFlyout();
        var right = new MenuFlyoutItem { Text = Tr("Chia sang phải", "Split Right"), IsEnabled = canSplit };
        right.Click += (_, _) => SplitTab(it, DockEdge.Right);
        var down = new MenuFlyoutItem { Text = Tr("Chia xuống dưới", "Split Down"), IsEnabled = canSplit };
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
