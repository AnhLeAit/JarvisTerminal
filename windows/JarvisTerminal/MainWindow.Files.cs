using System.Diagnostics;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;

namespace JarvisTerminal;

// Phần MainWindow cho: Auto Approve, vô lăng, kéo thả / dán file vào terminal, và panel duyệt file bên phải (như FilePanel.swift).
public sealed partial class MainWindow
{
    Button? _autoBtn;
    TextBlock? _autoText;
    string _fpRoot = "", _fpDir = "", _fpLang = "";
    bool _fpOpen;
    int _fpSeq;

    // ---------- Khởi tạo (gọi từ constructor) ----------
    void InitExtras()
    {
        // Nút Tự duyệt nằm cuối hàng phím dưới terminal.
        _autoText = new TextBlock { VerticalAlignment = VerticalAlignment.Center };
        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        content.Children.Add(new IconView { Icon = "shield-check", Size = 12 });
        content.Children.Add(_autoText);
        _autoBtn = new Button { Content = content, Style = (Style)Application.Current.Resources["KeyButton"] };
        _autoBtn.Click += (_, _) =>
        {
            Native.jb_set_auto_approve(E, Snap.Settings.AutoApprove ? 0 : 1);
            Refresh();
        };
        KeysPanel.Children.Add(_autoBtn);

        // Kéo thả file vào terminal (chèn đường dẫn): gắn cho từng ô terminal ở MakeTerm() (MainWindow.Split.cs).
    }

    /// <summary>Gọi cuối mỗi lần Update(): đồng bộ nút Tự duyệt, vô lăng và thư mục gốc của panel file.</summary>
    void UpdateExtras(Snapshot s)
    {
        // Auto Approve: xanh lá khi bật.
        if (_autoBtn != null && _autoText != null)
        {
            _autoText.Text = Tr("Tự duyệt", "Auto Approve");
            ToolTipService.SetToolTip(_autoBtn, Tr("Khi Kiro hỏi quyền: tự chọn “Create allow rule” rồi “Trust entire tool”", "When Kiro asks for approval: picks “Create allow rule”, then “Trust entire tool”"));
            if (s.Settings.AutoApprove)
            {
                _autoBtn.Background = new SolidColorBrush(Visuals.Hex(0x30d158, 0x33));
                _autoBtn.Foreground = new SolidColorBrush(Visuals.Hex(0x30d158));
            }
            else
            {
                _autoBtn.ClearValue(Control.BackgroundProperty);
                _autoBtn.ClearValue(Control.ForegroundProperty);
            }
        }

        // Vô lăng: bật thì nền cam, icon trắng, ẩn âm lượng. Theme sáng dùng cam đậm, rực hơn để nổi trên nền sáng.
        bool manual = s.Settings.ManualMode;
        VolumeButton.Visibility = manual ? Visibility.Collapsed : Visibility.Visible;
        if (manual != _lastManual) { _lastManual = manual; UpdateCoffeeLayout(); } // nút âm lượng ẩn / hiện đổi chỗ trống của hàng
        if (manual)
        {
            SteeringButton.Background = new SolidColorBrush(Visuals.Hex(s.Dark ? 0xff9f0au : 0xff7800u));
            SteeringButton.Foreground = new SolidColorBrush(Microsoft.UI.Colors.White);
        }
        else
        {
            SteeringButton.ClearValue(Control.BackgroundProperty);
            SteeringButton.ClearValue(Control.ForegroundProperty);
        }
        ToolTipService.SetToolTip(SteeringButton, Tr("Vô lăng: tự điều khiển, tắt cả mic lẫn loa", "Steering wheel: drive it yourself, mutes both mic and speaker"));
        ToolTipService.SetToolTip(FilesButton, Tr("Duyệt file trong thư mục làm việc", "Browse files in the working folder"));
        ToolTipService.SetToolTip(FilesBackButton, Tr("Lên thư mục cha", "Go to parent folder"));
        ToolTipService.SetToolTip(FilesRefreshButton, Tr("Làm mới", "Refresh"));

        // Đổi thư mục làm việc (hoặc đổi ngôn ngữ): quay về gốc / dựng lại danh sách.
        bool rootChanged = !string.Equals(_fpRoot, s.Settings.WorkDir, StringComparison.Ordinal);
        bool langChanged = _fpLang != s.Settings.Lang;
        _fpLang = s.Settings.Lang;
        if (rootChanged)
        {
            _fpRoot = s.Settings.WorkDir;
            _fpDir = _fpRoot;
            if (_fpOpen) LoadDir(_fpDir);
        }
        else if (langChanged && _fpOpen)
        {
            LoadDir(_fpDir);
        }
    }

    // ---------- Nút Vô lăng ----------
    bool _lastManual;

    void SteeringButton_Click(object sender, RoutedEventArgs e)
    {
        Native.jb_set_manual_mode(E, Snap.Settings.ManualMode ? 0 : 1);
        Refresh();
    }

    // ---------- Kéo thả / dán file ----------
    void Term_DragOver(object sender, DragEventArgs e)
    {
        if (e.DataView.Contains(StandardDataFormats.StorageItems))
        {
            e.AcceptedOperation = DataPackageOperation.Copy;
            e.DragUIOverride.Caption = Tr("Chèn đường dẫn", "Insert path");
        }
    }

    async void Term_Drop(object sender, DragEventArgs e)
    {
        if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
        var deferral = e.GetDeferral();
        try
        {
            var items = await e.DataView.GetStorageItemsAsync();
            PasteFiles(items.Select(i => i.Path));
        }
        catch (Exception)
        {
            // Nguồn kéo không cho đọc (đã đóng, không có quyền…): bỏ qua.
        }
        finally
        {
            deferral.Complete();
        }
    }

    /// <summary>Chèn đường dẫn vào terminal (backend tự thêm dấu cách đầu, nháy đơn, không Enter).</summary>
    internal void PasteFiles(IEnumerable<string> paths)
    {
        var list = paths.Where(p => !string.IsNullOrEmpty(p)).ToList();
        if (list.Count == 0) return;
        Native.jb_paste_files(E, string.Join("\n", list));
        Refresh();
        _needFocus = true;
    }

    // ---------- Panel file ----------
    void FilesButton_Click(object sender, RoutedEventArgs e)
    {
        _fpOpen = FilesButton.IsChecked == true;
        FloatFilesButton.IsChecked = _fpOpen;
        FilesPanel.Visibility = _fpOpen ? Visibility.Visible : Visibility.Collapsed;
        if (!_fpOpen) return;
        if (string.IsNullOrEmpty(_fpDir)) _fpDir = _fpRoot;
        LoadDir(_fpDir);
    }

    void FilesRefresh_Click(object sender, RoutedEventArgs e) => LoadDir(_fpDir);

    void FilesBack_Click(object sender, RoutedEventArgs e)
    {
        var up = ParentWithinRoot();
        if (up != null) LoadDir(up);
    }

    static string Norm(string p) => p.TrimEnd('\\', '/');

    static bool SamePath(string a, string b) => string.Equals(Norm(a), Norm(b), StringComparison.OrdinalIgnoreCase);

    /// <summary>Thư mục cha của thư mục đang xem, hoặc null nếu đang ở gốc (không bao giờ lên trên work_dir).</summary>
    string? ParentWithinRoot()
    {
        if (string.IsNullOrEmpty(_fpRoot) || string.IsNullOrEmpty(_fpDir) || SamePath(_fpDir, _fpRoot)) return null;
        var parent = Path.GetDirectoryName(Norm(_fpDir));
        if (string.IsNullOrEmpty(parent)) return null;
        string root = Norm(_fpRoot);
        string p = Norm(parent);
        bool inside = string.Equals(p, root, StringComparison.OrdinalIgnoreCase)
            || p.StartsWith(root + "\\", StringComparison.OrdinalIgnoreCase);
        return inside ? parent : null;
    }

    static DirListing? ReadDir(string dir, int vi)
    {
        // Chạy ngoài luồng giao diện: backend gọi git nên có thể mất vài trăm ms.
        string json = Native.TakeString(Native.jb_list_dir(dir, vi));
        if (string.IsNullOrEmpty(json)) return null;
        return JsonSerializer.Deserialize<DirListing>(json, Json.Options);
    }

    async void LoadDir(string dir)
    {
        if (string.IsNullOrEmpty(dir)) return;
        int seq = ++_fpSeq;
        _fpDir = dir;
        FilesBackButton.IsEnabled = ParentWithinRoot() != null;
        int vi = Snap.Settings.Lang == "en" ? 0 : 1;
        DirListing? listing = null;
        try { listing = await Task.Run(() => ReadDir(dir, vi)); }
        catch (Exception) { }
        // Kết quả cũ (người dùng đã bấm sang thư mục khác) thì bỏ. Sau await đã quay về luồng giao diện.
        if (seq != _fpSeq || listing == null) return;
        ShowListing(listing);
    }

    void ShowListing(DirListing l)
    {
        FilesTitle.Text = l.Title;
        FilesBackButton.IsEnabled = ParentWithinRoot() != null;
        if (l.Branch != null)
        {
            string state = l.Changed > 0 ? Tr($"{l.Changed} thay đổi", $"{l.Changed} changed") : "clean";
            FilesGit.Text = $"{l.Branch} · {state}";
            FilesGit.Visibility = Visibility.Visible;
        }
        else
        {
            FilesGit.Visibility = Visibility.Collapsed;
        }
        FilesSummary.Text = l.Summary;

        // Chỉ dựng lại danh sách khi có kết quả mới, không dựng lại khi rê chuột (hover do ListViewItem tự xử lý).
        FileList.Items.Clear();
        foreach (var it in l.Items) FileList.Items.Add(MakeRow(it));
    }

    static Windows.UI.Color GitColor(string g) => g switch
    {
        "M" => Visuals.Hex(0xff9f0a),
        "A" => Visuals.Hex(0x30d158),
        "D" => Visuals.Hex(0xff453a),
        "?" => Visuals.Hex(0x30d158),
        _ => Visuals.Hex(0x8e8e93),
    };

    ListViewItem MakeRow(FileItem it)
    {
        var grid = new Grid { ColumnSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(26) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        // Icon vẽ tay (thư mục xanh dương, file xám) thay cho thumbnail của shell.
        var icon = new IconView { Icon = it.IsDir ? "folder" : "doc", Size = 22, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        icon.Foreground = new SolidColorBrush(it.IsDir ? Visuals.Hex(0x4aa3ff) : Visuals.Hex(0x8e8e93));
        grid.Children.Add(icon);

        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 1 };
        text.Children.Add(new TextBlock { Text = it.Name, FontSize = 13, FontWeight = Microsoft.UI.Text.FontWeights.Medium, TextTrimming = TextTrimming.CharacterEllipsis });
        string sub = string.Join(" · ", new[] { it.SizeText, it.ModifiedText }.Where(x => !string.IsNullOrEmpty(x)));
        text.Children.Add(new TextBlock { Text = sub, FontSize = 11, Opacity = 0.6, TextTrimming = TextTrimming.CharacterEllipsis });
        Grid.SetColumn(text, 1);
        grid.Children.Add(text);

        if (!string.IsNullOrEmpty(it.Git))
        {
            var c = GitColor(it.Git);
            string label = it.IsDir && it.GitCount > 0 ? $"{it.Git} {it.GitCount}" : it.Git;
            var badge = new Border
            {
                CornerRadius = new CornerRadius(5),
                Padding = new Thickness(6, 1, 6, 1),
                VerticalAlignment = VerticalAlignment.Center,
                Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0x33, c.R, c.G, c.B)),
                Child = new TextBlock { Text = label, FontSize = 11, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Foreground = new SolidColorBrush(c) },
            };
            Grid.SetColumn(badge, 2);
            grid.Children.Add(badge);
        }

        var row = new ListViewItem
        {
            Content = grid,
            Height = 44,
            MinHeight = 44,
            Padding = new Thickness(8, 0, 8, 0),
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            CanDrag = true,
        };
        ToolTipService.SetToolTip(row, it.Path);

        row.DoubleTapped += (_, e) =>
        {
            e.Handled = true;
            if (it.IsDir) LoadDir(it.Path);
            else _ = OpenFileAsync(it.Path);
        };
        row.RightTapped += (_, e) =>
        {
            row.IsSelected = true;
            e.Handled = true;
            var menu = new MenuFlyout();
            var insert = new MenuFlyoutItem { Text = Tr("Chèn đường dẫn vào terminal", "Insert path into terminal"), Icon = Icons.Element("terminal") };
            insert.Click += (_, _) => PasteFiles(new[] { it.Path });
            var show = new MenuFlyoutItem { Text = Tr("Mở trong Explorer", "Show in Explorer"), Icon = Icons.Element("folder") };
            show.Click += (_, _) => ShowInExplorer(it.Path);
            menu.Items.Add(insert);
            menu.Items.Add(show);
            menu.ShowAt(row, e.GetPosition(row));
        };
        // Kéo dòng sang terminal: cấp IStorageItem để Term_Drop chèn đường dẫn.
        row.DragStarting += async (_, e) =>
        {
            e.Data.RequestedOperation = DataPackageOperation.Copy;
            e.Data.SetText(it.Path);
            var deferral = e.GetDeferral();
            try
            {
                Windows.Storage.IStorageItem item;
                if (it.IsDir) item = await Windows.Storage.StorageFolder.GetFolderFromPathAsync(it.Path);
                else item = await Windows.Storage.StorageFile.GetFileFromPathAsync(it.Path);
                e.Data.SetStorageItems(new[] { item });
            }
            catch (Exception)
            {
                // Không lấy được StorageItem: vẫn còn dạng chữ (đường dẫn) làm phương án dự phòng.
            }
            finally
            {
                deferral.Complete();
            }
        };
        return row;
    }

    static async Task OpenFileAsync(string path)
    {
        try
        {
            var f = await Windows.Storage.StorageFile.GetFileFromPathAsync(path);
            await Windows.System.Launcher.LaunchFileAsync(f);
        }
        catch (Exception)
        {
            try { Process.Start(new ProcessStartInfo(path) { UseShellExecute = true }); }
            catch (Exception) { }
        }
    }

    static void ShowInExplorer(string path)
    {
        try { Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{path}\"") { UseShellExecute = false }); }
        catch (Exception) { }
    }
}
