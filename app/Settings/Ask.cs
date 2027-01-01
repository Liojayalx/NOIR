using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;

namespace NoirSettings;

/// <summary>A line in a dialog: text, a password, or a choice when there are options.</summary>
public sealed record Field(string Label, string Value = "", bool Secret = false, string[]? Options = null);

/// <summary>The app's own dialogs. Call from the UI thread, except for Keep.</summary>
static class Ask
{
    /// <summary>What was filled in, or null if the user backed out.</summary>
    public static string[]? Form(string title, string note, string ok, params Field[] fields)
    {
        var window = Shell(title, note, ok, out var body);
        var inputs = new List<Func<string>>();
        foreach (var f in fields)
        {
            body.Children.Add(new TextBlock { Text = f.Label, Foreground = Brush("Muted"), Margin = new(0, 10, 0, 5) });
            FrameworkElement input;
            if (f.Options != null)
            {
                var c = new ComboBox { ItemsSource = f.Options, SelectedItem = f.Value == "" ? f.Options.FirstOrDefault() : f.Value };
                inputs.Add(() => c.SelectedItem as string ?? "");
                input = c;
            }
            else if (f.Secret)
            {
                var p = Style(new PasswordBox());
                p.CaretBrush = Brushes.White;
                inputs.Add(() => p.Password);
                input = p;
            }
            else
            {
                var t = Style(new TextBox { Text = f.Value });
                t.CaretBrush = Brushes.White;
                inputs.Add(() => t.Text.Trim());
                input = t;
            }
            System.Windows.Automation.AutomationProperties.SetName(input, f.Label);
            body.Children.Add(input);
            if (inputs.Count == 1) window.Loaded += (_, _) => input.Focus();
        }
        return window.ShowDialog() == true ? inputs.Select(i => i()).ToArray() : null;
    }

    public static bool Sure(string title, string note, string ok) => Shell(title, note, ok, out _).ShowDialog() == true;

    /// <summary>After a screen change: true if the user can still see and wants to keep it. Any thread.</summary>
    public static bool Keep() => Application.Current.Dispatcher.Invoke(() =>
    {
        var window = Shell("Keep this picture?", "", "Keep", out var body);
        var text = new TextBlock { Foreground = Brush("Muted") };
        body.Children.Add(text);
        int left = 15;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        void Show() => text.Text = $"Going back to the old settings in {left} seconds.";
        timer.Tick += (_, _) =>
        {
            if (--left <= 0) window.Close();
            Show();
        };
        Show();
        timer.Start();
        bool keep = window.ShowDialog() == true;
        timer.Stop();
        return keep;
    });

    static T Style<T>(T c) where T : System.Windows.Controls.Control
    {
        (c.Background, c.Foreground, c.BorderBrush, c.Padding, c.FontSize) = (Brush("Back"), Brushes.White, Brush("Line"), new(9, 7, 9, 7), 14);
        return c;
    }

    static Brush Brush(string name) => (Brush)Application.Current.FindResource(name);

    static Window Shell(string title, string note, string ok, out StackPanel body)
    {
        body = new StackPanel();
        var yes = new Button { Content = ok, IsDefault = true, MinWidth = 96 };
        var no = new Button { Content = "Cancel", IsCancel = true, MinWidth = 96, Margin = new(8, 0, 0, 0) };
        var all = new StackPanel
        {
            Margin = new(24), Width = 400,
            Children =
            {
                new TextBlock { Text = title, FontSize = 18, FontFamily = new("Segoe UI Semibold"), TextWrapping = TextWrapping.Wrap, Margin = new(0, 0, 0, 6) },
                new TextBlock { Text = note, Foreground = Brush("Muted"), TextWrapping = TextWrapping.Wrap, Visibility = note == "" ? Visibility.Collapsed : Visibility.Visible },
                body,
                new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new(0, 20, 0, 0), Children = { yes, no } },
            },
        };
        // Over the settings if they ask. The drawer is on its way out when it asks, so that question goes in the middle of the screen.
        var owner = Application.Current.Windows.OfType<MainWindow>().FirstOrDefault(w => w.IsActive);
        var window = new Window
        {
            Title = title, Owner = owner, Topmost = owner == null, SizeToContent = SizeToContent.WidthAndHeight, ResizeMode = ResizeMode.NoResize, WindowStyle = WindowStyle.None, ShowInTaskbar = false,
            WindowStartupLocation = owner == null ? WindowStartupLocation.CenterScreen : WindowStartupLocation.CenterOwner, Background = Brush("Pane"), Foreground = Brush("Text"), FontFamily = new("Segoe UI"), FontSize = 13.5,
            Content = new Border { BorderBrush = Brush("Muted"), BorderThickness = new(1), Child = all },
        };
        yes.Click += (_, _) => window.DialogResult = true;
        // An Enter that is still held from before is no answer.
        window.PreviewKeyDown += (_, e) => e.Handled = e.IsRepeat && e.Key == Key.Enter;
        window.MouseLeftButtonDown += (_, e) => { if (e.ButtonState == MouseButtonState.Pressed) window.DragMove(); };
        return window;
    }
}
