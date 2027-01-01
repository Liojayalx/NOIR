using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

namespace NoirSettings;

public partial class MainWindow : Window
{
    readonly DispatcherTimer clock = new() { Interval = TimeSpan.FromSeconds(1) };
    readonly Stack<Page> past = new();
    Page page = Pages.All[0];
    bool sampling;

    public MainWindow(string start)
    {
        InitializeComponent();
        (Width, Height) = (Math.Min(Width, SystemParameters.WorkArea.Width), Math.Min(Height, SystemParameters.WorkArea.Height));
        Menu.ItemsSource = Pages.All.Where(p => p.Listed);
        Live.Tell = (text, bad) => Dispatcher.BeginInvoke(() => Say(text, bad));
        Live.Reload = () => Dispatcher.BeginInvoke(() => { if (Find.Text == "") Fetch(page); });
        clock.Tick += (_, _) => Tick();
        clock.Start();
        SizeChanged += (_, _) => Arrange();
        Win.Run(() =>
        {
            Live.Now.LoadPerson();
            Dispatcher.BeginInvoke(() => { if (page.Id == "home") Head(); });
        });
        Go(Pages.All.Find(p => p.Id == start) ?? page, remember: false);
        Closed += (_, _) => clock.Stop();
    }

    /// <summary>Opens a page by its name, for the desktop's buttons.</summary>
    public void Go(string id) => Go(Pages.All.Find(p => p.Id == id) ?? page);

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);
        Live.Window = new WindowInteropHelper(this).Handle;
        HwndSource.FromHwnd(Live.Window).AddHook(Maximise);
        Wallpapers.Scale = VisualTreeHelper.GetDpi(this).DpiScaleX;
    }

    // ---- Pages --------------------------------------------------------------------------------------------------------

    void Go(Page to, bool remember = true)
    {
        if (remember && to != page) past.Push(page);
        page = to;
        Find.Text = "";
        Say("");
        Head();
        Side.ContentTemplate = TryFindResource("Side_" + to.Id) as DataTemplate;
        TopPanel.ContentTemplate = TryFindResource("Top_" + (to.Id == "system" ? "home" : to.Id)) as DataTemplate;
        Scroller.ScrollToTop();
        MarkMenu();

        if (to.Id == "home") Fill(Pages.All.Where(p => p.Listed && p.Id != "home").ToList(), "Category");
        else if (!to.Fresh) Fill(to.Items, "Setting");
        else
        {
            Rows.ItemsSource = null;
            Say("Reading...", bad: false);
        }
        Fetch(to);
        Tick();
    }

    /// <summary>Reads a page's values from Windows, and its rows too when they can change.</summary>
    void Fetch(Page to)
    {
        Win.Run(() =>
        {
            if (to.Fresh)
            {
                string? error = null;
                try { to.Renew(); }
                catch (Exception e) { error = (e as AggregateException)?.InnerException?.Message ?? e.Message; }
                Dispatcher.BeginInvoke(() =>
                {
                    if (page != to || Find.Text != "") return;
                    if (error != null) Say(error);
                    else if (Notice.Text == "Reading...") Say("");
                    if (error == null) Fill(to.Items, "Setting");
                });
                if (error != null) return;
            }
            if (to.Id == "accessibility") foreach (var t in Pages.Tools) t.Control!.Load();
            if (to.Id != "home") foreach (var i in to.Items) i.Control?.Load();
            Live.Now.LoadPage(to.Id);
        });
    }

    void Head()
    {
        (PageTitle.Text, PageDetail.Text, TitleGlyph.Text) = (page.Id == "home" ? Live.Now.Greeting : page.Name, page.Detail, page.Glyph);
        TitleGlyph.Visibility = page.Id == "home" ? Visibility.Collapsed : Visibility.Visible;
        Back.Visibility = past.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    void Fill(System.Collections.IEnumerable items, string template)
    {
        Rows.ItemTemplate = (DataTemplate)FindResource(template);
        Rows.ItemsSource = items;
        Arrange();
    }

    /// <summary>Fewer columns, and the side panel on top, when the window is narrow.</summary>
    void Arrange()
    {
        bool wide = ActualWidth >= 1240, side = Side.ContentTemplate != null && Find.Text == "";
        Root.Tag = wide; // The PC panel leaves its picture out when there is no room.
        Banner.Opacity = wide ? 0.85 : 0.35;
        Feathers.Visibility = ActualHeight >= 800 ? Visibility.Visible : Visibility.Collapsed;
        Side.Visibility = side ? Visibility.Visible : Visibility.Collapsed;
        TopPanel.Visibility = TopPanel.ContentTemplate != null && Find.Text == "" ? Visibility.Visible : Visibility.Collapsed;
        bool beside = ActualWidth >= 1060, left = page.Id == "personalization";
        DockPanel.SetDock(Side, !beside ? Dock.Top : left ? Dock.Left : Dock.Right);
        Side.Width = !beside ? double.NaN : left ? 410 : 330;
        Side.Margin = !beside ? new(0, 0, 4, 0) : left ? new(0, 0, 8, 0) : new(8, 0, 4, 0);
        Rows.Tag = Find.Text != "" ? 1 : page.Id == "home" ? wide ? 3 : 2 : wide ? page.Columns : 1;
    }

    void Find_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (!IsInitialized) return;
        var text = Find.Text.Trim();
        if (text == "")
        {
            Go(page, remember: false);
            return;
        }
        var found = Pages.All.Where(p => p.Id != "home" && (!p.Fresh || p == page))
            .SelectMany(p => p.Items.Where(i => Logic.Matches(text, i.Name, i.Detail, p.Name)).Select(i => i with { Where = p.Name })).ToList();
        (PageTitle.Text, PageDetail.Text, TitleGlyph.Text) = ("Search", found.Count == 0 ? $"Nothing found for “{text}”" : $"{found.Count} {(found.Count == 1 ? "setting" : "settings")}", "\uE721");
        TitleGlyph.Visibility = Visibility.Visible;
        Fill(found, "Setting");
        Win.Run(() => found.ForEach(i => i.Control?.Load()));
    }

    // ---- Clicks -------------------------------------------------------------------------------------------------------

    void Open(string target)
    {
        if (target.StartsWith("noir:")) Go(Pages.All.Single(p => p.Id == target[5..]));
        else Win.Open(target); // A website.
    }

    void Item_Click(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource != sender) return; // A button on the row.
        var item = (Item)((FrameworkElement)sender).DataContext;
        if (item.Open != null) Open(item.Open);
        else if (item.Control is Toggle { Ready: true } t) t.On = !t.On;
    }

    void Act_Click(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        ((Act)((FrameworkElement)sender).DataContext).Run();
    }

    void Open_Click(object sender, RoutedEventArgs e) => Open((string)((FrameworkElement)sender).Tag);
    void Category_Click(object sender, RoutedEventArgs e) => Go((Page)((FrameworkElement)sender).DataContext);
    void Nav_Click(object sender, RoutedEventArgs e) => Go((Page)((FrameworkElement)sender).DataContext);
    void Person_Click(object sender, RoutedEventArgs e) => Go(Pages.All.Single(p => p.Id == "accounts"));
    void Theme_Click(object sender, RoutedEventArgs e) => Live.Apply(((QuickTheme)((FrameworkElement)sender).DataContext).Name);
    void Accent_Click(object sender, RoutedEventArgs e) => Live.SetAccent(((QuickTheme)((FrameworkElement)sender).DataContext).Accent);
    void Check_Click(object sender, RoutedEventArgs e)
    {
        if (!Live.Now.Checking) Win.Run(() => Live.Now.LoadUpdates(online: true));
    }
    void Back_Click(object sender, RoutedEventArgs e)
    {
        if (past.TryPop(out var last)) Go(last, remember: false);
    }

    void Nav_Loaded(object sender, RoutedEventArgs e) => MarkMenu();
    void MarkMenu()
    {
        var shown = page;
        while (shown.Parent != null) shown = Pages.All.Single(p => p.Id == shown.Parent);
        for (int i = 0; i < Menu.Items.Count; i++)
            if (Menu.ItemContainerGenerator.ContainerFromIndex(i) is ContentPresenter c && VisualTreeHelper.GetChildrenCount(c) > 0 && VisualTreeHelper.GetChild(c, 0) is RadioButton b)
                b.IsChecked = (Page)b.DataContext == shown;
    }

    void Rename_Click(object sender, RoutedEventArgs e) => Pages.Rename.Run();

    void Say(string text, bool bad = true)
    {
        Notice.Text = text;
        Notice.Foreground = (Brush)FindResource(bad ? "Warn" : "Muted");
        Notice.Visibility = text == "" ? Visibility.Collapsed : Visibility.Visible;
    }

    // ---- Window -------------------------------------------------------------------------------------------------------

    /// <summary>Nothing is measured while the window is not in use, as asking the graphics card slows a game, or shows a page without meters.</summary>
    void Tick()
    {
        if (WindowState == WindowState.Minimized) return;
        Live.Now.Tick();
        if (sampling || !IsActive || page.Id is not ("home" or "system" or "network")) return;
        sampling = true;
        Task.Run(() =>
        {
            Win.Try(() => { Live.Now.Sample(); return true; });
            sampling = false;
        });
    }

    protected override void OnPreviewKeyDown(KeyEventArgs e)
    {
        var key = e.Key == Key.System ? e.SystemKey : e.Key;
        if (key == Key.S && Keyboard.Modifiers == ModifierKeys.Alt || key == Key.F && Keyboard.Modifiers == ModifierKeys.Control) Find.Focus();
        else if (key == Key.Escape && Find.Text != "") Find.Text = "";
        else
        {
            base.OnPreviewKeyDown(e);
            return;
        }
        e.Handled = true;
    }

    /// <summary>A window without a title bar of Windows' own covers the whole screen when it is maximised. The desktop would take it for a
    /// game then, and put its bar and dock away.</summary>
    static IntPtr Maximise(IntPtr h, int message, IntPtr w, IntPtr l, ref bool handled)
    {
        if (message != 0x24) return 0; // WM_GETMINMAXINFO
        var screen = new MONITORINFO { Size = Marshal.SizeOf<MONITORINFO>() };
        if (!GetMonitorInfo(MonitorFromWindow(h, 2), ref screen)) return 0;
        var size = Marshal.PtrToStructure<MINMAXINFO>(l);
        (size.MaxPosition.X, size.MaxPosition.Y) = (screen.Work.Left - screen.Whole.Left, screen.Work.Top - screen.Whole.Top);
        (size.MaxSize.X, size.MaxSize.Y) = (screen.Work.Right - screen.Work.Left, screen.Work.Bottom - screen.Work.Top);
        Marshal.StructureToPtr(size, l, false);
        return 0;
    }

    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct MINMAXINFO { public POINT Reserved, MaxSize, MaxPosition, MinTrack, MaxTrack; }
    [StructLayout(LayoutKind.Sequential)] struct MONITORINFO { public int Size; public RECT Whole, Work; public int Flags; }
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, int how);
    [DllImport("user32.dll", EntryPoint = "GetMonitorInfoW")] static extern bool GetMonitorInfo(IntPtr monitor, ref MONITORINFO info);

    void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    void Maximize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    void Close_Click(object sender, RoutedEventArgs e) => Close();
}
