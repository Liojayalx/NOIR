using System.ComponentModel;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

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
                if (Themes.Count == 0) Themes = Look.Quick.Select(q => new QuickTheme(q.Name, q.Accent, Look.Paint(q, 320, 180))).ToList();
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

    public static void Apply(string theme)
    {
        var (w, h) = ((int)(SystemParameters.PrimaryScreenWidth * Look.Scale), (int)(SystemParameters.PrimaryScreenHeight * Look.Scale));
        Do(() =>
        {
            var quick = Look.Quick.Single(q => q.Name == theme);
            var folder = Directory.CreateDirectory(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "NoirSettings")).FullName;
            var file = Path.Combine(folder, theme + ".png");
            var png = new PngBitmapEncoder { Frames = { BitmapFrame.Create(Look.Paint(quick, w, h)) } };
            using (var stream = File.Create(file)) png.Save(stream);
            Win.SetWallpaper(file);
            Win.SetPersonalize("AppsUseLightTheme", false);
            Win.SetPersonalize("SystemUsesLightTheme", false);
            Win.SetAccent(quick.Accent.R, quick.Accent.G, quick.Accent.B);
        });
    }

    internal static void Uninstall(Win.InstalledApp app)
    {
        if (!Ask.Sure($"Uninstall {app.Name}?", "This starts the program's own uninstaller.", "Uninstall")) return;
        var (file, args) = Logic.SplitCommand(app.Uninstall);
        try { Win.Open(file, args); }
        catch (Exception e) { Say(e.Message); }
    }
}

/// <summary>The quick themes. Their wallpapers are drawn here, at the size of the screen they are for.</summary>
static class Look
{
    public sealed record Theme(string Name, Color Accent, bool Halo)
    {
        public override string ToString() => Name;
    }

    public static double Scale = 1;
    public static readonly Theme[] Quick =
    [
        new("Noir", Color.FromRgb(0x8E, 0x8C, 0xE0), true), new("Silver", Color.FromRgb(0x8A, 0x8D, 0x96), false), new("Midnight", Color.FromRgb(0x3C, 0x6F, 0xC8), false),
        new("Crimson", Color.FromRgb(0xB8, 0x32, 0x3C), true), new("Emerald", Color.FromRgb(0x2E, 0x8B, 0x5E), false), new("Ember", Color.FromRgb(0xC8, 0x7A, 0x32), true),
    ];

    public static BitmapSource Paint(Theme t, int width, int height)
    {
        Color A(byte alpha) => Color.FromArgb(alpha, t.Accent.R, t.Accent.G, t.Accent.B);
        var visual = new DrawingVisual();
        using (var d = visual.RenderOpen())
        {
            d.PushTransform(new ScaleTransform(width / 1600.0, height / 900.0));
            d.DrawRectangle(new LinearGradientBrush(Color.FromRgb(0x0A, 0x0A, 0x0C), Color.FromRgb(0x16, 0x16, 0x1A), 90), null, new(0, 0, 1600, 900));
            if (t.Halo)
            {
                d.DrawEllipse(new RadialGradientBrush(A(110), A(0)), null, new(800, 560), 760, 420);
                foreach (var (thick, alpha) in new (double, byte)[] { (34, 22), (18, 40), (9, 90) }) d.DrawEllipse(null, new Pen(new SolidColorBrush(A(alpha)), thick), new(800, 560), 270, 270);
                d.DrawEllipse(null, new Pen(new SolidColorBrush(Color.FromRgb(0xF4, 0xF3, 0xFA)), 4), new(800, 560), 270, 270);
                // Two ridges: fixed seed, so a theme always looks the same.
                foreach (var (floor, peak, shade) in new[] { (640, 210, (byte)0x15), (760, 150, (byte)0x09) })
                {
                    var random = new Random(floor);
                    var ridge = new StreamGeometry();
                    using (var g = ridge.Open())
                    {
                        g.BeginFigure(new(0, 900), true, true);
                        for (int x = 0; x <= 1600; x += 32)
                            g.LineTo(new(x, floor - peak * Math.Exp(-Math.Pow((x - 800) / 330.0, 2)) - random.Next(0, 46) + Math.Sin(x / 130.0 + floor) * 24), true, false);
                        g.LineTo(new(1600, 900), true, false);
                    }
                    d.DrawGeometry(new LinearGradientBrush(Color.FromRgb((byte)(shade + 14), (byte)(shade + 14), (byte)(shade + 18)), Color.FromRgb(6, 6, 8), 90), new Pen(new SolidColorBrush(A(70)), 1.5), ridge);
                }
            }
            else
                for (int i = 0; i < 26; i++) // Silk: many thin lines that drift apart.
                {
                    var wave = new StreamGeometry();
                    using (var g = wave.Open())
                    {
                        g.BeginFigure(new(-20, 640 + i * 5), false, false);
                        g.BezierTo(new(420, 900 - i * 13), new(760, 220 + i * 17), new(1620, 300 + i * 4), true, false);
                    }
                    d.DrawGeometry(null, new Pen(new SolidColorBrush(i == 0 ? Color.FromRgb(0xEC, 0xEC, 0xF2) : A((byte)(150 - i * 5))), i == 0 ? 3 : 7), wave);
                }
            d.Pop();
        }
        var bitmap = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(visual);
        bitmap.Freeze();
        return bitmap;
    }
}
