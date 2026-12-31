using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace NoirLaunch;

public sealed record Section(string Name, bool Featured, List<Tile> Tiles);

/// <summary>One app on screen. Its path, icon and status arrive after the drawer is already visible.</summary>
public sealed class Tile(AppEntry app) : INotifyPropertyChanged
{
    const string DefaultGlyph = "\uECAA";

    public AppEntry App => app;
    public string Name => app.Name;
    public string? Path { get; private set; }
    public string? Exe { get; private set; }
    public ImageSource? Icon { get; private set; }
    public string Glyph { get; private set; } = Symbol(app.Icon) ?? "";
    public string Status { get; private set; } = "";
    public string Badge { get; private set; } = "";
    public string? Tip { get; private set; }
    public bool Missing { get; private set; }
    public bool Ambiguous { get; private set; }
    public bool Resolved { get; private set; }

    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>"glyph:E74D" to the character itself.</summary>
    static string? Symbol(string? icon) =>
        icon?.StartsWith("glyph:", StringComparison.OrdinalIgnoreCase) == true
        && int.TryParse(icon[6..], System.Globalization.NumberStyles.HexNumber, null, out int code) && code is > 0 and < 0xD800 or > 0xDFFF and <= 0xFFFF
            ? ((char)code).ToString() : null;

    public void Resolve(Lazy<Dictionary<string, string>> installed, bool script)
    {
        if (script)
        {
            var found = Catalog.Find(Catalog.Expand(app.Target ?? ""));
            Path = found.Count == 1 ? found[0] : null; // Running the wrong script is worse than running none.
            Ambiguous = found.Count > 1;
            Tip = Ambiguous ? $"{found.Count} scripts match {app.Target}. Put the full name in apps.json." : Path ?? $"No file matches {app.Target}";
        }
        else
        {
            Path = Shell.Locate(app, installed);
            Tip = Path == null ? "Not found on this PC. Set its target in apps.json." : null;
        }
        Missing = Path == null;
        if (Path != null && !script)
        {
            var (exe, icon, index) = Shell.Behind(Path);
            Exe = app.Process ?? (File.Exists(exe) ? exe : null);
            if (Glyph == "") Icon = app.Icon is { Length: > 0 } custom ? Shell.Icon(Catalog.Expand(custom), 0) : null;
            if (Glyph == "") Icon ??= Shell.Icon(icon, index);
        }
        if (Glyph == "" && Icon == null) Glyph = DefaultGlyph;
        Resolved = true;
        Refresh();
    }

    /// <summary>Updates status and badge. Only runs when the drawer opens, so nothing polls in the background.</summary>
    public void Refresh()
    {
        Process[] running = Exe != null && (app.Status == "process" || app.Badge != null)
            ? Process.GetProcessesByName(System.IO.Path.GetFileNameWithoutExtension(Exe)) : [];
        Status = app.Status switch
        {
            "recyclebin" => Shell.RecycleBinStatus(),
            "process" => Exe == null ? "" : running.Length > 0 ? "Running" : "Idle",
            var text => text ?? "",
        };
        Badge = app.Badge?.ToString() switch
        {
            null or "0" => "",
            "title" => running.Select(p => Regex.Match(p.MainWindowTitle, @"^\((\d+)\)").Groups[1].Value).FirstOrDefault(n => n != "") ?? "",
            var number => number,
        };
        foreach (var p in running) p.Dispose();
        PropertyChanged?.Invoke(this, new(null)); // WPF moves binding updates to the UI thread itself.
    }
}

public partial class MainWindow : Window
{
    public static readonly string ConfigPath = System.IO.Path.Combine(AppContext.BaseDirectory, "apps.json");

    /// <summary>Something the user should know even while the drawer is closed.</summary>
    public event Action<string>? Problem;

    readonly IntPtr handle;
    Catalog catalog = new();
    List<(Category Category, List<Tile> Tiles)> all = [];
    List<Tile> scripts = [];
    DateTime loaded;
    string? error;
    Hotkey? hotkey;
    string tab = "All";
    int scans;
    bool scanning;
    bool open;
    DateTime closedAt;
    IntPtr previous;

    public MainWindow()
    {
        InitializeComponent();
        handle = new WindowInteropHelper(this).EnsureHandle();
        // A tool window has no Alt+Tab entry either.
        SetWindowLong(handle, GWL_EXSTYLE, GetWindowLong(handle, GWL_EXSTYLE) | WS_EX_TOOLWINDOW);
        Deactivated += (_, _) => Close(restoreFocus: false);
    }

    // ---- Config -----------------------------------------------------------------------------------------------------

    public void Reload()
    {
        try
        {
            if (!File.Exists(ConfigPath)) WriteStarter();
            loaded = File.GetLastWriteTimeUtc(ConfigPath);
            var read = Catalog.Parse(File.ReadAllText(ConfigPath));
            if (read.Scan == null)
            {
                var kept = $"apps.old-{DateTime.Now:yyyyMMdd-HHmmss}.json";
                File.Move(ConfigPath, System.IO.Path.Combine(AppContext.BaseDirectory, kept));
                WriteStarter();
                loaded = File.GetLastWriteTimeUtc(ConfigPath);
                read = Catalog.Parse(File.ReadAllText(ConfigPath));
                Problem?.Invoke($"apps.json now holds sorting rules instead of a fixed list. Your previous file is kept as {kept}.");
            }
            catalog = read;
            error = null;
        }
        catch (Exception e) when (e is JsonException or IOException or UnauthorizedAccessException)
        {
            // The last good tiles stay on screen. JsonException counts lines from 0 and repeats itself after "Path:".
            error = e is JsonException { LineNumber: { } line } ? $"apps.json, line {line + 1}: {e.Message.Split(" Path:")[0]}" : $"apps.json: {e.Message}";
            Show(tab);
            return;
        }

        scripts = catalog.Scripts.Select(a => new Tile(a)).ToList();
        HotkeyBadge.Text = catalog.Hotkey.Replace("+", " + ");
        Show(tab);

        hotkey?.Dispose();
        hotkey = new Hotkey(handle, catalog.Hotkey, Toggle);
        if (!hotkey.Registered)
            Problem?.Invoke($"{catalog.Hotkey} is not available, probably because another app uses it. Change \"hotkey\" in apps.json.");

        Scan(known: []);
    }

    static void WriteStarter()
    {
        using var starter = typeof(MainWindow).Assembly.GetManifestResourceStream("apps.json")!;
        using var file = File.Create(ConfigPath);
        starter.CopyTo(file);
    }

    /// <summary>Looks for apps in the background and shows what changed. Tiles that are already known keep their icon.</summary>
    void Scan(List<Tile> known)
    {
        var (id, config, commands) = (++scans, catalog, scripts);
        scanning = true;
        var worker = new Thread(() =>
        {
            foreach (var t in commands) t.Resolve(new([]), script: true);
            var menu = NoirLaunch.Scan.StartMenu();
            var installed = new Lazy<Dictionary<string, string>>(() =>
                menu.GroupBy(f => f.App.Name, StringComparer.OrdinalIgnoreCase).ToDictionary(g => g.Key, g => g.First().App.Target!, StringComparer.OrdinalIgnoreCase));
            var old = known.GroupBy(t => t.App).ToDictionary(g => g.Key, g => g.First());
            var next = config.Organize(config.Scan == true ? NoirLaunch.Scan.Everything(menu) : [])
                .Select(x => (x.Category, Tiles: x.Apps.Select(a => old.GetValueOrDefault(a) ?? new Tile(a)).ToList())).ToList();
            Dispatcher.BeginInvoke(() =>
            {
                if (id != scans) return; // A newer scan is on its way.
                scanning = false;
                bool same = all.SelectMany(x => x.Tiles).SequenceEqual(next.SelectMany(x => x.Tiles)) && ShownScripts().SequenceEqual(Scripts.Items.OfType<Tile>());
                all = next;
                if (!same) Show(tab); // Rebuilding for nothing would lose the scroll position.
            });
            foreach (var t in next.SelectMany(x => x.Tiles))
                if (t.Resolved) t.Refresh(); else t.Resolve(installed, script: false);
        })
        { IsBackground = true };
        worker.SetApartmentState(ApartmentState.STA); // The Windows shell objects need it.
        worker.Start();
    }

    // ---- What is on screen --------------------------------------------------------------------------------------------

    void Show(string newTab)
    {
        tab = newTab;
        var text = Search.Text;
        var sections = all
            .Select(x => new Section(x.Category.Name, x.Category.Featured, x.Tiles.Where(t => Catalog.Matches(x.Category, t.Name, tab, text)).ToList()))
            .Where(s => s.Tiles.Count > 0).ToList();
        Sections.ItemsSource = sections;
        Scripts.ItemsSource = ShownScripts();
        bool anyScript = tab == "All" && ShownScripts().Any(s => Catalog.Matches(new(), s.Name, "All", text));
        ScriptArea.Visibility = anyScript ? Visibility.Visible : Visibility.Collapsed;

        int shown = sections.SelectMany(s => s.Tiles).DistinctBy(t => t.Name).Count(); // Favourites are listed twice.
        Subtitle.Text = error ?? (all.Count == 0 ? "Looking for your apps..."
            : shown == 0 && text.Trim() != "" ? $"Press Enter to run “{text.Trim()}”"
            : $"{shown} {(shown == 1 ? "App" : "Apps")} • {(text.Trim() != "" ? "Search" : tab == "All" ? "Active" : tab)}");
        Subtitle.Foreground = error == null ? (Brush)FindResource("Muted") : Brushes.LightCoral;
    }

    /// <summary>Scripts that are not on this PC stay out of the way, unless there is something to explain.</summary>
    List<Tile> ShownScripts() => scripts.Where(s => s.Resolved && (!s.Missing || s.Ambiguous)).ToList();

    void Search_TextChanged(object sender, TextChangedEventArgs e) => Show(tab);

    void Tab_Checked(object sender, RoutedEventArgs e)
    {
        if (IsInitialized) Show((string)((RadioButton)sender).Content);
    }

    void Settings_Click(object sender, RoutedEventArgs e)
    {
        Close(restoreFocus: false);
        ((Noir.App)Application.Current).OpenSettings(null);
    }

    void Power_Click(object sender, RoutedEventArgs e) => ((Button)sender).ContextMenu.IsOpen = true;
    void Lock_Click(object sender, RoutedEventArgs e) => LockWorkStation();
    void Sleep_Click(object sender, RoutedEventArgs e) => Task.Run(() => SetSuspendState(false, false, false));
    void SignOut_Click(object sender, RoutedEventArgs e) => End("/l");
    void Restart_Click(object sender, RoutedEventArgs e) => End("/r /t 0");
    void ShutDown_Click(object sender, RoutedEventArgs e) => End("/s /t 0");
    static void End(string how) => Process.Start(new ProcessStartInfo("shutdown.exe", how) { CreateNoWindow = true })?.Dispose();

    void Tile_Click(object sender, RoutedEventArgs e) => Launch((Tile)((Button)sender).DataContext);

    void Launch(Tile t)
    {
        if (t.Path?.Contains("windows.immersivecontrolpanel", StringComparison.OrdinalIgnoreCase) == true) Settings_Click(t, new()); // Windows' own settings.
        else if (t.Path is { } path) Run(path, t.App.Args);
        else Say($"{t.Name}: {t.Tip ?? "still looking for it"}");
    }

    async void Run(string target, string? args)
    {
        if (catalog.HideOnLaunch) Close(restoreFocus: false);
        try { await Shell.Launch(target, args); }
        catch (Win32Exception e) when (e.NativeErrorCode == 1223) { } // The user said no to the UAC prompt.
        catch (Exception e)
        {
            Open();
            Say(e.Message);
        }
    }

    void Say(string text)
    {
        Subtitle.Text = text;
        Subtitle.Foreground = Brushes.LightCoral;
    }

    protected override void OnPreviewKeyDown(KeyEventArgs e)
    {
        var first = Sections.Items.OfType<Section>().FirstOrDefault()?.Tiles[0];
        if (e.Key == Key.Escape) Close(restoreFocus: true);
        else if (e.Key == Key.Enter && Search.IsKeyboardFocused && Search.Text.Trim() != "")
        {
            if (first != null) Launch(first);
            else Run(Search.Text.Trim(), null); // Anything the Run dialog would open.
        }
        else if (e.Key == Key.Down && Search.IsKeyboardFocused) Search.MoveFocus(new(FocusNavigationDirection.Next));
        else
        {
            base.OnPreviewKeyDown(e);
            return;
        }
        e.Handled = true;
    }

    // ---- Opening and closing ------------------------------------------------------------------------------------------

    public void Toggle()
    {
        if (open) Close(restoreFocus: true);
        else Open();
    }

    public void Open()
    {
        // Clicking the tray icon first closes the drawer by taking focus; that click must not open it again.
        if (open || DateTime.UtcNow - closedAt < TimeSpan.FromMilliseconds(250)) return;
        open = true;
        if (File.GetLastWriteTimeUtc(ConfigPath) != loaded) Reload();
        else if (!scanning) Scan(known: all.SelectMany(x => x.Tiles).ToList());

        var area = SystemParameters.WorkArea;
        (Left, Top, Height) = (area.Left, area.Top, area.Height);
        previous = GetForegroundWindow();
        AllTab.IsChecked = true;
        Search.Text = "";
        Show("All");
        Scroller.ScrollToTop();
        Show();
        Activate();
        SetForegroundWindow(handle);
        Search.Focus();
        Animate(to: 1);
    }

    void Close(bool restoreFocus)
    {
        if (!open) return;
        open = false;
        closedAt = DateTime.UtcNow;
        if (restoreFocus && previous != 0) SetForegroundWindow(previous);
        Animate(to: 0);
    }

    void Animate(double to)
    {
        var time = TimeSpan.FromMilliseconds(SystemParameters.ClientAreaAnimation ? 170 : 0);
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var fade = new DoubleAnimation(to, time) { EasingFunction = ease };
        fade.Completed += (_, _) => { if (!open) Hide(); };
        Panel.BeginAnimation(OpacityProperty, fade);
        Slide.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(to == 1 ? 0 : -24, time) { EasingFunction = ease });
    }

    /// <summary>Alt+F4 only puts the drawer away; the tray menu exits.</summary>
    protected override void OnClosing(CancelEventArgs e)
    {
        e.Cancel = true;
        Close(restoreFocus: true);
    }

    const int GWL_EXSTYLE = -20, WS_EX_TOOLWINDOW = 0x80;
    [DllImport("user32.dll")] static extern bool LockWorkStation();
    [DllImport("powrprof.dll")] static extern bool SetSuspendState(bool hibernate, bool force, bool noWake);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int index);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int index, int value);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
}
