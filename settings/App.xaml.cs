using System.Windows;

namespace NoirSettings;

public partial class App : Application
{
    EventWaitHandle? show;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        // Starting it a second time brings the open window to the front.
        show = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\NoirSettings.Show", out bool first);
        if (!first)
        {
            show.Set();
            Shutdown();
            return;
        }
        var window = new MainWindow(e.Args.FirstOrDefault() ?? "home");
        ThreadPool.RegisterWaitForSingleObject(show, (_, _) => Dispatcher.BeginInvoke(() =>
        {
            if (window.WindowState == WindowState.Minimized) window.WindowState = WindowState.Normal;
            window.Activate();
        }), null, Timeout.Infinite, false);
        window.Show();
    }
}
