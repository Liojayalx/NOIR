using System.Windows;
using System.Windows.Media;

namespace Noir;

/// <summary>One of NOIR's themes, from the same list as the desktop's. Style is the kind of wallpaper that goes with it.</summary>
public sealed record Theme(string Name, Color Accent, Color Tint, string Style)
{
    public static readonly List<Theme> All = Read();
    // What App.xaml says is the first theme.
    static readonly Dictionary<string, Color> plain = new[] { "Accent", "Glow", "Focus", "Back", "Pane", "Card", "Raised", "Glass" }
        .ToDictionary(n => n, n => ((SolidColorBrush)Application.Current.Resources[n]).Color);

    static List<Theme> Read()
    {
        using var list = new StreamReader(typeof(Theme).Assembly.GetManifestResourceStream("themes.txt")!);
        static Color Hex(string six) => (Color)ColorConverter.ConvertFromString("#" + six);
        return [.. list.ReadToEnd().Split('\n').Where(l => l.Contains('\t')).Select(l => l.Trim().Split('\t')).Select(p => new Theme(p[0], Hex(p[1]), Hex(p[2]), p[3]))];
    }

    /// <summary>The one in use.</summary>
    public static Theme Now => All[Math.Clamp(NoirSettings.Win.Number(@"HKEY_CURRENT_USER\Software\NOIR", "Theme", 0) ?? 0, 0, All.Count - 1)];

    /// <summary>Gives the drawer and the settings the colors of the theme in use.</summary>
    public static void Show()
    {
        var now = Now;
        foreach (var (name, c) in plain)
        {
            var (from, to) = name is "Accent" or "Glow" or "Focus" ? (All[0].Accent, now.Accent) : (All[0].Tint, now.Tint);
            static byte Move(byte c, byte from, byte to) => (byte)Math.Clamp(c + to - from, 0, 255);
            var color = Color.FromArgb(c.A, Move(c.R, from.R, to.R), Move(c.G, from.G, to.G), Move(c.B, from.B, to.B));
            Application.Current.Resources[name] = new SolidColorBrush(color);
            if (name == "Glow") Application.Current.Resources["GlowColor"] = Color.FromRgb(color.R, color.G, color.B);
        }
    }
}
