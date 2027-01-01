using System.Collections.Concurrent;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Interop;
using Windows.Devices.Radios;
using Forms = System.Windows.Forms;

namespace Noir;

/// <summary>
/// The whole of NOIR in one exe: the desktop (a small Rust program carried inside), the app drawer and the settings.
/// Only one copy runs. Everyone else, the desktop included, sends it a word: "start", "launcher", "settings [page]", "theme" or "exit".
/// </summary>
public partial class App : Application
{
    const string Name = "NOIR.App";
    const int WM_COPYDATA = 0x4A, WM_CLOSE = 0x10;

    Mutex? only;
    HwndSource? mail;
    Forms.NotifyIcon? tray;
    NoirLaunch.MainWindow? drawer;
    NoirSettings.MainWindow? settings;
    bool switcher;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        if (e.Args is ["--admin", var pipe])
        {
            NoirSettings.Win.Try(() => { NoirSettings.Admin.Help(pipe); return true; });
            Shutdown();
            return;
        }
        var ask = e.Args.Length == 0 ? "start" : string.Join(' ', e.Args);
        only = new Mutex(false, @"Local\" + Name, out bool first);
        if (!first)
        {
            Send(ask == "start" ? "launcher" : ask, ask == "start");
            Shutdown();
            return;
        }
        if (ask == "exit")
        {
            CloseDesktop();
            Shutdown();
            return;
        }
        mail = new HwndSource(new HwndSourceParameters(Name) { ParentWindow = -3, WindowStyle = 0 }); // -3: receives messages, never shows.
        mail.AddHook(Receive);
        Theme.Show();
        Do(ask);
    }

    void Do(string ask)
    {
        var words = ask.Split(' ', 2);
        switch (words[0])
        {
            case "start":
                Say(StartDesktop);
                Drawer();
                break;
            case "launcher":
                Drawer().Toggle();
                break;
            case "settings":
                OpenSettings(words.ElementAtOrDefault(1));
                break;
            case "quick":
                Quick(words.ElementAtOrDefault(1) ?? "");
                break;
            case "theme":
                Theme.Show();
                break;
            case "exit":
                Shutdown();
                break;
        }
    }

    static readonly BlockingCollection<string> switching = [];

    /// <summary>The switches in the desktop's panel: sets one if asked to, then tells how all of them are. Those this PC lacks are left out.</summary>
    void Quick(string order)
    {
        switching.Add(order);
        if (switcher) return;
        switcher = true;
        (string Name, Func<int?> Get, Action<int> Set)[] all =
        [
            ("wifi", () => Bit(NoirSettings.Win.RadioOn(RadioKind.WiFi)), v => NoirSettings.Win.SetRadio(RadioKind.WiFi, v != 0)),
            ("bluetooth", () => Bit(NoirSettings.Win.RadioOn(RadioKind.Bluetooth)), v => NoirSettings.Win.SetRadio(RadioKind.Bluetooth, v != 0)),
            ("focus", () => NoirSettings.Win.Focus()?.Item2, NoirSettings.Win.SetFocus),
            ("night", () => Bit(NoirSettings.Display.NightLight()), v => NoirSettings.Display.SetNightLight(v != 0)),
            ("brightness", NoirSettings.Win.Brightness, NoirSettings.Win.SetBrightness),
        ];
        NoirSettings.Win.Run(() =>
        {
            foreach (var next in switching.GetConsumingEnumerable())
            {
                // A slider sends more than the screen can follow: only where it is now counts.
                if (next.StartsWith("brightness") && switching.Any(o => o.StartsWith("brightness"))) continue;
                if (next.Split(' ') is [var name, var value] && int.TryParse(value, out int v))
                    NoirSettings.Win.Try(() => { all.Single(q => q.Name == name).Set(v); return true; });
                if (switching.Count == 0) TellDesktop("quick" + string.Concat(all.Select(q => NoirSettings.Win.Try(q.Get) is { } now ? $" {q.Name}={now}" : "")));
            }
        });
        static int? Bit(bool? on) => on switch { true => 1, false => 0, _ => null };
    }

    static void Say(Action work)
    {
        try { work(); }
        catch (Exception e) { MessageBox.Show(e.Message, "NOIR", MessageBoxButton.OK, MessageBoxImage.Warning); }
    }

    // ---- Drawer and settings ------------------------------------------------------------------------------------------

    NoirLaunch.MainWindow Drawer()
    {
        if (drawer != null) return drawer;
        drawer = new();
        var menu = new Forms.ContextMenuStrip();
        menu.Items.Add("Open apps", null, (_, _) => drawer.Open());
        menu.Items.Add("Settings", null, (_, _) => OpenSettings(null));
        menu.Items.Add("Exit NOIR and restore Windows", null, (_, _) => Shutdown());
        tray = new Forms.NotifyIcon
        {
            Text = "NOIR",
            Icon = System.Drawing.Icon.ExtractAssociatedIcon(Environment.ProcessPath!),
            ContextMenuStrip = menu,
            Visible = true,
        };
        tray.MouseClick += (_, a) => { if (a.Button == Forms.MouseButtons.Left) drawer.Open(); };
        drawer.Notice += (text, bad) => tray.ShowBalloonTip(6000, "NOIR", text, bad ? Forms.ToolTipIcon.Warning : Forms.ToolTipIcon.None);
        drawer.Reload();
        return drawer;
    }

    /// <summary>Opens the settings, or brings them to the front, on a page if one is asked for.</summary>
    public void OpenSettings(string? page)
    {
        if (settings == null)
        {
            settings = new(page ?? "home");
            settings.Closed += (_, _) =>
            {
                settings = null;
                if (drawer == null) Shutdown(); // Only the settings were asked for.
            };
            settings.Show();
        }
        else if (page != null) settings.Go(page);
        if (settings.WindowState == WindowState.Minimized) settings.WindowState = WindowState.Normal;
        settings.Activate();
        Front(new WindowInteropHelper(settings).Handle);
    }

    /// <summary>Brings a window of NOIR to the front. Only the program behind the latest input may do that, and a key of the shortcut
    /// that asked for the window can go up after it asked. So this adds an input of its own: a mouse that does not move.</summary>
    public static async void Front(IntPtr h)
    {
        for (int i = 0; i < 25; i++) // Windows can still refuse it now and then.
        {
            var nudge = new INPUT();
            SendInput(1, ref nudge, Marshal.SizeOf<INPUT>());
            SetForegroundWindow(h);
            if (GetForegroundWindow() == h) return;
            await Task.Delay(20);
            if (!IsWindowVisible(h)) return;
        }
    }

    // ---- Desktop ------------------------------------------------------------------------------------------------------

    static readonly string Desktop = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "NOIR", "noir-shell.exe");

    /// <summary>Unpacks the desktop shell and starts it. It replaces the taskbar until NOIR exits, however that happens.</summary>
    static void StartDesktop()
    {
        if (DesktopWindow() != 0) return;
        using var packed = new MemoryStream();
        using (var inside = typeof(App).Assembly.GetManifestResourceStream("noir-shell.exe")!) inside.CopyTo(packed);
        if (!File.Exists(Desktop) || !File.ReadAllBytes(Desktop).AsSpan().SequenceEqual(packed.GetBuffer().AsSpan(0, (int)packed.Length)))
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Desktop)!);
            File.WriteAllBytes(Desktop, packed.ToArray());
        }
        var start = new ProcessStartInfo(Desktop) { UseShellExecute = false };
        start.Environment["NOIR_APP"] = Environment.ProcessPath!; // Where the desktop finds the rest of NOIR.
        Process.Start(start)?.Dispose();
    }

    /// <summary>The desktop answers this by quitting, and a guard process it left behind puts Windows back.</summary>
    static void CloseDesktop() => PostMessage(DesktopWindow(), WM_CLOSE, 0, 0);

    /// <summary>The desktop's own window, which takes orders.</summary>
    public static IntPtr DesktopWindow() => FindWindowEx(0, 0, "NOIR.Desktop", null);

    protected override void OnExit(ExitEventArgs e)
    {
        if (tray != null)
        {
            tray.Dispose(); // Otherwise a dead icon stays in the tray until the mouse passes over it.
            CloseDesktop();
        }
        base.OnExit(e);
    }

    // ---- One copy -----------------------------------------------------------------------------------------------------

    static void Send(string ask, bool start)
    {
        // The first copy may still be starting.
        IntPtr h = 0;
        for (int i = 0; i < 50 && (h = FindWindowEx(-3, 0, null, Name)) == 0; i++) Thread.Sleep(100);
        if (h == 0) return;
        AllowSetForegroundWindow(-1); // This copy was started by a click, so it may pass on the right to come to the front.
        if (start) Post(h, "start");
        Post(h, ask);
    }

    /// <summary>Gives the desktop an order, such as "pin" and what to pin.</summary>
    public static void TellDesktop(string order) => Post(DesktopWindow(), order);

    static void Post(IntPtr h, string ask)
    {
        var text = Marshal.StringToHGlobalUni(ask);
        var data = new COPYDATA { Size = ask.Length * 2, Text = text };
        SendMessageTimeout(h, WM_COPYDATA, 0, ref data, 2, 5000, out _);
        Marshal.FreeHGlobal(text);
    }

    IntPtr Receive(IntPtr h, int message, IntPtr w, IntPtr l, ref bool handled)
    {
        if (message != WM_COPYDATA) return 0;
        var data = Marshal.PtrToStructure<COPYDATA>(l);
        var ask = Marshal.PtrToStringUni(data.Text, data.Size / 2);
        Dispatcher.BeginInvoke(() => Do(ask)); // The sender is waiting for an answer.
        handled = true;
        Note("heard " + ask);
        return 1;
    }

    public static void Note(string s) { try { lock (typeof(App)) File.AppendAllText(Path.Combine(Path.GetTempPath(), "noir-probe2.txt"), Environment.TickCount64 % 1000000 + " " + s + "\n"); } catch { } }

    [StructLayout(LayoutKind.Sequential)] struct COPYDATA { public IntPtr Kind; public int Size; public IntPtr Text; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowExW")] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string? kind, string? title);
    [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(int process);
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public int Kind; public MOUSEINPUT Mouse; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int X, Y, Data, Flags, Time; public IntPtr Extra; }
    [DllImport("user32.dll")] static extern int SendInput(int count, ref INPUT input, int size);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", EntryPoint = "PostMessageW")] public static extern bool PostMessage(IntPtr h, int message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")] static extern IntPtr SendMessageTimeout(IntPtr h, int message, IntPtr w, ref COPYDATA l, int flags, int wait, out IntPtr result);
}
