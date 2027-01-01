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

/// <summary>Wide is for answers, each over the whole width.</summary>
public sealed record Section(string Name, bool Featured, List<Tile> Tiles, bool Wide = false)
{
    public override string ToString() => Name; // What a screen reader says.
}

/// <summary>One app on screen. Its path, icon and status arrive after the drawer is already visible.</summary>
public sealed class Tile(AppEntry app) : INotifyPropertyChanged
{
    const string DefaultGlyph = "\uECAA";

    public AppEntry App => app;
    /// <summary>Set for what is no app: a result, a setting or a command.</summary>
    public Action? Do { get; init; }
    public string Name => app.Name;
    public override string ToString() => Name; // What a screen reader says.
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

    /// <summary>A file the search found.</summary>
    public static Tile Of(string file)
    {
        var t = new Tile(new() { Name = System.IO.Path.GetFileName(file.TrimEnd('\\')) }) { Path = file, Tip = file, Resolved = true };
        t.Icon = Shell.Icon(file, 0);
        if (t.Icon == null) t.Glyph = DefaultGlyph;
        return t;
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

    /// <summary>Something the user should know even while the drawer is closed, and whether it is a problem.</summary>
    public event Action<string, bool>? Notice;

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
    /// <summary>Waits until typing pauses before a worker looks further.</summary>
    readonly System.Windows.Threading.DispatcherTimer pause = new() { Interval = TimeSpan.FromMilliseconds(250) };
    /// <summary>The program that a text names, and files. Only a worker looks for them, as that can mean a network drive that is gone.</summary>
    (string Text, (string File, string? Args)? Program, List<Tile> Files) found = ("", null, []);
    List<(string Name, string Page, string Id, string Glyph, string Detail)> settings = [];

    public MainWindow()
    {
        InitializeComponent();
        handle = new WindowInteropHelper(this).EnsureHandle();
        // A tool window has no Alt+Tab entry either.
        SetWindowLong(handle, GWL_EXSTYLE, GetWindowLong(handle, GWL_EXSTYLE) | WS_EX_TOOLWINDOW);
        Deactivated += (_, _) => Close(restoreFocus: false);
        pause.Tick += (_, _) => LookFurther();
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
                Notice?.Invoke($"apps.json now holds sorting rules instead of a fixed list. Your previous file is kept as {kept}.", true);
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
            Notice?.Invoke($"{catalog.Hotkey} is not available, probably because another app uses it. Change \"hotkey\" in apps.json.", true);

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
        int apps = sections.Count;
        if (tab == "All" && text.Trim() != "") sections = [.. Before(text), .. sections, .. After(text.Trim())];
        Sections.ItemsSource = sections;
        Scripts.ItemsSource = ShownScripts();
        bool anyScript = tab == "All" && ShownScripts().Any(s => Catalog.Matches(new(), s.Name, "All", text));
        ScriptArea.Visibility = anyScript ? Visibility.Visible : Visibility.Collapsed;

        int shown = sections.Where(s => s.Name != Web).SelectMany(s => s.Tiles).DistinctBy(t => t.Name).Count(); // Favourites are listed twice.
        var what = sections.Count > apps ? "Result" : "App";
        Subtitle.Text = error ?? (all.Count == 0 ? "Looking for your apps..."
            : shown == 0 && text.Trim() != "" ? $"Press Enter to run “{text.Trim()}”"
            : $"{shown} {(shown == 1 ? what : what + "s")} • {(text.Trim() != "" ? "Search" : tab == "All" ? "Active" : tab)}");
        Subtitle.Foreground = error == null ? (Brush)FindResource("Muted") : Brushes.LightCoral;
    }

    /// <summary>Scripts that are not on this PC stay out of the way, unless there is something to explain.</summary>
    List<Tile> ShownScripts() => scripts.Where(s => s.Resolved && (!s.Missing || s.Ambiguous)).ToList();

    void Search_TextChanged(object sender, TextChangedEventArgs e)
    {
        Show(tab);
        pause.Stop();
        if (Search.Text.Trim().Length > 1) pause.Start();
    }

    // ---- More than apps in the search ---------------------------------------------------------------------------------

    /// <summary>What Enter does not pick by itself, as the text may be something to run.</summary>
    const string Web = "WEB";

    static Tile Entry(string name, string glyph, Action run, string? more = null)
    {
        var t = new Tile(new() { Name = name, Icon = "glyph:" + glyph, Status = more }) { Do = run };
        t.Refresh();
        return t;
    }

    /// <summary>Answers: a sum, another unit, the time elsewhere, a timer.</summary>
    IEnumerable<Section> Before(string text)
    {
        static Tile Copy(string answer, string glyph, string more, string copied) => Entry(answer, glyph, () => Clipboard.SetText(copied), more);
        if (Sum.Of(text) is { } v) yield return new("CALCULATOR", false, [Copy("= " + Sum.Show(v), "E8EF", "Enter copies it", Sum.Show(v))], Wide: true);
        if (Units.Of(text) is var (value, unit)) yield return new("CONVERTER", false, [Copy($"= {value} {unit}".TrimEnd(), "E8AB", "Enter copies the number", value)], Wide: true);
        if (Places.Of(text, DateTimeOffset.Now) is { Count: > 0 } times) yield return new("WORLD CLOCK", false, times.Select(t => Copy(t.Time, "E774", t.About, t.Time)).ToList(), Wide: true);
        if (Units.Timer(text) is { } wait) yield return new("TIMER", false, [Entry($"Timer: {wait.Name}", "E916", async () =>
        {
            await Task.Delay(wait.Time);
            Notice?.Invoke($"Time is up: {wait.Name}", false);
        }, "Enter starts it. NOIR says when it is over")], Wide: true);
    }

    /// <summary>What else fits the text: a program by its file name, settings, commands and files.</summary>
    IEnumerable<Section> After(string text)
    {
        var (program, files) = found.Text == text ? (found.Program, found.Files) : (null, []);
        if (program is { } p) yield return new("RUN", false, [Entry(text, "E756", () => Run(p.File, p.Args))]);
        bool Fits(string name) => text.Split(' ', StringSplitOptions.RemoveEmptyEntries).All(w => name.Contains(w, StringComparison.CurrentCultureIgnoreCase));
        var rows = settings.Where(s => Fits(s.Name)).Concat(settings.Where(s => !Fits(s.Name) && Fits($"{s.Page} {s.Name} {s.Detail}"))).Take(8)
            .Select(s => Entry(s.Name, s.Glyph, () => ((Noir.App)Application.Current).OpenSettings(s.Id))).ToList();
        var commands = Commands().Where(c => Fits(c.Name)).ToList();
        // Enter picks the first result, so a command that is called just that goes before a setting that only mentions it.
        bool called = commands.Any(c => text.Length > 2 && c.Name.StartsWith(text, StringComparison.CurrentCultureIgnoreCase));
        if (called) yield return new("COMMANDS", false, commands);
        if (rows.Count > 0) yield return new("SETTINGS", false, rows);
        if (!called && commands.Count > 0) yield return new("COMMANDS", false, commands);
        if (files.Count > 0) yield return new("FILES", false, files);
        yield return new(Web, false, [Entry("Search the web", "E774", () => Run(catalog.Web + Uri.EscapeDataString(text), null))]);
    }

    IEnumerable<Tile> Commands() =>
    [
        Entry("Lock", "E72E", () => LockWorkStation()),
        Entry("Sleep", "E708", () => Task.Run(() => SetSuspendState(false, false, false))),
        Entry("Sign out", "F3B1", () => Sure("Sign out", "/l")),
        Entry("Restart", "E777", () => Sure("Restart", "/r /t 0")),
        Entry("Shut down", "E7E8", () => Sure("Shut down", "/s /t 0")),
        Entry("Emoji and signs", "E76E", () =>
        {
            GiveBack(); // They are typed there.
            Noir.App.TellDesktop("show emoji");
        }),
        Entry("Empty Recycle Bin", "E74D", () => Task.Run(() => SHEmptyRecycleBin(0, null, 0))),
        Entry("Exit NOIR", "E7A7", () => Application.Current.Shutdown()),
    ];

    /// <summary>Enter picks the first result, so what closes everything asks first.</summary>
    void Sure(string what, string how)
    {
        if (NoirSettings.Ask.Sure($"{what} now?", "Apps that are open will be closed.", what)) End(how);
        else GiveBack(); // Otherwise the hidden drawer would have the keyboard.
    }

    /// <summary>Names all settings once, in the background. Lists of devices and apps are not among them.</summary>
    void NameSettings() => Task.Run(() =>
    {
        var all = NoirSettings.Pages.All.Where(p => p.Id != "home" && !p.Fresh).ToList();
        var names = all.Select(p => (Name: p.Name, Page: "", Id: p.Id, Glyph: Code(p.Glyph), Detail: p.Detail))
            .Concat(all.SelectMany(p => (NoirSettings.Win.Try(() => p.Items) ?? []).Select(i => (Name: i.Name, Page: p.Name, Id: p.Id, Glyph: Code(i.Glyph), Detail: i.Detail)))).Where(s => s.Name != "").ToList();
        Dispatcher.BeginInvoke(() => settings = names);
        static string Code(string glyph) => ((int)glyph.FirstOrDefault('\uE713')).ToString("X4");
    });

    void LookFurther()
    {
        pause.Stop();
        var text = Search.Text.Trim();
        var worker = new Thread(() =>
        {
            void Tell((string, string?)? program, List<Tile> files) => Dispatcher.BeginInvoke(() =>
            {
                if (Search.Text.Trim() != text) return;
                found = (text, program, files);
                if (Keyboard.FocusedElement is not Button) Show(tab); // Drawing the results anew would take the focus from one of them.
            });
            var program = Shell.Program(text);
            if (program != null) Tell(program, []);
            var files = Shell.Files(text).Select(Tile.Of).ToList();
            if (files.Count > 0) Tell(program, files);
        })
        { IsBackground = true };
        worker.SetApartmentState(ApartmentState.STA); // The icons need it.
        worker.Start();
    }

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
        if (t.Do != null)
        {
            Close(restoreFocus: false, then: () =>
            {
                try { t.Do(); }
                catch (Exception e) { Fail(e.Message); } // Such as a clipboard that another program holds on to.
            });
            return;
        }
        if (t.Path?.Contains("windows.immersivecontrolpanel", StringComparison.OrdinalIgnoreCase) == true) Settings_Click(t, new()); // Windows' own settings.
        else if (t.Path is { } path) Run(path, t.App.Args);
        else Say($"{t.Name}: {t.Tip ?? "still looking for it"}");
    }

    void Tile_Menu(object sender, RoutedEventArgs e)
    {
        var t = (Tile)((Button)sender).DataContext;
        if (t.Path is not { } path || path.Contains("windows.immersivecontrolpanel", StringComparison.OrdinalIgnoreCase)) return;
        var menu = new ContextMenu();
        void Add(string glyph, string name, Action run)
        {
            var item = new MenuItem { Tag = ((char)Convert.ToInt32(glyph, 16)).ToString(), Header = name };
            item.Click += (_, _) => run();
            menu.Items.Add(item);
        }
        Add("E8A7", "Open", () => Launch(t));
        var file = System.IO.Path.IsPathRooted(t.Exe) ? t.Exe : System.IO.Path.IsPathRooted(path) ? path : null;
        if (t.Exe?.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) == true) Add("E7EF", "Run as administrator", () => Run(path, t.App.Args, admin: true));
        if (file != null) Add("E8DA", "Open file location", () => Run("explorer.exe", $"/select,\"{file}\""));
        if (Noir.App.DesktopWindow() != 0) Add("E718", "Pin to dock", () => Noir.App.TellDesktop("pin " + path));
        bool windows = t.Exe?.StartsWith(Environment.GetFolderPath(Environment.SpecialFolder.Windows), StringComparison.OrdinalIgnoreCase) == true;
        if (path.StartsWith("shell:AppsFolder", StringComparison.OrdinalIgnoreCase) && !windows) Add("E74D", "Uninstall in settings", () => { Close(restoreFocus: false); ((Noir.App)Application.Current).OpenSettings("apps"); });
        menu.PlacementTarget = (UIElement)sender;
        if (e is KeyEventArgs) menu.Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom; // Otherwise where the mouse is.
        menu.IsOpen = true;
        e.Handled = true;
    }

    async void Run(string target, string? args, bool admin = false)
    {
        if (catalog.HideOnLaunch) Close(restoreFocus: false);
        try { await Shell.Launch(target, args, admin); }
        catch (Win32Exception e) when (e.NativeErrorCode == 1223) { } // The user said no to the UAC prompt.
        catch (Exception e) { Fail(e.Message); }
    }

    void Fail(string text)
    {
        closedAt = default; // Even right after closing.
        Open();
        Say(text);
    }

    /// <summary>Anything else the Run dialog would open.</summary>
    async void RunTyped(string text)
    {
        if (catalog.HideOnLaunch) Close(restoreFocus: false);
        var p = await Task.Run(() => Shell.Program(text));
        Run(p?.File ?? text, p?.Args);
    }

    void Say(string text)
    {
        Subtitle.Text = text;
        Subtitle.Foreground = Brushes.LightCoral;
    }

    protected override void OnPreviewKeyDown(KeyEventArgs e)
    {
        var first = Sections.Items.OfType<Section>().FirstOrDefault(s => s.Name != Web)?.Tiles[0];
        if (e.Key == Key.Escape) Close(restoreFocus: true);
        else if (e.Key == Key.Enter && Search.IsKeyboardFocused && Search.Text.Trim() != "")
        {
            if (first != null) Launch(first);
            else RunTyped(Search.Text.Trim());
        }
        else if (e.Key == Key.Down && Search.IsKeyboardFocused) Search.MoveFocus(new(FocusNavigationDirection.Next));
        else if ((e.Key == Key.Apps || e.SystemKey == Key.F10 && Keyboard.Modifiers == ModifierKeys.Shift) && Keyboard.FocusedElement is Button { DataContext: Tile } tile) Tile_Menu(tile, e);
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
        Noir.App.Note($"open, was {open}");
        if (open || DateTime.UtcNow - closedAt < TimeSpan.FromMilliseconds(250)) return;
        open = true;
        if (settings.Count == 0) NameSettings();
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
        Noir.App.Note("shown");
        Activate();
        Noir.App.Front(handle);
        Noir.App.Note("in front");
        Search.Focus();
        Animate(to: 1);
    }

    /// <summary>Fades out and hides, and then does something if asked to.</summary>
    async void Close(bool restoreFocus, Action? then = null)
    {
        Noir.App.Note($"close, was {open}, {new System.Diagnostics.StackTrace().ToString().Split('\n').Skip(1).Take(7).Aggregate("", (x, y) => x + y.Trim().Split('(')[0] + " < ")}");
        if (!open) return;
        open = false;
        closedAt = DateTime.UtcNow;
        if (restoreFocus) GiveBack();
        Animate(to: 0);
        // Not when the animation says it is done: it never does if a window opens at that moment, and the drawer would stay, unseen.
        await Task.Delay(FadeTime);
        if (open) return;
        Hide();
        then?.Invoke();
    }

    /// <summary>Gives the keyboard back to the window in use before. That can have been a panel of the desktop, which has gone since: then Windows
    /// picks the next window when the drawer goes.</summary>
    void GiveBack()
    {
        if (IsWindowVisible(previous)) SetForegroundWindow(previous);
    }

    static TimeSpan FadeTime => TimeSpan.FromMilliseconds(SystemParameters.ClientAreaAnimation ? 170 : 0);

    void Animate(double to)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        Panel.BeginAnimation(OpacityProperty, new DoubleAnimation(to, FadeTime) { EasingFunction = ease });
        Slide.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(to == 1 ? 0 : -24, FadeTime) { EasingFunction = ease });
    }

    /// <summary>Alt+F4 only puts the drawer away; the tray menu exits.</summary>
    protected override void OnClosing(CancelEventArgs e)
    {
        e.Cancel = true;
        Close(restoreFocus: true);
    }

    const int GWL_EXSTYLE = -20, WS_EX_TOOLWINDOW = 0x80;
    [DllImport("user32.dll")] static extern bool LockWorkStation();
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHEmptyRecycleBin(IntPtr window, string? root, int flags);
    [DllImport("powrprof.dll")] static extern bool SetSuspendState(bool hibernate, bool force, bool noWake);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int index);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int index, int value);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
}
