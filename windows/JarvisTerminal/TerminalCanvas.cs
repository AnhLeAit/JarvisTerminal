using System.Numerics;
using System.Text;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Text;
using Microsoft.Graphics.Canvas.UI.Xaml;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;
using Windows.UI;

namespace JarvisTerminal;

/// <summary>
/// Khung terminal tự vẽ theo lưới ô bằng Win2D (như Windows Terminal): màu, chữ đậm / nghiêng / gạch chân,
/// con trỏ, cuộn, kéo chọn chữ và sao chép. Bấm một lần = đưa con trỏ soạn thảo tới đó (như bản macOS).
/// Phím: Ctrl+C sao chép khi đang chọn chữ (không chọn thì gửi ^C), Ctrl+V dán.
/// </summary>
public sealed class TerminalCanvas : Grid
{
    public readonly CanvasControl Canvas = new();
    public Func<int, bool, bool>? OnNamedKey;          // mã phím (xem Native.jb_key_named), shift
    public Func<string, bool, bool, bool>? OnText;      // chữ, ctrl, alt
    public Action<string>? OnPaste;
    public Action<IReadOnlyList<string>>? OnPasteFiles;   // đường dẫn file đang nằm trong clipboard
    public Action<int, int>? OnClick;                   // dòng, cột ô
    public Action<int, int, int, int>? OnCutRange;      // như OnCut cho vùng chọn nhiều dòng: dòng + cột đầu, dòng + cột cuối (không gồm)
    public Action<int, int, int>? OnCut;                // Ctrl+X: dòng, cột ô đầu, cột ô cuối (không gồm) của phần chọn cần xoá khỏi dòng lệnh
    /// <summary>Lăn chuột n nấc (dương = lên): true nếu chương trình trong terminal đang bắt chuột và đã nhận. 0 = chỉ hỏi.</summary>
    public Func<int, bool>? OnWheel;
    int _wheelAccum;
    public Action<float>? OnZoomBy;                     // hệ số phóng / thu chữ (Ctrl +/-, Ctrl+cuộn, chụm touchpad)
    public Action? OnZoomReset;                         // Ctrl+0
    public Action? OnFocused;                           // ô nhận focus (bấm hoặc gõ vào ô): chia màn hình thì chọn tab của ô
    public Color Accent = Visuals.Hex(0x64d2ff);

    Snapshot? _s;
    List<List<RunView>> _rows = new();   // màn hình của ô này (tab đang chọn: Snapshot.Rows, tab khác: PaneView.Rows)
    CursorView? _cursor;
    float _font = 13, _cellW = 8, _cellH = 17;
    float _zoom = 1;             // hệ số phóng chữ từ cài đặt, nhân với cỡ chữ tự co theo bề ngang
    int _scroll;                 // số dòng đã cuộn lên khỏi đáy
    (int row, int col)? _selA, _selB;
    (int row, int col)? _kbAnchor;   // Shift + ←/→/Home/End: ô con trỏ lúc bắt đầu chọn; vùng chọn là từ đó tới con trỏ thật
    Vector2 _pressAt;
    bool _pressed;
    char _highSurrogate;
    string _fontFamily = "Consolas";
    const float Pad = 14;

    public TerminalCanvas()
    {
        IsTabStop = true;
        AllowFocusOnInteraction = true;
        UseSystemFocusVisuals = false;
        Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.Transparent);
        Children.Add(Canvas);
        Canvas.ClearColor = Microsoft.UI.Colors.Transparent;
        Canvas.Draw += (_, e) => Draw(e.DrawingSession);
        foreach (var f in new[] { "Cascadia Mono", "Cascadia Code", "Consolas" })
            if (CanvasTextFormat.GetSystemFontFamilies().Contains(f)) { _fontFamily = f; break; }

        GotFocus += (_, _) =>
        {
            Canvas.Invalidate();
            // Chỉ khi người dùng bấm / Tab vào ô; focus do code đặt (Programmatic) không được chọn lại tab.
            if (FocusState is FocusState.Pointer or FocusState.Keyboard) OnFocused?.Invoke();
        };
        LostFocus += (_, _) => Canvas.Invalidate();
        PreviewKeyDown += OnKeyDown;
        CharacterReceived += OnCharacter;
        PointerPressed += (_, e) =>
        {
            Focus(FocusState.Pointer);
            var pt = e.GetCurrentPoint(this);
            if (!pt.Properties.IsLeftButtonPressed) return;
            _pressed = true;
            _kbAnchor = null;
            _pressAt = pt.Position.ToVector2();
            _selA = _selB = CellAt(_pressAt);
            CapturePointer(e.Pointer);
            Canvas.Invalidate();
        };
        PointerMoved += (_, e) =>
        {
            if (!_pressed) return;
            _selB = CellAt(e.GetCurrentPoint(this).Position.ToVector2());
            Canvas.Invalidate();
        };
        PointerReleased += (_, e) =>
        {
            if (!_pressed) return;
            _pressed = false;
            ReleasePointerCapture(e.Pointer);
            var at = e.GetCurrentPoint(this).Position.ToVector2();
            bool moved = Vector2.Distance(at, _pressAt) > 4;
            var mods = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift) | InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control);
            if (!moved)
            {
                _selA = _selB = null;
                if (!mods.HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down) && CellAt(at) is { } cell) OnClick?.Invoke(cell.row, cell.col);
            }
            Canvas.Invalidate();
        };
        PointerWheelChanged += (_, e) =>
        {
            int d = e.GetCurrentPoint(this).Properties.MouseWheelDelta;
            // Ctrl + cuộn (cũng là cách touchpad chính xác gửi cử chỉ chụm): phóng thu chữ.
            if (InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down))
            {
                OnZoomBy?.Invoke(MathF.Pow(1.1f, d / 120f));
                e.Handled = true;
                return;
            }
            // Chương trình đang bắt chuột (Claude Code ở màn hình phụ, vim, less…): gửi lăn chuột vào nó để nó tự cuộn.
            // Giữ Shift: luôn cuộn lịch sử của terminal.
            if (!InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down)
                && OnWheel?.Invoke(0) == true)
            {
                _wheelAccum += d;
                int n = _wheelAccum / 120;   // 120 = một nấc
                if (n != 0 && OnWheel(n)) _wheelAccum -= n * 120;
                e.Handled = true;
                return;
            }
            _wheelAccum = 0;
            int rows = _rows.Count;
            _scroll = Math.Clamp(_scroll + (d > 0 ? 3 : -3), 0, Math.Max(0, rows - VisibleRows));
            Canvas.Invalidate();
            e.Handled = true;
        };
        RightTapped += (_, e) =>
        {
            var menu = new MenuFlyout();
            var copy = new MenuFlyoutItem { Text = Lang == "vi" ? "Sao chép" : "Copy", IsEnabled = SelectedText().Length > 0 };
            copy.Click += (_, _) => CopySelection();
            var paste = new MenuFlyoutItem { Text = Lang == "vi" ? "Dán" : "Paste" };
            paste.Click += async (_, _) => await PasteClipboard();
            menu.Items.Add(copy);
            menu.Items.Add(paste);
            menu.ShowAt(this, e.GetPosition(this));
        };
        SizeChanged += (_, _) => { Fit(); Canvas.Invalidate(); };
    }

    string Lang => _s?.Settings.Lang ?? "vi";

    /// <summary>Số cột vừa khung ở cỡ chữ hiện tại (đổi cỡ chữ thì số ký tự mỗi dòng đổi theo).</summary>
    public int Cols => _cellW > 0 && ActualWidth > 0 ? Math.Clamp((int)Math.Floor((ActualWidth - Pad * 2) / _cellW), 20, 500) : 110;

    int VisibleRows => Math.Max(1, (int)((ActualHeight - Pad * 2) / _cellH));

    /// <summary>Số hàng vừa khung (gửi cho PTY): chương trình dùng cả màn hình (Claude Code ở màn hình phụ, vim…) vẽ vừa khung.</summary>
    public int Rows => _cellH > 0 && ActualHeight > 0 ? Math.Clamp(VisibleRows, 8, 300) : 50;

    int FirstRow => Math.Max(0, _rows.Count - VisibleRows - _scroll);

    /// <summary>Co chữ để vừa 110 cột, trong khoảng 8–15 px (như bản macOS).</summary>
    void Fit()
    {
        float w = (float)ActualWidth;
        if (w <= 0) return;
        _font = Math.Clamp((w - 28) / (110 * 0.602f), 8, 15) * _zoom;
        using var fmt = Format(false, false);
        using var layout = new CanvasTextLayout(CanvasDevice.GetSharedDevice(), "MMMMMMMMMM", fmt, 1000, 100);
        _cellW = (float)layout.LayoutBounds.Width / 10;
        _cellH = (float)Math.Ceiling(_font * 1.3);
    }

    CanvasTextFormat Format(bool bold, bool italic) => new()
    {
        FontFamily = _fontFamily,
        FontSize = _font,
        FontWeight = bold ? Microsoft.UI.Text.FontWeights.Bold : Microsoft.UI.Text.FontWeights.Normal,
        FontStyle = italic ? Windows.UI.Text.FontStyle.Italic : Windows.UI.Text.FontStyle.Normal,
        WordWrapping = CanvasWordWrapping.NoWrap,
        VerticalAlignment = CanvasVerticalAlignment.Top,
    };

    (int row, int col)? CellAt(Vector2 p)
    {
        if (_s == null || _rows.Count == 0) return null;
        int row = FirstRow + (int)((p.Y - Pad) / _cellH);
        if (row < 0 || row >= _rows.Count) return null;
        int col = Math.Max(0, (int)Math.Round((p.X - Pad) / _cellW - 0.3));
        return (row, col);
    }

    /// <summary>Tab đang chọn: màn hình lấy từ chính snapshot.</summary>
    public void Update(Snapshot s) => Update(s, s.Rows, s.Cursor);

    /// <summary>Một ô (có thể là tab không được chọn): `rows` / `cursor` là màn hình của tab của ô, phần còn lại lấy từ snapshot.</summary>
    public void Update(Snapshot s, List<List<RunView>> rows, CursorView? cursor)
    {
        bool grew = _s != null && rows.Count != _rows.Count;
        _s = s;
        _rows = rows;
        _cursor = cursor;
        SyncKbSelection();
        if (grew && _scroll > 0) _scroll = Math.Min(_scroll, Math.Max(0, rows.Count - VisibleRows));
        float zoom = Math.Clamp(s.Settings.TermZoom, 0.5f, 4f);
        if (Math.Abs(zoom - _zoom) > 0.001f) { _zoom = zoom; Fit(); }
        if (_font <= 0 || _cellW <= 0) Fit();
        Canvas.Invalidate();
    }

    // ---------- Vẽ ----------
    static bool IsWide(int cp) =>
        cp >= 0x1100 && (cp <= 0x115f || (cp >= 0x2e80 && cp <= 0xa4cf) || (cp >= 0xac00 && cp <= 0xd7a3) || (cp >= 0xf900 && cp <= 0xfaff)
            || (cp >= 0xfe30 && cp <= 0xfe4f) || (cp >= 0xff00 && cp <= 0xff60) || (cp >= 0xffe0 && cp <= 0xffe6) || cp >= 0x1f300);

    /// <summary>Từng ký tự của một đoạn kèm cột ô của nó.</summary>
    static IEnumerable<(string ch, int col)> Cells(RunView r)
    {
        int col = r.Col;
        var e = System.Globalization.StringInfo.GetTextElementEnumerator(r.Text);
        while (e.MoveNext())
        {
            string ch = e.GetTextElement();
            yield return (ch, col);
            col += IsWide(char.ConvertToUtf32(ch, 0)) ? 2 : 1;
        }
    }

    void Draw(CanvasDrawingSession ds)
    {
        var s = _s;
        if (s == null) return;
        var defFg = s.Dark ? Color.FromArgb(255, 235, 235, 235) : Color.FromArgb(255, 20, 20, 20);
        if (_rows.Count == 0)
        {
            using var hint = Format(false, false);
            hint.WordWrapping = CanvasWordWrapping.Wrap;
            ds.DrawText(s.Hint, new Windows.Foundation.Rect(Pad, Pad, Math.Max(10, ActualWidth - Pad * 2), Math.Max(10, ActualHeight - Pad * 2)), Color.FromArgb(115, defFg.R, defFg.G, defFg.B), hint);
            return;
        }
        int first = FirstRow, last = Math.Min(_rows.Count, first + VisibleRows + 1);
        using var regular = Format(false, false);
        using var bold = Format(true, false);
        using var italic = Format(false, true);
        using var boldItalic = Format(true, true);
        var sel = SelectionRange();

        for (int ri = first; ri < last; ri++)
        {
            float y = Pad + (ri - first) * _cellH;
            var row = _rows[ri];
            // Nền
            foreach (var r in row)
                if (r.Bg is uint bg)
                    ds.FillRectangle(Pad + r.Col * _cellW, y, r.Cols * _cellW, _cellH, Visuals.Hex(bg));
            // Vùng chọn
            if (sel is { } range && ri >= range.Item1.Item1 && ri <= range.Item2.Item1)
            {
                var ((ar, ac), (br, bc)) = range;
                int from = ri == ar ? ac : 0, to = ri == br ? bc : 400;
                ds.FillRectangle(Pad + from * _cellW, y, Math.Max(1, to - from + 1) * _cellW, _cellH, Color.FromArgb(90, Accent.R, Accent.G, Accent.B));
            }
            // Con trỏ
            if (_cursor is { } cur && cur.Row == ri && FocusState != FocusState.Unfocused)
                ds.FillRectangle(Pad + cur.Col * _cellW, y, _cellW, _cellH, Color.FromArgb(220, Accent.R, Accent.G, Accent.B));
            // Chữ
            foreach (var r in row)
            {
                var fmt = r.Bold ? (r.Italic ? boldItalic : bold) : r.Italic ? italic : regular;
                var fg = Visuals.Hex(r.Fg);
                bool grid = r.Cols == new System.Globalization.StringInfo(r.Text).LengthInTextElements;
                if (grid && r.Text.All(ch => ch < 0x2500 || ch > 0x259f))
                    ds.DrawText(r.Text, Pad + r.Col * _cellW, y, fg, fmt);
                else
                    // Ký tự rộng / ký tự vẽ khung: đặt từng ký tự đúng ô để lưới không lệch.
                    foreach (var (ch, col) in Cells(r))
                        if (ch != " ") ds.DrawText(ch, Pad + col * _cellW, y, fg, fmt);
                if (r.Underline)
                    ds.DrawLine(Pad + r.Col * _cellW, y + _cellH - 2, Pad + (r.Col + r.Cols) * _cellW, y + _cellH - 2, fg, 1);
            }
        }
    }

    // ---------- Chọn / sao chép ----------
    ((int, int), (int, int))? SelectionRange()
    {
        if (_selA is not { } a || _selB is not { } b || (a == b && _kbAnchor == null)) return null;
        return (a.row < b.row || (a.row == b.row && a.col <= b.col)) ? (a, b) : (b, a);
    }

    string SelectedText()
    {
        if (_s == null || SelectionRange() is not { } range) return "";
        var ((ar, ac), (br, bc)) = range;
        var sb = new StringBuilder();
        for (int ri = ar; ri <= br && ri < _rows.Count; ri++)
        {
            var line = new SortedDictionary<int, string>();
            foreach (var r in _rows[ri])
                foreach (var (ch, col) in Cells(r)) line[col] = ch;
            int from = ri == ar ? ac : 0, to = ri == br ? bc : int.MaxValue;
            var text = new StringBuilder();
            int w = from;
            foreach (var (col, ch) in line)
            {
                if (col < from || col > to) continue;
                while (w < col) { text.Append(' '); w++; }
                text.Append(ch);
                w = col + 1;
            }
            sb.Append(text.ToString().TrimEnd());
            if (ri < br) sb.Append("\r\n");
        }
        return sb.ToString();
    }

    void CopySelection()
    {
        var t = SelectedText();
        if (t.Length == 0) return;
        var dp = new DataPackage();
        dp.SetText(t);
        Clipboard.SetContent(dp);
        _selA = _selB = null;
        _kbAnchor = null;
        Canvas.Invalidate();
    }

    /// <summary>Tô vùng từ điểm bắt đầu tới con trỏ thật (ô cuối của vùng chọn là ô tính cả, nên trừ 1 ở đầu bên phải).</summary>
    void SyncKbSelection()
    {
        if (_kbAnchor is not { } a || _cursor is not { } c) return;
        var cur = (c.Row, c.Col);
        if (cur == a) { _selA = _selB = null; return; }
        var (lo, hi) = (a.row < cur.Item1 || (a.row == cur.Item1 && a.col <= cur.Item2)) ? (a, cur) : (cur, a);
        _selA = lo;
        _selB = (hi.Item1, Math.Max(0, hi.Item2 - 1));
    }

    /// <summary>Đang chọn bằng Shift trên một dòng: xoá vùng chọn khỏi dòng lệnh (gõ chữ / dán sẽ thay vào chỗ đó).</summary>
    bool CutKbSelection()
    {
        if (_kbAnchor == null || SelectionRange() is not { } ks) return false;
        _selA = _selB = null; _kbAnchor = null;
        CutRange(ks);
        Canvas.Invalidate();
        return true;
    }

    /// <summary>Xoá vùng chọn khỏi dòng lệnh: một dòng thì xoá phần đó, nhiều dòng thì xoá hết cả các dòng trong ô nhập.</summary>
    void CutRange(((int, int), (int, int)) r)
    {
        var ((ar, ac), (br, bc)) = r;
        if (ar == br) OnCut?.Invoke(ar, ac, bc + 1);
        else OnCutRange?.Invoke(ar, ac, br, bc + 1);
    }

    /// <summary>Số lần ←/→ để con trỏ thật tới đầu (left) hoặc cuối vùng chọn bằng Shift; 0 nếu đã ở đó hoặc không chọn được.</summary>
    int CollapseSteps(bool left)
    {
        if (SelectionRange() is not { } ks || ks.Item1.Item1 != ks.Item2.Item1 || _cursor is not { } c) return 0;
        int row = ks.Item1.Item1, from = ks.Item1.Item2, to = ks.Item2.Item2 + 1;
        if ((c.Col <= from) == left || row >= _rows.Count) return 0;
        int n = 0;
        foreach (var r in _rows[row])
            foreach (var (_, col) in Cells(r))
                if (col >= from && col < to) n++;
        return n;
    }

    async Task PasteClipboard()
    {
        CutKbSelection();
        var c = Clipboard.GetContent();
        // Clipboard có file (Explorer: Ctrl+C): dán đường dẫn thay vì chữ.
        if (c.Contains(StandardDataFormats.StorageItems))
        {
            try
            {
                var items = await c.GetStorageItemsAsync();
                var paths = items.Select(i => i.Path).Where(p => !string.IsNullOrEmpty(p)).ToList();
                if (paths.Count > 0) { OnPasteFiles?.Invoke(paths); return; }
            }
            catch (Exception)
            {
                // Không đọc được danh sách file: rơi xuống dán chữ.
            }
        }
        if (c.Contains(StandardDataFormats.Text)) OnPaste?.Invoke(await c.GetTextAsync());
    }

    // ---------- Phím ----------
    void OnKeyDown(object sender, KeyRoutedEventArgs e)
    {
        bool Down(VirtualKey k) => InputKeyboardSource.GetKeyStateForCurrentThread(k).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        bool ctrl = Down(VirtualKey.Control), shift = Down(VirtualKey.Shift), alt = Down(VirtualKey.Menu);
        int code = e.Key switch
        {
            VirtualKey.Up => 1, VirtualKey.Down => 2, VirtualKey.Left => 3, VirtualKey.Right => 4,
            VirtualKey.Home => 5, VirtualKey.End => 6, VirtualKey.PageUp => 7, VirtualKey.PageDown => 8,
            VirtualKey.Delete => 9, VirtualKey.Escape => 10, VirtualKey.Back => 11, VirtualKey.Enter => 12,
            VirtualKey.Tab => shift ? 14 : 13,
            _ => 0,
        };
        // Ctrl+←/→ về đầu / cuối dòng đang soạn (như ⌘←/→ trên macOS); thêm Shift thì chọn tới đó.
        bool lineJump = ctrl && !alt && e.Key is VirtualKey.Left or VirtualKey.Right;
        VirtualKey key = e.Key;
        // Ctrl+↑/↓ về đầu / cuối toàn bộ nội dung đang soạn (như ⌘↑/↓ trên macOS); thêm Shift thì chọn tới đó.
        bool docJump = ctrl && !alt && (e.Key == VirtualKey.Up || e.Key == VirtualKey.Down);
        if (docJump) { code = e.Key == VirtualKey.Up ? 15 : 16; ctrl = false; }
        if (lineJump) { key = e.Key == VirtualKey.Left ? VirtualKey.Home : VirtualKey.End; code = key == VirtualKey.Home ? 5 : 6; ctrl = false; }
        // Alt+←/→: nhảy theo từ (ESC b / ESC f như readline); thêm Shift thì chọn từng từ.
        bool wordJump = alt && !ctrl && e.Key is VirtualKey.Left or VirtualKey.Right;
        bool isModifier = e.Key is VirtualKey.Shift or VirtualKey.LeftShift or VirtualKey.RightShift
            or VirtualKey.Control or VirtualKey.LeftControl or VirtualKey.RightControl or VirtualKey.Menu or VirtualKey.LeftMenu or VirtualKey.RightMenu;
        if (shift && !ctrl && (!alt || wordJump) && key is VirtualKey.Left or VirtualKey.Right or VirtualKey.Up or VirtualKey.Down or VirtualKey.Home or VirtualKey.End)
        {
            // Shift + ←/→/↑/↓/Home/End: con trỏ thật di chuyển như thường, vùng từ chỗ bắt đầu tới con trỏ được chọn.
            if (_kbAnchor == null && _cursor is { } c0) _kbAnchor = (c0.Row, c0.Col);
            bool moved = wordJump ? OnText?.Invoke(e.Key == VirtualKey.Left ? "b" : "f", false, true) == true : OnNamedKey?.Invoke(code, true) == true;
            if (moved) { e.Handled = true; _scroll = 0; }
            return;
        }
        if (_kbAnchor != null && !isModifier)
        {
            // Đang chọn bằng bàn phím: Delete / Backspace xoá đúng vùng chọn (như Ctrl+X nhưng không copy).
            if (!shift && !ctrl && !alt && e.Key is VirtualKey.Delete or VirtualKey.Back && CutKbSelection())
            {
                e.Handled = true;
                return;
            }
            // ← / → khi đang chọn: bỏ chọn, con trỏ về đầu / cuối vùng chọn (không đi thêm một bước).
            if (!shift && !ctrl && !alt && e.Key is VirtualKey.Left or VirtualKey.Right && SelectionRange() is not null)
            {
                bool left = e.Key == VirtualKey.Left;
                int steps = CollapseSteps(left);
                _kbAnchor = null; _selA = _selB = null; Canvas.Invalidate();
                for (int i = 0; i < steps; i++) OnNamedKey?.Invoke(code, false);
                e.Handled = true;
                return;
            }
            // Gõ chữ khi đang chọn: xoá vùng chọn trước, chữ mới thay vào chỗ đó.
            int vk = (int)e.Key;
            bool typing = !ctrl && !alt && (vk is >= 48 and <= 57 or >= 65 and <= 90 or 32 or >= 96 and <= 111 or >= 186 and <= 192 or >= 219 and <= 222 or 229);
            if (typing) CutKbSelection();
            // Ctrl+C / Ctrl+X cần vùng chọn nên giữ lại; phím khác thì bỏ chọn.
            if (!(ctrl && e.Key is VirtualKey.C or VirtualKey.X)) { _kbAnchor = null; _selA = _selB = null; Canvas.Invalidate(); }
        }
        if (wordJump)
        {
            if (OnText?.Invoke(e.Key == VirtualKey.Left ? "b" : "f", false, true) == true) { e.Handled = true; _scroll = 0; }
            return;
        }
        if (code != 0)
        {
            if (OnNamedKey?.Invoke(code, shift) == true) { e.Handled = true; _scroll = 0; }
            return;
        }
        // Ctrl + / Ctrl - / Ctrl 0: cỡ chữ (như ⌘+ ⌘- ⌘0 trên macOS). Không đụng Alt để AltGr vẫn gõ được.
        if (ctrl && !alt)
        {
            int vk = (int)e.Key;
            if (vk == 187 || e.Key == VirtualKey.Add) { OnZoomBy?.Invoke(1.1f); e.Handled = true; return; }
            if (vk == 189 || e.Key == VirtualKey.Subtract) { OnZoomBy?.Invoke(1 / 1.1f); e.Handled = true; return; }
            if (e.Key == VirtualKey.Number0 || e.Key == VirtualKey.NumberPad0) { OnZoomReset?.Invoke(); e.Handled = true; return; }
        }
        // Ctrl+X khi đang chọn chữ trên một dòng: copy rồi xoá khỏi dòng lệnh (không chọn gì thì vẫn là mã ^X ở dưới).
        if (ctrl && !shift && !alt && e.Key == VirtualKey.X && SelectionRange() is { } sel && SelectedText().Length > 0)
        {
            CopySelection();
            CutRange(sel);
            e.Handled = true;
            return;
        }
        if (ctrl && e.Key == VirtualKey.C && (shift || SelectedText().Length > 0)) { CopySelection(); e.Handled = true; return; }
        if (ctrl && e.Key == VirtualKey.V) { _ = PasteClipboard(); e.Handled = true; return; }
        if (ctrl && e.Key >= VirtualKey.A && e.Key <= VirtualKey.Z)
        {
            string letter = ((char)('a' + (e.Key - VirtualKey.A))).ToString();
            if (OnText?.Invoke(letter, true, false) == true) { e.Handled = true; _scroll = 0; }
            return;
        }
        if (alt && e.Key >= VirtualKey.A && e.Key <= VirtualKey.Z)
        {
            string letter = ((char)('a' + (e.Key - VirtualKey.A))).ToString();
            if (OnText?.Invoke(letter, false, true) == true) e.Handled = true;
        }
    }

    /// <summary>Chữ đã qua bàn phím / bộ gõ (gồm tiếng Việt Telex / VNI của Windows và Unikey).</summary>
    void OnCharacter(UIElement sender, CharacterReceivedRoutedEventArgs e)
    {
        char c = e.Character;
        if (char.IsHighSurrogate(c)) { _highSurrogate = c; e.Handled = true; return; }
        string text = char.IsLowSurrogate(c) && _highSurrogate != 0 ? new string([_highSurrogate, c]) : c.ToString();
        _highSurrogate = '\0';
        if (char.IsControl(c)) return; // phím điều khiển đã xử lý ở KeyDown
        // Ctrl + - 0 là phím cỡ chữ (xử lý ở KeyDown), không gửi chữ vào CLI.
        if ((c is '+' or '=' or '-' or '0') && InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down)
            && !InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Menu).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down)) { e.Handled = true; return; }
        if (OnText?.Invoke(text, false, false) == true) { e.Handled = true; _scroll = 0; }
    }
}
