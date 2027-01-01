using System.ComponentModel;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;
using Noir;

namespace NoirSettings;

public sealed record Fact(string Glyph, string Name, string Value, bool? Good = null)
{
    public override string ToString() => $"{Name}: {Value}"; // What a screen reader says.
}
public sealed record QuickTheme(string Name, Color Accent, ImageSource Picture)
{
    public override string ToString() => Name; // What a screen reader says.
}

/// <summary>What the panels at the top of the pages show. All of it is read from this PC.</summary>
public sealed class Live : INotifyPropertyChanged
{
    public static readonly Live Now = new();
    public event PropertyChangedEventHandler? PropertyChanged;

    // The person and the PC
    public string UserName { get; private set; } = Environment.UserName;
    public string Email { get; private set; } = "";
    public string Role { get; private set; } = "";
    public string AccountKind => Email == "" ? "Local account" : "Microsoft account";
    public string AccountDetail => Email == "" ? "Signed in on this PC only" : "Connected";
    public ImageSource? Picture { get; private set; }
    public string Greeting => $"{Logic.Greeting(DateTime.Now.Hour)}, {UserName.Split(' ')[0]}";
    public string PcName { get; } = Environment.MachineName;
    public string Edition { get; private set; } = "";
    public string Version { get; private set; } = "";
    public string Specs { get; private set; } = "";
    public ImageSource? Wallpaper { get; private set; }

    // Meters
    readonly Queue<double> cpu = new(), ram = new(), gpu = new();
    public string Cpu { get; private set; } = "–";
    public string Ram { get; private set; } = "–";
    public string RamDetail { get; private set; } = "";
    public string Gpu { get; private set; } = "–";
    public PointCollection? CpuLine { get; private set; }
    public PointCollection? RamLine { get; private set; }
    public PointCollection? GpuLine { get; private set; }
    public double StorageUsed { get; private set; }
    public string Storage { get; private set; } = "";
    public string Down { get; private set; } = "–";
    public string Up { get; private set; } = "–";

    // Pages
    public string NetName { get; private set; } = "";
    public string NetState { get; private set; } = "Checking...";
    public string NetSecurity { get; private set; } = "";
    public string NetGlyph { get; private set; } = "\uE774";
    public bool Online { get; private set; }
    public List<Fact> Devices { get; private set; } = [];
    public string DevicesTitle { get; private set; } = "Connected devices";
    public string Clock => DateTime.Now.ToShortTimeString();
    public string Date => DateTime.Now.ToLongDateString();
    public string Zone => TimeZoneInfo.Local.DisplayName;
    public string AppCount { get; private set; } = "–";
    public string AppSize { get; private set; } = "–";
    public string StartupCount { get; private set; } = "–";
    public List<Fact> SearchFacts { get; private set; } = [];
    public string UpdateTitle { get; private set; } = "Checking...";
    public string UpdateDetail { get; private set; } = "";
    public string UpdateGlyph { get; private set; } = "\uE895";
    public bool Checking { get; private set; }
    public List<Fact> Security { get; private set; } = [];
    public Brush Accent { get; private set; } = Brushes.Gray;
    public List<QuickTheme> Themes { get; private set; } = [];

    void Changed(string? name = null) => PropertyChanged?.Invoke(this, new(name));

    // ---- Reading ------------------------------------------------------------------------------------------------------

    public void LoadPerson()
    {
        UserName = Win.Try(Win.FullName) ?? UserName;
        Email = Win.Try(Win.Email) ?? "";
        Role = Win.Try(() => Win.Administrator()) ? "Administrator" : "Standard user";
        Picture = Win.Try(() => Win.Picture() is { } p ? Load(p, 160) : null);
        (Edition, Version) = Win.Try(() => Win.Edition());
        LoadLook();
        Changed();
        Specs = string.Join("  •  ", new[] { Win.Try(() => Win.Processor), Win.Try(() => Win.Graphics) }.Where(s => !string.IsNullOrEmpty(s)));
        Changed(nameof(Specs));
    }

    void LoadLook()
    {
        Wallpaper = Win.Try(() => Win.Wallpaper() is { } w ? Load(w, 720) : null);
        var (r, g, b) = Win.Try(() => Win.Accent());
        Accent = Frozen(new SolidColorBrush(Color.FromRgb(r, g, b)));
        Changed();
    }

    public void LoadPage(string id)
    {
        switch (id)
        {
            case "network":
                var n = Win.Try(() => Win.Network());
                (NetName, NetSecurity, Online) = n is { } net ? (net.Name, net.Security, net.Online) : ("Not connected", "–", false);
                NetGlyph = n?.Wifi == true ? "\uE701" : "\uE839";
                NetState = n == null ? "No connection" : Online ? "Connected to the internet" : "Connected, no internet";
                break;
            case "devices":
                var found = Win.Try(Win.Devices) ?? [];
                Devices = found.Select(d => new Fact(DeviceGlyph(d.Kind), d.Name, d.Battery is { } b ? $"{d.Kind} • {b}%" : d.Kind)).ToList();
                var printer = "";
                var printers = Win.Try(() => Win.Printers(out printer)) ?? [];
                Devices.AddRange(printers.Where(p => p == printer).Select(p => new Fact("\uE749", p, "Default printer")));
                DevicesTitle = $"Connected devices ({Devices.Count})";
                break;
            case "apps":
                var apps = Win.Try(Win.Apps) ?? [];
                (AppCount, AppSize) = (apps.Count.ToString(), Logic.Size(apps.Sum(a => a.Bytes)));
                StartupCount = (Win.Try(Win.Startup) ?? []).Count(s => Win.StartsUp(s) == true).ToString();
                break;
            case "search":
                var index = Win.Try(() => ((int, int)?)Win.Index());
                SearchFacts =
                [
                    new("\uE8B7", "Indexed items", index is { } i ? i.Item1.ToString("N0") : "Not running"),
                    new("\uE823", "Waiting", index is { } w ? w.Item2.ToString("N0") : "–"),
                    new("\uE81C", "Search history", Win.Number(Win.Search, "IsDeviceSearchHistoryEnabled", 1) != 0 ? "On" : "Off"),
                    new("\uE753", "Cloud content", Win.Number(Win.Search, "IsMSACloudSearchEnabled", 1) != 0 ? "On" : "Off"),
                ];
                break;
            case "update":
                Security = new (int Provider, string Glyph, string Name)[] { (4, "\uEA18", "Virus & threat protection"), (1, "\uE774", "Firewall & network protection"), (2, "\uE777", "Automatic updates"), (32, "\uE7EF", "User Account Control") }
                    .Select(p => Win.Try(() => Win.Healthy(p.Provider)) is var ok ? new Fact(p.Glyph, p.Name, ok switch { true => "On", false => "Needs attention", _ => "Unknown" }, ok) : null!).ToList();
                Changed();
                if (!Checking) LoadUpdates(online: false);
                break;
            case "personalization":
                LoadLook();
                if (Themes.Count == 0) Themes = Theme.All.Select(t => new QuickTheme(t.Name, t.Accent, Wallpapers.Paint(t, 240, 135))).ToList();
                break;
        }
        Changed();
    }

    public void LoadUpdates(bool online)
    {
        (Checking, UpdateGlyph) = (true, "\uE895");
        UpdateTitle = online ? "Checking for updates..." : "Reading the last result...";
        Changed();
        try
        {
            var waiting = Win.Updates(online);
            var last = Win.Try(() => Win.LastUpdateCheck());
            (UpdateTitle, UpdateGlyph) = Win.Try(() => Win.RestartNeeded) ? ("Restart needed", "\uE7E8")
                : waiting.Count > 0 ? ($"{waiting.Count} {(waiting.Count == 1 ? "update" : "updates")} available", "\uE896") : ("You're up to date", "\uE73E");
            UpdateDetail = waiting.Count > 0 ? string.Join("\n", waiting.Take(3)) : last is { } d ? $"Last checked: {d:g}" : "";
        }
        catch (Exception e) { (UpdateTitle, UpdateDetail, UpdateGlyph) = ("Could not check for updates", e.Message, "\uE783"); }
        Checking = false;
        Changed();
    }

    Counters? counters;

    /// <summary>Called once a second, only while a page with meters is on screen.</summary>
    public void Sample()
    {
        counters ??= new();
        var now = Win.Try(() => counters.Read());
        var (used, total) = Win.Memory();
        double share = 100.0 * used / total;
        (Cpu, CpuLine) = (Percent(now.Cpu), Line(cpu, now.Cpu ?? 0));
        (Gpu, GpuLine) = (Percent(now.Gpu), Line(gpu, now.Gpu ?? 0));
        (Ram, RamLine) = (Percent(share), Line(ram, share));
        RamDetail = $"{used / 1073741824.0:0.0} / {Math.Round(total / 1073741824.0)} GB";
        (Down, Up) = (now.Down is { } d ? Logic.Speed(d) : "–", now.Up is { } u ? Logic.Speed(u) : "–");
        var disk = new DriveInfo(Path.GetPathRoot(Environment.SystemDirectory)!);
        StorageUsed = 100.0 * (disk.TotalSize - disk.AvailableFreeSpace) / disk.TotalSize;
        Storage = $"{Logic.Size(disk.AvailableFreeSpace)} free of {Logic.Size(disk.TotalSize)}";
        Changed();
    }

    public void Tick() => Changed(nameof(Clock));

    static string Percent(double? v) => v is { } p ? $"{p:0}%" : "–";

    /// <summary>The last 30 seconds as a line 100 wide and 24 high.</summary>
    static PointCollection Line(Queue<double> past, double value)
    {
        past.Enqueue(value);
        if (past.Count > 30) past.Dequeue();
        var points = new PointCollection(past.Select((v, i) => new Point((30 - past.Count + i) * 100 / 29.0, 23 - v * 0.22)));
        points.Freeze();
        return points;
    }

    static string DeviceGlyph(string kind) => kind switch
    {
        "Mouse" => "\uE962", "Keyboard" => "\uE765", "Headphone" or "Headset" => "\uE7F6", "Speakers" or "Speaker" => "\uE7F5", "Microphone" => "\uE720", "Monitor" or "Display" => "\uE7F4",
        "Gamepad" or "GameController" => "\uE7FC", "Phone" => "\uE8EA", "Webcam" or "Camera" => "\uE722", "Printer" => "\uE749", _ when kind.Contains("Storage") || kind.Contains("Drive") => "\uE88E", _ => "\uE772",
    };

    static BitmapImage Load(string path, int width)
    {
        var b = new BitmapImage();
        b.BeginInit();
        (b.UriSource, b.DecodePixelWidth, b.CacheOption) = (new(path), width, BitmapCacheOption.OnLoad);
        b.CreateOptions = BitmapCreateOptions.IgnoreImageCache; // Windows reuses one file name for every wallpaper.
        b.EndInit();
        return Frozen(b);
    }

    static T Frozen<T>(T x) where T : Freezable
    {
        x.Freeze();
        return x;
    }

    // ---- Acting ---------------------------------------------------------------------------------------------------------

    /// <summary>Set by the window: shows a line above the page, reads the page again, and the window itself.</summary>
    public static Action<string, bool> Tell = (_, _) => { };
    public static Action Reload = () => { };
    public static IntPtr Window;
    public static void Say(string text, bool bad = true) => Tell(text, bad);

    /// <summary>Does something that may take a while, says how it went, and shows what Windows reports afterwards.</summary>
    public static void Work(Action work) => Win.Run(() =>
    {
        Say("Working...", bad: false);
        try
        {
            work();
            Say("Done.", bad: false);
        }
        catch (Exception e) { Say((e as AggregateException)?.InnerException?.Message ?? e.Message); }
        Reload();
    });

    static void Do(Action work) => Win.Run(() =>
    {
        try { work(); }
        catch (Exception e) { Say(e.Message); }
        Now.LoadLook();
    });

    public static void PickWallpaper()
    {
        var dialog = new OpenFileDialog { Title = "Choose a background", Filter = "Pictures|*.jpg;*.jpeg;*.png;*.bmp" };
        if (dialog.ShowDialog() == true) Do(() => Win.SetWallpaper(dialog.FileName));
    }

    public static void SetAccent(Color c) => Do(() => Win.SetAccent(c.R, c.G, c.B));

    public static void Apply(string theme) => Do(() =>
    {
        var quick = Theme.All.Single(t => t.Name == theme);
        Wallpapers.Use(quick);
        Win.SetPersonalize("AppsUseLightTheme", false);
        Win.SetPersonalize("SystemUsesLightTheme", false);
        Win.SetAccent(quick.Accent.R, quick.Accent.G, quick.Accent.B);
        Pages.SetTheme(Theme.All.IndexOf(quick));
    });

    internal static void Uninstall(Win.InstalledApp app)
    {
        if (!Ask.Sure($"Uninstall {app.Name}?", "This starts the program's own uninstaller.", "Uninstall")) return;
        var (file, args) = Logic.SplitCommand(app.Uninstall);
        try { Win.Open(file, args); }
        catch (Exception e) { Say(e.Message); }
    }
}

/// <summary>The themes' wallpapers, drawn here at the size of the screen they are for.</summary>
static class Wallpapers
{
    public static double Scale = 1;
    public static readonly string[] Styles = ["Halo", "Silk", "Stars", "Aurora", "Peaks", "Grid"];
    static readonly string Folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "NoirSettings");

    /// <summary>Draws the theme's wallpaper and puts it on the desktop.</summary>
    public static void Use(Theme t)
    {
        var file = Path.Combine(Directory.CreateDirectory(Folder).FullName, $"{t.Name} {t.Style}.png");
        var picture = Paint(t, (int)(SystemParameters.PrimaryScreenWidth * Scale), (int)(SystemParameters.PrimaryScreenHeight * Scale));
        var png = new PngBitmapEncoder { Frames = { BitmapFrame.Create(picture) } };
        using (var stream = File.Create(file)) png.Save(stream);
        Win.SetWallpaper(file);
    }

    /// <summary>The style of a wallpaper from here, or null for any other.</summary>
    public static string? StyleOf(string? file) =>
        file != null && Path.GetDirectoryName(file) is { } folder && folder.Equals(Folder, StringComparison.OrdinalIgnoreCase) ? Path.GetFileNameWithoutExtension(file).Split(' ')[^1] : null;

    public static BitmapSource Paint(Theme t, int width, int height)
    {
        Color A(byte alpha) => Color.FromArgb(alpha, t.Accent.R, t.Accent.G, t.Accent.B);
        static Color Dark(int c) => Color.FromRgb((byte)c, (byte)c, (byte)(c + 2));
        var random = new Random(1); // A fixed seed, so a theme always looks the same.
        var visual = new DrawingVisual();
        using (var d = visual.RenderOpen())
        {
            // A mountain range, highest in the middle or all along.
            void Ridge(int floor, int peak, int shade, bool middle, byte edge)
            {
                var ridge = new StreamGeometry();
                using (var g = ridge.Open())
                {
                    g.BeginFigure(new(0, 900), true, true);
                    for (int x = 0; x <= 1600; x += 32)
                    {
                        var high = middle ? Math.Exp(-Math.Pow((x - 800) / 330.0, 2)) : Math.Abs(Math.Sin(x / 240.0 + floor) + Math.Sin(x / 97.0 + peak)) / 2;
                        g.LineTo(new(x, floor - peak * high - random.Next(0, 46) + Math.Sin(x / 130.0 + floor) * 24), true, false);
                    }
                    g.LineTo(new(1600, 900), true, false);
                }
                d.DrawGeometry(new LinearGradientBrush(Dark(shade + 14), Dark(6), 90), new Pen(new SolidColorBrush(A(edge)), 1.5), ridge);
            }
            void Stars(int count, int floor)
            {
                for (int i = 0; i < count; i++)
                {
                    var (at, size, bright) = (new Point(random.NextDouble() * 1600, random.NextDouble() * floor), 0.6 + Math.Pow(random.NextDouble(), 4) * 2.4, (byte)random.Next(60, 230));
                    if (size > 2) d.DrawEllipse(new RadialGradientBrush(A(120), A(0)), null, at, size * 9, size * 9);
                    d.DrawEllipse(new SolidColorBrush(Color.FromArgb(bright, 0xF4, 0xF3, 0xFA)), null, at, size, size);
                }
            }

            d.PushTransform(new ScaleTransform(width / 1600.0, height / 900.0));
            d.DrawRectangle(new LinearGradientBrush(Dark(0x0A), Dark(0x16), 90), null, new(0, 0, 1600, 900));
            switch (t.Style)
            {
                case "Halo":
                    d.DrawEllipse(new RadialGradientBrush(A(110), A(0)), null, new(800, 560), 760, 420);
                    foreach (var (thick, alpha) in new (double, byte)[] { (34, 22), (18, 40), (9, 90) }) d.DrawEllipse(null, new Pen(new SolidColorBrush(A(alpha)), thick), new(800, 560), 270, 270);
                    d.DrawEllipse(null, new Pen(new SolidColorBrush(Color.FromRgb(0xF4, 0xF3, 0xFA)), 4), new(800, 560), 270, 270);
                    Ridge(640, 210, 0x15, true, 70);
                    Ridge(760, 150, 0x09, true, 70);
                    break;
                case "Silk": // Many thin lines that drift apart.
                    for (int i = 0; i < 26; i++)
                    {
                        var wave = new StreamGeometry();
                        using (var g = wave.Open())
                        {
                            g.BeginFigure(new(-20, 640 + i * 5), false, false);
                            g.BezierTo(new(420, 900 - i * 13), new(760, 220 + i * 17), new(1620, 300 + i * 4), true, false);
                        }
                        d.DrawGeometry(null, new Pen(new SolidColorBrush(i == 0 ? Color.FromRgb(0xEC, 0xEC, 0xF2) : A((byte)(150 - i * 5))), i == 0 ? 3 : 7), wave);
                    }
                    break;
                case "Stars": // A clear night with a band of haze.
                    d.PushTransform(new RotateTransform(-24, 800, 450));
                    d.DrawEllipse(new RadialGradientBrush(A(95), A(0)), null, new(800, 430), 1100, 190);
                    d.DrawEllipse(new RadialGradientBrush(A(70), A(0)), null, new(980, 410), 420, 110);
                    d.Pop();
                    Stars(420, 900);
                    Ridge(860, 70, 0x05, false, 45);
                    break;
                case "Aurora": // Curtains of light over the hills.
                    Stars(140, 520);
                    for (int c = 0; c < 3; c++)
                        for (int x = 0; x < 1600; x += 5)
                        {
                            var foot = 470 + c * 70 + Math.Sin(x / 210.0 + c * 2) * 70 + Math.Sin(x / 83.0 + c) * 22;
                            var high = 250 + Math.Sin(x / 47.0 + c * 3) * 60 + Math.Sin(x / 19.0) * 24;
                            var light = new LinearGradientBrush([new(A(0), 0), new(A((byte)(58 - c * 14)), 0.75), new(A(0), 1)], 90);
                            d.DrawRectangle(light, null, new(x, foot - high, 6, high));
                        }
                    Ridge(760, 130, 0x0B, false, 60);
                    Ridge(850, 80, 0x03, false, 40);
                    break;
                case "Peaks": // Ranges behind each other, with the light behind them.
                    d.DrawEllipse(new RadialGradientBrush(A(130), A(0)), null, new(1120, 420), 700, 380);
                    d.DrawEllipse(new SolidColorBrush(Color.FromRgb(0xF4, 0xF3, 0xFA)), null, new(1120, 330), 46, 46);
                    foreach (var (floor, peak, shade) in new[] { (560, 260, 0x24), (660, 220, 0x1A), (770, 170, 0x10), (870, 110, 0x06) }) Ridge(floor, peak, shade, false, (byte)(shade * 3));
                    break;
                case "Grid": // A floor of lines that runs to a low sun.
                    d.DrawEllipse(new RadialGradientBrush(A(120), A(0)), null, new(800, 560), 820, 330);
                    d.DrawEllipse(new LinearGradientBrush(Color.FromRgb(0xF4, 0xF3, 0xFA), t.Accent, 90), null, new(800, 470), 170, 170);
                    d.PushClip(new EllipseGeometry(new Point(800, 470), 171, 171));
                    for (int i = 0; i < 6; i++) d.DrawRectangle(new SolidColorBrush(Dark(0x12)), null, new(600, 455 + i * 24, 400, 3 + i * 2.4));
                    d.Pop();
                    d.DrawRectangle(new LinearGradientBrush(Dark(0x0D), Dark(0x07), 90), null, new(0, 580, 1600, 320));
                    for (int i = -30; i <= 30; i++) d.DrawLine(new Pen(new SolidColorBrush(A(95)), 1.6), new(800 + i * 34, 580), new(800 + i * 250, 900));
                    for (double y = 1; y < 330; y *= 1.45) d.DrawLine(new Pen(new SolidColorBrush(A(95)), 1.6), new(0, 579 + y), new(1600, 579 + y));
                    break;
            }
            d.Pop();
        }
        var bitmap = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(visual);
        bitmap.Freeze();
        return bitmap;
    }
}
