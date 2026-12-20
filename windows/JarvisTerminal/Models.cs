using System.Text.Json;
using System.Text.Json.Serialization;

namespace JarvisTerminal;

// Bản C# của các kiểu JSON trong backend/src/engine.rs (tên trường dạng snake_case).

public sealed class RunView
{
    public string Text { get; set; } = "";
    public int Col { get; set; }
    public int Cols { get; set; }
    public uint Fg { get; set; }
    public uint? Bg { get; set; }
    public bool Bold { get; set; }
    public bool Italic { get; set; }
    public bool Underline { get; set; }
}

public sealed class AgentView
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string Command { get; set; } = "";
    public string Voice { get; set; } = "";
    public bool Builtin { get; set; }
    public bool Running { get; set; }
    public bool Default { get; set; }
}

public sealed class FlashView
{
    public int Id { get; set; }
    public string Label { get; set; } = "";
    public bool Wide { get; set; }
    /// <summary>Tab nhận phím: huy hiệu hiện giữa ô terminal đang hiện tab đó khi chia màn hình.</summary>
    public int Tab { get; set; }
}

public sealed class CmdView
{
    public string Say { get; set; } = "";
    public string What { get; set; } = "";
}

public sealed class CursorView
{
    public int Row { get; set; }
    public int Col { get; set; }
}

public sealed class SettingsView
{
    public string Lang { get; set; } = "vi";
    public bool Muted { get; set; }
    public float Volume { get; set; } = 0.8f;
    public float Rate { get; set; } = 0.5f;
    public string Theme { get; set; } = "system";
    public float TermAlpha { get; set; } = 0.55f;
    public float TermZoom { get; set; } = 1f;
    public bool ShowKeyFlash { get; set; } = true;
    public bool AlertPrompts { get; set; } = true;
    public string WorkDir { get; set; } = "";
    public string DefaultAgent { get; set; } = "kiro";
    public bool AutoApprove { get; set; }
    public bool ManualMode { get; set; }
}

/// <summary>Một dòng của panel file (FileItem trong backend/src/files.rs).</summary>
public sealed class FileItem
{
    public string Name { get; set; } = "";
    public string Path { get; set; } = "";
    public bool IsDir { get; set; }
    public long Size { get; set; }
    public string SizeText { get; set; } = "";
    public string ModifiedText { get; set; } = "";
    /// <summary>"M" | "A" | "D" | "?" | "".</summary>
    public string Git { get; set; } = "";
    public int GitCount { get; set; }
}

/// <summary>Kết quả jb_list_dir (DirListing trong backend/src/files.rs).</summary>
public sealed class DirListing
{
    public string Path { get; set; } = "";
    public string Title { get; set; } = "";
    public List<FileItem> Items { get; set; } = new();
    public string? Branch { get; set; }
    public int Changed { get; set; }
    public string Summary { get; set; } = "";
}

/// <summary>Một tab trên thanh tab (TabView trong engine.rs).</summary>
public sealed class TabView
{
    public string Title { get; set; } = "";
    public string DirLabel { get; set; } = "";
    public bool Running { get; set; }
    public bool Attention { get; set; }
}

/// <summary>Màn hình của một tab đang hiện ở một ô khác khi chia màn hình (PaneView trong engine.rs).</summary>
public sealed class PaneView
{
    public int Tab { get; set; }
    public List<List<RunView>> Rows { get; set; } = new();
    public CursorView? Cursor { get; set; }
}

public sealed class Snapshot
{
    public string Phase { get; set; } = "ready";
    public string Status { get; set; } = "";
    public string Heard { get; set; } = "";
    public bool SessionRunning { get; set; }
    public string AgentTitle { get; set; } = "";
    public List<AgentView> Agents { get; set; } = new();
    public List<FlashView> Flashes { get; set; } = new();
    public List<List<RunView>> Rows { get; set; } = new();
    public string Hint { get; set; } = "";
    public CursorView? Cursor { get; set; }
    public bool Dark { get; set; } = true;
    public SettingsView Settings { get; set; } = new();
    public string WorkDirLabel { get; set; } = "";
    public List<CmdView> Commands { get; set; } = new();
    public int FocusTick { get; set; }
    public List<TabView> Tabs { get; set; } = new();
    public int ActiveTab { get; set; }
    /// <summary>Các tab đang hiện (theo jb_set_visible_tabs), trừ tab đang chọn; màn hình tab đang chọn nằm ở Rows / Cursor.</summary>
    public List<PaneView> Panes { get; set; } = new();
}

/// <summary>Việc app làm hộ backend (HostAction trong engine.rs).</summary>
public sealed class HostAction
{
    public string Kind { get; set; } = "";
    public string? Text { get; set; }
    public string? Lang { get; set; }
    public float Rate { get; set; }
    public float Volume { get; set; }
    public bool On { get; set; }
    public string? Initial { get; set; }
    public string? Name { get; set; }
}

public static class Json
{
    public static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        NumberHandling = JsonNumberHandling.AllowReadingFromString,
    };
}

/// <summary>Vỏ quản lý vòng đời của engine Rust.</summary>
public sealed class Backend : IDisposable
{
    private IntPtr _e = Native.jb_engine_new();

    public IntPtr Handle => _e;
    public bool Tick() => Native.jb_tick(_e) != 0;
    public Snapshot Snapshot() => JsonSerializer.Deserialize<Snapshot>(Native.TakeString(Native.jb_snapshot(_e)), Json.Options) ?? new();
    public List<HostAction> TakeActions() => JsonSerializer.Deserialize<List<HostAction>>(Native.TakeString(Native.jb_take_actions(_e)), Json.Options) ?? new();

    public void Dispose()
    {
        if (_e != IntPtr.Zero) { Native.jb_engine_free(_e); _e = IntPtr.Zero; }
    }
}
