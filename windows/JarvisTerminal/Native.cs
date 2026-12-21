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
    /// <summary>Tab mới (mở ở thư mục của tab đang chọn, chưa chạy trợ lý) và chọn nó.</summary>
    [DllImport(Dll)] public static extern void jb_new_tab(IntPtr e);
    /// <summary>Đóng tab `index` (từ 0), dừng PTY của nó. Đóng tab cuối thì còn lại một tab trống.</summary>
    [DllImport(Dll)] public static extern void jb_close_tab(IntPtr e, int index);
    [DllImport(Dll)] public static extern void jb_select_tab(IntPtr e, int index);
    /// <summary>Chuyển tab `from` sang vị trí `to` (từ 0); tab đang chọn vẫn là tab đó. Chỉ số sai thì bỏ qua.</summary>
    [DllImport(Dll)] public static extern void jb_move_tab(IntPtr e, int from, int to);
    /// <summary>Báo cho engine những tab đang hiện ở các ô (chia màn hình): snapshot kèm `panes` cho các tab đó, trừ tab đang chọn. Danh sách rỗng = không chia.</summary>
    [DllImport(Dll)] public static extern void jb_set_visible_tabs(IntPtr e, int[]? tabs, int len);
    /// <summary>Số cột vừa khung của tab `tab`: PTY đổi cỡ theo (cỡ chữ đổi thì số ký tự mỗi dòng đổi theo).</summary>
    [DllImport(Dll)] public static extern void jb_set_tab_cols(IntPtr e, int tab, int cols);
    [DllImport(Dll)] public static extern void jb_set_tab_size(IntPtr e, int tab, int cols, int rows);
    /// <summary>Lăn chuột n nấc (dương = lên): 1 nếu chương trình trong terminal đang bắt chuột và đã nhận. n = 0 chỉ hỏi.</summary>
    [DllImport(Dll)] public static extern int jb_wheel(IntPtr e, int count);
    [DllImport(Dll)] public static extern void jb_orb_tapped(IntPtr e);
    [DllImport(Dll)] public static extern void jb_request_pick_folder(IntPtr e);
    [DllImport(Dll)] public static extern void jb_speech_ended(IntPtr e);
    [DllImport(Dll)] public static extern void jb_terminal_click(IntPtr e, int row, int col);
    [DllImport(Dll)] public static extern void jb_terminal_cut(IntPtr e, int row, int from, int to);
    [DllImport(Dll)] public static extern void jb_terminal_cut_range(IntPtr e, int r1, int c1, int r2, int c2);

    [DllImport(Dll)] public static extern void jb_set_muted(IntPtr e, int v);
    [DllImport(Dll)] public static extern void jb_set_alert_prompts(IntPtr e, int v);
    [DllImport(Dll)] public static extern void jb_set_auto_approve(IntPtr e, int v);
    /// <summary>Vô lăng: tự điều khiển, backend tắt cả mic lẫn loa.</summary>
    [DllImport(Dll)] public static extern void jb_set_manual_mode(IntPtr e, int v);
    /// <summary>Dán đường dẫn file vào terminal (nhiều đường dẫn cách nhau bằng "\n"): ra dạng ` 'C:\path'`, không Enter.</summary>
    [DllImport(Dll)] public static extern void jb_paste_files(IntPtr e, [MarshalAs(U8)] string paths);
    /// <summary>Liệt kê thư mục cho panel file (JSON của DirListing). Không cần engine; có gọi git nên chạy ngoài luồng giao diện. Giải phóng bằng TakeString.</summary>
    [DllImport(Dll)] public static extern IntPtr jb_list_dir([MarshalAs(U8)] string dir, int vi);
    [DllImport(Dll)] public static extern void jb_set_system_dark(IntPtr e, int v);
    [DllImport(Dll)] public static extern void jb_set_volume(IntPtr e, float v);
    [DllImport(Dll)] public static extern void jb_set_rate(IntPtr e, float v);
    [DllImport(Dll)] public static extern void jb_set_term_alpha(IntPtr e, float v);
    [DllImport(Dll)] public static extern void jb_set_term_zoom(IntPtr e, float v);
    [DllImport(Dll)] public static extern void jb_zoom_by(IntPtr e, float k);
    /// <summary>Bố cục chia màn hình đã lưu (JSON, xem MainWindow.Session.cs).</summary>
    [DllImport(Dll)] public static extern IntPtr jb_saved_layout(IntPtr e);
    [DllImport(Dll)] public static extern void jb_save_session(IntPtr e, [MarshalAs(U8)] string layout);
    [DllImport(Dll)] public static extern void jb_set_show_key_flash(IntPtr e, [MarshalAs(UnmanagedType.U1)] bool v);

    /// <summary>code: 1 Up, 2 Down, 3 Left, 4 Right, 5 Home, 6 End, 7 PageUp, 8 PageDown, 9 Delete, 10 Escape, 11 Backspace, 12 Enter, 13 Tab, 14 BackTab, 15 DocStart (Ctrl+↑), 16 DocEnd (Ctrl+↓).</summary>
    [DllImport(Dll)] public static extern int jb_key_named(IntPtr e, int code, int shift);
    [DllImport(Dll)] public static extern int jb_key_text(IntPtr e, [MarshalAs(U8)] string text, int ctrl, int alt);
    /// <summary>Tab gợi ý ở ô gõ lệnh: JSON {"text","cursor"} (UTF-16), IntPtr.Zero khi không có gợi ý.</summary>
    [DllImport(Dll)] public static extern IntPtr jb_complete_input(IntPtr e, [MarshalAs(U8)] string text, int cursor, int backward);

    [DllImport("user32.dll")] public static extern bool MessageBeep(uint type);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);

    /// <summary>Hàm xử lý thông điệp gắn thêm vào cửa sổ (comctl32 SetWindowSubclass).</summary>
    public delegate IntPtr SubclassProc(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam, UIntPtr id, UIntPtr data);
    [DllImport("comctl32.dll")] public static extern bool SetWindowSubclass(IntPtr hwnd, SubclassProc proc, UIntPtr id, UIntPtr data);
    [DllImport("comctl32.dll")] public static extern IntPtr DefSubclassProc(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);

    /// <summary>
    /// "Jarvis, lại đây / on top": đưa cửa sổ sang virtual desktop người dùng đang đứng (không nhảy sang desktop cũ
    /// đang chứa cửa sổ), rồi đưa lên trên cùng. Desktop hiện tại = desktop của cửa sổ đang được dùng.
    /// </summary>
    public static void BringToCurrentDesktop(IntPtr hwnd)
    {
        try
        {
            var vdm = (IVirtualDesktopManager)new VirtualDesktopManagerClass();
            if (vdm.IsWindowOnCurrentVirtualDesktop(hwnd, out var onCurrent) == 0 && onCurrent == 0)
            {
                var fg = GetForegroundWindow();
                if (fg != IntPtr.Zero && fg != hwnd && vdm.GetWindowDesktopId(fg, out var current) == 0 && current != Guid.Empty)
                    vdm.MoveWindowToDesktop(hwnd, ref current);
            }
        }
        catch (Exception)
        {
            // Máy không có virtual desktop (Windows Server, chính sách nhóm…): chỉ đưa lên trên cùng.
        }
        SetForegroundWindow(hwnd);
    }

    [ComImport, Guid("a5cd92ff-29be-454c-8d04-d82879fb3f1b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IVirtualDesktopManager
    {
        [PreserveSig] int IsWindowOnCurrentVirtualDesktop(IntPtr topLevelWindow, out int onCurrentDesktop);
        [PreserveSig] int GetWindowDesktopId(IntPtr topLevelWindow, out Guid desktopId);
        [PreserveSig] int MoveWindowToDesktop(IntPtr topLevelWindow, ref Guid desktopId);
    }

    [ComImport, Guid("aa509086-5ca9-4c25-8f95-589d3c07b48a")]
    private class VirtualDesktopManagerClass { }

    /// <summary>Lấy chuỗi JSON do Rust cấp rồi trả bộ nhớ lại cho Rust.</summary>
    public static string TakeString(IntPtr p)
    {
        if (p == IntPtr.Zero) return "";
        try { return Marshal.PtrToStringUTF8(p) ?? ""; }
        finally { jb_string_free(p); }
    }
}
