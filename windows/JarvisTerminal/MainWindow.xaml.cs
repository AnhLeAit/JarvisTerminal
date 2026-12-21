using System.Diagnostics;
using Microsoft.Graphics.Canvas.UI.Xaml;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.Storage.Pickers;
using Windows.UI.ViewManagement;

namespace JarvisTerminal;

public sealed partial class MainWindow : Window
{
    internal readonly Backend Engine = new();
    internal readonly Speech Speech = new();
    internal Snapshot Snap = new();
    readonly Visuals.Tint _tint = new();
    readonly DispatcherQueueTimer _timer;
    readonly UISettings _uiSettings = new();
    readonly Dictionary<int, double> _flashBirth = new();
    List<(FlashView f, double born)> _flashes = new();
    bool _updating;
    int _lastFocusTick = -1;
    string _helpSig = "", _theme = "";

    internal IntPtr E => Engine.Handle;
    internal IntPtr Hwnd => WinRT.Interop.WindowNative.GetWindowHandle(this);
    internal string Tr(string vi, string en) => Snap.Settings.Lang == "en" ? en : vi;

    public MainWindow()
    {
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(DragArea);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico"));
        // Bề rộng tối thiểu (DIP) để hàng nút dưới, Coffee là nút tròn, không bị cắt:
        // 5 nút tròn 32 (vô lăng, âm lượng, lệnh, trợ lý, Coffee) + cài đặt 32 = 6×32 = 192
        // + thư mục (đệm 12+12, icon 14, cách 8, nhãn tối đa 170) = 216
        // + VI/EN 2×36 + đệm 6 = 78 + 8 khoảng cách × 8 = 64 + lề Root 2×16 = 32  → 582;
        // cộng ~16 viền cửa sổ, làm tròn 620.
        const int MinWidthDip = 620, MinHeightDip = 480;
        double scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        if (AppWindow.Presenter is OverlappedPresenter op)
        {
            op.PreferredMinimumWidth = (int)Math.Ceiling(MinWidthDip * scale);
            op.PreferredMinimumHeight = (int)Math.Ceiling(MinHeightDip * scale);
        }
        AppWindow.Resize(new SizeInt32((int)Math.Ceiling(Math.Max(1000, MinWidthDip) * scale), (int)(800 * scale)));
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;

        Aurora.Draw += (s, e) => { _tint.Step(); Visuals.DrawAurora(e.DrawingSession, (float)s.ActualWidth, (float)s.ActualHeight, Snap.Dark, _tint); };
        Orb.Draw += (s, e) => Visuals.DrawOrb(e.DrawingSession, (float)s.ActualWidth, (float)s.ActualHeight, 44, _tint);
        Bars.Draw += (s, e) => Visuals.DrawBars(e.DrawingSession, (float)s.ActualWidth, (float)s.ActualHeight, _tint);
        Badges.Draw += (s, e) =>
        {
            foreach (var (f, born) in _flashes)
            {
                // Chia màn hình: giữa ô của tab nhận phím; chưa chia: giữa cả vùng terminal.
                var r = BadgeRect(f.Tab) ?? new Windows.Foundation.Rect(0, 0, s.ActualWidth, s.ActualHeight);
                e.DrawingSession.Transform = System.Numerics.Matrix3x2.CreateTranslation((float)r.X, (float)r.Y);
                Visuals.DrawBadge(e.DrawingSession, (float)r.Width, (float)r.Height, f.Label, f.Wide, _tint.Time - born, Snap.Dark);
            }
            e.DrawingSession.Transform = System.Numerics.Matrix3x2.Identity;
        };
        // Mỗi khung hình: vẽ lại các lớp chuyển động.
        CompositionTarget.Rendering += (_, _) =>
        {
            Aurora.Invalidate();
            Orb.Invalidate();
            Bars.Invalidate();
            if (_flashes.Count > 0) Badges.Invalidate();
        };

        InitExtras();
        InitChrome();
        // Phím tắt tab bắt ở gốc (pha tunneling) để chạy trước terminal: Ctrl+T / Ctrl+W nếu không sẽ thành mã điều khiển gửi vào CLI.
        Root.PreviewKeyDown += Root_PreviewKeyDown;
        CmdBox.PreviewKeyDown += CmdBox_PreviewKeyDown;

        Speech.Ended += () => DispatcherQueue.TryEnqueue(() => { Native.jb_speech_ended(E); Refresh(); });

        // Theme hệ thống.
        Native.jb_set_system_dark(E, SystemDark() ? 1 : 0);
        _uiSettings.ColorValuesChanged += (_, _) => DispatcherQueue.TryEnqueue(() => { Native.jb_set_system_dark(E, SystemDark() ? 1 : 0); Refresh(); });

        // Ctrl+, mở cửa sổ Cài đặt đầy đủ (như ⌘, trên bản macOS).
        var prefs = new KeyboardAccelerator { Modifiers = Windows.System.VirtualKeyModifiers.Control, Key = (Windows.System.VirtualKey)188 };
        prefs.Invoked += (_, e) => { e.Handled = true; SettingsWindow.Show(this); };
        Root.KeyboardAccelerators.Add(prefs);

        Closed += (_, _) =>
        {
            SettingsWindow.CloseIfOpen();
            AboutWindow.CloseIfOpen();
            HelpWindow.CloseIfOpen();
            _timer?.Stop();
            Speech.Stop();
            SaveSession(now: true);
            Native.jb_close_session(E);
            Engine.Dispose();
        };

        // Vòng lặp ~30 lần/giây.
        _timer = DispatcherQueue.CreateTimer();
        _timer.Interval = TimeSpan.FromMilliseconds(33);
        _timer.Tick += (_, _) => Refresh();
        _timer.Start();

        Engine.Tick();
        Update();
    }

    static bool SystemDark()
    {
        var bg = new UISettings().GetColorValue(UIColorType.Background);
        return bg.R + bg.G + bg.B < 382;
    }

    bool After(bool handled)
    {
        Refresh();
        return handled;
    }

    /// <summary>Chạy một nhịp của động cơ: việc cần làm hộ, rồi vẽ lại nếu có gì đổi.</summary>
    internal void Refresh()
    {
        bool changed = Engine.Tick();
        foreach (var a in Engine.TakeActions()) Handle(a);
        if (changed) Update();
        SaveSession();
        // Huy hiệu hết hạn
        if (_flashes.Count > 0 && _flashes.TrueForAll(x => _tint.Time - x.born > 1.1)) { _flashes.Clear(); Badges.Invalidate(); }
    }

    async void Handle(HostAction a)
    {
        switch (a.Kind)
        {
            case "speak":
                Speech.Speak(a.Text ?? "", a.Lang ?? "vi", a.Rate, a.Volume);
                break;
            case "stop_speaking":
                Speech.Stop();
                break;
            case "minimize":
                if (a.On)
                {
                    if (AppWindow.Presenter is OverlappedPresenter p) p.Minimize();
                }
                else
                {
                    // "Lại đây / on top": mang cửa sổ sang desktop đang dùng rồi đưa lên trên cùng (kể cả khi đang toàn màn hình).
                    if (AppWindow.Presenter is OverlappedPresenter p && p.State == OverlappedPresenterState.Minimized) p.Restore();
                    Native.BringToCurrentDesktop(Hwnd);
                    Activate();
                }
                break;
            case "fullscreen":
                AppWindow.SetPresenter(a.On ? AppWindowPresenterKind.FullScreen : AppWindowPresenterKind.Overlapped);
                break;
            case "pick_folder":
                var picker = new FolderPicker { SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
                picker.FileTypeFilter.Add("*");
                WinRT.Interop.InitializeWithWindow.Initialize(picker, Hwnd);
                var folder = await picker.PickSingleFolderAsync();
                if (folder != null) { Native.jb_set_work_dir(E, folder.Path); Refresh(); }
                break;
            case "sound":
                Native.MessageBeep(a.Name switch { "ping" => 0x40u, "done" => 0x0u, _ => 0x10u });
                break;
        }
    }

    void Update()
    {
        Snap = Engine.Snapshot();
        var s = Snap;
        _updating = true;

        _tint.Phase = s.Phase;
        StatusText.Text = s.Status;
        HeardText.Text = s.Heard;

        // Ô lệnh cho Jarvis ở hàng dưới chỉ hiện khi có phiên; lúc chưa có phiên, ô nhập nằm trong khung terminal của từng tab (xem PaneFor).
        CmdBox.PlaceholderText = Tr("Lệnh cho Jarvis: dừng, làm đi, trạng thái, gõ …, xuống 2 lần…", "Jarvis command: stop, do it, status, type …, down 2 times…");
        CmdPrompt.Visibility = CmdBox.Visibility = s.SessionRunning ? Visibility.Visible : Visibility.Collapsed;
        // Nút Tự duyệt (KeysPanel) luôn hiện như bản macOS: bật sẵn trước khi mở Kiro / Claude.
        QuitButton.Visibility = s.SessionRunning ? Visibility.Visible : Visibility.Collapsed;
        QuitButton.Content = Tr("✕ Thoát", "✕ Quit");
        ToolTipService.SetToolTip(QuitButton, Tr($"Đóng phiên {s.AgentTitle} và xoá terminal", $"Close the {s.AgentTitle} session and clear the terminal"));

        AlphaSlider.Value = s.Settings.TermAlpha;
        ToolTipService.SetToolTip(AlphaSlider, Tr("Độ trong suốt của terminal", "Terminal opacity"));
        var bg = s.Dark ? Colors.Black : Colors.White;
        // Cùng một brush với tab đang mở (xem UpdateTabs) nên tab luôn cùng màu nền với khung terminal.
        _panelBrush.Color = Windows.UI.Color.FromArgb((byte)(s.Settings.TermAlpha * 255), bg.R, bg.G, bg.B);
        Panel.Background = _panelBrush;

        FolderText.Text = s.WorkDirLabel;
        ToolTipService.SetToolTip(FolderButton, $"{s.Settings.WorkDir}\n{Tr("Chọn thư mục làm việc", "Choose working folder")}");

        double vol = s.Settings.Muted ? 0 : s.Settings.Volume;
        VolumeSlider.Value = vol;
        VolumePct.Text = $"{Math.Round(vol * 100)}%";
        VolumeIcon.Icon = vol <= 0.001 ? "speaker-slash" : vol < 0.34 ? "speaker-1" : vol < 0.67 ? "speaker-2" : "speaker-3";
        VolumeNote.Text = Tr("Chỉ giọng đọc của app", "App voice only");
        ToolTipService.SetToolTip(VolumeButton, Tr("Bấm: chỉnh âm lượng", "Click: volume"));
        ToolTipService.SetToolTip(MuteButton, Tr("Tắt tiếng", "Mute"));

        ViButton.IsChecked = s.Settings.Lang == "vi";
        EnButton.IsChecked = s.Settings.Lang == "en";
        ToolTipService.SetToolTip(HelpButton, Tr("Các lệnh", "Commands"));
        ToolTipService.SetToolTip(AgentsButton, Tr("Trợ lý AI", "AI agents"));
        ToolTipService.SetToolTip(SettingsButton, Tr("Cài đặt", "Settings"));
        ToolTipService.SetToolTip(CoffeeButton, Tr("Mời mình ly cà phê", "Buy me a coffee"));

        if (_theme != s.Settings.Theme)
        {
            _theme = s.Settings.Theme;
            Root.RequestedTheme = s.Settings.Theme switch { "dark" => ElementTheme.Dark, "light" => ElementTheme.Light, _ => ElementTheme.Default };
        }

        // Huy hiệu phím
        double now = _tint.Time;
        var list = new List<(FlashView, double)>();
        foreach (var f in s.Flashes)
        {
            if (!_flashBirth.TryGetValue(f.Id, out var born)) _flashBirth[f.Id] = born = now;
            list.Add((f, born));
        }
        // Chỉ giữ huy hiệu mới nhất khi phím đến liên tục (cái sau đè cái trước như bản macOS).
        if (list.Count > 1)
        {
            var last = list[^1];
            list = list.Where(x => now - x.Item2 > 0.3).Append(last).Distinct().ToList();
        }
        _flashes = list;
        Badges.Invalidate();

        RebuildHelp(s);
        UpdateTabs(s);
        SyncLayout();
        UpdateExtras(s);
        UpdateChrome(s);
        SettingsWindow.RefreshIfOpen();
        HelpWindow.RefreshIfOpen();
        _updating = false;
        FocusActiveTerm(s.FocusTick);
    }

    void RebuildHelp(Snapshot s)
    {
        if (_helpSig == s.Settings.Lang) return;
        _helpSig = s.Settings.Lang;
        HelpTitle.Text = Tr("Lệnh (gõ ở ô dưới terminal)", "Commands (type in the box under the terminal)");
        HelpNote.Text = Tr("Gõ như khi nói với Jarvis. Câu không phải lệnh sẽ được dán vào CLI và Enter. Bấm một lệnh để điền vào ô.",
                           "Type as you'd talk to Jarvis. Anything that isn't a command is pasted into the CLI with Enter. Click a command to fill the box.");
        HelpList.Children.Clear();
        foreach (var c in s.Commands)
        {
            var col = new StackPanel { Spacing = 1 };
            col.Children.Add(new TextBlock { Text = c.Say, FontWeight = Microsoft.UI.Text.FontWeights.Medium, FontSize = 12.5, TextWrapping = TextWrapping.Wrap });
            col.Children.Add(new TextBlock { Text = c.What, FontSize = 12, Opacity = 0.65, TextWrapping = TextWrapping.Wrap });
            var b = new Button { Content = col, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Left, Background = new SolidColorBrush(Colors.Transparent), BorderThickness = new Thickness(0), Padding = new Thickness(8, 5, 8, 5) };
            string say = c.Say.Split(" / ")[0].Replace("<", "").Replace(">", "");
            b.Click += (_, _) =>
            {
                HelpFlyout.Hide();
                var box = ManualBox();
                box.Text = say;
                box.Focus(FocusState.Keyboard);
                box.SelectionStart = say.Length;
            };
            HelpList.Children.Add(b);
        }
        var more = new HyperlinkButton { Content = Tr("Mở Trợ giúp JarvisTerminal (F1)…", "Open JarvisTerminal Help (F1)…"), Padding = new Thickness(8, 5, 8, 5) };
        more.Click += (_, _) => { HelpFlyout.Hide(); HelpWindow.Show(this); };
        HelpList.Children.Add(more);
    }

    // ---------- Sự kiện ----------
    void Orb_Tapped(object sender, TappedRoutedEventArgs e) { Native.jb_orb_tapped(E); Refresh(); }

    void CmdBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        e.Handled = true;
        string t = CmdBox.Text;
        CmdBox.Text = "";
        Native.jb_submit(E, t);
        Refresh();
    }

    /// <summary>Tab / Shift+Tab ở ô gõ lệnh lúc chưa mở terminal: gợi ý file / thư mục / lệnh như trong terminal
    /// (một kết quả thì điền luôn, nhiều kết quả thì điền phần chung, Tab tiếp để lần lượt qua từng kết quả).</summary>
    void CmdBox_PreviewKeyDown(object sender, KeyRoutedEventArgs e) => TabComplete(CmdBox, e);

    internal void TabComplete(TextBox box, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Tab || Snap.SessionRunning) return;
        bool Down(Windows.System.VirtualKey k) =>
            Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(k).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        if (Down(Windows.System.VirtualKey.Control) || Down(Windows.System.VirtualKey.Menu)) return;
        e.Handled = true;
        int cursor = box.SelectionStart + box.SelectionLength;
        string json = Native.TakeString(Native.jb_complete_input(E, box.Text, cursor, Down(Windows.System.VirtualKey.Shift) ? 1 : 0));
        if (json.Length == 0) return;   // không có gợi ý
        using var doc = System.Text.Json.JsonDocument.Parse(json);
        box.Text = doc.RootElement.GetProperty("text").GetString() ?? "";
        box.SelectionStart = doc.RootElement.GetProperty("cursor").GetInt32();
        box.SelectionLength = 0;
    }

    void QuitButton_Click(object sender, RoutedEventArgs e) { Native.jb_close_session(E); Refresh(); }

    void AlphaSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_updating) return;
        Native.jb_set_term_alpha(E, (float)e.NewValue);
        Refresh();
    }

    void FolderButton_Click(object sender, RoutedEventArgs e) { Native.jb_request_pick_folder(E); Refresh(); }

    void VolumeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_updating) return;
        Native.jb_set_volume(E, (float)e.NewValue);
        // Kéo thanh trượt lên lại là tự bật tiếng.
        Native.jb_set_muted(E, e.NewValue <= 0.001 ? 1 : 0);
        Refresh();
    }

    void MuteButton_Click(object sender, RoutedEventArgs e) { Native.jb_set_muted(E, 1); Refresh(); }

    void Lang_Click(object sender, RoutedEventArgs e)
    {
        Native.jb_set_lang(E, (string)((FrameworkElement)sender).Tag);
        Refresh();
        Update();
    }

    void SettingsButton_Click(object sender, RoutedEventArgs e) => _ = Dialogs.ShowSettings(this);

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern uint GetDpiForWindow(IntPtr hwnd);

    void CoffeeButton_Click(object sender, RoutedEventArgs e) => Dialogs.ShowCoffee(this);

    void AgentsMenu_Opening(object sender, object e)
    {
        AgentsMenu.Items.Clear();
        var s = Snap;
        foreach (var a in s.Agents)
        {
            string title = Tr($"Mở {a.Title}", $"Open {a.Title}") + (a.Running ? "  ●" : "");
            string id = a.Id;
            if (a.Builtin)
            {
                var item = new MenuFlyoutItem { Text = title, Icon = Icons.Element("terminal") };
                ToolTipService.SetToolTip(item, a.Command);
                item.Click += (_, _) => { Native.jb_open_agent(E, id); Refresh(); };
                AgentsMenu.Items.Add(item);
            }
            else
            {
                var sub = new MenuFlyoutSubItem { Text = title, Icon = Icons.Element("terminal") };
                var open = new MenuFlyoutItem { Text = Tr("Mở", "Open"), Icon = Icons.Element("play") };
                open.Click += (_, _) => { Native.jb_open_agent(E, id); Refresh(); };
                var edit = new MenuFlyoutItem { Text = Tr("Sửa…", "Edit…"), Icon = Icons.Element("pencil") };
                var agent = a;
                edit.Click += (_, _) => _ = Dialogs.EditAgent(this, agent);
                var del = new MenuFlyoutItem { Text = Tr("Xoá", "Delete"), Icon = Icons.Element("trash") };
                del.Click += (_, _) => { Native.jb_delete_agent(E, id); Refresh(); };
                sub.Items.Add(open);
                sub.Items.Add(edit);
                sub.Items.Add(del);
                AgentsMenu.Items.Add(sub);
            }
        }
        AgentsMenu.Items.Add(new MenuFlyoutSeparator());
        var add = new MenuFlyoutItem { Text = Tr("Tạo lệnh mở mới…", "New launcher…"), Icon = Icons.Element("plus-circle") };
        add.Click += (_, _) => _ = Dialogs.EditAgent(this, null);
        AgentsMenu.Items.Add(add);
        if (s.SessionRunning)
        {
            var close = new MenuFlyoutItem { Text = Tr("Đóng phiên", "Close session"), Icon = Icons.Element("xmark-circle") };
            close.Click += (_, _) => { Native.jb_close_session(E); Refresh(); };
            AgentsMenu.Items.Add(close);
        }
    }
}
