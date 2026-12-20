using System.Globalization;
using System.Text;
using System.Text.Json;

namespace JarvisTerminal;

// Mở lại app thì dựng lại như lúc tắt: engine lưu thư mục / trợ lý từng tab và tab đang mở (session.json),
// phần này chuyển cây chia màn hình (_layout, _groups) sang / từ dạng chung của backend:
// {"tree":{"leaf":0} | {"h":true,"ratio":0.5,"a":…,"b":…} | null,"groups":[[0,1],[2]]} (lá / nhóm là chỉ số tab).
public sealed partial class MainWindow
{
    bool _layoutRestored;
    int _saveTicks;

    /// <summary>Lần đầu thanh tab khớp với các tab của engine: dựng lại bố cục đã lưu (engine đã kiểm tra hợp lệ).</summary>
    void RestoreLayoutOnce()
    {
        if (_layoutRestored) return;
        _layoutRestored = true;
        try
        {
            using var doc = JsonDocument.Parse(Native.TakeString(Native.jb_saved_layout(E)));
            var root = doc.RootElement;
            if (!root.TryGetProperty("tree", out var tree) || tree.ValueKind != JsonValueKind.Object) return;
            var node = ReadNode(tree);
            if (node == null || LeavesOf(node).Count < 2) return;
            _layout = node;
            _groups.Clear();
            if (root.TryGetProperty("groups", out var groups) && groups.ValueKind == JsonValueKind.Array)
                foreach (var g in groups.EnumerateArray())
                {
                    var list = g.EnumerateArray().Select(x => x.GetInt32()).Where(i => i >= 0 && i < _tabItems.Count).Select(i => _tabItems[i]).ToList();
                    if (list.Count > 0) _groups.Add(list);
                }
            _layoutVer++;
        }
        catch (Exception)
        {
            _layout = null;
            _groups.Clear();
        }
    }

    PaneNode? ReadNode(JsonElement e)
    {
        if (e.TryGetProperty("leaf", out var leaf))
        {
            int i = leaf.GetInt32();
            return i >= 0 && i < _tabItems.Count ? new PaneLeaf(_tabItems[i]) : null;
        }
        if (!e.TryGetProperty("a", out var ja) || !e.TryGetProperty("b", out var jb)) return null;
        var a = ReadNode(ja);
        var b = ReadNode(jb);
        if (a == null || b == null) return a ?? b;
        bool h = e.TryGetProperty("h", out var jh) && jh.GetBoolean();
        double r = e.TryGetProperty("ratio", out var jr) ? jr.GetDouble() : 0.5;
        return new PaneSplit(h, a, b) { Ratio = Math.Clamp(r, 0.1, 0.9) };
    }

    string LayoutJson()
    {
        var sb = new StringBuilder("{\"tree\":");
        void Write(PaneNode n)
        {
            if (n is PaneLeaf leaf) { sb.Append("{\"leaf\":").Append(_tabItems.IndexOf(leaf.Tab)).Append('}'); return; }
            var s = (PaneSplit)n;
            sb.Append("{\"h\":").Append(s.Horizontal ? "true" : "false")
              .Append(",\"ratio\":").Append(s.Ratio.ToString("R", CultureInfo.InvariantCulture))
              .Append(",\"a\":");
            Write(s.A);
            sb.Append(",\"b\":");
            Write(s.B);
            sb.Append('}');
        }
        if (_layout != null) Write(_layout); else sb.Append("null");
        sb.Append(",\"groups\":[");
        if (_layout != null)
            sb.Append(string.Join(",", _groups.Select(g => "[" + string.Join(",", g.Select(t => _tabItems.IndexOf(t)).Where(i => i >= 0)) + "]")));
        sb.Append("]}");
        return sb.ToString();
    }

    /// <summary>Lưu tab và bố cục (engine bỏ qua nếu không đổi). `now` = lưu ngay (lúc thoát), không thì khoảng mỗi giây.</summary>
    void SaveSession(bool now = false)
    {
        if (!_layoutRestored || (!now && ++_saveTicks < 30)) return;
        if (_tabItems.Count != Snap.Tabs.Count) return;   // thanh tab chưa khớp engine: để lần sau
        _saveTicks = 0;
        Native.jb_save_session(E, LayoutJson());
    }
}
