using System.Globalization;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows.Media;
using Microsoft.Win32;
using Noir;
using Windows.Devices.Radios;
using static NoirSettings.Logic;

namespace NoirSettings;

/// <summary>The detailed pages behind the rows of Pages.cs.</summary>
static partial class Pages
{
    static Page Sub(string parent, string id, string name, string glyph, string detail, Func<List<Item>> build, bool fresh = false) =>
        new(id, name, glyph, detail, "", build) { Parent = parent, Fresh = fresh };

    // ---- Kinds of rows ------------------------------------------------------------------------------------------------

    static Item Fact(string glyph, string name, string detail, string value) => new(glyph, name, detail) { Value = value };
    static Act Do(string glyph, string name, Action work) => new(glyph, name, () => Live.Work(work));
    static Act Sure(string glyph, string name, string title, string note, Action work) => new(glyph, name, () => { if (Ask.Sure(title, note, name)) Live.Work(work); });
    static Act Form(string glyph, string name, string title, string note, Action<string[]> work, params Field[] fields) =>
        new(glyph, name, () => { if (Ask.Form(title, note, name, fields) is { } f) Live.Work(() => work(f)); });
    static Act Web(string name, string address) => new("\uE774", name, () => Win.Open(address));
    /// <summary>For the few things Windows only lets people do in its own window: PINs, organisations, and the like.</summary>
    static Act Windows(string name, string target) => new("\uE8A7", name, () => { try { Win.Open(target); } catch (Exception e) { Live.Say(e.Message); } });

    static Toggle Flag(string key, string name, int on, int off, bool missing, Action? after = null) => new(() => Win.Number(key, name, missing ? on : off) == on, v =>
    {
        Win.Number(key, name, v ? on : off, true);
        after?.Invoke();
    });
    /// <summary>The same for everybody on this PC, which needs an administrator.</summary>
    static Toggle Shared(string key, string name, int on, int off, bool missing) => new(() => Win.Number(Win.Machine + key, name, missing ? on : off) == on, v => Admin.Number(key, name, v ? on : off));
    static Choice Pick(string key, string name, int missing, (string Name, int Value)[] all, Action? after = null, bool machine = false) => new(
        () => (all.Select(a => a.Name).ToList(), Array.FindIndex(all, a => a.Value == Win.Number(machine ? Win.Machine + key : key, name, missing))), i =>
        {
            if (machine) Admin.Number(key, name, all[i].Value);
            else Win.Number(key, name, all[i].Value, true);
            after?.Invoke();
        });
    static Toggle Parameter(int get, bool first = false, bool inverted = false) => new(() => Win.Parameter(get) is { } v ? v != 0 != inverted : null, on => Win.SetParameter(get + 1, on != inverted ? 1 : 0, first));
    static Toggle Access(int get, int size, int flag = 1) => new(() => Win.Access(get, size, flag), on => Win.SetAccess(get, size, flag, on));
    static Toggle Bar(string name, int on, int off, bool missing) => Flag(Win.Bar, name, on, off, missing, () => Win.Tell("TraySettings"));
    /// <summary>For values that are slow to read: it keeps what the page read, and what was changed without an error.</summary>
    static Toggle Held(bool now, Action<bool> set) => new(() => now, on =>
    {
        set(on);
        now = on;
    });

    static void Slowly(string script)
    {
        Live.Say("Working. This can take a few minutes; you can keep using this PC.", bad: false);
        try
        {
            Admin.Run(script);
            Live.Say("Done.", bad: false);
        }
        catch
        {
            Live.Say(""); // The row says what went wrong.
            throw;
        }
    }

    static string S(this JsonElement e, string name) => e.TryGetProperty(name, out var v) ? v.ToString() : "";
    static string Need(string value, string what) => value != "" ? value : throw new InvalidOperationException($"{what} is missing.");
    static List<Item> Or(this List<Item> items, string glyph, string empty) => items.Count > 0 ? items : [new(glyph, empty, "")];

    // ---- Privacy pages, one per permission ------------------------------------------------------------------------------

    static readonly (string Id, string Name, string Glyph, string Detail)[] Permissions =
    [
        ("webcam", "Camera", "\uE722", "use your camera"), ("microphone", "Microphone", "\uE720", "use your microphone"), ("location", "Location", "\uE81D", "use your location"),
        ("userNotificationListener", "Notifications", "\uEA8F", "read your notifications"), ("userAccountInformation", "Account info", "\uE77B", "read your name and picture"),
        ("contacts", "Contacts", "\uE716", "read your contacts"), ("appointments", "Calendar", "\uE787", "read your calendar"), ("phoneCall", "Phone calls", "\uE717", "make phone calls"),
        ("phoneCallHistory", "Call history", "\uE81C", "read your call history"), ("email", "Email", "\uE715", "read and send email"), ("userDataTasks", "Tasks", "\uE9D5", "read your tasks"),
        ("chat", "Messaging", "\uE8BD", "read and send messages"), ("radios", "Radios", "\uE704", "switch Bluetooth and other radios"), ("bluetoothSync", "Other devices", "\uE772", "sync with devices that are not paired"),
        ("appDiagnostics", "App diagnostics", "\uE9D9", "see which other apps run"), ("documentsLibrary", "Documents", "\uE8A5", "open your documents library"),
        ("picturesLibrary", "Pictures", "\uE91B", "open your pictures library"), ("videosLibrary", "Videos", "\uE714", "open your videos library"), ("broadFileSystemAccess", "File system", "\uE8B7", "open all your files"),
    ];

    static IEnumerable<Page> PermissionPages() => Permissions.Select(p => Sub("privacy", p.Id, p.Name, p.Glyph, $"Which apps may {p.Detail}.", () =>
    {
        List<Item> rows = [new(p.Glyph, "Let apps " + p.Detail, "The switch for every app below", Control: Capability(p.Id))];
        using var key = Registry.CurrentUser.OpenSubKey(Win.Consent[18..] + p.Id);
        foreach (var app in key?.GetSubKeyNames() ?? [])
            if (app == "NonPackaged") rows.Add(new("\uE74C", "Desktop programs", "Programs that do not come from the Store share one switch", Control: Capability(p.Id + "\\NonPackaged")));
            else if (StoreName(app) is { } name) rows.Add(new("\uE71D", name, "", Control: Capability(p.Id + "\\" + app)));
        return rows;
    }, fresh: true));

    static string? StoreName(string family) => Win.Try(() => new global::Windows.Management.Deployment.PackageManager().FindPackagesForUser("", family).FirstOrDefault()?.DisplayName) is { Length: > 0 } n ? n : null;

    // ---- Words and lists ---------------------------------------------------------------------------------------------------

    const string Pad = Win.Current + "PrecisionTouchPad", Tablet = @"HKEY_CURRENT_USER\Software\Microsoft\TabletTip\1.7", Sense = Win.Current + @"StorageSense\Parameters\StoragePolicy",
        Magnify = @"HKEY_CURRENT_USER\Software\Microsoft\ScreenMagnifier", Narrate = @"HKEY_CURRENT_USER\Software\Microsoft\Narrator", Caption = Win.Current + "ClosedCaptioning",
        Filters = @"HKEY_CURRENT_USER\Software\Microsoft\ColorFiltering", Ease = @"HKEY_CURRENT_USER\Software\Microsoft\Accessibility", Format = @"HKEY_CURRENT_USER\Control Panel\International",
        Net = Win.Current + "Internet Settings", Dwm = @"HKEY_CURRENT_USER\Software\Microsoft\Windows\DWM", Update = @"SOFTWARE\Microsoft\WindowsUpdate\UX\Settings", Sync = Win.Current + "SettingSync",
        Unlock = @"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock", Audio = @"HKEY_CURRENT_USER\Software\Microsoft\Multimedia\Audio", Gpu = @"Software\Microsoft\DirectX\UserGpuPreferences";
    const string Signed = "Takes effect the next time you sign in";
    static readonly (string, int)[] Days = [("Never", 0), ("After 1 day", 1), ("After 14 days", 14), ("After 30 days", 30), ("After 60 days", 60)];
    static readonly (string, int)[] CaptionColors = [("Default", 0), ("White", 1), ("Black", 2), ("Red", 3), ("Green", 4), ("Blue", 5), ("Yellow", 6), ("Magenta", 7), ("Cyan", 8)];
    static readonly (string, int)[] Opacities = [("Default", 0), ("Solid", 1), ("75%", 2), ("25%", 3), ("Clear", 4)];

    const string Noir = @"HKEY_CURRENT_USER\Software\NOIR", NoirRun = @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run";
    /// <summary>The ones the desktop's own panel offers, then all others on this PC that have letters.</summary>
    static readonly Lazy<string[]> NoirFonts = new(() => [.. new[] { "Segoe UI", "Bahnschrift", "Calibri", "Trebuchet MS", "Consolas" }
        .Union(Fonts.SystemFontFamilies.Select(f => f.Source).Where(n => !Regex.IsMatch(n, "MDL2|Icons|dings|Marlett|Symbol|Emoji|MT Extra")).Order())]);
    static string NoirStart => $"\"{Environment.ProcessPath}\"";
    /// <summary>Asks the desktop to read its settings again (M_RELOAD in shell.rs).</summary>
    static void NoirChanged() => global::Noir.App.PostMessage(global::Noir.App.DesktopWindow(), 0x8000 + 51, 0, 0);
    /// <summary>For the desktop, which hears of it through its settings, and for this window and the drawer.</summary>
    public static void SetTheme(int index)
    {
        Win.Number(Noir, "Theme", index, true);
        NoirChanged();
        System.Windows.Application.Current.Dispatcher.BeginInvoke(Theme.Show);
    }

    static Choice Words(string key, string name, string missing, string[] shown, string[] values, Action after) => new(
        () => ([.. shown], Array.IndexOf(values, Win.Text(key, name, missing))), i =>
        {
            Win.SetText(key, name, values[i]);
            after();
        });
    static void FormatChanged() => Win.Tell("intl");

    /// <summary>A color typed as six hexadecimal digits.</summary>
    static (byte R, byte G, byte B) Hex(string text)
    {
        var t = text.TrimStart('#');
        return t.Length == 6 && t.All(char.IsAsciiHexDigit) && Convert.FromHexString(t) is var c ? (c[0], c[1], c[2]) : throw new InvalidOperationException("A color looks like #8E8CE0: six digits from 0 to 9 and A to F.");
    }

    static string PickFile(string title, string filter) => new OpenFileDialog { Title = title, Filter = filter } is var d && d.ShowDialog() == true ? d.FileName : "";
    static string PickFolder(string title) => new OpenFolderDialog { Title = title } is var d && d.ShowDialog() == true ? d.FolderName : "";
    static Act File(string glyph, string name, string title, string filter, Action<string> work) => new(glyph, name, () => { if (PickFile(title, filter) is { Length: > 0 } f) Live.Work(() => work(f)); });
    static Act Folder(string glyph, string name, string title, Action<string> work) => new(glyph, name, () => { if (PickFolder(title) is { Length: > 0 } f) Live.Work(() => work(f)); });
    const string Pictures = "Pictures|*.jpg;*.jpeg;*.png;*.bmp";

    static readonly CultureInfo[] Cultures = [.. CultureInfo.GetCultures(CultureTypes.SpecificCultures).Where(c => c.Name != "" && c.LCID != 4096).OrderBy(c => c.EnglishName)];
    static readonly RegionInfo[] Countries = [.. Cultures.Select(c => new RegionInfo(c.Name)).Where(r => r.GeoId > 0).DistinctBy(r => r.GeoId).OrderBy(r => r.EnglishName)];

    // ---- The pages ---------------------------------------------------------------------------------------------------------

    static List<Page> More() =>
    [
        // ---- System
        Sub("system", "display", "Display", "\uE770", "Resolution, scale, HDR, night light, and more than one screen.", () =>
        [
            new("\uE706", "Brightness", "The built-in screen", Control: new Range(0, 100, Win.Brightness, Win.SetBrightness, v => v + "%")),
            new("\uE793", "Night light", "Warmer colors in the evening", Control: new Toggle(Display.NightLight, Display.SetNightLight)),
            .. Display.All().DistinctBy(m => m.Device).ToList() is var all ? all.SelectMany(m =>
            {
                var on = all.Count > 1 ? m.Name : "This screen";
                return new Item[]
                {
                    new("\uE7F4", "Resolution", on, Control: new Choice(() => Display.Resolution(m), i => Display.SetResolution(m, i))),
                    new("\uE8A3", "Scale", on + ", size of text, apps, and other items", Control: new Choice(() => Display.Scale(m), i => Display.SetScale(m, i))),
                    new("\uE72C", "Refresh rate", on, Control: new Choice(() => Display.Refresh(m), i => Display.SetRefresh(m, i))),
                    new("\uE7AD", "Orientation", on, Control: new Choice(() => Display.Rotation(m), i => Display.SetRotation(m, i))),
                    new("\uE706", "Use HDR", on, Control: new Toggle(() => Display.Hdr(m), v => Display.SetHdr(m, v))),
                    new("\uE735", "Main screen", on, Control: new Toggle(() => all.Count > 1 ? Display.IsMain(m) : null, v => { if (v) Display.MakeMain(m); })),
                };
            }) : [],
            new("\uEBC6", "Multiple displays", "What a second screen shows", Control: new Choice(Display.Layout, Display.SetLayout)),
            new("\uE9D9", "Graphics", "Choose a graphics processor per app", "noir:graphics"),
        ], fresh: true),

        Sub("system", "sound", "Sound", "\uE767", "Speakers, microphones, and Windows' own sounds.", () =>
        [
            new("\uE7F5", "Output device", "Where sound plays", Control: new Choice(() => Sound.Device(0), i => Sound.SetDevice(0, i)), Acts: Do("\uE768", "Test", () =>
                new System.Media.SoundPlayer(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), @"Media\Windows Notify System Generic.wav")).PlaySync())),
            new("\uE767", "Volume", "The output device", Control: new Range(0, 100, () => Sound.Volume(0), v => Sound.SetVolume(0, v), v => v + "%")),
            new("\uE74F", "Mute", "Silence the output device", Control: new Toggle(() => Sound.Muted(0), v => Sound.SetMuted(0, v))),
            new("\uE720", "Input device", "The microphone apps listen to", Control: new Choice(() => Sound.Device(1), i => Sound.SetDevice(1, i))),
            new("\uE720", "Microphone volume", "The input device", Control: new Range(0, 100, () => Sound.Volume(1), v => Sound.SetVolume(1, v), v => v + "%")),
            new("\uE74F", "Mute microphone", "Nobody hears you", Control: new Toggle(() => Sound.Muted(1), v => Sound.SetMuted(1, v))),
            new("\uE717", "During calls", "What happens to other sounds", Control: Pick(Audio, "UserDuckingPreference", 1, [("Mute them", 0), ("Reduce by 80%", 1), ("Reduce by 50%", 2), ("Do nothing", 3)])),
            new("\uE767", "Audio for accessibility", "Mono audio and visual alerts", "noir:audio"),
        ]),

        Sub("system", "notifications", "Notifications", "\uEA8F", "Which apps may show alerts, and where.", () =>
        [
            new("\uEA8F", "Notifications", "From apps and other senders. " + Signed, Control: Flag(Win.Current + "PushNotifications", "ToastEnabled", 1, 0, true)),
            new("\uE72E", "On the lock screen", "Show notifications before you sign in", Control: Flag(Win.Notify, "NOC_GLOBAL_SETTING_ALLOW_TOASTS_ABOVE_LOCK", 1, 0, true)),
            new("\uE717", "Reminders and calls on the lock screen", "Also VoIP calls", Control: Flag(Win.Notify, "NOC_GLOBAL_SETTING_ALLOW_CRITICAL_TOASTS_ABOVE_LOCK", 1, 0, true)),
            new("\uE767", "Sounds", "Let notifications play sounds", Control: Flag(Win.Notify, "NOC_GLOBAL_SETTING_ALLOW_NOTIFICATION_SOUND", 1, 0, true)),
            new("\uE946", "Welcome screen after updates", "What is new and suggested", Control: Flag(Win.Content, "SubscribedContent-310093Enabled", 1, 0, true)),
            new("\uE946", "Suggest ways to finish setting up", "Windows reminds you now and then", Control: Flag(Win.Current + "UserProfileEngagement", "ScoobeSystemSettingEnabled", 1, 0, true)),
            new("\uE946", "Tips and suggestions", "While you use Windows", Control: Flag(Win.Content, "SubscribedContent-338389Enabled", 1, 0, true)),
            new("\uE708", "Focus assist", "Choose when notifications may interrupt you", "noir:focus"),
            .. Senders().Select(a => new Item("\uE71D", a.Name, "Notifications from this app", Control: Flag(Win.Notify + "\\" + a.Id, "Enabled", 1, 0, true))),
        ], fresh: true),
        Sub("system", "focus", "Focus assist", "\uE708", "Choose which notifications you see and hear.", () =>
        [
            new("\uE708", "Focus assist", "Priority only lets chosen people and apps through; alarms only hides everything else", Control: new Choice(Win.Focus, Win.SetFocus)),
        ]),

        Sub("system", "power", "Power & sleep", "\uE7E8", "When the screen and the PC go to sleep, and how hard the PC works.", () =>
        [
            new("\uE7E8", "Turn screen off after", "When plugged in", Control: Timeout(Win.ScreenOff, false)),
            new("\uE708", "Sleep after", "When plugged in", Control: Timeout(Win.Sleep, false)),
            new("\uE83F", "Turn screen off after", "On battery", Control: Timeout(Win.ScreenOff, true)),
            new("\uE83F", "Sleep after", "On battery", Control: Timeout(Win.Sleep, true)),
            .. Admin.List("Get-CimInstance -Namespace root/cimv2/power Win32_PowerPlan | Select-Object ElementName, InstanceID, IsActive") is { Count: > 0 } plans
                ? [new Item("\uE945", "Power plan", "Balance speed against energy", Control: new Choice(() => (plans.Select(p => p.S("ElementName")).ToList(), plans.FindIndex(p => p.S("InstanceID").Contains(ActivePlan(), StringComparison.OrdinalIgnoreCase))),
                    i => Win.Tool("powercfg.exe", "/setactive", plans[i].S("InstanceID").Split('{', '}')[1])))] : Array.Empty<Item>(),
        ], fresh: true),

        Sub("system", "storage", "Storage", "\uEDA2", "What is full, and what can go.", () =>
        [
            .. DriveInfo.GetDrives().Where(d => d.IsReady && d.DriveType is DriveType.Fixed or DriveType.Removable && d.IsReady).Select(d =>
                Fact("\uEDA2", $"{(d.VolumeLabel == "" ? "Drive" : d.VolumeLabel)} ({d.Name[..2]})", $"{Size(d.AvailableFreeSpace)} free of {Size(d.TotalSize)}", $"{100 - 100 * d.AvailableFreeSpace / Math.Max(1, d.TotalSize)}% used")),
            new("\uE74D", "Temporary files", $"{Size(Win.Try(() => Win.TempSize()))} that nothing used for a day",
                Acts: Sure("\uE74D", "Delete", "Delete temporary files?", "Files that programs left in your temporary folder and did not use for a day. They cannot be brought back.", Win.ClearTemp)),
            Win.Bin() is var bin ? new("\uE74D", "Recycle Bin", $"{bin.Items:N0} items, {Size(bin.Bytes)}", Acts: Sure("\uE74D", "Empty", "Empty the Recycle Bin?", $"{bin.Items:N0} items will be gone for good.", Win.EmptyBin)) : null!,
            new("\uE895", "Storage Sense", "Lets Windows free up space by itself", Control: Flag(Sense, "01", 1, 0, false)),
            new("\uE787", "Run Storage Sense", "How often", Control: Pick(Sense, "2048", 0, [("When space is low", 0), ("Every day", 1), ("Every week", 7), ("Every month", 30)])),
            new("\uE74D", "Delete temporary files of apps", "With Storage Sense", Control: Flag(Sense, "04", 1, 0, true)),
            new("\uE74D", "Empty the Recycle Bin", "With Storage Sense, what was deleted this long ago", Control: Pick(Sense, "256", 30, Days, () => Win.Number(Sense, "08", Win.Number(Sense, "256", 0) == 0 ? 0 : 1, true))),
            new("\uE896", "Clean up Downloads", "With Storage Sense, files nobody opened for this long", Control: Pick(Sense, "512", 0, Days, () => Win.Number(Sense, "32", Win.Number(Sense, "512", 0) == 0 ? 0 : 1, true))),
            new("\uE74C", "Installed programs", "See what takes space, and uninstall", "noir:installed"),
        ], fresh: true),

        Sub("system", "multitasking", "Multitasking", "\uE7C4", "Snapping windows, Alt + Tab, and virtual desktops.", () =>
        [
            new("\uE7C4", "Snap windows", "Drag them to an edge or corner to arrange them", Control: new Toggle(() => Win.Parameter(0x82) is { } v ? v != 0 : null, on => Win.SetParameter(0x83, on ? 1 : 0, first: true))),
            new("\uE740", "Fill the space", "A snapped window sizes itself to what is free", Control: Bar("SnapFill", 1, 0, true)),
            new("\uE7C4", "Snap assist", "Show what can go beside a snapped window", Control: Bar("SnapAssist", 1, 0, true)),
            new("\uE740", "Resize together", "Snapped neighbors make room for each other", Control: Bar("JointResize", 1, 0, true)),
            new("\uE7C4", "Alt + Tab shows", "Windows, and tabs from Microsoft Edge", Control: Pick(Win.Bar, "MultiTaskingAltTabFilter", 0, [("Windows and all tabs", 0), ("Windows and 5 recent tabs", 1), ("Windows and 3 recent tabs", 2), ("Windows only", 3)])),
            new("\uE7F4", "Taskbar shows windows of", "With virtual desktops", Control: Pick(Win.Bar, "VirtualDesktopTaskbarFilter", 1, [("All desktops", 0), ("This desktop", 1)], () => Win.Tell("TraySettings"))),
            new("\uE7F4", "Alt + Tab shows windows of", "With virtual desktops", Control: Pick(Win.Bar, "VirtualDesktopAltTabFilter", 1, [("All desktops", 0), ("This desktop", 1)])),
            new("\uE73F", "Shake to minimize", "Shake a title bar to hide the other windows", Control: Bar("DisallowShaking", 0, 1, true)),
        ]),

        Sub("system", "clipboard", "Clipboard", "\uE77F", "What you copy, and where it goes.", () =>
        [
            new("\uE81C", "Clipboard history", "Press the Windows key + V to paste earlier items", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Clipboard", "EnableClipboardHistory", 1, 0, false)),
            new("\uE895", "Sync across devices", "Text you copy goes to your other devices with the same account", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Clipboard", "EnableCloudClipboard", 1, 0, false)),
            new("\uE898", "Sync by itself", "Otherwise only what you choose in the history", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Clipboard", "CloudClipboardAutomaticUpload", 1, 0, false)),
            new("\uE74D", "Clear clipboard", "Everything except pinned items", Acts: new Act("\uE74D", "Clear", () => { System.Windows.Clipboard.Clear(); global::Windows.ApplicationModel.DataTransfer.Clipboard.ClearHistory(); Live.Say("The clipboard is empty.", false); })),
        ]),

        Sub("system", "project", "Projecting to this PC", "\uEBC6", "Use this PC as a wireless screen for a phone or another PC.", () =>
        [
            new("\uE74C", "Wireless Display", "The part of Windows this needs, about 1 MB", Acts: Do("\uE896", "Install", () => Admin.Run("Add-WindowsCapability -Online -Name (Get-WindowsCapability -Online -Name 'App.WirelessDisplay.Connect*').Name | Out-Null"))),
            new("\uEBC6", "Allow projecting to this PC", "Other devices see it as a screen", Control: Shared(Win.Policies + @"Windows\Connect", "AllowProjectionToPC", 1, 0, true)),
            new("\uE8D7", "Ask for a PIN", "When a device connects", Control: Pick(Win.Policies + @"Windows\Connect", "RequirePinForPairing", 0, [("Never", 0), ("The first time", 1), ("Always", 2)], machine: true)),
        ]),

        Sub("system", "remote", "Remote Desktop", "\uE8AF", "Use this PC from another one.", () =>
        [
            Win.Text(Win.Machine + @"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "EditionID").StartsWith("Core")
                ? new("\uE946", "Not in this edition", "Windows Home can connect to other PCs, but other PCs cannot connect to it")
                : new("\uE8AF", "Allow Remote Desktop", $"Connect to {Environment.MachineName} with the name and password of an account on this PC", Control: new Toggle(() => Win.Number(Remote, "fDenyTSConnections", 1) == 0, on =>
                    Admin.Run($"Set-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Terminal Server' fDenyTSConnections {(on ? 0 : 1)}; Set-NetFirewallRule -Group '@FirewallAPI.dll,-28752' -Enabled {(on ? "True" : "False")}"))),
            new("\uE72E", "Require sign-in first", "Network Level Authentication, recommended", Control: Shared(Remote[19..] + @"\WinStations\RDP-Tcp", "UserAuthentication", 1, 0, true)),
        ]),

        Sub("system", "about", "About", "\uE946", "This PC and its Windows.", () =>
        [
            new("\uE977", Environment.MachineName, "The name of this PC on the network", Acts: Rename),
            Fact("\uE950", "Processor", "", Win.Processor),
            Fact("\uE9D9", "Installed memory", "", $"{Math.Round(Win.Memory().Total / 1073741824.0)} GB"),
            Fact("\uE7F4", "Graphics", "", Win.Try(() => Win.Graphics) ?? ""),
            Fact("\uE772", "System type", "", $"{(Environment.Is64BitOperatingSystem ? "64" : "32")}-bit, {System.Runtime.InteropServices.RuntimeInformation.OSArchitecture}"),
            Fact("\uE770", "Edition", "", Win.Edition().Name),
            Fact("\uE946", "Version", "", Win.Edition().Version),
            Fact("\uE787", "Installed on", "", DateTimeOffset.FromUnixTimeSeconds((uint)Win.Number(Win.Machine + @"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "InstallDate", 0)!.Value).LocalDateTime.ToShortDateString()),
            Fact("\uE8EC", "Product ID", "", Win.Text(Win.Machine + @"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "ProductId")),
            new("\uE8D7", "Activation", "License and product key", "noir:activation"),
        ], fresh: true),

        // ---- Devices
        Sub("devices", "bluetooth", "Bluetooth", "\uE702", "Devices this PC knows, and new ones.", () =>
        [
            new("\uE702", "Bluetooth", "Find and use wireless devices", Control: new Toggle(() => Win.RadioOn(RadioKind.Bluetooth), on => Win.SetRadio(RadioKind.Bluetooth, on))),
            new("\uE710", "Add a device", "Switch the device on and make it visible first", "noir:pair"),
            .. Wireless.Bluetooth(paired: true).Select(d => new Item("\uE772", d.Name, "Paired", Acts: Sure("\uE74D", "Remove", $"Remove {d.Name}?", "To use it again, pair it again.", () => Wireless.Unpair(d)))).ToList(),
        ], fresh: true),
        Sub("bluetooth", "pair", "Add a device", "\uE710", "Bluetooth devices nearby that are ready to pair. Looking takes up to half a minute.", () =>
            Wireless.Bluetooth(paired: false).Select(d => new Item("\uE702", d.Name, "Ready to pair", Acts: Do("\uE710", "Pair", () => Wireless.Pair(d)))).ToList()
                .Or("\uE946", "No device found. Check that Bluetooth is on and the device is visible, then open this page again."), fresh: true),

        Sub("devices", "printers", "Printers & scanners", "\uE749", "Printers on this PC. New ones on USB appear by themselves.", () =>
        [
            new("\uE710", "Add a network printer", "By its address on the network, or shared by another PC", Acts:
            [
                Form("\uE710", "Add by address", "Add a printer by its address", "The printer's page or display shows its IP address.", f =>
                {
                    if (!IsAddress(f[0])) throw new InvalidOperationException("An address looks like 192.168.1.20");
                    Admin.Run($"if (-not (Get-PrinterPort -Name {Quote(f[0])} -ErrorAction Ignore)) {{ Add-PrinterPort -Name {Quote(f[0])} -PrinterHostAddress {Quote(f[0])} }}; Add-Printer -Name {Quote(Need(f[1], "The name"))} -PortName {Quote(f[0])} -DriverName 'Microsoft IPP Class Driver'");
                }, new Field("Address"), new Field("Name", "Network printer")),
                Form("\uE710", "Add shared", "Add a shared printer", @"For example \\DESKTOP\Printer", f => Admin.User($"Add-Printer -ConnectionName {Quote(Need(f[0], "The address"))}"), new Field("Address", @"\\")),
            ]),
            new("\uE749", "Let Windows choose the default printer", "The one you used last", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Windows NT\CurrentVersion\Windows", "LegacyDefaultPrinterMode", 0, 1, true)),
            .. Admin.List("Get-CimInstance Win32_Printer | Select-Object Name, Default, WorkOffline, @{n='Jobs';e={@(Get-PrintJob -PrinterName $_.Name -ErrorAction Ignore).Count}}").Select(p =>
            {
                var name = p.S("Name");
                Act On(string glyph, string act, string method) => Do(glyph, act, () => Admin.User($"Get-CimInstance Win32_Printer | Where-Object Name -eq {Quote(name)} | Invoke-CimMethod -MethodName {method} | Out-Null"));
                bool standard = p.S("Default") == "True";
                List<Act> acts = [On("\uE749", "Test page", "PrintTestPage")];
                if (!standard) acts.Add(On("\uE73E", "Make default", "SetDefaultPrinter"));
                if (p.S("Jobs") != "0") acts.Add(Sure("\uE711", "Clear queue", $"Cancel everything {name} has to print?", "", () => Admin.User($"Get-PrintJob -PrinterName {Quote(name)} | Remove-PrintJob")));
                acts.Add(Sure("\uE74D", "Remove", $"Remove {name}?", "", () => Admin.Run($"Remove-Printer -Name {Quote(name)}")));
                return new Item("\uE749", name, string.Join("  •  ", new[] { standard ? "Default" : "", p.S("WorkOffline") == "True" ? "Offline" : "", p.S("Jobs") is not "0" and var jobs ? jobs + " in the queue" : "" }.Where(t => t != "")), Acts: [.. acts]);
            }),
        ], fresh: true),

        Sub("devices", "mouse", "Mouse", "\uE962", "Buttons, wheel, and pointer.", () =>
        [
            new("\uE962", "Pointer speed", "How far the pointer moves", Control: new Range(1, 20, () => Win.Parameter(0x70), v => Win.SetParameter(0x71, v))),
            new("\uE962", "Enhance pointer precision", "Fast movements carry the pointer farther", Control: new Toggle(Win.Precision, Win.SetPrecision)),
            new("\uE8AB", "Swap mouse buttons", "Make the right button the main one", Control: new Toggle(() => Win.LeftHanded, on => Win.SetParameter(0x21, on ? 1 : 0, first: true))),
            new("\uE962", "Double-click time", "How far apart two clicks may be", Control: new Range(200, 900, () => Win.DoubleClick, v => Win.SetParameter(0x20, v, first: true), v => v + " ms")),
            new("\uE8CB", "Scrolling", "Lines per notch of the wheel", Control: new Range(1, 20, () => Win.Parameter(0x68), v => Win.SetParameter(0x69, v, first: true))),
            new("\uE8AB", "Sideways scrolling", "Characters per tilt of the wheel", Control: new Range(1, 20, () => Win.Parameter(0x6C), v => Win.SetParameter(0x6D, v, first: true))),
            new("\uE8CB", "Scroll inactive windows", "The wheel works on what is under the pointer", Control: new Toggle(() => Win.Parameter(0x201C) is { } v ? v == 2 : null, on => Win.SetParameter(0x201D, on ? 2 : 0))),
            new("\uE7C9", "Jump to the default button", "The pointer moves there when a dialog opens", Control: Parameter(0x5F, first: true)),
            new("\uE7C9", "Pointer trails", "Helps to follow the pointer", Control: new Toggle(() => Win.Parameter(0x5E) is { } v ? v > 1 : null, on => Win.SetParameter(0x5D, on ? 7 : 0, first: true))),
            new("\uE765", "Hide while typing", "The pointer comes back when it moves", Control: Parameter(0x1020)),
            new("\uE81D", "Find with Ctrl", "Circles close in on the pointer when you press Ctrl", Control: Parameter(0x101C)),
            new("\uE7C9", "Pointer look", "Size and scheme", "noir:pointer"),
        ]) with { Columns = 2 },

        Sub("devices", "typing", "Typing", "\uE8C1", "Spelling and suggestions, on a keyboard and on screen.", () =>
        [
            new("\uE765", "Text suggestions", "While typing on a keyboard", Control: Switch(Win.Typing, "EnableHwkbTextPrediction", missing: false)),
            new("\uE8AC", "Autocorrect", "While typing on a keyboard", Control: Switch(Win.Typing, "EnableHwkbAutocorrection", missing: false)),
            new("\uE8C1", "Multilingual suggestions", "From all your languages", Control: Switch(Win.Typing, "MultilingualEnabled", missing: false)),
            new("\uE9D2", "Typing insights", "Counts what suggestions and corrections saved you", Control: Switch(Win.Typing, "InsightsEnabled")),
            new("\uE8AC", "Autocorrect on the touch keyboard", "Misspelled words", Control: Switch(Tablet, "EnableAutocorrection")),
            new("\uE8C1", "Mark misspelled words", "On the touch keyboard", Control: Switch(Tablet, "EnableSpellchecking")),
            new("\uE765", "Suggestions on the touch keyboard", "While you type", Control: Switch(Tablet, "EnableTextPrediction")),
            new("\uE8C1", "Space after a suggestion", "When you choose one", Control: Switch(Tablet, "EnablePredictionSpaceInsertion")),
            new("\uE8C1", "Two spaces make a period", "On the touch keyboard", Control: Switch(Tablet, "EnableDoubleTapSpace")),
            new("\uE8E9", "Capital letters", "At the start of a sentence", Control: Switch(Tablet, "EnableAutoShiftEngage")),
            new("\uE767", "Key sounds", "On the touch keyboard", Control: Switch(Tablet, "EnableKeyAudioFeedback")),
            new("\uE765", "Touch keyboard without a keyboard", "Show it by itself when none is attached", Control: Switch(Tablet, "EnableDesktopModeAutoInvoke", missing: false)),
            new("\uE765", "Keyboard", "Key repeat, sticky keys, and filter keys", "noir:keyboard"),
            new("\uE8C1", "Languages and layouts", "What the keys type", "noir:language"),
        ]) with { Columns = 2 },

        Sub("devices", "touchpad", "Touchpad", "\uEFA5", "Taps, scrolling, and gestures. Changes take effect the next time you sign in.", () =>
            Win.Try(() => global::Windows.Devices.Enumeration.DeviceInformation.FindAllAsync(global::Windows.Devices.HumanInterfaceDevice.HidDevice.GetDeviceSelector(0x0D, 0x05)).AsTask().Result.Count) == 0
            ? [new("\uE946", "No precision touchpad found", "A touchpad with settings of its own has them in its maker's program")]
            :
            [
                new("\uEFA5", "Touchpad", "Off turns it off completely", Control: Flag(Pad + @"\Status", "Enabled", 1, 0, true)),
                new("\uE962", "Leave on with a mouse", "Otherwise it is off while a mouse is connected", Control: Flag(Pad, "LeaveOnWithMouse", -1, 0, true)),
                new("\uE962", "Pointer speed", "How far the pointer moves", Control: new Range(1, 10, () => Win.Number(Pad, "CursorSpeed", 10) / 2, v => Win.Number(Pad, "CursorSpeed", v * 2, true))),
                new("\uE815", "Sensitivity", "To taps", Control: Pick(Pad, "AAPThreshold", 2, [("Most sensitive", 0), ("High", 1), ("Medium", 2), ("Low", 3)])),
                new("\uE815", "Tap to click", "With one finger", Control: Flag(Pad, "TapsEnabled", -1, 0, true)),
                new("\uE815", "Tap with two fingers", "For a right-click", Control: Flag(Pad, "TwoFingerTapEnabled", -1, 0, true)),
                new("\uE962", "Tap twice and drag", "To select several things", Control: Flag(Pad, "TapAndDrag", -1, 0, true)),
                new("\uE8AB", "Right-click corner", "Press the lower right corner", Control: Flag(Pad, "RightClickZoneEnabled", -1, 0, true)),
                new("\uE8CB", "Scroll with two fingers", "", Control: Flag(Pad, "PanEnabled", -1, 0, true)),
                new("\uE8CB", "Scrolling direction", "", Control: Pick(Pad, "ScrollDirection", 0, [("Down moves down", -1), ("Down moves up", 0)])),
                new("\uE8A3", "Pinch to zoom", "", Control: Flag(Pad, "ZoomEnabled", -1, 0, true)),
                new("\uE7C4", "Three-finger swipes", "", Control: Pick(Pad, "ThreeFingerSlideEnabled", 1, [("Nothing", 0), ("Switch apps", 1), ("Switch desktops", 2), ("Sound and volume", 3)])),
                new("\uE7C4", "Four-finger swipes", "", Control: Pick(Pad, "FourFingerSlideEnabled", 2, [("Nothing", 0), ("Switch apps", 1), ("Switch desktops", 2), ("Sound and volume", 3)])),
            ], fresh: true),

        Sub("devices", "usb", "USB", "\uE88E", "What is plugged in, and what Windows tells you about it.", () =>
        [
            new("\uEA8F", "Tell me about problems", "When a USB device does not work", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Shell\USB", "NotifyOnUsbErrors", 1, 0, true)),
            new("\uE83F", "Tell me about slow charging", "When this PC charges slowly over USB", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Shell\USB", "NotifyOnWeakCharger", 1, 0, true)),
            new("\uE945", "Save power when the screen is off", "Stops idle USB devices to save battery", Control: Shared(@"SYSTEM\CurrentControlSet\Services\USB\AutomaticSurpriseRemoval", "AttemptRecoveryFromUsbPowerDrain", 1, 0, true)),
            .. Admin.List("Get-PnpDevice -PresentOnly -ErrorAction Ignore | Where-Object { $_.InstanceId -like 'USB\\VID*' -and $_.InstanceId -notlike '*&MI_*' } | Select-Object FriendlyName, @{n='Status';e={[string]$_.Status}}")
                .Select(d => Fact("\uE88E", d.S("FriendlyName"), "", d.S("Status") == "OK" ? "Works" : "Needs attention")),
        ], fresh: true),

        Sub("devices", "autoplay", "AutoPlay", "\uE768", "What happens when you plug something in.", () =>
        [
            new("\uE768", "AutoPlay", "For all media and devices", Control: Flag(Win.Current + @"Explorer\AutoplayHandlers", "DisableAutoplay", 0, 1, true)),
            new("\uE88E", "Removable drive", "", Control: OnArrival("StorageOnArrival")),
            new("\uE7F1", "Memory card", "", Control: OnArrival("CameraAlternate\\ShowPicturesOnArrival", "ImportPictures")),
        ]),

        Sub("devices", "pen", "Pen & Windows Ink", "\uEDC6", "For a pen on this PC's screen.", () =>
        [
            new("\uEDC6", "Writing hand", "Menus open on the other side", Control: new Choice(() => Win.Parameter(0x1B) is { } v ? (["Right hand", "Left hand"], v != 0 ? 0 : 1) : null, i => Win.SetParameter(0x1C, i == 0 ? 1 : 0, first: true))),
            new("\uEDC6", "Visual effects", "Small circles where the pen touches", Control: new Toggle(() => Win.Parameter(0x201E) is { } v ? v != 0 : null, on => Win.SetParameter(0x201F, on ? 0x23 : 0))),
            new("\uEDC6", "Windows Ink button", "On the taskbar", Control: Flag(Win.Current + "PenWorkspace", "PenWorkspaceButtonDesiredVisibility", 1, 0, false, () => Win.Tell("TraySettings"))),
            new("\uE946", "Suggested apps", "In the Windows Ink workspace", Control: Flag(Win.Current + "PenWorkspace", "PenWorkspaceAppSuggestionsEnabled", 1, 0, true)),
        ]),

        // ---- Mobile
        Sub("mobile", "phone", "Phone", "\uE8EA", "Texts, calls, and photos of your phone on this PC.", () =>
        [
            new("\uE8EA", "Phone Link", "Microsoft's app does the linking: open it here and scan its code with your phone", Acts: [new Act("\uE8A7", "Open Phone Link", () => Win.Open("ms-phone:")), Web("For Android", "https://play.google.com/store/apps/details?id=com.microsoft.appmanager")]),
            new("\uE8EA", "Allow linking phones", "For everybody on this PC", Control: Shared(Win.Policies + @"Windows\System", "EnableMmx", 1, 0, true)),
        ]),
        Sub("mobile", "shared", "Shared experiences", "\uE8EB", "Send things to devices nearby, and continue on another one.", () =>
        [
            new("\uE8EB", "Share across devices", "Continue apps from", Control: Pick(Win.Current + "CDP", "CdpSessionUserAuthzPolicy", 1, [("Off", 0), ("My devices only", 1), ("Everyone nearby", 2)])),
            new("\uE72D", "Nearby sharing", "Receive files and links from", Control: Pick(Win.Current + "CDP", "NearShareChannelUserAuthzPolicy", 0, [("Off", 0), ("My devices only", 1), ("Everyone nearby", 2)])),
        ]),

        // ---- Network
        Sub("network", "wifi", "Wi-Fi", "\uE701", "Networks nearby, strongest first.", () =>
        {
            List<Item> rows =
            [
                new("\uE701", "Wi-Fi", "", Control: new Toggle(() => Win.RadioOn(RadioKind.WiFi), on => Win.SetRadio(RadioKind.WiFi, on))),
                new("\uE8D7", "Known networks", "Networks this PC remembers", "noir:known"),
                new("\uE710", "Hidden network", "One that does not show its name", Acts: Form("\uE710", "Connect", "Connect to a hidden network", "", f => Wireless.Connect(Need(f[0], "The name"), f[1]), new Field("Network name"), new Field("Password", Secret: true))),
            ];
            var (networks, connected) = Win.Try(Wireless.Nearby);
            if (networks == null) return [new("\uE701", "No Wi-Fi", "This PC has no Wi-Fi adapter, or its Wi-Fi service is off")];
            var saved = Wireless.Saved();
            rows.AddRange(networks.Select(n =>
            {
                bool open = Wireless.Open(n), known = saved.Contains(n.Ssid);
                return new Item("\uE701", n.Ssid, $"{n.SignalBars} of 4 bars  •  {(open ? "Open: others can read what is not encrypted" : "Secured")}{(known ? "  •  Saved" : "")}", Acts:
                    n.Ssid == connected ? Do("\uE711", "Disconnect", Wireless.Disconnect)
                    : known ? Do("\uE73E", "Connect", () => Wireless.ConnectSaved(n.Ssid))
                    : open ? Do("\uE73E", "Connect", () => Wireless.Connect(n.Ssid, ""))
                    : Form("\uE73E", "Connect", $"Connect to {n.Ssid}", "", f => Wireless.Connect(n.Ssid, Need(f[0], "The password")), new Field("Password", Secret: true))) { Value = n.Ssid == connected ? "Connected" : null };
            }));
            return rows;
        }, fresh: true),
        Sub("wifi", "known", "Known networks", "\uE8D7", "This PC connects to these by itself.", () =>
            (Win.Try(Wireless.Saved) ?? []).Select(n => new Item("\uE701", n, "", Acts: Sure("\uE74D", "Forget", $"Forget {n}?", "You need its password to connect again.", () => Wireless.Forget(n)))).ToList().Or("\uE946", "No saved networks"), fresh: true),

        Sub("network", "adapters", "Adapters", "\uE839", "Every connection of this PC: addresses, DNS, and whether it is private.", () =>
        [
            .. Admin.List("Get-NetConnectionProfile | Select-Object Name, InterfaceIndex, @{n='Category';e={[string]$_.NetworkCategory}}").Where(p => p.S("Category") != "DomainAuthenticated").Select(p =>
            {
                bool home = p.S("Category") == "Private";
                return new Item("\uE80F", $"{p.S("Name")} is a private network", "Lets other devices on it find this PC. Leave it off away from home and work",
                    Control: Held(home, on => Admin.Run($"Set-NetConnectionProfile -InterfaceIndex {int.Parse(p.S("InterfaceIndex"))} -NetworkCategory {(on ? "Private" : "Public")}")));
            }),
            .. Admin.List("""
                Get-NetAdapter | ForEach-Object { $a = $_; $ip = Get-NetIPAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction Ignore | Select-Object -First 1
                [pscustomobject]@{ Name = $a.Name; What = $a.InterfaceDescription; Status = [string]$a.Status; Speed = $a.LinkSpeed; Mac = $a.MacAddress; Index = $a.ifIndex; Ip = $ip.IPAddress; Length = $ip.PrefixLength
                  Dhcp = [string](Get-NetIPInterface -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction Ignore).Dhcp
                  Gateway = [string](Get-NetRoute -InterfaceIndex $a.ifIndex -DestinationPrefix '0.0.0.0/0' -ErrorAction Ignore | Select-Object -First 1).NextHop
                  Dns = @((Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction Ignore).ServerAddresses) -join ' ' } }
                """).Select(Adapter),
        ], fresh: true),

        Sub("network", "vpn", "VPN", "\uE705", "Private connections to work or a provider.", () =>
        [
            new("\uE710", "Add a VPN connection", "Your work or provider tells you what to fill in", Acts: Form("\uE710", "Add", "Add a VPN connection", "", f =>
            {
                var kind = Array.IndexOf(VpnKinds, f[2]) is var i and > 0 ? VpnValues[i] : VpnValues[0];
                Admin.User($"Add-VpnConnection -Name {Quote(Need(f[0], "The name"))} -ServerAddress {Quote(Need(f[1], "The server"))} -TunnelType {kind} -RememberCredential -Force{(f[3] != "" ? " -L2tpPsk $env:NOIR_SECRET" : "")}", f[3]);
            }, new Field("Name"), new Field("Server name or address"), new Field("Type", Options: VpnKinds), new Field("Shared key, only for L2TP", Secret: true))),
            .. Admin.List("Get-VpnConnection | Select-Object Name, ServerAddress, @{n='Status';e={[string]$_.ConnectionStatus}}").Select(v =>
            {
                var name = v.S("Name");
                bool on = v.S("Status") == "Connected";
                return new Item("\uE705", name, v.S("ServerAddress"), Acts:
                [
                    on ? Do("\uE711", "Disconnect", () => Win.Tool("rasdial.exe", name, "/disconnect"))
                        : Form("\uE73E", "Connect", $"Connect to {name}", "", f => Wireless.Dial(name, f[0], f[1]), new Field("User name"), new Field("Password", Secret: true)),
                    Sure("\uE74D", "Remove", $"Remove {name}?", "", () => Admin.User($"Remove-VpnConnection -Name {Quote(name)} -Force")),
                ]) { Value = on ? "Connected" : null };
            }),
        ], fresh: true),

        Sub("network", "hotspot", "Mobile hotspot", "\uE88A", "Share this PC's connection with other devices.", () =>
        [
            new("\uE88A", "Mobile hotspot", "", Control: new Toggle(Win.Hotspot, Win.SetHotspot)),
            Win.Try(() => ((string Name, string Password)?)Wireless.HotspotAccess()) is { } h
                ? new("\uE701", h.Name, "The name other devices see", Acts: Form("\uE70F", "Edit", "Name and password of the hotspot", "The password needs at least 8 characters.", f =>
                {
                    if (f[1].Length is < 8 or > 63) throw new InvalidOperationException("The password needs 8 to 63 characters.");
                    Wireless.SetHotspotAccess(Need(f[0], "The name"), f[1]);
                }, new Field("Name", h.Name), new Field("Password", h.Password)))
                : new("\uE946", "Nothing to share", "Connect this PC to the internet first"),
        ], fresh: true),

        Sub("network", "proxy", "Proxy", "\uE968", "For networks that reach the internet through a proxy. Does not apply to VPNs.", () =>
        [
            new("\uE895", "Detect settings by itself", "", Control: new Toggle(Win.ProxyDetect, Win.SetProxyDetect)),
            new("\uE943", "Setup script", Win.Text(Net, "AutoConfigURL") is { Length: > 0 } script ? script : "None", Acts: Form("\uE70F", "Edit", "Address of the setup script", "Leave it empty to use none.", f =>
            {
                if (f[0] != "") Win.SetText(Net, "AutoConfigURL", f[0]);
                else Registry.CurrentUser.OpenSubKey(Net[18..], true)?.DeleteValue("AutoConfigURL", false);
                Win.ProxyChanged();
            }, new Field("Address", Win.Text(Net, "AutoConfigURL")))),
            new("\uE968", "Use a proxy server", Win.Text(Net, "ProxyServer") is { Length: > 0 } server ? server : "No server set", Control: Flag(Net, "ProxyEnable", 1, 0, false, Win.ProxyChanged),
                Acts: Form("\uE70F", "Edit", "Proxy server", "", f =>
                {
                    Win.SetText(Net, "ProxyServer", $"{Need(f[0], "The address")}:{(ushort.TryParse(f[1], out var port) ? port : throw new InvalidOperationException("The port is a number up to 65535."))}");
                    Win.SetText(Net, "ProxyOverride", string.Join(";", new[] { f[2], f[3] == "Yes" ? "<local>" : "" }.Where(t => t != "")));
                    Win.ProxyChanged();
                }, new Field("Address", Win.Text(Net, "ProxyServer").Split(':')[0]), new Field("Port", Win.Text(Net, "ProxyServer").Split(':').ElementAtOrDefault(1) ?? "8080"),
                    new Field("Do not use it for (separate with ;)", Win.Text(Net, "ProxyOverride").Replace("<local>", "").Trim(';')), new Field("Skip it for local addresses", Win.Text(Net, "ProxyOverride").Contains("<local>") ? "Yes" : "No", Options: ["Yes", "No"]))),
        ], fresh: true),

        Sub("network", "datausage", "Data usage", "\uE9D2", "The last 30 days.", () =>
        [
            new("\uE8C7", "Metered connection", "Windows and apps use less data on this Wi-Fi network", Control: new Toggle(Wireless.Metered, Wireless.SetMetered)),
            .. (Win.Try(Wireless.Usage) ?? []).Select(p => Fact("\uE774", p.Name, "This connection", Size(p.Bytes))).ToList().Or("\uE9D2", "Windows has no usage to show for this connection"),
            .. (Win.Try(Wireless.AppUsage) ?? []).Select(a => Fact("\uE71D", a.Name, "", Size(a.Bytes))),
        ], fresh: true),

        // ---- Personalization
        Sub("personalization", "noir", "NOIR", "\uE7F8", "The bar, the dock, the app drawer, and starting with Windows.", () =>
        [
            new("\uE771", "Theme", "Quick themes, under Personalization, change the wallpaper and Windows' accent color too", Control: new Choice(
                () => ([.. Theme.All.Select(t => t.Name)], Win.Number(Noir, "Theme", 0) ?? 0), SetTheme)),
            new("\uE91B", "Wallpaper", "Drawn in the colors of the theme", Control: new Choice(() => ([.. Wallpapers.Styles], Array.IndexOf(Wallpapers.Styles, Wallpapers.StyleOf(Win.Wallpaper()))), i => Wallpapers.Use(Theme.Now with { Style = Wallpapers.Styles[i] }))),
            new("\uE8D2", "Font", "", Control: new Choice(
                () => ([.. NoirFonts.Value], Array.IndexOf(NoirFonts.Value, Win.Text(Noir, "Font", NoirFonts.Value[0]))), i => { Win.SetText(Noir, "Font", NoirFonts.Value[i]); NoirChanged(); })),
            new("\uE7B3", "Glass blur", "See-through panels", Control: Flag(Noir, "Blur", 1, 0, true, NoirChanged)),
            new("\uE739", "Thin borders", "A fine line around panels", Control: Flag(Noir, "Borders", 1, 0, true, NoirChanged)),
            new("\uE790", "Dark app windows", "Dark title bars in other programs, for as long as NOIR runs", Control: Flag(Noir, "Theming", 1, 0, true, NoirChanged)),
            new("\uE76F", "Top bar", "Clock, tray icons, and status", Control: Flag(Noir, "Bar", 1, 0, true, NoirChanged)),
            new("\uE916", "Seconds in the clock", "", Control: Flag(Noir, "Seconds", 1, 0, false, NoirChanged)),
            new("\uE950", "CPU and RAM in the bar", "", Control: Flag(Noir, "Load", 1, 0, true, NoirChanged)),
            new("\uE768", "Now playing in the bar", "Pause and the name of what plays, if there is room", Control: Flag(Noir, "Playing", 1, 0, true, NoirChanged)),
            new("\uE90E", "Dock", "Your apps at the bottom", Control: Flag(Noir, "Dock", 1, 0, true, NoirChanged)),
            new("\uEA8F", "Notifications in NOIR style", "Below the top bar, in place of Windows' own", Control: Flag(Noir, "Notes", 1, 0, true, NoirChanged)),
            new("\uE7E8", "Start with Windows", "NOIR starts when you sign in", Control: new Toggle(() => Win.Text(NoirRun, "NOIR") == NoirStart, on =>
            {
                using var run = Registry.CurrentUser.CreateSubKey(NoirRun[18..]);
                if (on) run.SetValue("NOIR", NoirStart);
                else run.DeleteValue("NOIR", false);
            })),
            new("\uE71D", "App drawer", "Sections, hidden apps, scripts, and the shortcut are in one text file", Acts: Do("\uE70F", "Edit", () => System.Diagnostics.Process.Start("notepad.exe", [NoirLaunch.MainWindow.ConfigPath]).Dispose())),
            new("\uE7A7", "Exit NOIR", "Closes the desktop, the drawer, and this window, and brings the Windows taskbar back", Acts: new Act("\uE7A7", "Exit", () => System.Windows.Application.Current.Shutdown())),
        ]),
        Sub("personalization", "background", "Background", "\uE91B", "A picture, a slideshow, or a color.", () =>
        [
            new("\uE91B", "Picture", "", Acts: File("\uE8E5", "Choose picture", "Choose a background", Pictures, Win.SetWallpaper)),
            new("\uE740", "Fit", "How a picture fills the screen", Control: new Choice(Win.Fit, Win.SetFit)),
            new("\uE790", "Solid color", "", Acts: Form("\uE790", "Choose color", "Background color", "Six digits, for example #101014", f => { var (r, g, b) = Hex(f[0]); Win.SetSolid(r, g, b); }, new Field("Color", "#101014"))),
            new("\uE8B9", "Slideshow", "Pictures from a folder, one after the other", Acts: new Act("\uE8B7", "Choose folder", () =>
            {
                if (PickFolder("Choose a folder with pictures") is { Length: > 0 } folder && Ask.Form("Slideshow", folder, "Start", new("Change picture every", Options: ["1 minute", "10 minutes", "30 minutes", "1 hour", "6 hours", "1 day"]), new("Shuffle", Options: ["Yes", "No"])) is { } f)
                    Live.Work(() => Win.SetSlideshow(folder, f[0] switch { "1 minute" => 1, "10 minutes" => 10, "30 minutes" => 30, "1 hour" => 60, "6 hours" => 360, _ => 1440 }, f[1] == "Yes"));
            })),
        ]),
        Sub("personalization", "colors", "Colors", "\uE790", "Dark mode, the accent color, and where it shows.", () =>
        [
            new("\uE790", "Accent color", "Any color you like; ready-made ones are under Personalization", Acts: Form("\uE790", "Choose color", "Accent color", "Six digits, for example #8E8CE0", f => { var (r, g, b) = Hex(f[0]); Win.SetAccent(r, g, b); }, new Field("Color", "#8E8CE0"))),
            new("\uE91B", "Take it from the background", "Changes with your picture", Control: Flag(Win.Desktop, "AutoColorization", 1, 0, false, Win.Announce)),
            new("\uE708", "Dark apps", "Dark mode in apps", Control: Look("AppsUseLightTheme", inverted: true)),
            new("\uE7F4", "Dark Windows", "Dark taskbar, Start, and notifications", Control: Look("SystemUsesLightTheme", inverted: true)),
            new("\uE81E", "Transparency", "See-through taskbar and panels", Control: Look("EnableTransparency", inverted: false)),
            new("\uE90E", "Accent on Start and taskbar", "Needs dark Windows", Control: Flag(Win.Personalize, "ColorPrevalence", 1, 0, false, Win.Announce)),
            new("\uE7C4", "Accent on title bars", "And window borders", Control: Flag(Dwm, "ColorPrevalence", 1, 0, false, Win.Announce)),
        ]),
        Sub("personalization", "themes", "Themes", "\uE771", "Background, colors, sounds, and pointers together, and the desktop's own icons.", () =>
        [
            .. Win.Themes().Select(t => new Item("\uE771", t.Name, "", Acts: Do("\uE73E", "Use", () => { Win.SetTheme(t.Path); Thread.Sleep(1500); })) { Value = string.Equals(t.Path, Win.Theme, StringComparison.OrdinalIgnoreCase) ? "In use" : null }),
            Icon("\uE977", "This PC", "{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), Icon("\uE77B", "Your files", "{59031a47-3f72-44a7-89c5-5595fe6b30ee}"), Icon("\uE774", "Network", "{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}"),
            Icon("\uE74D", "Recycle Bin", "{645FF040-5081-101B-9F08-00AA002F954E}", missing: true), Icon("\uE713", "Control Panel", "{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}"),
        ], fresh: true),
        Sub("personalization", "lock", "Lock screen", "\uE72E", "What you see before you sign in, and the screen saver.", () =>
        [
            new("\uE91B", "Picture", "Turns Windows spotlight off", Acts: File("\uE8E5", "Choose picture", "Choose a lock screen picture", Pictures, f => { Win.SetLockPicture(f); Win.Number(Win.Content, "RotatingLockScreenEnabled", 0, true); })),
            new("\uE774", "Windows spotlight", "A new picture from Microsoft every day", Control: Flag(Win.Content, "RotatingLockScreenEnabled", 1, 0, false)),
            new("\uE946", "Fun facts and tips", "On the lock screen", Control: Flag(Win.Content, "RotatingLockScreenOverlayEnabled", 1, 0, true, () => Win.Number(Win.Content, "SubscribedContent-338387Enabled", Win.Number(Win.Content, "RotatingLockScreenOverlayEnabled", 1)!.Value, true))),
            new("\uE91B", "Picture behind the sign-in", "Keep showing it while you type", Control: Shared(Win.Policies + @"Windows\System", "DisableLogonBackgroundImage", 0, 1, true)),
            new("\uE7F4", "Screen saver", "", Control: new Choice(() => ([.. Savers().Select(s => s.Name)], Savers().FindIndex(s => string.Equals(s.Path, Win.Text(Win.Desktop, "SCRNSAVE.EXE"), StringComparison.OrdinalIgnoreCase))), i =>
            {
                Win.SetText(Win.Desktop, "SCRNSAVE.EXE", Savers()[i].Path);
                Win.SetParameter(0x11, i > 0 ? 1 : 0, first: true);
            })),
            new("\uE823", "Screen saver after", "Minutes without a touch", Control: new Range(1, 60, () => Win.Parameter(0x0E) / 60, v => Win.SetParameter(0x0F, v * 60, first: true), v => v + " min")),
            new("\uE72E", "Ask for sign-in after the screen saver", "", Control: new Toggle(() => Win.Parameter(0x76) is { } v ? v != 0 : null, on => Win.SetParameter(0x77, on ? 1 : 0, first: true))),
        ]),
        Sub("personalization", "start", "Start", "\uE71D", "What the Start menu shows.", () =>
        [
            new("\uE8FD", "Most used apps", "Needs \"Track app launches\"", Control: Switch(Win.Explorer, "Start_TrackProgs")),
            new("\uE81C", "Recently opened items", "In Start, Jump Lists, and File Explorer", Control: Switch(Win.Explorer, "Start_TrackDocs")),
            new("\uE946", "Suggestions", "Apps Microsoft recommends", Control: Flag(Win.Content, "SubscribedContent-338388Enabled", 1, 0, true)),
            new("\uE710", "Recently added apps", "At the top of the list, for everybody on this PC", Control: Shared(Win.Policies + @"Windows\Explorer", "HideRecentlyAddedApps", 0, 1, true)),
            new("\uE740", "Size", "For everybody on this PC. " + Signed, Control: Pick(Win.Policies + @"Windows\Explorer", "ForceStartSize", 0, [("Your choice", 0), ("Menu", 1), ("Full screen", 2)], machine: true)),
        ]),
        Sub("personalization", "taskbar", "Taskbar", "\uE90E", "Place, size, and buttons.", () =>
        [
            new("\uE72E", "Lock the taskbar", "", Control: Bar("TaskbarSizeMove", 0, 1, true)),
            new("\uE890", "Hide by itself", "The bar comes back when you move to its edge", Control: new Toggle(Win.AutoHide, Win.SetAutoHide)),
            new("\uE90E", "Place on screen", "Restarts the desktop; open folders close", Control: new Choice(Win.BarSide, Win.SetBarSide)),
            new("\uE73F", "Small buttons", "", Control: Bar("TaskbarSmallIcons", 1, 0, false)),
            new("\uE8FD", "Combine buttons", "", Control: Pick(Win.Bar, "TaskbarGlomLevel", 0, [("Always, no labels", 0), ("When full", 1), ("Never", 2)], () => Win.Tell("TraySettings"))),
            new("\uEA8F", "Badges", "Small numbers on buttons", Control: Bar("TaskbarBadges", 1, 0, true)),
            new("\uE721", "Search", "", Control: Pick(Win.Current + "Search", "SearchboxTaskbarMode", 2, [("Hidden", 0), ("Icon", 1), ("Search box", 2)], () => Win.Tell("TraySettings"))),
            new("\uE7C4", "Task View button", "", Control: Bar("ShowTaskViewButton", 1, 0, true)),
            new("\uE7F4", "Peek at the desktop", "Point at the end of the bar", Control: Bar("DisablePreviewDesktop", 0, 1, false)),
            new("\uE70D", "Hide extra icons beside the clock", "", Control: Flag(Win.Current + "Explorer", "EnableAutoTray", 1, 0, true, () => Win.Tell("TraySettings"))),
            new("\uE7F4", "Taskbar on every screen", "", Control: Bar("MMTaskbarEnabled", 1, 0, true)),
            new("\uE7F4", "Buttons with several screens", "", Control: Pick(Win.Bar, "MMTaskbarMode", 0, [("On every taskbar", 0), ("Main and where the window is", 1), ("Where the window is", 2)], () => Win.Tell("TraySettings"))),
        ]) with { Columns = 2 },
        Sub("personalization", "fonts", "Fonts", "\uE8D2", "Fonts on this PC, each in its own look.", () =>
        [
            new("\uE710", "Add a font", "For your account", Acts: File("\uE710", "Choose file", "Choose a font", "Fonts|*.ttf;*.otf;*.ttc", InstallFont)),
            .. MyFonts().Select(f => new Item("\uE8D2", f.Name, "Added by you", Acts: Sure("\uE74D", "Remove", $"Remove {f.Name}?", "Programs that are open may keep using it.", () => RemoveFont(f.Name, f.Path)))),
            .. System.Windows.Media.Fonts.SystemFontFamilies.OrderBy(f => f.Source).Select(f => new Item("\uE8D2", f.Source, "The quick brown fox jumps over the lazy dog. 0123456789") { Font = f }),
        ], fresh: true),

        // ---- Apps
        Sub("apps", "defaults", "Default apps", "\uE7AC", "Which app opens what. Windows shows its own small list to choose from, so that no program can change this for you.", () => Kinds.Select(k =>
            new Item(k.Glyph, k.Name, k.Kind, Acts: new Act("\uE70F", "Change", () => { try { Win.ChooseDefault(Live.Window, k.Kind); } catch (Exception e) { Live.Say(e.Message); return; } Live.Reload(); })) { Value = Win.DefaultApp(k.Kind) }).ToList(), fresh: true),
        Sub("apps", "features", "Optional features", "\uE74C", "Parts of Windows you can turn on. Some need a restart.", () =>
        [
            new("\uE710", "More features", "Languages, tools, and older programs. Windows asks for permission to read the list", "noir:capabilities"),
            .. Admin.List("Get-CimInstance Win32_OptionalFeature | Where-Object InstallState -in 1,2 | Sort-Object Caption | Select-Object Name, Caption, InstallState").Select(f =>
            {
                var name = f.S("Name");
                return new Item("\uE74C", f.S("Caption") is { Length: > 0 } c ? c : name, name, Control: Held(f.S("InstallState") == "1", on =>
                    Slowly($"Native dism.exe /Online {(on ? "/Enable-Feature /All" : "/Disable-Feature")} {Quote("/FeatureName:" + name)} /NoRestart /Quiet")));
            }),
        ], fresh: true),
        Sub("features", "capabilities", "More features", "\uE710", "Windows downloads what you turn on.", () => JsonDocument.Parse(Admin.Run("ConvertTo-Json -Compress @(Get-WindowsCapability -Online | Sort-Object Name | Select-Object Name, @{n='State';e={[string]$_.State}})")).RootElement.EnumerateArray().Select(c =>
        {
            var name = c.S("Name");
            return new Item("\uE74C", name.Split('~')[0].Replace('.', ' ') + (name.Split('~') is { Length: > 3 } p && p[3] != "" ? $" ({p[3]})" : ""), "", Control: Held(c.S("State") == "Installed", on =>
                Slowly($"{(on ? "Add" : "Remove")}-WindowsCapability -Online -Name {Quote(name)} | Out-Null")));
        }).ToList(), fresh: true),
        Sub("apps", "maps", "Offline maps", "\uE707", "Maps that apps use without internet. Microsoft retired its Maps app, which downloaded them.", () =>
        [
            new("\uE895", "Update maps by themselves", "", Control: Shared(@"SYSTEM\Maps", "AutoUpdateEnabled", 1, 0, true)),
            new("\uE8C7", "Only on unmetered connections", "", Control: Shared(@"SYSTEM\Maps", "UpdateOnlyOnWifi", 1, 0, true)),
        ]),
        Sub("apps", "websites", "Apps for websites", "\uE71B", "Some websites can open in their app instead of the browser.", () =>
        [
            new("\uE71B", "Let apps open websites", "For everybody on this PC", Control: Shared(Win.Policies + @"Windows\System", "EnableAppUriHandlers", 1, 0, true)),
        ]),
        Sub("apps", "video", "Video playback", "\uE714", "For Windows' own video apps.", () =>
        [
            new("\uE706", "Stream HDR video", "On a screen that can show it", Control: Flag(Win.Current + "VideoSettings", "EnableHDRForPlayback", 1, 0, false)),
            new("\uE790", "Enhance video", "Uses more power", Control: Flag(Win.Current + "VideoSettings", "EnableAutoEnhanceDuringPlayback", 1, 0, false)),
            new("\uE896", "Save data", "Play video at a lower resolution", Control: Flag(Win.Current + "VideoSettings", "AllowLowResolution", 1, 0, false)),
            new("\uE83F", "On battery", "", Control: Pick(Win.Current + "VideoSettings", "VideoQualityOnBattery", 0, [("Save battery", 0), ("Best quality", 1)])),
        ]),

        // ---- Accounts
        Sub("accounts", "info", "Your info", "\uE77B", "How you appear on this PC.", () =>
        [
            Fact("\uE77B", Win.Try(Win.FullName) ?? Environment.UserName, Win.Email() ?? "Local account", Win.Administrator() ? "Administrator" : "Standard user"),
            new("\uE70F", "Your name", Win.Email() == null ? "Shown when you sign in" : "Comes from your Microsoft account", Acts: Win.Email() == null
                ? Form("\uE70F", "Change", "Your name", Signed + ".", f => Admin.Run($"Set-LocalUser -SID {Win.Sid} -FullName {Quote(Need(f[0], "The name"))}"), new Field("Name", Win.Try(Win.FullName) ?? "")) : Web("Change online", "https://account.microsoft.com/profile/")),
            new("\uE91B", "Your picture", "For this PC", Acts: new Act("\uE8E5", "Choose picture", () => { if (PickFile("Choose your picture", Pictures) is { Length: > 0 } f) Live.Work(() => SetPicture(f)); })),
        ], fresh: true),
        Sub("accounts", "emails", "Email & accounts", "\uE715", "Microsoft accounts on this PC. Mail apps add email accounts in the app itself.", () =>
            [.. Emails().Select(m => new Item("\uE715", m, "Microsoft account", Acts: Web("Manage online", "https://account.microsoft.com/"))).ToList().Or("\uE946", "This PC uses no Microsoft account"),
                new("\uE8A7", "Sign in with a Microsoft account", "Microsoft's sign-in has to run in Windows' own window, so no other program sees your password", Acts: Windows("Continue in Windows", "ms-settings:emailandaccounts"))], fresh: true),
        Sub("accounts", "signin", "Sign-in options", "\uE8D7", "Password, PIN, and when Windows asks for them.", () =>
        [
            new("\uE8D7", "Password", Win.Email() == null ? "Of this local account" : "Of your Microsoft account", Acts: Win.Email() == null
                ? Form("\uE70F", "Change", "Change your password", "", f =>
                {
                    if (f[1] != f[2]) throw new InvalidOperationException("The new passwords are not the same.");
                    Win.SetPassword(f[0], f[1]);
                }, new Field("Current password", Secret: true), new Field("New password", Secret: true), new Field("New password again", Secret: true)) : Web("Change online", "https://account.live.com/password/change")),
            new("\uE928", "PIN, face, and fingerprint", "Windows keeps these in a protected chip and lets no other program set them", Acts: Windows("Continue in Windows", "ms-settings:signinoptions")),
            new("\uE708", "Ask for sign-in after sleep", "", Control: new Toggle(WakeLock, on => Admin.Run($"Native powercfg.exe /setacvalueindex scheme_current sub_none consolelock {(on ? 1 : 0)}; Native powercfg.exe /setdcvalueindex scheme_current sub_none consolelock {(on ? 1 : 0)}; Native powercfg.exe /setactive scheme_current"))),
            new("\uE702", "Dynamic lock", "Locks this PC when your paired phone goes away", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Windows NT\CurrentVersion\Winlogon", "EnableGoodbye", 1, 0, false)),
            new("\uE72C", "Reopen apps after signing in", "The ones that were open and can restart", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Windows NT\CurrentVersion\Winlogon", "RestartApps", 1, 0, false)),
            new("\uE777", "Finish setup after an update", "Windows signs in by itself once, then locks", Control: Shared(@"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "DisableAutomaticRestartSignOn", 0, 1, true)),
        ], fresh: true),
        Sub("accounts", "work", "Access work or school", "\uE821", "What an organization manages on this PC.", () =>
        [
            .. Admin.List("Get-CimInstance Win32_ComputerSystem | Select-Object Domain, PartOfDomain").Select(c => Fact("\uE821", c.S("PartOfDomain") == "True" ? "Domain" : "Workgroup", "", c.S("Domain"))),
            new("\uE821", "Join a domain", "Restart afterwards", Acts: Form("\uE710", "Join", "Join a domain", "With an account that may add PCs to it.", f =>
                Admin.Run($"Add-Computer -DomainName {Quote(Need(f[0], "The domain"))} -Credential (New-Object pscredential {Quote(Need(f[1], "The user name"))}, (ConvertTo-SecureString $env:NOIR_SECRET -AsPlainText -Force)) -Force", Need(f[2], "The password")), new Field("Domain"), new Field("User name"), new Field("Password", Secret: true))),
            new("\uE8A7", "Connect a work or school account", "The organization's sign-in has to run in Windows' own window", Acts: Windows("Continue in Windows", "ms-device-enrollment:?mode=mdm")),
        ], fresh: true),
        Sub("accounts", "users", "Family & other users", "\uE716", "Everybody with an account on this PC. Family rules are on Microsoft's website.", () =>
        [
            new("\uE710", "Add someone", "A local account", Acts: [Form("\uE710", "Add account", "Add a local account", "Leave the password empty for an account without one.", f =>
                {
                    if (f[1] != f[2]) throw new InvalidOperationException("The passwords are not the same.");
                    var password = f[1] == "" ? "-NoPassword" : "-Password (ConvertTo-SecureString $env:NOIR_SECRET -AsPlainText -Force) -PasswordNeverExpires";
                    Admin.Run($"New-LocalUser -Name {Quote(Need(f[0], "The name"))} {password} | Out-Null; Add-LocalGroupMember -SID S-1-5-32-545 -Member {Quote(f[0])}", f[1]);
                }, new Field("Name"), new Field("Password", Secret: true), new Field("Password again", Secret: true)), Web("Family", "https://family.microsoft.com/")]),
            .. Admin.List("$a = @(Get-LocalGroupMember -SID S-1-5-32-544 -ErrorAction Ignore | ForEach-Object { $_.SID.Value }); Get-LocalUser | Where-Object Enabled | Select-Object Name, FullName, @{n='Sid';e={$_.SID.Value}}, @{n='Admin';e={$a -contains $_.SID.Value}}").Select(u =>
            {
                string name = u.S("Name"), sid = u.S("Sid");
                bool me = sid == Win.Sid;
                return new Item("\uE77B", u.S("FullName") is { Length: > 0 } full ? full : name, me ? "You" : "Administrator", Control: me ? null : Held(u.S("Admin") == "True", on => Admin.Run($"{(on ? "Add" : "Remove")}-LocalGroupMember -SID S-1-5-32-544 -Member {sid}")), Acts: me ? [] :
                [
                    Form("\uE8D7", "Set password", $"New password for {name}", "They lose access to files they encrypted themselves.", f => Admin.Run($"Set-LocalUser -SID {sid} -Password (ConvertTo-SecureString $env:NOIR_SECRET -AsPlainText -Force)", Need(f[0], "The password")), new Field("New password", Secret: true)),
                    Sure("\uE74D", "Remove", $"Remove {name}?", "They can no longer sign in. Their files stay in the Users folder of this PC.", () => Admin.Run($"Remove-LocalUser -SID {sid}")),
                ]);
            }),
        ], fresh: true),
        Sub("accounts", "sync", "Sync your settings", "\uE895", "To other PCs with the same Microsoft account.", () =>
        [
            new("\uE895", "Sync settings", "", Control: Flag(Sync, "SyncPolicy", 5, 1, true)),
            .. new (string Id, string Name, string Glyph)[] { ("Personalization", "Theme", "\uE771"), ("Credentials", "Passwords", "\uE8D7"), ("Language", "Language preferences", "\uE8C1"), ("Accessibility", "Accessibility", "\uE776"), ("Windows", "Other Windows settings", "\uE770") }
                .Select(g => new Item(g.Glyph, g.Name, "", Control: Flag(Sync + @"\Groups\" + g.Id, "Enabled", 1, 0, true))),
        ]),

        // ---- Time & language
        Sub("time", "datetime", "Date & time", "\uE787", "The clock of this PC.", () =>
        [
            new("\uE895", "Set the time by itself", "From the internet", Control: new Toggle(() => Win.Text(Win.Machine + @"SYSTEM\CurrentControlSet\Services\W32Time\Parameters", "Type") != "NoSync", on =>
                Admin.Run($"Set-ItemProperty HKLM:\\SYSTEM\\CurrentControlSet\\Services\\W32Time\\Parameters Type {(on ? "NTP" : "NoSync")}; Restart-Service w32time")), Acts: Do("\uE895", "Sync now", () => Admin.Run("Start-Service w32time; Native w32tm.exe /resync /force"))),
            new("\uE81D", "Set the time zone by itself", "Uses your location", Control: new Toggle(() => Win.Number(Win.Machine + @"SYSTEM\CurrentControlSet\Services\tzautoupdate", "Start", 4) == 3, on =>
                Admin.Run($"Native sc.exe config tzautoupdate start= {(on ? "demand" : "disabled")}"))),
            new("\uE909", "Time zone", "", Control: Zone()),
            new("\uE706", "Daylight saving time", "Change the clock by itself", Control: new Toggle(() => TimeZoneInfo.FindSystemTimeZoneById(TimeZoneInfo.Local.Id).SupportsDaylightSavingTime ? Win.Number(Win.Machine + @"SYSTEM\CurrentControlSet\Control\TimeZoneInformation", "DynamicDaylightTimeDisabled", 0) == 0 : null, on =>
                Win.SetTimeZone(TimeZoneInfo.Local.Id + (on ? "" : "_dstoff")))),
            new("\uE70F", "Set it yourself", "Turn off the first switch, or Windows sets it back", Acts: Form("\uE70F", "Change", "Date and time", "", f =>
            {
                if (!DateTime.TryParse(f[0] + " " + f[1], CultureInfo.CurrentCulture, out var t)) throw new InvalidOperationException("That is not a date and time.");
                Admin.Run($"Set-Date '{t:yyyy-MM-ddTHH:mm:ss}' | Out-Null");
            }, new Field("Date", DateTime.Now.ToShortDateString()), new Field("Time", DateTime.Now.ToShortTimeString()))),
            new("\uE774", "Formats", "How dates and times look", "noir:region"),
        ], fresh: true),
        Sub("time", "region", "Region", "\uE774", "Country, and how dates, times, and numbers look.", () =>
        [
            new("\uE774", "Country or region", "Windows and apps use it for local content", Control: new Choice(() => (Countries.Select(c => c.EnglishName).ToList(), Array.FindIndex(Countries, c => c.GeoId.ToString() == Win.Text(Format + @"\Geo", "Nation"))),
                i => Admin.User($"Set-WinHomeLocation -GeoId {Countries[i].GeoId}"))),
            new("\uE8C1", "Regional format", "Open programs change after a restart", Control: new Choice(() => (Cultures.Select(c => c.EnglishName).ToList(), Array.FindIndex(Cultures, c => c.Name == Win.Text(Format, "LocaleName"))),
                i => Admin.User($"Set-Culture {Quote(Cultures[i].Name)}"))),
            new("\uE787", "First day of the week", "", Control: Words(Format, "iFirstDayOfWeek", "6", ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"], ["0", "1", "2", "3", "4", "5", "6"], FormatChanged)),
            new("\uE787", "Short date", "", Control: Formats("sShortDate", ["M/d/yyyy", "MM/dd/yyyy", "dd/MM/yyyy", "d/M/yyyy", "dd.MM.yyyy", "dd-MM-yyyy", "yyyy-MM-dd", "dd-MMM-yy"])),
            new("\uE787", "Long date", "", Control: Formats("sLongDate", ["dddd, MMMM d, yyyy", "MMMM d, yyyy", "dddd, d MMMM yyyy", "d MMMM yyyy"])),
            new("\uE823", "Short time", "", Control: Formats("sShortTime", ["h:mm tt", "hh:mm tt", "H:mm", "HH:mm"])),
            new("\uE823", "Long time", "", Control: Formats("sTimeFormat", ["h:mm:ss tt", "hh:mm:ss tt", "H:mm:ss", "HH:mm:ss"])),
        ]),
        Sub("time", "language", "Language", "\uE8C1", "The language of Windows, and what your keyboard types. The first one is preferred.", () => Languages(), fresh: true),
        Sub("time", "speech", "Speech", "\uE720", "Voices that read, and speech that is understood.", () =>
        [
            new("\uE720", "Voice", "Used by programs that read text aloud", Control: new Choice(Win.Voices, Win.SetVoice), Acts: Do("\uE768", "Test", () => Win.Speak("This is the voice you have chosen."))),
            new("\uE823", "Speed", "", Control: new Range(-10, 10, () => Win.Number(@"HKEY_CURRENT_USER\Software\Microsoft\Speech\Voices", "DefaultTTSRate", 0), v => Win.Number(@"HKEY_CURRENT_USER\Software\Microsoft\Speech\Voices", "DefaultTTSRate", v, true))),
            new("\uE774", "Online speech recognition", "Dictation sends your voice to Microsoft", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy", "HasAccepted", 1, 0, false)),
            new("\uE710", "More voices", "They come with a language", "noir:language"),
        ]),

        // ---- Gaming
        Sub("gaming", "captures", "Captures", "\uE714", "Clips and screenshots with Game Bar.", () =>
        [
            new("\uE714", "Record clips and screenshots", "", Control: Switch(Win.Captures, "AppCaptureEnabled")),
            new("\uE81C", "Record in the background", "Keeps the last moments of a game; can slow it down", Control: Switch(Win.Captures, "HistoricalCaptureEnabled", missing: false)),
            new("\uE720", "Microphone", "Record it too", Control: Switch(Win.Captures, "MicrophoneCaptureEnabled", missing: false)),
            new("\uE767", "Game sound", "", Control: Switch(Win.Captures, "AudioCaptureEnabled")),
            new("\uE7C9", "Mouse pointer", "In recordings", Control: Switch(Win.Captures, "CursorCaptureEnabled")),
            new("\uE714", "Frame rate", "", Control: Pick(Win.Captures, "VideoEncodingFrameRateMode", 0, [("30 fps", 0), ("60 fps", 1)])),
            new("\uE714", "Quality", "", Control: Pick(Win.Captures, "VideoEncodingBitrateMode", 1, [("High", 0), ("Standard", 1)])),
        ]),
        Sub("gaming", "graphics", "Graphics performance", "\uE9D9", "Which graphics processor a program uses.", () =>
        [
            new("\uE9D9", "Hardware-accelerated scheduling", "Takes effect after a restart", Control: new Toggle(() => Registry.GetValue(Win.Machine + @"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", null) is int v ? v == 2 : null, on => Admin.Number(@"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", on ? 2 : 1))),
            new("\uE710", "Add a program", "", Acts: File("\uE710", "Choose program", "Choose a program", "Programs|*.exe", f => Win.SetText(@"HKEY_CURRENT_USER\" + Gpu, f, "GpuPreference=0;"))),
            .. GpuPrograms().Select(f => new Item("\uE74C", Path.GetFileNameWithoutExtension(f), f, Control: Words(@"HKEY_CURRENT_USER\" + Gpu, f, "GpuPreference=0;", ["Let Windows decide", "Power saving", "High performance"], ["GpuPreference=0;", "GpuPreference=1;", "GpuPreference=2;"], () => { }),
                Acts: Do("\uE711", "Remove", () => Registry.CurrentUser.OpenSubKey(Gpu, true)?.DeleteValue(f, false)))),
        ], fresh: true),
        Sub("gaming", "xbox", "Xbox networking", "\uE774", "Whether multiplayer games can reach others.", () =>
        [
            Fact("\uE774", "Internet", "", Win.Network()?.Online == true ? "Connected" : "Not connected"),
            Fact("\uE774", "Xbox Live", "", Reach("xboxlive.com")),
            Fact("\uE968", "Teredo", "Connects players behind home routers", Win.Try(() => Admin.User("[string](Get-NetTeredoState).State")) is { Length: > 0 } teredo ? teredo : "Unknown"),
            new("\uE90F", "Fix it", "Puts Teredo back to how Windows sets it up", Acts: Do("\uE90F", "Fix", () => Admin.Run("Native netsh.exe interface teredo set state type=default servername=default"))),
        ], fresh: true),

        // ---- Accessibility
        Sub("accessibility", "seeing", "Display", "\uE7F4", "Make things bigger and calmer.", () =>
        [
            new("\uE8E9", "Text size", Signed, Control: new Range(100, 225, () => Win.Number(Ease, "TextScaleFactor", 100), v => Win.Number(Ease, "TextScaleFactor", v, true), v => v + "%")),
            new("\uE8A3", "Make everything bigger", "Scale and resolution", "noir:display"),
            new("\uE768", "Animations", "Movement when windows open and close", Control: Parameter(0x1042)),
            new("\uE81E", "Transparency", "See-through taskbar and panels", Control: Look("EnableTransparency", inverted: false)),
            new("\uE8CB", "Hide scroll bars by themselves", "In apps from the Store", Control: Flag(@"HKEY_CURRENT_USER\Control Panel\Accessibility", "DynamicScrollbars", 1, 0, true)),
            new("\uEA8F", "Show notifications for", "", Control: new Choice(() => Win.Parameter(0x2016) is { } v ? (["5 seconds", "7 seconds", "15 seconds", "30 seconds", "1 minute", "5 minutes"], Array.IndexOf(Seconds, v)) : null, i => Win.SetParameter(0x2017, Seconds[i]))),
        ]),
        Sub("accessibility", "pointer", "Mouse pointer", "\uE7C9", "Easier to see.", () =>
        [
            new("\uE7C9", "Size", "", Control: new Range(1, 15, () => Win.Number(Ease, "CursorSize", 1), Win.SetPointerSize)),
            new("\uE771", "Scheme", "Black, white, inverted, and large pointers", Control: new Choice(Win.PointerScheme, Win.SetPointerScheme)),
            new("\uE962", "More mouse options", "Trails, speed, and buttons", "noir:mouse"),
        ]),
        Sub("accessibility", "cursor", "Text cursor", "\uE8E9", "The line where you type.", () =>
        [
            new("\uE8E9", "Thickness", "", Control: new Range(1, 20, () => Win.Parameter(0x2006), v => Win.SetParameter(0x2007, v))),
            new("\uE823", "Blinking", Signed, Control: Words(Win.Desktop, "CursorBlinkRate", "530", ["Off", "Slow", "Normal", "Fast"], ["-1", "1000", "530", "250"], () => { })),
        ]),
        Sub("accessibility", "magnifier", "Magnifier", "\uE8A3", "Zoom in on part of the screen.", () =>
        [
            new("\uE8A3", "Magnifier", "Windows key + Plus starts it, Windows key + Esc ends it", Control: Tool("Magnify")),
            new("\uE8A3", "Zoom", "When it starts", Control: new Range(100, 1600, () => Win.Number(Magnify, "Magnification", 200), v => Win.Number(Magnify, "Magnification", v, true), v => v + "%")),
            new("\uE710", "Zoom step", "", Control: Pick(Magnify, "ZoomIncrement", 100, [("5%", 5), ("10%", 10), ("25%", 25), ("50%", 50), ("100%", 100), ("150%", 150), ("200%", 200), ("400%", 400)])),
            new("\uE7F4", "View", "", Control: Pick(Magnify, "MagnificationMode", 2, [("Docked", 1), ("Full screen", 2), ("Lens", 3)])),
            new("\uE7C9", "Follow the mouse pointer", "", Control: Switch(Magnify, "FollowMouse")),
            new("\uE765", "Follow the keyboard focus", "", Control: Switch(Magnify, "FollowFocus")),
            new("\uE8E9", "Follow the text cursor", "", Control: Switch(Magnify, "FollowCaret")),
            new("\uE793", "Invert colors", "", Control: Switch(Magnify, "Invert", missing: false)),
            new("\uE8A3", "Smooth edges", "Of images and text", Control: Switch(Magnify, "UseBitmapSmoothing")),
        ]),
        Sub("accessibility", "filters", "Color filters", "\uE790", "Make colors easier to tell apart.", () =>
        [
            new("\uE790", "Color filters", "", Control: new Toggle(Win.ColorFilter, Win.SetColorFilter)),
            new("\uE793", "Filter", "", Control: Pick(Filters, "FilterType", 0, [("Grayscale", 0), ("Inverted", 1), ("Grayscale inverted", 2), ("Red-green (deuteranopia)", 3), ("Red-green (protanopia)", 4), ("Blue-yellow (tritanopia)", 5)])),
            new("\uE765", "Shortcut", "Windows key + Ctrl + C", Control: Flag(Filters, "HotkeyEnabled", 1, 0, false)),
        ]),
        Sub("accessibility", "contrast", "High contrast", "\uE793", "Stronger colors for text and windows. It changes the whole desktop.", () =>
        [
            new("\uE793", "High contrast", "Left Alt + left Shift + Print Screen does the same", Control: new Toggle(Win.Contrast, Win.SetContrast)),
            new("\uE771", "Contrast themes", "Choose one of the high contrast themes", "noir:themes"),
        ]),
        Sub("accessibility", "narrator", "Narrator", "\uE7F5", "Reads the screen aloud.", () =>
        [
            new("\uE7F5", "Narrator", "", Control: Tool("Narrator")),
            new("\uE765", "Shortcut", "Windows key + Ctrl + Enter", Control: Flag(Narrate + @"\NoRoam", "WinEnterLaunchEnabled", 1, 0, true)),
            new("\uE823", "Speed", "", Control: new Range(0, 20, () => Win.Number(Narrate, "SpeechSpeed", 10), v => Win.Number(Narrate, "SpeechSpeed", v, true))),
            new("\uE8D6", "Pitch", "", Control: new Range(0, 20, () => Win.Number(Narrate, "SpeechPitch", 10), v => Win.Number(Narrate, "SpeechPitch", v, true))),
            new("\uE767", "Quieter apps while speaking", "", Control: Flag(Narrate + @"\NoRoam", "DuckAudio", 1, 0, true)),
            new("\uE7C9", "Show the Narrator cursor", "A box around what is read", Control: Switch(Narrate, "NarratorCursorHighlight")),
            new("\uE8E9", "Follow the text cursor", "", Control: Switch(Narrate, "FollowInsertion")),
            new("\uE765", "Say letters as you type", "", Control: Switch(Narrate, "EchoChars")),
            new("\uE765", "Say words as you type", "", Control: Switch(Narrate, "EchoWords")),
        ]) with { Columns = 2 },
        Sub("accessibility", "audio", "Audio", "\uE767", "Easier to hear, or to see.", () =>
        [
            new("\uE767", "Mono audio", "Both ears hear everything. Restarts the sound service", Control: new Toggle(() => Win.Number(Audio, "AccessibilityMonoMixState", 0) != 0, on =>
            {
                Win.Number(Audio, "AccessibilityMonoMixState", on ? 1 : 0, true);
                Admin.Run("Restart-Service Audiosrv -Force");
            })),
            new("\uE706", "Flash for alerts", "The screen flashes when a sound plays", Control: Access(0x40, 56)),
        ]),
        Sub("accessibility", "captions", "Closed captions", "\uE7F0", "How captions look in videos that support this.", () =>
        [
            new("\uE8E9", "Color", "", Control: Pick(Caption, "CaptionColor", 0, CaptionColors)),
            new("\uE81E", "Transparency", "", Control: Pick(Caption, "CaptionOpacity", 0, Opacities)),
            new("\uE8E9", "Size", "", Control: Pick(Caption, "CaptionSize", 0, [("Default", 0), ("50%", 1), ("100%", 2), ("150%", 3), ("200%", 4)])),
            new("\uE8D2", "Style", "", Control: Pick(Caption, "CaptionFontStyle", 0, [("Default", 0), ("Mono serif", 1), ("Serif", 2), ("Mono sans serif", 3), ("Sans serif", 4), ("Casual", 5), ("Cursive", 6), ("Small capitals", 7)])),
            new("\uE8D2", "Edges", "", Control: Pick(Caption, "CaptionEdgeEffect", 0, [("Default", 0), ("None", 1), ("Raised", 2), ("Depressed", 3), ("Uniform", 4), ("Shadow", 5)])),
            new("\uE91B", "Background color", "", Control: Pick(Caption, "BackgroundColor", 0, CaptionColors)),
            new("\uE81E", "Background transparency", "", Control: Pick(Caption, "BackgroundOpacity", 0, Opacities)),
            new("\uE7F4", "Window color", "", Control: Pick(Caption, "RegionColor", 0, CaptionColors)),
            new("\uE81E", "Window transparency", "", Control: Pick(Caption, "RegionOpacity", 0, Opacities)),
        ]) with { Columns = 2 },
        Sub("accessibility", "keyboard", "Keyboard", "\uE765", "Make keys wait, repeat, or stick.", () =>
        [
            new("\uE765", "On-Screen Keyboard", "Type with the mouse", Control: Tool("osk")),
            new("\uE765", "Key repeat", "How fast a held key repeats", Control: new Range(0, 31, () => Win.Parameter(0x0A), v => Win.SetParameter(0x0B, v, first: true))),
            new("\uE823", "Repeat delay", "Before a held key repeats", Control: new Choice(() => Win.Parameter(0x16) is { } v ? (["Short", "Medium", "Long", "Longest"], v) : null, i => Win.SetParameter(0x17, i, first: true))),
            new("\uE752", "Sticky keys", "Press shortcuts one key at a time", Control: Access(0x3A, 8)),
            new("\uE752", "Shift five times", "Turns sticky keys on", Control: Access(0x3A, 8, 4)),
            new("\uE765", "Toggle keys", "A sound for Caps Lock, Num Lock, and Scroll Lock", Control: Access(0x34, 8)),
            new("\uE71C", "Filter keys", "Ignore short and repeated presses", Control: Access(0x32, 24)),
            new("\uE8D2", "Underline shortcut letters", "In menus", Control: Parameter(0x100A)),
            new("\uE722", "Print Screen starts a snip", "", Control: Flag(@"HKEY_CURRENT_USER\Control Panel\Keyboard", "PrintScreenKeyForSnippingEnabled", 1, 0, false)),
        ]) with { Columns = 2 },
        Sub("accessibility", "mousekeys", "Mouse", "\uE962", "Move the pointer with the number pad.", () =>
        [
            new("\uE962", "Mouse keys", "", Control: Access(0x36, 28)),
            new("\uE765", "Only with Num Lock on", "", Control: Access(0x36, 28, 0x80)),
            new("\uE765", "Ctrl speeds up, Shift slows down", "", Control: Access(0x36, 28, 0x40)),
            new("\uE962", "More mouse options", "Trails, speed, and buttons", "noir:mouse"),
        ]),
        Sub("accessibility", "eye", "Eye control", "\uE7B3", "Use this PC with your eyes.", () =>
        [
            Win.Try(() => global::Windows.Devices.Enumeration.DeviceInformation.FindAllAsync(global::Windows.Devices.HumanInterfaceDevice.HidDevice.GetDeviceSelector(0x12, 0x01)).AsTask().Result.Count) == 0
                ? new("\uE946", "No eye tracker found", "Connect one that Windows supports to use this")
                : new("\uE7B3", "Eye tracker connected", "Only Windows itself can start eye control", Acts: Windows("Continue in Windows", "ms-settings:easeofaccess-eyecontrol")),
        ], fresh: true),

        // ---- Search
        Sub("search", "indexing", "Searching Windows", "\uE8B7", "Folders that search looks into.", () => Win.Try(Win.Indexed) is not { } folders ?
        [
            new("\uE721", "Windows Search is turned off", "Searching for files is slow or finds nothing without it", Acts: Do("\uE7E8", "Turn on", () => Admin.Run("Set-Service WSearch -StartupType Automatic; Start-Service WSearch"))),
        ] :
        [
            new("\uE8B7", "Search the whole PC", "Not only your libraries and desktop; uses more power at first", Control: Shared(@"SOFTWARE\Microsoft\Windows Search\Gather\Windows\SystemIndex", "EnableFindMyFiles", 1, 0, false)),
            new("\uE710", "Add a folder", "", Acts: [Folder("\uE710", "Search in", "Search this folder", f => Win.SetIndexed("file:///" + f.TrimEnd('\\') + "\\", true)), Folder("\uE711", "Leave out", "Leave this folder out", f => Win.SetIndexed("file:///" + f.TrimEnd('\\') + "\\", false))]),
            new("\uE72C", "Read everything again", "When search misses things; takes a while in the background", Acts: Sure("\uE72C", "Rebuild", "Read every folder again?", "Search may miss things until it is done.", Win.Reindex)),
            .. folders.Select(r => new Item("\uE8B7", r.Url[8..], r.Included ? "Searched" : "Left out", Control: Held(r.Included, on => Win.SetIndexed(r.Url, on)))),
        ], fresh: true),

        // ---- Privacy
        .. PermissionPages(),
        Sub("privacy", "diagnostics", "Diagnostics & feedback", "\uE9D9", "What Windows sends to Microsoft.", () =>
        [
            new("\uE9D9", "Diagnostic data", "For everybody on this PC", Control: Pick(Win.Policies + @"Windows\DataCollection", "AllowTelemetry", 3, [("Required only", 1), ("Optional too", 3)], machine: true)),
            new("\uE7C1", "Tailored experiences", "Tips and ads based on diagnostic data", Control: Switch(Win.Tailored, "TailoredExperiencesWithDiagnosticDataEnabled")),
            new("\uEDC6", "Improve inking and typing", "Send samples of what you write", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Input\TIPC", "Enabled", 1, 0, false)),
            new("\uEDC6", "Personal dictionary", "Learns from your typing and writing on this PC", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", 0, 1, true, () => Win.Number(@"HKEY_CURRENT_USER\Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", Win.Number(@"HKEY_CURRENT_USER\Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", 0)!.Value, true))),
            new("\uE939", "Ask for feedback", "", Control: Flag(@"HKEY_CURRENT_USER\Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", 1, 0, true)),
        ]),
        Sub("privacy", "activity", "Activity history", "\uE81C", "What this PC remembers about what you did, for everybody on it.", () =>
        [
            new("\uE81C", "Store activity on this PC", "", Control: Shared(Win.Policies + @"Windows\System", "PublishUserActivities", 1, 0, true)),
            new("\uE898", "Send activity to Microsoft", "", Control: Shared(Win.Policies + @"Windows\System", "UploadUserActivities", 1, 0, true)),
            new("\uE74D", "Clear online history", "With a Microsoft account", Acts: Web("Clear online", "https://account.microsoft.com/privacy/activity-history")),
        ]),

        // ---- Update & security
        Sub("update", "winupdate", "Windows Update", "\uE777", "Updates that are waiting.", () =>
        [
            .. Win.Try(() => Win.Updates(online: false)) is not { } found ? [new Item("\uE7BA", "Windows Update does not answer", "Try again later, or repair it", "noir:troubleshoot")]
                : found.Select(u => new Item("\uE896", u, "Ready to download and install")).ToList() is { Count: > 0 } waiting ? waiting.Prepend(new("\uE896", "Install all", "Can take an hour. You choose when to restart", Acts: Do("\uE896", "Install now", InstallUpdates))) : [new Item("\uE73E", "Nothing to install", "Check for updates on the page before this one")],
            Win.Try(() => Win.RestartNeeded) ? new("\uE7E8", "Restart to finish", "Updates are installed", Acts: Sure("\uE7E8", "Restart", "Restart now?", "Save your work first.", () => Win.Tool("shutdown.exe", "/r", "/t", "5"))) : null!,
            new("\uE769", "Pause updates", Win.Text(Win.Machine + Update, "PauseUpdatesExpiryTime") is { Length: > 0 } until && DateTimeOffset.TryParse(until, CultureInfo.InvariantCulture, out var end) && end > DateTimeOffset.Now ? $"Paused until {end.LocalDateTime:d}" : "Not paused",
                Acts: [Do("\uE769", "Pause 7 days", () => Pause(7)), Do("\uE769", "Pause 35 days", () => Pause(35)), Do("\uE768", "Resume", () => Pause(0))]),
            new("\uE81C", "Update history", "Updates installed on this device", "noir:history"),
            new("\uE713", "Advanced options", "Active hours, notices, and other products", "noir:options"),
        ], fresh: true),
        Sub("update", "history", "Update history", "\uE81C", "The last 60, newest first.", () => Win.UpdateHistory().Select(u => Fact("\uE896", u.Title, u.When.ToLocalTime().ToString("g"), u.Ok ? "Installed" : "Failed")).ToList().Or("\uE946", "No updates yet"), fresh: true),
        Sub("update", "options", "Advanced options", "\uE713", "How Windows installs updates, for everybody on this PC.", () =>
        [
            new("\uE74C", "Other Microsoft products", "Update Office and others together with Windows", Control: new Toggle(() => Win.Number(Win.Machine + Update, "AllowMUUpdateService", 0) == 1, on =>
                Admin.Run($"$m = New-Object -ComObject Microsoft.Update.ServiceManager; {(on ? "$m.AddService2('7971f918-a847-4430-9279-4a52d1efe18d', 7, '') | Out-Null" : "$m.RemoveService('7971f918-a847-4430-9279-4a52d1efe18d')")}; Native reg.exe add 'HKLM\\{Update}' /v AllowMUUpdateService /t REG_DWORD /d {(on ? 1 : 0)} /f"))),
            new("\uE8C7", "Download over metered connections", "May cost extra", Control: Shared(Update, "AllowAutoWindowsUpdateDownloadOverMeteredNetwork", 1, 0, false)),
            new("\uE7E8", "Restart as soon as possible", "With a notice first, also in active hours", Control: Shared(Update, "IsExpedited", 1, 0, false)),
            new("\uEA8F", "Tell me when a restart is needed", "", Control: Shared(Update, "RestartNotificationsAllowed2", 1, 0, false)),
            new("\uE823", "Active hours start", "Windows does not restart by itself in this time", Control: Hour("ActiveHoursStart", 8)),
            new("\uE823", "Active hours end", "At most 18 hours later", Control: Hour("ActiveHoursEnd", 17)),
        ]),
        Sub("update", "delivery", "Delivery Optimization", "\uE896", "Get updates from other PCs too, and send them.", () =>
        [
            new("\uE896", "Downloads from other PCs", "For everybody on this PC", Control: Pick(Win.Policies + @"Windows\DeliveryOptimization", "DODownloadMode", 1, [("Off", 0), ("On my network", 1), ("On my network and the internet", 3)], machine: true)),
        ]),
        Sub("update", "backup", "Backup", "\uE753", "File History keeps copies of your folders on another drive.", () =>
        [
            new("\uE753", "Back up my files", "Documents, pictures, desktop, and other libraries", Control: new Toggle(Win.Backup, Win.SetBackup), Acts: Do("\uE768", "Back up now", Win.BackupNow)),
            new("\uE823", "How often", "", Control: new Choice(Win.BackupEvery, Win.SetBackupEvery)),
            .. DriveInfo.GetDrives().Where(d => d.IsReady && d.DriveType is DriveType.Fixed or DriveType.Removable && d.IsReady && d.Name != Path.GetPathRoot(Environment.SystemDirectory))
                .Select(d => new Item("\uEDA2", $"{(d.VolumeLabel == "" ? "Drive" : d.VolumeLabel)} ({d.Name[..2]})", $"{Size(d.AvailableFreeSpace)} free", Acts: Do("\uE73E", "Use this drive", () => Win.SetBackupDrive(d.Name)))).ToList().Or("\uE946", "Connect another drive to back up to"),
        ], fresh: true),
        Sub("update", "recovery", "Recovery", "\uE777", "When this PC does not work well.", () =>
        [
            new("\uE90F", "Troubleshoot", "Try this first", "noir:troubleshoot"),
            new("\uE710", "Restore points", "Go back to how the system was before a change", "noir:restore"),
            new("\uE7E8", "Advanced startup", "Restarts into Windows' repair menu", Acts: Sure("\uE7E8", "Restart now", "Restart into the repair menu?", "Save your work first.", () => Admin.Run("Native shutdown.exe /r /o /t 5"))),
            new("\uE777", "Reset this PC", "Installs Windows again and removes your programs. Windows' own assistant does this and asks what to keep", Acts: Windows("Continue in Windows", Path.Combine(Environment.SystemDirectory, "systemreset.exe"))),
        ]),
        Sub("update", "restore", "Restore points", "\uE710", "They bring back system files and settings, not your documents.", () =>
        [
            new("\uE710", "Create a restore point", "Windows makes at most one a day this way", Acts: Form("\uE710", "Create", "Create a restore point", "", f => Admin.Run($"Checkpoint-Computer -Description {Quote(Need(f[0], "The name"))} -RestorePointType MODIFY_SETTINGS"), new Field("Name", "Before a change"))),
            new("\uE72E", "Protect the Windows drive", "Restore points need this", Acts: [Do("\uE73E", "Turn on", () => Admin.Run("Enable-ComputerRestore -Drive ($env:SystemDrive + '\\')")),
                Sure("\uE711", "Turn off", "Turn protection off?", "There will be no new restore points.", () => Admin.Run("Disable-ComputerRestore -Drive ($env:SystemDrive + '\\')"))]),
            new("\uE81C", "Go back to a restore point", "Windows asks for permission to read the list", "noir:points"),
        ]),
        Sub("restore", "points", "Go back to a restore point", "\uE81C", "This PC restarts, and programs installed since then are gone.", () =>
            JsonDocument.Parse(Admin.Run("ConvertTo-Json -Compress @(Get-ComputerRestorePoint | Sort-Object SequenceNumber -Descending | Select-Object SequenceNumber, Description, @{n='When';e={$_.ConvertToDateTime($_.CreationTime).ToString('g')}})")).RootElement.EnumerateArray()
                .Select(p => new Item("\uE81C", p.S("Description"), p.S("When"), Acts: Sure("\uE777", "Go back", $"Go back to \"{p.S("Description")}\"?", $"From {p.S("When")}. This PC restarts at once: save your work first.",
                    () => Admin.Run($"Restore-Computer -RestorePoint {int.Parse(p.S("SequenceNumber"))} -Confirm:$false")))).ToList().Or("\uE946", "There are no restore points"), fresh: true),
        Sub("update", "activation", "Activation", "\uE8D7", "The license of this Windows.", () =>
        [
            Admin.List("Get-CimInstance SoftwareLicensingProduct -Filter \"ApplicationId='55c92734-d682-4d71-983e-d6ec3f16059f' and PartialProductKey is not null\" | Select-Object Name, LicenseStatus, PartialProductKey") is [var l, ..]
                ? Fact("\uE8D7", l.S("Name"), "Key ends in " + l.S("PartialProductKey"), l.S("LicenseStatus") == "1" ? "Activated" : "Not activated") : Fact("\uE8D7", Win.Edition().Name, "", "No product key"),
            new("\uE8D7", "Product key", "", Acts: Form("\uE70F", "Change", "Product key", "25 letters and digits", f =>
            {
                if (!System.Text.RegularExpressions.Regex.IsMatch(f[0], "^([A-Za-z0-9]{5}-){4}[A-Za-z0-9]{5}$")) throw new InvalidOperationException("A key looks like XXXXX-XXXXX-XXXXX-XXXXX-XXXXX.");
                Admin.Run("$s = Get-CimInstance SoftwareLicensingService; $s | Invoke-CimMethod -MethodName InstallProductKey -Arguments @{ ProductKey = $env:NOIR_SECRET } | Out-Null; $s | Invoke-CimMethod -MethodName RefreshLicenseStatus | Out-Null", f[0].ToUpperInvariant());
            }, new Field("Key"))),
            new("\uE895", "Activate", "Asks Microsoft again", Acts: Do("\uE895", "Activate", () => Admin.Run("Get-CimInstance SoftwareLicensingProduct -Filter \"ApplicationId='55c92734-d682-4d71-983e-d6ec3f16059f' and PartialProductKey is not null\" | Invoke-CimMethod -MethodName Activate | Out-Null"))),
        ], fresh: true),
        Sub("update", "troubleshoot", "Troubleshoot", "\uE90F", "Repairs for common problems.", () =>
        [
            new("\uE774", "Internet", "Gets a new address and forgets old names", Acts: Do("\uE90F", "Repair", () => { Win.Tool("ipconfig.exe", "/flushdns"); Admin.Run("ipconfig.exe /release | Out-Null; ipconfig.exe /renew | Out-Null; Native netsh.exe winsock reset"); })),
            new("\uE767", "Sound", "Restarts the sound service", Acts: Do("\uE90F", "Repair", () => Admin.Run("Restart-Service Audiosrv -Force"))),
            new("\uE749", "Printer", "Restarts printing and empties stuck queues", Acts: Sure("\uE90F", "Repair", "Restart printing?", "Everything waiting to be printed is cancelled.", () => Admin.Run("Stop-Service Spooler -Force; Remove-Item \"$env:SystemRoot\\System32\\spool\\PRINTERS\\*\" -Force -ErrorAction Ignore; Start-Service Spooler"))),
            new("\uE777", "Windows Update", "Empties the download folder of updates", Acts: Do("\uE90F", "Repair", () => Admin.Run("Stop-Service wuauserv, bits -Force; Remove-Item \"$env:SystemRoot\\SoftwareDistribution\\Download\\*\" -Recurse -Force -ErrorAction Ignore; Start-Service bits, wuauserv"))),
            new("\uE90E", "Desktop and taskbar", "Restarts them; open folders close", Acts: Do("\uE90F", "Restart", Win.RestartExplorer)),
            new("\uE721", "Search", "Restarts search", Acts: Do("\uE90F", "Repair", () => Admin.Run("Restart-Service WSearch -Force"))),
            new("\uE90F", "Damaged Windows files", "Checks and repairs them. Takes up to half an hour", Acts: Do("\uE90F", "Repair", () => Admin.Run("Native dism.exe /Online /Cleanup-Image /RestoreHealth /Quiet; Native sfc.exe /scannow"))),
        ]) with { Columns = 2 },
        Sub("update", "findmydevice", "Find my device", "\uE81D", "See where this PC is, with a Microsoft account.", () =>
        [
            new("\uE81D", "Send the location now and then", "Needs location to be on", Control: Shared(@"SOFTWARE\Microsoft\MdmCommon\SettingValues", "LocationSyncEnabled", 1, 0, false), Acts: Web("See my devices", "https://account.microsoft.com/devices")),
        ]),
        Sub("update", "developers", "For developers", "\uE943", "Only turn on what you need.", () =>
        [
            new("\uE943", "Developer Mode", "Install apps from any source, also loose files", Control: Shared(Unlock, "AllowDevelopmentWithoutDevLicense", 1, 0, false)),
            new("\uE8E9", "Show file endings", "In File Explorer", Control: Flag(Win.Explorer, "HideFileExt", 0, 1, false, () => Win.Tell("ShellState"))),
            new("\uE890", "Show hidden files", "In File Explorer", Control: Flag(Win.Explorer, "Hidden", 1, 2, false, () => Win.Tell("ShellState"))),
            new("\uE8B7", "Full path in the title bar", "Of File Explorer", Control: Flag(Win.Current + @"Explorer\CabinetState", "FullPath", 1, 0, false)),
            new("\uE8A5", "Long paths", "More than 260 characters", Control: Shared(@"SYSTEM\CurrentControlSet\Control\FileSystem", "LongPathsEnabled", 1, 0, false)),
            new("\uE756", "PowerShell scripts", "Run your own; ones from the internet need a signature", Control: Words(@"HKEY_CURRENT_USER\Software\Microsoft\PowerShell\1\ShellIds\Microsoft.PowerShell", "ExecutionPolicy", "Restricted", ["Not allowed", "Allowed"], ["Restricted", "RemoteSigned"], () => { })),
        ]) with { Columns = 2 },
        Sub("update", "insider", "Windows Insider Program", "\uE716", "Early builds of Windows, with more problems than usual.", () =>
        [
            Fact("\uE716", "This PC", "", Win.Text(Win.Machine + @"SOFTWARE\Microsoft\WindowsSelfHost\Applicability", "BranchName") is { Length: > 0 } ring ? $"Gets {ring} builds" : "Gets normal updates"),
            new("\uE8A7", "Join or leave", "Needs a Microsoft sign-in, which has to run in Windows' own window", Acts: Windows("Continue in Windows", "ms-settings:windowsinsider")),
        ], fresh: true),
        Sub("update", "security", "Windows Security", "\uEA18", "Virus protection and the firewall.", () =>
        [
            .. Win.Try(() => Admin.List("Get-MpComputerStatus | Select-Object RealTimeProtectionEnabled, AntivirusSignatureLastUpdated, QuickScanEndTime, @{n='Update';e={$_.AntivirusSignatureLastUpdated.ToString('g')}}, @{n='Scan';e={if ($_.QuickScanEndTime) {$_.QuickScanEndTime.ToString('g')}}}")) is [var mp, ..] ? new[]
            {
                Fact("\uEA18", "Virus protection", "Microsoft Defender lets no other program turn it off", mp.S("RealTimeProtectionEnabled") == "True" ? "On" : "Off"),
                new Item("\uE721", "Quick scan", mp.S("Scan") is { Length: > 0 } scan ? "Last one: " + scan : "Never run", Acts: Do("\uE721", "Scan now", () => Admin.User("Start-MpScan -ScanType QuickScan"))),
                new Item("\uE896", "Virus definitions", "From " + mp.S("Update"), Acts: Do("\uE895", "Update", () => Admin.User("Update-MpSignature"))),
            } : [new Item("\uEA18", "Virus protection", "Another program protects this PC, or Defender is not installed")],
            .. Admin.List("Get-NetFirewallProfile -PolicyStore ActiveStore | Select-Object Name, @{n='On';e={[string]$_.Enabled}}").Select(p => new Item("\uE774", $"Firewall: {p.S("Name").ToLowerInvariant()} networks", "Blocks connections nobody asked for. Leave it on",
                Control: Held(p.S("On") == "True", on => Admin.Run($"Set-NetFirewallProfile -Name {Quote(p.S("Name"))} -Enabled {(on ? "True" : "False")}")))),
            .. (Win.Try(() => Admin.List("Get-MpThreat | Select-Object ThreatName, IsActive")) ?? []).Select(t => Fact("\uE7BA", t.S("ThreatName"), "Found by Defender", t.S("IsActive") == "True" ? "Still active" : "Removed")),
        ], fresh: true),
    ];

    // ---- Helpers of single pages ----------------------------------------------------------------------------------------------

    const string Remote = Win.Machine + @"SYSTEM\CurrentControlSet\Control\Terminal Server";
    static readonly int[] Seconds = [5, 7, 15, 30, 60, 300];
    static readonly string[] VpnKinds = ["Automatic", "IKEv2", "SSTP", "L2TP/IPsec with a shared key", "PPTP (not secure)"], VpnValues = ["Automatic", "Ikev2", "Sstp", "L2tp", "Pptp"];
    static readonly (string Glyph, string Name, string Kind)[] Kinds =
    [
        ("\uE774", "Web browser", "https"), ("\uE774", "Web pages", ".html"), ("\uE715", "Email", "mailto"), ("\uE8A5", "PDF documents", ".pdf"), ("\uE91B", "Photos (JPG)", ".jpg"), ("\uE91B", "Photos (PNG)", ".png"),
        ("\uE8D6", "Music (MP3)", ".mp3"), ("\uE8D6", "Music (FLAC)", ".flac"), ("\uE714", "Video (MP4)", ".mp4"), ("\uE714", "Video (MKV)", ".mkv"), ("\uE8A5", "Text files", ".txt"), ("\uE8B7", "ZIP archives", ".zip"),
    ];

    public static readonly Act Rename = new("\uE70F", "Rename this PC", () =>
    {
        if (Ask.Form("Rename this PC", "Up to 15 letters, digits, and hyphens. The name changes after a restart.", "Rename", new Field("New name", Environment.MachineName)) is [var name] && name != Environment.MachineName)
            Live.Work(() => Admin.Run(ValidPcName(name) ? $"Rename-Computer -NewName {Quote(name)} -WarningAction Ignore" : throw new InvalidOperationException("A name has up to 15 letters, digits, and hyphens, and not only digits.")));
    });

    static Item Icon(string glyph, string name, string id, bool missing = false) => new(glyph, "Desktop icon: " + name, "", Control: new Toggle(() => Win.Number(Win.Current + @"Explorer\HideDesktopIcons\NewStartPanel", id, missing ? 0 : 1) == 0, on => Win.ShowIcon(id, on)));
    static Choice Zone() => new(() => (Zones.Select(z => z.DisplayName).ToList(), Zones.FindIndex(z => z.Id == TimeZoneInfo.Local.Id)), i => Win.SetTimeZone(Zones[i].Id));
    static Choice Hour(string name, int missing) => Pick(Update, name, missing, [.. Enumerable.Range(0, 24).Select(h => (new DateTime(1, 1, 1, h, 0, 0).ToShortTimeString(), h))], machine: true);
    static Choice Formats(string name, string[] ready)
    {
        // The one in use stays in the list, also when it is not a common one.
        List<string> All() => [.. ready.Append(Win.Text(Format, name)).Where(f => f != "").Distinct()];
        return new(() => (All().Select(f => DateTime.Now.ToString(f)).ToList(), All().IndexOf(Win.Text(Format, name))), i =>
        {
            Win.SetText(Format, name, All()[i]);
            FormatChanged();
        });
    }

    static Choice OnArrival(string kind, string? extra = null)
    {
        const string root = Win.Current + @"Explorer\AutoplayHandlers\";
        List<(string Name, string Value)> all = [("Ask every time", "MSPromptEachTime"), ("Open folder", "MSOpenFolder"), ("Take no action", "MSTakeNoAction")];
        return new(() => (["Choose a default", .. all.Select(a => a.Name)], all.FindIndex(a => a.Value == Win.Text(root + @"UserChosenExecuteHandlers\" + kind, "")) + 1), i =>
        {
            foreach (var place in new[] { "UserChosenExecuteHandlers", "EventHandlersDefaultSelection" })
                if (i == 0) Registry.CurrentUser.DeleteSubKeyTree((root + place + "\\" + kind)[18..], false);
                else Win.SetText(root + place + "\\" + kind, "", all[i - 1].Value);
        });
    }

    static List<(string Id, string Name)> Senders()
    {
        using var key = Registry.CurrentUser.OpenSubKey(Win.Notify[18..]);
        return (key?.GetSubKeyNames() ?? []).Select(id => (id, Win.Try(() => Win.AppName(id)) ?? "")).Where(a => a.Item2 != "").OrderBy(a => a.Item2).ToList();
    }

    static string ActivePlan() => Win.Text(Win.Machine + @"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes", "ActivePowerScheme", "?");
    static bool? WakeLock()
    {
        var text = Win.Tool("powercfg.exe", "/q", "scheme_current", "sub_none", "consolelock");
        return System.Text.RegularExpressions.Regex.Matches(text, "0x[0-9a-fA-F]{8}") is { Count: >= 2 } m ? m[^2].Value.EndsWith('1') : null; // Plugged in, then battery, in any language.
    }

    static Item Adapter(JsonElement a)
    {
        string name = a.S("Name"), index = a.S("Index");
        bool off = a.S("Status") == "Disabled";
        var dns = a.S("Dns").Split(' ');
        return new("\uE839", name, string.Join("  •  ", new[] { a.S("What"), a.S("Ip"), a.S("Speed"), a.S("Mac") }.Where(t => t != "")), Acts:
        [
            Form("\uE70F", "Edit address", name, "Automatic is right for almost every network.", f => SetAddress(int.Parse(index), f), new Field("Address", a.S("Dhcp") == "Disabled" ? "Manual" : "Automatic", Options: ["Automatic", "Manual"]),
                new Field("IP address", a.S("Ip")), new Field("Subnet prefix length", a.S("Length") is { Length: > 0 } l ? l : "24"), new Field("Gateway", a.S("Gateway")), new Field("DNS server", dns[0]), new Field("Second DNS server", dns.ElementAtOrDefault(1) ?? "")),
            off ? Do("\uE73E", "Turn on", () => Admin.Run($"Enable-NetAdapter -Name {Quote(name)}")) : Sure("\uE711", "Turn off", $"Turn {name} off?", "This PC loses this connection until you turn it on again.", () => Admin.Run($"Disable-NetAdapter -Name {Quote(name)} -Confirm:$false")),
        ]) { Value = a.S("Status") switch { "Up" => "Connected", "Disabled" => "Off", _ => "Not connected" } };
    }

    static void SetAddress(int i, string[] f)
    {
        const string clear = "Get-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -ErrorAction Ignore | Remove-NetRoute -Confirm:$false; ";
        const string auto = clear + "Set-NetIPInterface -InterfaceIndex $i -AddressFamily IPv4 -Dhcp Enabled; Set-DnsClientServerAddress -InterfaceIndex $i -ResetServerAddresses";
        if (f[0] == "Automatic")
        {
            Admin.Run($"$i = {i}; {auto}");
            return;
        }
        // Everything is checked before anything changes, and a manual address that fails goes back to automatic.
        if (!IsAddress(f[1])) throw new InvalidOperationException("The IP address looks like 192.168.1.20");
        if (!int.TryParse(f[2], out int length) || length is < 1 or > 32) throw new InvalidOperationException("The prefix length is a number from 1 to 32, usually 24.");
        foreach (var x in f[3..].Where(x => x != "")) if (!IsAddress(x)) throw new InvalidOperationException($"{x} is not an address.");
        var dns = string.Join(",", f[4..].Where(x => x != "").Select(Quote));
        Admin.Run($$"""
            $i = {{i}}; try { {{clear}} Get-NetIPAddress -InterfaceIndex $i -AddressFamily IPv4 -ErrorAction Ignore | Remove-NetIPAddress -Confirm:$false
            Set-NetIPInterface -InterfaceIndex $i -AddressFamily IPv4 -Dhcp Disabled
            New-NetIPAddress -InterfaceIndex $i -IPAddress {{f[1]}} -PrefixLength {{length}}{{(f[3] != "" ? " -DefaultGateway " + f[3] : "")}} | Out-Null
            {{(dns != "" ? "Set-DnsClientServerAddress -InterfaceIndex $i -ServerAddresses " + dns : "")}} } catch { $e = $_; {{auto}}; throw $e }
            """);
    }

    static List<(string Name, string Path)> Savers() => [("None", ""), .. Directory.EnumerateFiles(Environment.SystemDirectory, "*.scr").Select(f => (Path.GetFileNameWithoutExtension(f), f))];
    static List<string> GpuPrograms()
    {
        using var key = Registry.CurrentUser.OpenSubKey(Gpu);
        return (key?.GetValueNames() ?? []).Where(n => n.Contains('\\')).Order().ToList();
    }
    static List<string> Emails()
    {
        using var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\IdentityCRL\UserExtendedProperties");
        return (key?.GetSubKeyNames() ?? []).Where(n => n.Contains('@')).ToList();
    }

    const string FontKey = @"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
    static List<(string Name, string Path)> MyFonts()
    {
        using var key = Registry.CurrentUser.OpenSubKey(FontKey);
        return (key?.GetValueNames() ?? []).Select(n => (n, key!.GetValue(n) as string ?? "")).ToList();
    }
    static void InstallFont(string file)
    {
        var name = new GlyphTypeface(new Uri(file)) is var g ? g.Win32FamilyNames.Values.First() + " " + g.Win32FaceNames.Values.First() : "";
        var folder = Directory.CreateDirectory(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Microsoft\Windows\Fonts")).FullName;
        var target = Path.Combine(folder, Path.GetFileName(file));
        System.IO.File.Copy(file, target, true);
        Win.SetText(@"HKEY_CURRENT_USER\" + FontKey, name + " (TrueType)", target);
        Win.FontChanged(target, true);
    }
    static void RemoveFont(string name, string path)
    {
        Win.FontChanged(path, false);
        Registry.CurrentUser.OpenSubKey(FontKey, true)?.DeleteValue(name, false);
        Win.Try(() => { System.IO.File.Delete(path); return true; }); // Still in use somewhere: Windows no longer loads it.
    }

    static readonly int[] PictureSizes = [32, 40, 48, 64, 96, 192, 208, 240, 424, 448, 1080];
    static void SetPicture(string file)
    {
        var source = new System.Windows.Media.Imaging.BitmapImage(new(file));
        int side = Math.Min(source.PixelWidth, source.PixelHeight);
        var square = new System.Windows.Media.Imaging.CroppedBitmap(source, new((source.PixelWidth - side) / 2, (source.PixelHeight - side) / 2, side, side));
        var folder = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "NoirPicture")).FullName;
        foreach (var size in PictureSizes)
        {
            var jpg = new System.Windows.Media.Imaging.JpegBitmapEncoder { QualityLevel = 92 };
            jpg.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(new System.Windows.Media.Imaging.TransformedBitmap(square, new ScaleTransform((double)size / side, (double)size / side))));
            using var stream = System.IO.File.Create(Path.Combine(folder, size + ".jpg"));
            jpg.Save(stream);
        }
        Admin.Run($$"""
            $to = "$env:PUBLIC\AccountPictures\{{Win.Sid}}"; New-Item $to -ItemType Directory -Force | Out-Null
            $key = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{{Win.Sid}}'; if (-not (Test-Path $key)) { New-Item $key -Force | Out-Null }
            foreach ($s in {{string.Join(",", PictureSizes)}}) { Copy-Item (Join-Path {{Quote(folder)}} "$s.jpg") "$to\noir-$s.jpg" -Force; Set-ItemProperty $key "Image$s" "$to\noir-$s.jpg" }
            """);
        Live.Now.LoadPerson();
    }

    static List<Item> Languages()
    {
        var mine = Admin.List("(Get-WinUserLanguageList) | Select-Object LanguageTag, LocalizedName, @{n='Tips';e={$_.InputMethodTips -join ' '}}");
        var layouts = Layouts();
        string Change(string work) => "$l = Get-WinUserLanguageList; " + work + "; Set-WinUserLanguageList $l -Force";
        string Entry(string tag) => $"$x = $l | Where-Object LanguageTag -eq {Quote(tag)}";
        var shown = Admin.List("Get-CimInstance Win32_OperatingSystem | Select-Object MUILanguages") is [var os, ..] ? os.GetProperty("MUILanguages").EnumerateArray().Select(m => m.GetString()!).ToList() : [];
        return
        [
            new("\uE7F4", "Windows display language", Signed, Control: new Choice(() => (shown.Select(t => new CultureInfo(t).DisplayName).ToList(), shown.IndexOf(CultureInfo.InstalledUICulture.Name) is var i && Win.Text(@"HKEY_CURRENT_USER\Control Panel\Desktop\LanguageConfiguration", "") is "" ? Math.Max(i, 0) : i),
                i => Admin.User($"Set-WinUILanguageOverride -Language {Quote(shown[i])}"))),
            new("\uE710", "Add a language", "For typing at once; Windows' own texts need a download", Acts: Form("\uE710", "Add", "Add a language", "", f =>
                Admin.User(Change($"$l.Add({Quote(Cultures.First(c => c.EnglishName == f[0]).Name)})")), new Field("Language", CultureInfo.CurrentCulture.EnglishName, Options: [.. Cultures.Select(c => c.EnglishName)]))),
            .. mine.SelectMany((m, n) =>
            {
                var tag = m.S("LanguageTag");
                var tips = m.S("Tips").Split(' ', StringSplitOptions.RemoveEmptyEntries);
                List<Act> acts = [Do("\uE896", "Download", () => Admin.Run($"$c = Get-WindowsCapability -Online | Where-Object {{ $_.Name -like ('Language.*~' + {Quote(tag)} + '~*') -and $_.State -ne 'Installed' }}; if (-not $c) {{ throw 'Everything for this language is installed.' }}; $c | Add-WindowsCapability -Online | Out-Null")),
                    Form("\uE765", "Add keyboard", $"Keyboard for {m.S("LocalizedName")}", "", f => Admin.User(Change($"{Entry(tag)}; $x.InputMethodTips.Add({Quote($"{new CultureInfo(tag).LCID:X4}:{layouts.First(k => k.Name == f[0]).Id}")})")), new Field("Layout", Options: [.. layouts.Select(k => k.Name)]))];
                if (n > 0) acts.Add(Do("\uE74A", "Prefer", () => Admin.User(Change($"{Entry(tag)}; $l.Remove($x) | Out-Null; $l.Insert(0, $x)"))));
                if (mine.Count > 1) acts.Add(Sure("\uE74D", "Remove", $"Remove {m.S("LocalizedName")}?", "", () => Admin.User(Change($"{Entry(tag)}; $l.Remove($x) | Out-Null"))));
                return tips.Select(t => new Item("\uE765", layouts.FirstOrDefault(k => t.EndsWith(":" + k.Id, StringComparison.OrdinalIgnoreCase)).Name ?? "Input method", "Keyboard for " + m.S("LocalizedName"), Acts: tips.Length < 2 ? [] :
                    [Do("\uE74D", "Remove", () => Admin.User(Change($"{Entry(tag)}; $x.InputMethodTips.Remove({Quote(t)}) | Out-Null")))])).Prepend(new("\uE8C1", m.S("LocalizedName"), tag, Acts: [.. acts]));
            }),
        ];
    }
    static List<(string Name, string Id)> Layouts()
    {
        using var key = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Keyboard Layouts");
        return (key?.GetSubKeyNames() ?? []).Select(id => { using var k = key!.OpenSubKey(id); return (k?.GetValue("Layout Text") as string ?? "", id); }).Where(l => l.Item1 != "").OrderBy(l => l.Item1).ToList();
    }

    static string Reach(string host)
    {
        try
        {
            using var c = new System.Net.Sockets.TcpClient();
            var clock = System.Diagnostics.Stopwatch.StartNew();
            return c.ConnectAsync(host, 443).Wait(4000) ? $"Reachable, {clock.ElapsedMilliseconds} ms" : "No answer";
        }
        catch (Exception) { return "Blocked or offline"; }
    }

    static void InstallUpdates()
    {
        Live.Say("Installing updates. You can keep using this PC...", false);
        var result = Admin.Run("""
            $s = New-Object -ComObject Microsoft.Update.Session; $found = $s.CreateUpdateSearcher().Search('IsInstalled=0 and IsHidden=0').Updates
            $all = New-Object -ComObject Microsoft.Update.UpdateColl; foreach ($u in $found) { if (-not $u.InstallationBehavior.CanRequestUserInput) { if (-not $u.EulaAccepted) { $u.AcceptEula() }; $all.Add($u) | Out-Null } }
            if ($all.Count -eq 0) { return '2' }
            $d = $s.CreateUpdateDownloader(); $d.Updates = $all; $d.Download() | Out-Null
            $i = $s.CreateUpdateInstaller(); $i.Updates = $all; [string]$i.Install().ResultCode
            """);
        if (result != "2") throw new InvalidOperationException(result == "3" ? "Some updates failed. See the update history." : "The updates could not be installed. See the update history.");
    }

    static void Pause(int days)
    {
        string now = DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ"), end = DateTime.UtcNow.AddDays(days).ToString("yyyy-MM-ddTHH:mm:ssZ");
        string[] starts = ["PauseFeatureUpdatesStartTime", "PauseQualityUpdatesStartTime", "PauseUpdatesStartTime"], ends = ["PauseFeatureUpdatesEndTime", "PauseQualityUpdatesEndTime", "PauseUpdatesExpiryTime"];
        Admin.Run($"$k = 'HKLM:\\{Update}'; " + (days == 0
            ? $"foreach ($n in {string.Join(",", starts.Concat(ends).Select(Quote))}) {{ Remove-ItemProperty $k $n -ErrorAction Ignore }}"
            : $"foreach ($n in {string.Join(",", starts.Select(Quote))}) {{ Set-ItemProperty $k $n '{now}' }}; foreach ($n in {string.Join(",", ends.Select(Quote))}) {{ Set-ItemProperty $k $n '{end}' }}"));
    }
}
