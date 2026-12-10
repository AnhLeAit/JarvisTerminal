using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace JarvisTerminal;

public static partial class Icons
{
    /// <summary>Icon dạng PathIcon cỡ `size` px (mặc định 16), màu theo Foreground như FontIcon.</summary>
    public static PathIcon Element(string name, double size = 16)
    {
        var geo = (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), Paths.TryGetValue(name, out var d) ? d : Paths["info"]);
        geo.Transform = new ScaleTransform { ScaleX = size / 24, ScaleY = size / 24 };
        return new PathIcon { Data = geo, Width = size, Height = size, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
    }
}

/// <summary>Dùng trong XAML: &lt;local:IconView Icon="mic-slash" Size="16" /&gt;.</summary>
public sealed class IconView : ContentControl
{
    public static readonly DependencyProperty IconProperty = DependencyProperty.Register(nameof(Icon), typeof(string), typeof(IconView), new PropertyMetadata("", (d, _) => ((IconView)d).Rebuild()));
    public static readonly DependencyProperty SizeProperty = DependencyProperty.Register(nameof(Size), typeof(double), typeof(IconView), new PropertyMetadata(16.0, (d, _) => ((IconView)d).Rebuild()));

    public string Icon { get => (string)GetValue(IconProperty); set => SetValue(IconProperty, value); }
    public double Size { get => (double)GetValue(SizeProperty); set => SetValue(SizeProperty, value); }

    public IconView()
    {
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Center;
        VerticalContentAlignment = VerticalAlignment.Center;
        VerticalAlignment = VerticalAlignment.Center;
    }

    void Rebuild()
    {
        if (string.IsNullOrEmpty(Icon)) { Content = null; return; }
        Content = Icons.Element(Icon, Size);
    }
}
