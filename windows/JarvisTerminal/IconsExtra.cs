namespace JarvisTerminal;

/// <summary>
/// Icon vẽ tay bổ sung (path 24×24, fill nonzero: viền ngoài theo chiều kim đồng hồ, lỗ khoét ngược chiều).
/// Để riêng khỏi Icons.cs vì file đó do script sinh ra.
/// </summary>
public static partial class Icons
{
    static Icons()
    {
        // Khiên có dấu tick (Auto Approve).
        Paths["shield-check"] = "F1 M12,2.5 L19.5,5.2 L19.5,11.5 C19.5,16 16.5,19.8 12,21.5 C7.5,19.8 4.5,16 4.5,11.5 L4.5,5.2 Z M7.6,12.2 L11,15.6 L16.6,10 L15.2,8.6 L11,12.8 L9,10.8 Z";
        // Biểu tượng sidebar bên phải: khung + cột phải đặc.
        Paths["sidebar-right"] = "F1 M3,4 L21,4 L21,20 L3,20 Z M4.8,5.8 L4.8,18.2 L19.2,18.2 L19.2,5.8 Z M14,5.8 L19.2,5.8 L19.2,18.2 L14,18.2 Z";
        // Mũi tên quay lại (chevron trái, đậm).
        Paths["arrow-left"] = "F1 M14.6,5.4 L16,6.8 L10.8,12 L16,17.2 L14.6,18.6 L8,12 Z";
        // Làm mới: vòng cung hở + đầu mũi tên.
        Paths["refresh"] = "F1 M20.37,13.48 A8.5,8.5 0 1 1 18.51,6.53 L17.13,7.69 A6.7,6.7 0 1 0 18.6,13.16 Z M20.12,5.18 L20.07,9.79 L15.52,9.04 Z";
        // Trang giấy có góc gập và hai dòng chữ.
        Paths["doc"] = "F1 M6,3 L13.5,3 L19,8.5 L19,21 L6,21 Z M8.5,12 L8.5,13.5 L16.5,13.5 L16.5,12 Z M8.5,16 L8.5,17.5 L16.5,17.5 L16.5,16 Z";
        // Ẩn header + footer: hai mũi tên chụm vào một vạch ngang (như rectangle.compress.vertical).
        Paths["chrome-hide"] = "F1 M5,3.5 L19,3.5 L12,10.5 Z M5,20.5 L19,20.5 L12,13.5 Z M3,11.2 L21,11.2 L21,12.8 L3,12.8 Z";
        // Hiện lại header + footer: hai mũi tên tách ra khỏi vạch ngang (như rectangle.expand.vertical).
        Paths["chrome-show"] = "F1 M5,10.5 L19,10.5 L12,3.5 Z M5,13.5 L19,13.5 L12,20.5 Z M3,11.2 L21,11.2 L21,12.8 L3,12.8 Z";
    }
}
