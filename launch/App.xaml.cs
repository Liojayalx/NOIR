using System.Windows;
using Forms = System.Windows.Forms;

namespace NoirLaunch;

public partial class App : Application
{
    EventWaitHandle? open;
    Forms.NotifyIcon? tray;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        // Starting it a second time just opens the drawer of the one already running.
        open = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\NoirLaunch.Open", out bool first);
        if (!first)
        {
            open.Set();
            Shutdown();
            return;
        }

        var drawer = new MainWindow();
        ThreadPool.RegisterWaitForSingleObject(open, (_, _) => Dispatcher.BeginInvoke(drawer.Open), null, Timeout.Infinite, false);

        var menu = new Forms.ContextMenuStrip();
        menu.Items.Add("Open", null, (_, _) => drawer.Open());
        menu.Items.Add("Reload Config", null, (_, _) => { drawer.Reload(); drawer.Open(); });
        menu.Items.Add("Exit", null, (_, _) => Shutdown());
        tray = new Forms.NotifyIcon
        {
            Text = "NOIR // LAUNCH",
            Icon = System.Drawing.Icon.ExtractAssociatedIcon(Environment.ProcessPath!),
            ContextMenuStrip = menu,
            Visible = true,
        };
        tray.MouseClick += (_, a) => { if (a.Button == Forms.MouseButtons.Left) drawer.Open(); };
        drawer.Problem += text => tray.ShowBalloonTip(6000, "NOIR // LAUNCH", text, Forms.ToolTipIcon.Warning);

        drawer.Open(); // Reads apps.json too, because it has not been read yet.
    }

    protected override void OnExit(ExitEventArgs e)
    {
        tray?.Dispose(); // Otherwise a dead icon stays in the tray until the mouse passes over it.
        base.OnExit(e);
    }
}
