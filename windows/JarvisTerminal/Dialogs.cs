using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.ApplicationModel.DataTransfer;

namespace JarvisTerminal;

/// <summary>Cài đặt, sửa lệnh mở trợ lý, thẻ mời cà phê.</summary>
internal static class Dialogs
{
    internal const string Email = "anhle.ait@gmail.com";
    const string Phone = "0838059792";
    internal const string Name = "LÊ NGỌC ANH";
    const string WiseUrl = "https://wise.com/pay/me/ngocl293";

    static void Copy(string text)
    {
        var dp = new DataPackage();
        dp.SetText(text);
        Clipboard.SetContent(dp);
    }

    static Image Asset(string file, double width) => new()
    {
        Source = new BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", file))),
        Width = width,
        HorizontalAlignment = HorizontalAlignment.Center,
    };

    static TextBlock Caption(string t) => new() { Text = t, Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"], Opacity = 0.7, TextWrapping = TextWrapping.Wrap };

    /// <summary>Thẻ mời cà phê: MoMo / VietQR hoặc Wise, và email góp ý.</summary>
    public static UIElement Coffee(MainWindow w)
    {
        string done = w.Tr("Đã sao chép ✓", "Copied ✓");
        // 340 như CoffeeView của bản macOS, trừ lề trong của TeachingTip (12 mỗi bên).
        var root = new StackPanel { Width = 316, Spacing = 12 };
        root.Children.Add(new TextBlock { Text = "☕ " + w.Tr("Mời mình ly cà phê", "Buy me a coffee"), Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"] });
        root.Children.Add(new TextBlock
        {
            Text = w.Tr("Mình làm app này để bạn không phải làm nó nữa. Nếu bạn thấy thích những gì mình đang làm, hãy mời mình một ly cà phê nhé. Cảm ơn bạn rất nhiều!",
                        "I built this so you don’t have to. If you like what I’m doing, feel free to buy me a coffee. Thank you so much!"),
            TextWrapping = TextWrapping.Wrap,
        });

        var bar = new SelectorBar { HorizontalAlignment = HorizontalAlignment.Center };
        var momoItem = new SelectorBarItem { Text = "MoMo", IsSelected = true };
        var wiseItem = new SelectorBarItem { Text = "Wise" };
        bar.Items.Add(momoItem);
        bar.Items.Add(wiseItem);
        root.Children.Add(bar);

        // MoMo / VietQR
        var momo = new StackPanel { Spacing = 10 };
        momo.Children.Add(new Border { CornerRadius = new CornerRadius(16), HorizontalAlignment = HorizontalAlignment.Center, Child = Asset("MomoQR.png", 230) });
        momo.Children.Add(Caption(w.Tr("Quét bằng MoMo hoặc app ngân hàng (VietQR)", "Scan with MoMo or any banking app (VietQR)")));
        var card = new StackPanel { Spacing = 4, Padding = new Thickness(12) };
        card.Children.Add(Caption("MoMo"));
        card.Children.Add(new TextBlock { Text = Phone, FontSize = 22, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas"), IsTextSelectionEnabled = true });
        card.Children.Add(new TextBlock { Text = Name, FontWeight = Microsoft.UI.Text.FontWeights.Medium });
        momo.Children.Add(new Border { CornerRadius = new CornerRadius(14), Background = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["CardBackgroundFillColorDefaultBrush"], Child = card });
        var copyPhone = new Button { Content = w.Tr("Sao chép số MoMo", "Copy MoMo number") };
        copyPhone.Click += (_, _) => { Copy(Phone); copyPhone.Content = done; };
        momo.Children.Add(copyPhone);

        // Wise
        var wise = new StackPanel { Spacing = 10, Visibility = Visibility.Collapsed };
        wise.Children.Add(new Border { CornerRadius = new CornerRadius(16), HorizontalAlignment = HorizontalAlignment.Center, Child = Asset("WiseQR.png", 200) });
        wise.Children.Add(Caption(w.Tr("Quét bằng điện thoại, hoặc trả từ tài khoản Wise", "Scan with your phone, or pay from your Wise account")));
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center };
        var open = new Button { Content = w.Tr("Mở Wise", "Open Wise"), Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        open.Click += async (_, _) => await Windows.System.Launcher.LaunchUriAsync(new Uri(WiseUrl));
        var copyLink = new Button { Content = w.Tr("Sao chép link", "Copy link") };
        copyLink.Click += (_, _) => { Copy(WiseUrl); copyLink.Content = done; };
        row.Children.Add(open);
        row.Children.Add(copyLink);
        wise.Children.Add(row);

        bar.SelectionChanged += (_, _) =>
        {
            bool m = bar.SelectedItem == momoItem;
            momo.Visibility = m ? Visibility.Visible : Visibility.Collapsed;
            wise.Visibility = m ? Visibility.Collapsed : Visibility.Visible;
        };
        root.Children.Add(momo);
        root.Children.Add(wise);

        root.Children.Add(new Microsoft.UI.Xaml.Shapes.Rectangle { Height = 1, Fill = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["DividerStrokeColorDefaultBrush"] });
        root.Children.Add(Caption(w.Tr("Góp ý / phản hồi", "Feedback / contact")));
        root.Children.Add(new TextBlock { Text = Email, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas"), IsTextSelectionEnabled = true });
        var mailRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var copyMail = new Button { Content = w.Tr("Sao chép email", "Copy email") };
        copyMail.Click += (_, _) => { Copy(Email); copyMail.Content = done; };
        var send = new Button { Content = w.Tr("Gửi email", "Send email") };
        send.Click += async (_, _) => await Windows.System.Launcher.LaunchUriAsync(new Uri($"mailto:{Email}?subject=JarvisTerminal%20feedback"));
        mailRow.Children.Add(copyMail);
        mailRow.Children.Add(send);
        root.Children.Add(mailRow);
        return root;
    }

    /// <summary>Thẻ mời cà phê: TeachingTip có mũi tên chỉ vào nút Coffee, như popover của bản macOS.</summary>
    public static void ShowCoffee(MainWindow w)
    {
        var tip = new TeachingTip
        {
            Target = w.CoffeeButton,
            PreferredPlacement = TeachingTipPlacementMode.Top,
            PlacementMargin = new Thickness(6),
            IsLightDismissEnabled = true,
            Content = new ScrollViewer { Content = Coffee(w), MaxHeight = 600, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
        };
        tip.Resources["TeachingTipMaxWidth"] = 364.0;
        tip.Closed += (_, _) => w.Root.Children.Remove(tip);
        w.Root.Children.Add(tip);
        tip.IsOpen = true;
    }

    static FrameworkElement Row(string title, string icon, UIElement control, string? subtitle = null)
    {
        var g = new Grid { ColumnSpacing = 12, Padding = new Thickness(14, 10, 14, 10), MinHeight = 52 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.Children.Add(Icons.Element(icon, 18));
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        text.Children.Add(new TextBlock { Text = title });
        if (subtitle != null) text.Children.Add(new TextBlock { Text = subtitle, FontSize = 12, Opacity = 0.65, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });
        Grid.SetColumn(text, 1);
        g.Children.Add(text);
        if (control is FrameworkElement fe) fe.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn((FrameworkElement)control, 2);
        g.Children.Add(control);
        return new Border
        {
            CornerRadius = new CornerRadius(8),
            Background = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["CardBackgroundFillColorDefaultBrush"],
            BorderBrush = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"],
            BorderThickness = new Thickness(1),
            Child = g,
        };
    }

    static TextBlock Header(string t) => new() { Text = t, Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"], Margin = new Thickness(0, 10, 0, 2) };

    static Slider SliderOf(double min, double max, double value, Action<double> on)
    {
        var s = new Slider { Minimum = min, Maximum = max, StepFrequency = 0.05, Value = value, Width = 180, IsThumbToolTipEnabled = false };
        s.ValueChanged += (_, e) => on(e.NewValue);
        return s;
    }

    static ComboBox ComboOf(IEnumerable<string> items, int selected, Action<int> on)
    {
        var c = new ComboBox { MinWidth = 160 };
        foreach (var i in items) c.Items.Add(i);
        c.SelectedIndex = Math.Max(0, selected);
        c.SelectionChanged += (_, _) => on(c.SelectedIndex);
        return c;
    }

    static ToggleSwitch SwitchOf(bool on, Action<bool> changed)
    {
        var t = new ToggleSwitch { IsOn = on, OnContent = "", OffContent = "", MinWidth = 0 };
        t.Toggled += (_, _) => changed(t.IsOn);
        return t;
    }

    public static async Task ShowSettings(MainWindow w)
    {
        var e = w.E;
        var s = w.Snap;
        var set = s.Settings;
        var list = new StackPanel { Spacing = 4 };
        void Apply() => w.Refresh();

        list.Children.Add(Header(w.Tr("Chung", "General")));
        list.Children.Add(Row(w.Tr("Ngôn ngữ", "Language"), "globe", ComboOf(["Tiếng Việt", "English"], set.Lang == "en" ? 1 : 0, i => { Native.jb_set_lang(e, i == 1 ? "en" : "vi"); Apply(); })));
        var ids = s.Agents.Select(a => a.Id).ToList();
        list.Children.Add(Row(w.Tr("Trợ lý mặc định", "Default agent"), "wand", ComboOf(s.Agents.Select(a => a.Title), ids.IndexOf(set.DefaultAgent), i => { if (i >= 0 && i < ids.Count) { Native.jb_set_default_agent(e, ids[i]); Apply(); } })));
        string[] themes = ["system", "dark", "light"];
        list.Children.Add(Row(w.Tr("Giao diện", "Appearance"), "contrast", ComboOf([w.Tr("Theo hệ thống", "System"), w.Tr("Tối", "Dark"), w.Tr("Sáng", "Light")], Array.IndexOf(themes, set.Theme), i => { Native.jb_set_theme(e, themes[Math.Clamp(i, 0, 2)]); Apply(); })));

        list.Children.Add(Header(w.Tr("Giọng đọc", "Voice")));
        var voice = Speech.VoiceFor(set.Lang);
        list.Children.Add(Caption(voice != null
            ? w.Tr($"Đang dùng: {voice.DisplayName}", $"Using: {voice.DisplayName}")
            : w.Tr("Chưa có giọng tiếng Việt: Cài đặt Windows → Thời gian & ngôn ngữ → Ngôn ngữ → Tiếng Việt → Giọng nói.", "No voice for this language: Windows Settings → Time & language → Language → add the language with Speech.")));
        list.Children.Add(Row(w.Tr("Tắt tiếng", "Mute"), "speaker-slash", SwitchOf(set.Muted, v => { Native.jb_set_muted(e, v ? 1 : 0); Apply(); })));
        list.Children.Add(Row(w.Tr("Âm lượng", "Volume"), "speaker-3", SliderOf(0, 1, set.Volume, v => { Native.jb_set_volume(e, (float)v); Apply(); })));
        list.Children.Add(Row(w.Tr("Tốc độ đọc", "Speech rate"), "gauge", SliderOf(0.2, 0.9, set.Rate, v => { Native.jb_set_rate(e, (float)v); Apply(); })));
        var test = new Button { Content = w.Tr("Thử giọng", "Test voice") };
        test.Click += (_, _) =>
        {
            var cur = w.Snap.Settings;
            w.Speech.Speak(cur.Lang == "vi" ? "Xin chào, tôi là JarvisTerminal." : "Hello, I am JarvisTerminal.", cur.Lang, cur.Rate, cur.Volume);
        };
        list.Children.Add(Row(w.Tr("Thử giọng", "Test voice"), "play", test));

        list.Children.Add(Header(w.Tr("Hành vi", "Behavior")));
        list.Children.Add(Row(w.Tr("Tự báo khi CLI hỏi / xong việc", "Announce prompts and completion"), "bell",
            SwitchOf(set.AlertPrompts, v => { Native.jb_set_alert_prompts(e, v ? 1 : 0); Apply(); }),
            w.Tr("Đọc câu hỏi xin quyền và báo khi trợ lý làm xong", "Read permission prompts aloud and say when the agent is done")));
        list.Children.Add(Row(w.Tr("Hiệu ứng phím vừa nhấn", "Key press animation"), "keyboard",
            SwitchOf(set.ShowKeyFlash, v => { Native.jb_set_show_key_flash(e, v ? 1 : 0); Apply(); }),
            w.Tr("Hiện phím vừa nhấn giữa ô terminal đang gõ", "Show the key you just pressed in the middle of the terminal pane")));
        list.Children.Add(Row(w.Tr("Độ trong suốt terminal", "Terminal opacity"), "contrast", SliderOf(0.1, 1, set.TermAlpha, v => { Native.jb_set_term_alpha(e, (float)v); Apply(); })));

        list.Children.Add(Header(w.Tr("Thư mục làm việc", "Working folder")));
        // Bảng cài đặt có mũi tên chỉ vào nút ⚙ và nền Acrylic (kính mờ thật), như popover của bản macOS.
        var dlg = new TeachingTip
        {
            Target = w.SettingsButton,
            PreferredPlacement = TeachingTipPlacementMode.Top,
            PlacementMargin = new Thickness(6),
            IsLightDismissEnabled = true,
            Title = w.Tr("Cài đặt", "Settings"),
        };
        dlg.Resources["TeachingTipMaxWidth"] = 420.0;
        var choose = new Button { Content = w.Tr("Chọn…", "Choose…") };
        choose.Click += (_, _) => { dlg.IsOpen = false; Native.jb_request_pick_folder(e); Apply(); };
        list.Children.Add(Row(s.WorkDirLabel, "folder", choose, set.WorkDir));

        // Trợ giúp: cửa sổ Trợ giúp (F1) và vài chủ đề hay cần.
        list.Children.Add(Header(w.Tr("Trợ giúp", "Help")));
        var helpMain = new HyperlinkButton { Content = w.Tr("Trợ giúp JarvisTerminal (F1)", "JarvisTerminal Help (F1)"), Padding = new Thickness(0, 2, 0, 2) };
        helpMain.Click += (_, _) => { dlg.IsOpen = false; HelpWindow.Show(w); };
        list.Children.Add(helpMain);
        foreach (var (topic, vi, en) in new[] { ("tabs", "Tab và chia màn hình", "Tabs and split panes"), ("shortcuts", "Phím tắt", "Keyboard shortcuts"), ("troubleshooting", "Xử lý sự cố", "Troubleshooting") })
        {
            var id = topic;
            var link = new HyperlinkButton { Content = w.Tr(vi, en), Padding = new Thickness(0, 2, 0, 2) };
            link.Click += (_, _) => { dlg.IsOpen = false; HelpWindow.Show(w, id); };
            list.Children.Add(link);
        }

        list.Children.Add(Header(w.Tr("Giới thiệu", "About")));
        var ver = typeof(Dialogs).Assembly.GetName().Version?.ToString(3) ?? "0.1.0";
        list.Children.Add(Caption($"JarvisTerminal {ver} · {Name} · {Email}"));
        list.Children.Add(Caption(w.Tr("Bọc kiro-cli / claude trong một terminal điều khiển bằng lời: gõ hoặc nói lệnh, nghe đọc kết quả.",
                                       "Wraps kiro-cli / claude in a terminal you drive with words: type or say commands, hear the results.")));

        var more = new HyperlinkButton { Content = w.Tr("Xem thêm…", "More…"), Padding = new Thickness(0, 2, 0, 2) };
        more.Click += (_, _) => { dlg.IsOpen = false; AboutWindow.Show(w); };
        list.Children.Add(more);
        // Mở cửa sổ cài đặt đầy đủ (như “Tất cả cài đặt…” của bản macOS).
        var all = new HyperlinkButton { Content = w.Tr("Tất cả cài đặt…", "All Settings…"), HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 8, 0, 0) };
        all.Click += (_, _) => { dlg.IsOpen = false; SettingsWindow.Show(w); };
        list.Children.Add(all);

        list.Width = 372;
        dlg.Content = new ScrollViewer { Content = list, MaxHeight = 500, Padding = new Thickness(0, 0, 12, 0) };
        dlg.Closed += (_, _) => w.Root.Children.Remove(dlg);
        w.Root.Children.Add(dlg);
        dlg.IsOpen = true;
        await Task.CompletedTask;
    }

    /// <summary>Thêm (agent = null) hoặc sửa một lệnh mở trợ lý AI.</summary>
    /// <param name="root">XamlRoot của cửa sổ hiện hộp thoại (mặc định: cửa sổ chính).</param>
    /// <param name="after">Gọi sau khi lưu hoặc xoá (vd dựng lại cửa sổ Cài đặt).</param>
    public static async Task EditAgent(MainWindow w, AgentView? agent, XamlRoot? root = null, Action? after = null)
    {
        var title = new TextBox { Header = w.Tr("Tên", "Name"), PlaceholderText = "Claude", Text = agent?.Title ?? "" };
        var voice = new TextBox { Header = w.Tr("Câu gọi (gợi ý)", "Phrase (hint)"), PlaceholderText = "Open Claude", Text = agent?.Voice ?? "" };
        var command = new TextBox { Header = w.Tr("Lệnh", "Command"), PlaceholderText = "claude", Text = agent?.Command ?? "", FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas") };
        var panel = new StackPanel { Spacing = 12, Width = 380 };
        panel.Children.Add(title);
        panel.Children.Add(voice);
        panel.Children.Add(command);
        panel.Children.Add(Caption(w.Tr("Gõ câu gọi vào ô lệnh hoặc chọn trong menu ★ để chạy lệnh này trong terminal.",
                                        "Type the phrase in the command box or pick it from the ★ menu to run this command in the terminal.")));
        var dlg = new ContentDialog
        {
            XamlRoot = root ?? w.Content.XamlRoot,
            Style = (Style)Application.Current.Resources["DefaultContentDialogStyle"],
            Title = w.Tr("Lệnh mở trợ lý AI", "AI assistant launcher"),
            Content = panel,
            PrimaryButtonText = w.Tr("Lưu", "Save"),
            CloseButtonText = w.Tr("Huỷ", "Cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        if (agent != null) dlg.SecondaryButtonText = w.Tr("Xoá", "Delete");
        void Valid() => dlg.IsPrimaryButtonEnabled = title.Text.Trim().Length > 0 && command.Text.Trim().Length > 0;
        title.TextChanged += (_, _) => Valid();
        command.TextChanged += (_, _) => Valid();
        Valid();
        var r = await dlg.ShowAsync();
        if (r == ContentDialogResult.Primary) Native.jb_save_agent(w.E, agent?.Id ?? "", title.Text, command.Text, voice.Text);
        else if (r == ContentDialogResult.Secondary && agent != null) Native.jb_delete_agent(w.E, agent.Id);
        else return;
        w.Refresh();
        after?.Invoke();
    }
}
