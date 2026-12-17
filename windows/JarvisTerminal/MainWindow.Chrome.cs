using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Foundation;
using Windows.Graphics;

namespace JarvisTerminal;

// Phần MainWindow cho: ẩn / hiện header + footer (Ctrl+Shift+H, nhớ trạng thái), kéo cửa sổ ở các vùng trống, bấm đúp để bật / tắt toàn màn hình.
public sealed partial class MainWindow
{
    bool _chromeHidden;
    InputNonClientPointerSource? _nonClient;
    string _dragSig = "";
    // Phải giữ delegate trong field, nếu không GC thu mất trong khi Windows còn gọi lại.
    Native.SubclassProc? _captionProc;

    // Trạng thái giao diện chỉ của bản Windows (không nằm trong backend). App không đóng gói MSIX nên không dùng được
    // ApplicationData.Current.LocalSettings (ném lỗi khi không có package identity): lưu một file nhỏ trong %LocalAppData%.
    static string UiStateFile => System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "JarvisTerminal", "ui-state.txt");

    /// <summary>Gọi từ constructor, sau InitializeComponent.</summary>
    void InitChrome()
    {
        try
        {
            if (File.Exists(UiStateFile)) _chromeHidden = File.ReadAllText(UiStateFile).Contains("hide_chrome=1");
        }
        catch (Exception)
        {
            // Không đọc được: để header và footer hiện.
        }
        ApplyChrome();

        // Vùng trống bên phải các tab cũng kéo được cửa sổ; Canvas không nền thì không nhận chuột nên đặt nền trong suốt.
        TabBar.Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.Transparent);
        TabBar.DoubleTapped += (_, e) =>
        {
            // Chỉ bấm đúp vào chỗ trống, không phải vào một tab.
            if (!ReferenceEquals(e.OriginalSource, TabBar)) return;
            e.Handled = true;
            ToggleFullScreen();
        };
        Root.LayoutUpdated += (_, _) => UpdateDragRegions();
        // Vào / ra toàn màn hình thì nút hệ thống ở góc trên phải mất / hiện: đặt lại chỗ cho hai nút nhỏ.
        AppWindow.Changed += (_, a) =>
        {
            if (a.DidPresenterChange || a.DidSizeChange) DispatcherQueue.TryEnqueue(UpdateChromeInsets);
        };
        InstallCaptionDoubleClick();
    }

    /// <summary>Bật / tắt toàn màn hình (F11, bấm đúp vào vùng kéo cửa sổ).</summary>
    void ToggleFullScreen()
    {
        bool full = AppWindow.Presenter.Kind == AppWindowPresenterKind.FullScreen;
        AppWindow.SetPresenter(full ? AppWindowPresenterKind.Overlapped : AppWindowPresenterKind.FullScreen);
        _needFocus = true;
    }

    void ToggleChrome() => SetChromeHidden(!_chromeHidden);

    void SetChromeHidden(bool hidden)
    {
        if (_chromeHidden == hidden) return;
        _chromeHidden = hidden;
        try
        {
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(UiStateFile)!);
            File.WriteAllText(UiStateFile, $"hide_chrome={(hidden ? 1 : 0)}\n");
        }
        catch (Exception)
        {
            // Không ghi được: lần sau mở lại về mặc định.
        }
        ApplyChrome();
        _needFocus = true;
    }

    void HideChromeButton_Click(object sender, RoutedEventArgs e) => SetChromeHidden(true);

    void ShowChromeButton_Click(object sender, RoutedEventArgs e) => SetChromeHidden(false);

    void FloatFilesButton_Click(object sender, RoutedEventArgs e)
    {
        FilesButton.IsChecked = FloatFilesButton.IsChecked;
        FilesButton_Click(FilesButton, null!);
    }

    void DragArea_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        e.Handled = true;
        ToggleFullScreen();
    }

    /// <summary>Ẩn: bỏ header và footer, lề 8 px, hai nút nhỏ 28 px ở góc trên phải. Hiện: bố cục thường.</summary>
    void ApplyChrome()
    {
        bool h = _chromeHidden;
        TopBar.Visibility = BottomRow.Visibility = h ? Visibility.Collapsed : Visibility.Visible;
        FloatBar.Visibility = h ? Visibility.Visible : Visibility.Collapsed;
        // Hàng header / footer đã ẩn thì không để lại khoảng cách hàng (RowSpacing) và lề âm của khung terminal.
        MainGrid.RowSpacing = h ? 0 : 8;
        MainGrid.Padding = h ? new Thickness(8, 8, 8, 8) : new Thickness(16, 0, 16, 10);
        TermArea.Margin = h ? new Thickness(0) : new Thickness(0, -8, 0, 0);
        UpdateChromeInsets();
        _dragSig = "";
        UpdateDragRegions();
    }

    /// <summary>Hai nút nhỏ nằm ngay bên trái nút hệ thống (thu nhỏ / phóng to / đóng); thanh tab chừa chỗ cho chúng.</summary>
    void UpdateChromeInsets()
    {
        if (!_chromeHidden) { TabBar.Margin = new Thickness(6, 0, 6, 0); return; }
        double scale = Math.Max(1, Native.GetDpiForWindow(Hwnd) / 96.0);
        bool full = AppWindow.Presenter.Kind == AppWindowPresenterKind.FullScreen;
        double caption = full ? 0 : AppWindow.TitleBar.RightInset / scale;
        if (!full && caption <= 0) caption = 138;
        FloatBar.Margin = new Thickness(0, 12, caption + 8, 0);
        // Hai nút 28 + khoảng cách 8 + lề 8 phía trái nút.
        TabBar.Margin = new Thickness(6, 0, 6 + caption + 8 + 28 + 8 + 28 + 8, 0);
    }

    void UpdateChrome(Snapshot s)
    {
        ToolTipService.SetToolTip(HideChromeButton, Tr("Ẩn header và footer để có thêm chỗ làm việc (Ctrl+Shift+H)", "Hide header and footer for more room (Ctrl+Shift+H)"));
        ToolTipService.SetToolTip(ShowChromeButton, Tr("Hiện header và footer (Ctrl+Shift+H)", "Show header and footer (Ctrl+Shift+H)"));
        ToolTipService.SetToolTip(FloatFilesButton, Tr("Duyệt file trong thư mục làm việc", "Browse files in the working folder"));
    }

    // ---------- Kéo cửa sổ ----------
    /// <summary>
    /// Vùng kéo cửa sổ (Caption) ngoài vùng của SetTitleBar: phần trống của header, và phần trống bên phải các tab
    /// (khi header ẩn đó là dải trên cùng của cửa sổ). Nút và tab nằm ngoài các vùng này nên vẫn bấm được.
    /// </summary>
    void UpdateDragRegions()
    {
        if (Root.XamlRoot == null) return;
        double scale = Root.XamlRoot.RasterizationScale;
        var rects = new List<RectInt32>();

        void Add(FrameworkElement el, double fromX)
        {
            if (el.Visibility != Visibility.Visible || el.ActualWidth <= 0 || el.ActualHeight <= 0) return;
            double w = el.ActualWidth - fromX;
            if (w < 4) return;
            var p = el.TransformToVisual(Root).TransformPoint(new Point(fromX, 0));
            rects.Add(new RectInt32((int)Math.Round(p.X * scale), (int)Math.Round(p.Y * scale), (int)Math.Round(w * scale), (int)Math.Round(el.ActualHeight * scale)));
        }

        if (!_chromeHidden) Add(DragArea, 0);
        double tabsEnd = _tabAdd == null ? 0 : Canvas.GetLeft(_tabAdd) + TabPlus + 4;
        Add(TabBar, tabsEnd);

        string sig = string.Join(";", rects.Select(r => $"{r.X},{r.Y},{r.Width},{r.Height}"));
        if (sig == _dragSig) return;
        _dragSig = sig;
        _nonClient ??= InputNonClientPointerSource.GetForWindowId(AppWindow.Id);
        _nonClient.SetRegionRects(NonClientRegionKind.Caption, rects.ToArray());
    }

    /// <summary>
    /// Vùng Caption do hệ thống giữ nên XAML không nhận DoubleTapped ở đó (mặc định hệ thống phóng to / thu cửa sổ):
    /// bắt WM_NCLBUTTONDBLCLK trên HTCAPTION ở mức cửa sổ rồi bật / tắt toàn màn hình thay vào đó.
    /// </summary>
    void InstallCaptionDoubleClick()
    {
        const uint WM_NCLBUTTONDBLCLK = 0x00A3;
        const long HTCAPTION = 2;
        _captionProc = (hwnd, msg, wParam, lParam, id, data) =>
        {
            if (msg == WM_NCLBUTTONDBLCLK && wParam.ToInt64() == HTCAPTION)
            {
                DispatcherQueue.TryEnqueue(ToggleFullScreen);
                return IntPtr.Zero;
            }
            return Native.DefSubclassProc(hwnd, msg, wParam, lParam);
        };
        Native.SetWindowSubclass(Hwnd, _captionProc, (UIntPtr)1, UIntPtr.Zero);
    }
}
