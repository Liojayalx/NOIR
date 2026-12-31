using System.ComponentModel;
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
        Live.Say = text => Dispatcher.BeginInvoke(() => Say(text));
        clock.Tick += (_, _) => Tick();
        clock.Start();
        SizeChanged += (_, _) => Arrange();
        // Without a border Windows would hide the edges of a maximised window off screen.
        StateChanged += (_, _) => Root.Margin = new(WindowState == WindowState.Maximized ? 7 : 0);
        Win.Run(() =>
        {
            Live.Now.LoadPerson();
            Dispatcher.BeginInvoke(() => { if (page.Id == "home") Head(); });
        });
        Go(Pages.All.Find(p => p.Id == start) ?? page, remember: false);
    }

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);
        Look.Scale = VisualTreeHelper.GetDpi(this).DpiScaleX;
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
        else Rows.ItemsSource = null;

        Win.Run(() =>
        {
            if (to.Fresh)
            {
                to.Renew();
                Dispatcher.BeginInvoke(() => { if (page == to && Find.Text == "") Fill(to.Items, "Setting"); });
            }
            if (to.Id == "accessibility") foreach (var t in Pages.Tools) t.Control!.Load();
            if (to.Id != "home") foreach (var i in to.Items) i.Control?.Load();
            Live.Now.LoadPage(to.Id);
        });
        Tick();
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
        if (target.StartsWith("noir:"))
        {
            Go(Pages.All.Single(p => p.Id == target[5..]));
            return;
        }
        var (file, args) = target.Contains(".exe ") ? Logic.SplitCommand(target) : (target, "");
        try { Win.Open(file, args); }
        catch (Exception e) { Say($"This page is not available on this PC. ({e.Message})"); }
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
        var shown = page.Listed ? page : Pages.All.Single(p => p.Id == "apps");
        for (int i = 0; i < Menu.Items.Count; i++)
            if (Menu.ItemContainerGenerator.ContainerFromIndex(i) is ContentPresenter c && VisualTreeHelper.GetChildrenCount(c) > 0 && VisualTreeHelper.GetChild(c, 0) is RadioButton b)
                b.IsChecked = (Page)b.DataContext == shown;
    }

    void Rename_Click(object sender, RoutedEventArgs e)
    {
        var box = new TextBox { Text = Live.Now.PcName, MaxLength = 15, Margin = new(0, 10, 0, 6), Padding = new(8, 6, 8, 6), FontSize = 15, Background = Brushes.Black, Foreground = Brushes.White, CaretBrush = Brushes.White, BorderBrush = Brushes.DimGray };
        var ok = new Button { Content = "Rename", IsDefault = true };
        var panel = new StackPanel { Margin = new(22), Children = { new TextBlock { Text = "New name for this PC", FontSize = 16 }, box, new TextBlock { Text = "Up to 15 letters, digits, and hyphens. Windows asks for permission,\nand the name changes after a restart.", Foreground = Brushes.Gray, Margin = new(0, 0, 0, 14) }, ok } };
        var dialog = new Window
        {
            Title = "Rename this PC", Owner = this, Content = panel, SizeToContent = SizeToContent.WidthAndHeight, ResizeMode = ResizeMode.NoResize, ShowInTaskbar = false,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, Background = (Brush)FindResource("Pane"), Foreground = Brushes.White, FontFamily = FontFamily,
        };
        box.TextChanged += (_, _) => ok.IsEnabled = Logic.ValidPcName(box.Text) && box.Text != Live.Now.PcName;
        ok.IsEnabled = false;
        ok.Click += (_, _) => dialog.DialogResult = true;
        dialog.PreviewKeyDown += (_, a) => { if (a.Key == Key.Escape) dialog.Close(); };
        box.SelectAll();
        box.Focus();
        if (dialog.ShowDialog() != true) return;
        // Only letters, digits and hyphens get this far, so the name cannot add anything to the command.
        try { Win.Open("powershell.exe", $"-NoProfile -WindowStyle Hidden -Command Rename-Computer -NewName '{box.Text}'", admin: true); }
        catch (Win32Exception ex) { Say(ex.Message); }
    }

    void Say(string text)
    {
        Notice.Text = text;
        Notice.Visibility = text == "" ? Visibility.Collapsed : Visibility.Visible;
    }

    // ---- Window -------------------------------------------------------------------------------------------------------

    /// <summary>Nothing is measured while the window is minimised or shows a page without meters.</summary>
    void Tick()
    {
        if (WindowState == WindowState.Minimized) return;
        Live.Now.Tick();
        if (sampling || page.Id is not ("home" or "system" or "network")) return;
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

    void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    void Maximize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    void Close_Click(object sender, RoutedEventArgs e) => Close();
}
