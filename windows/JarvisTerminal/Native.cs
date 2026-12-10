using System.Runtime.InteropServices;

namespace JarvisTerminal;

/// <summary>C API của backend Rust (backend/src/ffi.rs). Mọi hàm gọi trên luồng giao diện.</summary>
internal static class Native
{
    private const string Dll = "jarvis_backend";
    private const UnmanagedType U8 = UnmanagedType.LPUTF8Str;

    [DllImport(Dll)] public static extern IntPtr jb_engine_new();
    [DllImport(Dll)] public static extern void jb_engine_free(IntPtr e);
    [DllImport(Dll)] public static extern void jb_string_free(IntPtr s);
    [DllImport(Dll)] public static extern int jb_tick(IntPtr e);
    [DllImport(Dll)] public static extern IntPtr jb_snapshot(IntPtr e);
    [DllImport(Dll)] public static extern IntPtr jb_take_actions(IntPtr e);

    [DllImport(Dll)] public static extern void jb_submit(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_open_agent(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_press_key(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_paste(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_set_work_dir(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_set_lang(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_set_theme(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_set_default_agent(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_delete_agent(IntPtr e, [MarshalAs(U8)] string v);
    [DllImport(Dll)] public static extern void jb_save_agent(IntPtr e, [MarshalAs(U8)] string id, [MarshalAs(U8)] string title, [MarshalAs(U8)] string command, [MarshalAs(U8)] string voice);

    [DllImport(Dll)] public static extern void jb_close_session(IntPtr e);
    [DllImport(Dll)] public static extern void jb_orb_tapped(IntPtr e);
    [DllImport(Dll)] public static extern void jb_request_pick_folder(IntPtr e);
    [DllImport(Dll)] public static extern void jb_speech_ended(IntPtr e);
    [DllImport(Dll)] public static extern void jb_terminal_click(IntPtr e, int row, int col);

    [DllImport(Dll)] public static extern void jb_set_muted(IntPtr e, int v);
    [DllImport(Dll)] public static extern void jb_set_alert_prompts(IntPtr e, int v);
    [DllImport(Dll)] public static extern void jb_set_system_dark(IntPtr e, int v);
    [DllImport(Dll)] public static extern void jb_set_volume(IntPtr e, float v);
    [DllImport(Dll)] public static extern void jb_set_rate(IntPtr e, float v);
    [DllImport(Dll)] public static extern void jb_set_term_alpha(IntPtr e, float v);

    /// <summary>code: 1 Up, 2 Down, 3 Left, 4 Right, 5 Home, 6 End, 7 PageUp, 8 PageDown, 9 Delete, 10 Escape, 11 Backspace, 12 Enter, 13 Tab, 14 BackTab.</summary>
    [DllImport(Dll)] public static extern int jb_key_named(IntPtr e, int code, int shift);
    [DllImport(Dll)] public static extern int jb_key_text(IntPtr e, [MarshalAs(U8)] string text, int ctrl, int alt);

    [DllImport("user32.dll")] public static extern bool MessageBeep(uint type);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);

    /// <summary>Lấy chuỗi JSON do Rust cấp rồi trả bộ nhớ lại cho Rust.</summary>
    public static string TakeString(IntPtr p)
    {
        if (p == IntPtr.Zero) return "";
        try { return Marshal.PtrToStringUTF8(p) ?? ""; }
        finally { jb_string_free(p); }
    }
}
