using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Interop;
using Forms = System.Windows.Forms;

namespace Noir;

/// <summary>
/// The whole of NOIR in one exe: the desktop (a small Rust program carried inside), the app drawer and the settings.
/// Only one copy runs. Everyone else, the desktop included, sends it a word: "start", "launcher", "settings [page]" or "exit".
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
            case "exit":
                Shutdown();
                break;
        }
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
        drawer.Problem += text => tray.ShowBalloonTip(6000, "NOIR", text, Forms.ToolTipIcon.Warning);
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

    /// <summary>The desktop's own window, which has the taskbar's class so programs find it.</summary>
    public static IntPtr DesktopWindow()
    {
        for (IntPtr h = 0; (h = FindWindowEx(0, h, "Shell_TrayWnd", null)) != 0;)
        {
            GetWindowThreadProcessId(h, out int id);
            using var p = NoirSettings.Win.Try(() => Process.GetProcessById(id));
            if (p?.ProcessName == "noir-shell") return h;
        }
        return 0;
    }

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
        return 1;
    }

    [StructLayout(LayoutKind.Sequential)] struct COPYDATA { public IntPtr Kind; public int Size; public IntPtr Text; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowExW")] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string? kind, string? title);
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int process);
    [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(int process);
    [DllImport("user32.dll", EntryPoint = "PostMessageW")] public static extern bool PostMessage(IntPtr h, int message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")] static extern IntPtr SendMessageTimeout(IntPtr h, int message, IntPtr w, ref COPYDATA l, int flags, int wait, out IntPtr result);
}
