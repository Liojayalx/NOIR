using System.ComponentModel;
using Windows.Devices.Radios;

namespace NoirSettings;

/// <summary>Something on a row that can be changed in place. It always shows what Windows reports, not what was asked for.</summary>
public abstract class Control : INotifyPropertyChanged
{
    public bool Ready { get; private set; }
    public string? Error { get; private set; }
    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>Reads the value from Windows; false when this PC does not have it. Runs in the background.</summary>
    protected abstract bool Read();

    public void Load()
    {
        Ready = Win.Try(() => (bool?)Read()) == true;
        Changed(null); // WPF moves this to the UI thread itself.
    }

    readonly object turn = new();
    Action? next;
    bool busy;

    /// <summary>Changes Windows in the background, one change after the other, so that the last one also comes last. Of those that wait only
    /// the newest counts.</summary>
    protected void Write(Action set)
    {
        lock (turn)
        {
            next = set;
            if (busy) return;
            busy = true;
        }
        Win.Run(() =>
        {
            while (true)
            {
                Action now;
                lock (turn)
                {
                    if (next == null)
                    {
                        busy = false;
                        return;
                    }
                    (now, next) = (next, null);
                }
                try
                {
                    now();
                    Error = null;
                }
                catch (Exception e) { Error = (e as AggregateException)?.InnerException?.Message ?? e.Message; }
                if (next == null) Win.Try(() => { Load(); return true; }); // This loop has to go on whatever happens.
            }
        });
    }

    protected void Changed(string? property) => PropertyChanged?.Invoke(this, new(property));
}

public sealed class Toggle(Func<bool?> get, Action<bool> set) : Control
{
    bool on;
    public bool On
    {
        get => on;
        set
        {
            if (value == on) return;
            on = value;
            Changed(nameof(Text));
            Write(() => set(value));
        }
    }
    public string Text => on ? "On" : "Off";
    protected override bool Read()
    {
        var v = get();
        on = v == true;
        return v != null;
    }
}

public sealed class Range(int min, int max, Func<int?> get, Action<int> set, Func<int, string>? text = null) : Control
{
    int value;
    public int Min => min;
    public int Max => max;
    public int Value
    {
        get => value;
        set
        {
            if (value == this.value) return;
            this.value = value;
            Changed(nameof(Text));
            Write(() => set(value));
        }
    }
    public string Text => text?.Invoke(value) ?? value.ToString();
    protected override bool Read()
    {
        var v = get();
        value = v ?? 0;
        return v != null;
    }
}

public sealed class Choice(Func<(List<string> Names, int Index)?> get, Action<int> set) : Control
{
    int index = -1;
    public List<string> Names { get; private set; } = [];
    public int Index
    {
        get => index;
        set
        {
            if (value < 0 || value == index) return; // The list box reports -1 while its list is replaced.
            index = value;
            Write(() => set(value));
        }
    }
    protected override bool Read()
    {
        if (get() is not { } v) return false;
        if (!v.Names.SequenceEqual(Names)) Names = v.Names;
        Changed(nameof(Names));
        index = v.Index;
        return true;
    }
}

/// <summary>A button on a row.</summary>
public sealed record Act(string Glyph, string Name, Action Run)
{
    public override string ToString() => Name; // What a screen reader says.
}

/// <summary>One setting. Open is "noir:" and the page of this app that has more of it.</summary>
public sealed record Item(string Glyph, string Name, string Detail, string? Open = null, Control? Control = null, string? Art = null, params Act[] Acts)
{
    public System.Windows.Media.ImageSource? ArtSource => Art == null ? null : new System.Windows.Media.Imaging.BitmapImage(new($"pack://application:,,,/art/{Art}.png"));
    /// <summary>Something to read at the end of the row.</summary>
    public string? Value { get; init; }
    public System.Windows.Media.FontFamily? Font { get; init; }
    /// <summary>Set for search results, to say where the setting lives.</summary>
    public string? Where { get; init; }
    public override string ToString() => Name; // What a screen reader says.
}

public sealed record Page(string Id, string Name, string Glyph, string Detail, string Summary, Func<List<Item>> Build)
{
    List<Item>? items;
    /// <summary>Fixed pages keep their rows; lists of apps are read again on every visit.</summary>
    public List<Item> Items => items ??= Rows();
    /// <summary>The page this one belongs under; only pages without one are in the sidebar.</summary>
    public string? Parent { get; init; }
    public bool Listed => Parent == null;
    public bool Fresh { get; init; }
    public int Columns { get; init; } = 1;
    public string Card => $"/art/{Id}.png";
    public void Renew() => items = Rows();
    List<Item> Rows() => Build().Where(i => i is not null).ToList(); // A row that does not apply to this PC is null.
    public override string ToString() => Name; // What a screen reader says. By itself it would build the whole page first.
}

static partial class Pages
{
    static Toggle Switch(string key, string name, bool missing = true) =>
        new(() => Win.Number(key, name, missing ? 1 : 0) != 0, on => Win.Number(key, name, on ? 1 : 0, true));
    static Toggle Look(string name, bool inverted) => new(() => Win.Number(Win.Personalize, name, 1) != 0 != inverted, on => Win.SetPersonalize(name, on != inverted));
    static Toggle Capability(string name) => new(() => Win.Allowed(name), on => Win.Allow(name, on));
    static Toggle Tool(string program) => new(() => Win.Running(program), on => Win.SetRunning(program, on));

    static Choice Timeout((Guid, Guid) what, bool battery) => new(
        () => battery && !Win.HasBattery ? null : Logic.Timeouts(Win.Timeout(what, battery)) is var all ? (all.Select(Logic.Minutes).ToList(), all.IndexOf(Win.Timeout(what, battery))) : null,
        i => Win.SetTimeout(what, battery, Logic.Timeouts(Win.Timeout(what, battery))[i]));

    static readonly List<TimeZoneInfo> Zones = [.. TimeZoneInfo.GetSystemTimeZones()];

    public static readonly List<Item> Tools =
    [
        new("\uE7F5", "Narrator", "Reads the screen aloud", Control: Tool("Narrator")),
        new("\uE8A3", "Magnifier", "Zooms in on part of the screen", Control: Tool("Magnify")),
        new("\uE765", "On-Screen Keyboard", "Type with the mouse", Control: Tool("osk")),
        new("\uE752", "Sticky Keys", "Press shortcuts one key at a time", Control: Access(0x3A, 8)),
    ];

    public static readonly List<Page> All = [.. Listed(), .. More()];

    static List<Page> Listed() =>
    [
        new("home", "Home", "\uE80F", "Welcome to NOIR Settings. Tailor your system, boost performance, and stay secure.", "", () => []),

        new("system", "System", "\uE770", "Display, sound, notifications, power, storage, and more.", "Display, sound, notifications, power, and performance", () =>
        [
            new("\uE7F4", "Display", "Night light, HDR, scale, resolution, and multiple displays", "noir:display", Art: "row-display"),
            new("\uE706", "Brightness", "The built-in screen", Control: new Range(0, 100, Win.Brightness, Win.SetBrightness, v => v + "%"), Art: "row-display"),
            new("\uE767", "Sound", "Volume, input and output devices, spatial sound", "noir:sound", new Range(0, 100, () => Sound.Volume(0), v => Sound.SetVolume(0, v), v => v + "%"), "row-sound"),
            new("\uE74F", "Mute", "Silence everything", Control: new Toggle(() => Sound.Muted(0), on => Sound.SetMuted(0, on)), Art: "row-sound"),
            new("\uEA8F", "Notifications", "Alerts from apps and other senders", "noir:notifications", Art: "row-notifications"),
            new("\uE708", "Focus assist", "Choose when notifications may interrupt you", "noir:focus", Art: "row-notifications"),
            new("\uE7E8", "Turn screen off after", "When plugged in", "noir:power", Timeout(Win.ScreenOff, false), "row-power"),
            new("\uE708", "Sleep after", "When plugged in", Control: Timeout(Win.Sleep, false), Art: "row-power"),
            new("\uE83F", "Turn screen off after", "On battery", Control: Timeout(Win.ScreenOff, true), Art: "row-power"),
            new("\uE83F", "Sleep after", "On battery", Control: Timeout(Win.Sleep, true), Art: "row-power"),
            new("\uEDA2", "Storage", "Storage usage, cleanup, and storage sense", "noir:storage", null, "row-storage"),
            new("\uE7C4", "Multitasking", "Snap windows when dragged to an edge", "noir:multitasking",
                new Toggle(() => Win.Parameter(0x82) is { } v ? v != 0 : null, on => Win.SetParameter(0x83, on ? 1 : 0, first: true)), "row-multitasking"),
            new("\uE77F", "Clipboard", "Clipboard history and sync", "noir:clipboard", Art: "row-multitasking"),
            new("\uEBC6", "Projecting to this PC", "Use this PC as a second screen", "noir:project", Art: "row-display"),
            new("\uE8AF", "Remote Desktop", "Connect to this PC from another one", "noir:remote", Art: "row-display"),
            new("\uE946", "About", "Device specifications, Windows specifications, and related settings", "noir:about", Art: "row-about"),
        ]),

        new("devices", "Devices", "\uE772", "Manage your connected devices, peripherals, and input settings.", "Bluetooth, printers, mouse, and other devices", () =>
        [
            new("\uE702", "Bluetooth", "Connect, pair, and manage Bluetooth devices", "noir:bluetooth", new Toggle(() => Win.RadioOn(RadioKind.Bluetooth), on => Win.SetRadio(RadioKind.Bluetooth, on))),
            new("\uE749", "Printers & scanners", "Add, remove, and manage printers and scanners", "noir:printers"),
            new("\uE962", "Pointer speed", "How far the pointer moves", "noir:mouse", new Range(1, 20, () => Win.Parameter(0x70), v => Win.SetParameter(0x71, v))),
            new("\uE8CB", "Scrolling", "Lines per notch of the wheel", Control: new Range(1, 20, () => Win.Parameter(0x68), v => Win.SetParameter(0x69, v, first: true))),
            new("\uE8AB", "Swap mouse buttons", "Make the right button the main one", Control: new Toggle(() => Win.LeftHanded, on => Win.SetParameter(0x21, on ? 1 : 0, first: true))),
            new("\uE765", "Key repeat", "How fast a held key repeats", "noir:keyboard", new Range(0, 31, () => Win.Parameter(0x0A), v => Win.SetParameter(0x0B, v, first: true))),
            new("\uE8C1", "Typing", "Spelling, suggestions, and advanced keyboard settings", "noir:typing"),
            new("\uEFA5", "Touchpad", "Gestures, taps, scrolling, and sensitivity", "noir:touchpad"),
            new("\uE88E", "USB", "Notifications and power saving for USB devices", "noir:usb"),
            new("\uE768", "AutoPlay", "What happens when a drive or card is plugged in", "noir:autoplay"),
            new("\uEDC6", "Pen & Windows Ink", "Pen shortcuts and handwriting", "noir:pen"),
            new("\uE964", "Mouse", "Pointer schemes, precision, and wheel options", "noir:mouse"),
        ]) { Columns = 2 },

        new("mobile", "Mobile devices", "\uE8EA", "Link your phone and keep it in sync with this PC.", "Link your Android or iPhone, and manage device sync", () =>
        [
            new("\uE8EA", "Phone", "Link an Android phone or iPhone to this PC", "noir:phone"),
            new("\uE8EB", "Shared experiences", "Continue on other devices and share nearby", "noir:shared"),
            new("\uE88A", "Mobile hotspot", "Share this PC's connection with your phone", "noir:hotspot", new Toggle(Win.Hotspot, Win.SetHotspot)),
        ]),

        new("network", "Network & Internet", "\uE774", "Connect, manage, and troubleshoot your network.", "Wi-Fi, Ethernet, VPN, hotspot, and proxy", () =>
        [
            new("\uE701", "Wi-Fi", "Connect to and manage wireless networks", "noir:wifi", new Toggle(() => Win.RadioOn(RadioKind.WiFi), on => Win.SetRadio(RadioKind.WiFi, on))),
            new("\uE839", "Ethernet & adapters", "Addresses, DNS, and private networks", "noir:adapters"),
            new("\uE705", "VPN", "Add, connect, or manage VPN connections", "noir:vpn"),
            new("\uE88A", "Mobile hotspot", "Share your internet connection", "noir:hotspot", new Toggle(Win.Hotspot, Win.SetHotspot)),
            new("\uE968", "Proxy", "Set up a proxy server", "noir:proxy"),
            new("\uE9D2", "Data usage", "Usage per app, and limits", "noir:datausage"),
            new("\uE709", "Airplane mode", "Turn Wi-Fi, Bluetooth, and mobile data off", Control: new Toggle(Wireless.Airplane, Wireless.SetAirplane)),
        ]) { Columns = 2 },

        new("personalization", "Personalization", "\uE771", "Make Windows your own: change your background, colors, themes, and more.", "Background, lock screen, colors, themes, and more", () =>
        [
            new("\uE7F8", "NOIR", "The bar, the dock, the app drawer, and starting with Windows", "noir:noir"),
            new("\uE91B", "Background", "Choose a picture, slideshow, or solid color", "noir:background", null, null, new Act("\uE8E5", "Choose picture", Live.PickWallpaper)),
            new("\uE790", "Colors", "Accent color and where it shows", "noir:colors"),
            new("\uE708", "Dark apps", "Dark mode in apps", Control: Look("AppsUseLightTheme", inverted: true)),
            new("\uE7F4", "Dark Windows", "Dark taskbar, Start, and notifications", Control: Look("SystemUsesLightTheme", inverted: true)),
            new("\uE81E", "Transparency", "See-through taskbar and panels", Control: Look("EnableTransparency", inverted: false)),
            new("\uE771", "Themes", "Wallpapers, colors, sounds, and cursors together", "noir:themes"),
            new("\uE72E", "Lock screen", "Background, apps, and status", "noir:lock"),
            new("\uE71D", "Start", "Layout, pinned apps, and folders", "noir:start"),
            new("\uE90E", "Taskbar", "Behavior, position, and system tray", "noir:taskbar"),
            new("\uE8D2", "Fonts", "View, install, and manage fonts", "noir:fonts"),
        ]),

        new("apps", "Apps", "\uE71D", "Manage your apps, installs, defaults, and app behavior.", "Install, uninstall, defaults, and optional features", () =>
        [
            new("\uE74C", "Apps & features", "See what takes space, uninstall, and reset", "noir:installed"),
            new("\uE7E8", "Startup", "Choose what starts when you sign in", "noir:startup"),
            new("\uE7AC", "Default apps", "Choose which apps open your files and links", "noir:defaults"),
            new("\uE74C", "Optional features", "Add or remove parts of Windows", "noir:features"),
            new("\uE707", "Offline maps", "Download maps to use without internet", "noir:maps"),
            new("\uE71B", "Apps for websites", "Choose which apps can open websites", "noir:websites"),
            new("\uE714", "Video playback", "HDR, streaming quality, and battery options", "noir:video"),
        ]),
        new("installed", "Apps & features", "\uE74C", "Uninstall starts the program's own uninstaller. Reset puts a Store app back to how it was when new.", "", () =>
        [
            .. Win.Apps().Select(a => new Item("\uE74C", a.Name, string.Join("  •  ", new[] { a.Publisher, a.Bytes > 0 ? Logic.Size(a.Bytes) : "" }.Where(t => t != "")), Acts: new Act("\uE74D", "Uninstall", () => Live.Uninstall(a)))),
            .. (Win.Try(Win.StoreApps) ?? []).Select(p => (p.DisplayName, p.PublisherDisplayName, p.Id.FullName)).Select(p => new Item("\uE71D", p.DisplayName, p.PublisherDisplayName + "  •  Store app", Acts:
            [
                Sure("\uE72C", "Reset", $"Reset {p.DisplayName}?", "Its data and settings on this PC are deleted.", () => Admin.User($"Get-AppxPackage | Where-Object PackageFullName -eq {Logic.Quote(p.FullName)} | Reset-AppxPackage")),
                Sure("\uE74D", "Uninstall", $"Uninstall {p.DisplayName}?", "Its data on this PC is deleted too.", () => Win.RemoveStoreApp(p.FullName)),
            ])),
        ]) { Parent = "apps", Fresh = true },
        new("startup", "Startup", "\uE7E8", "Programs that start when you sign in.", "", () =>
        [
            .. Win.Startup().Select(n => new Item("\uE7E8", n, "For your account", Control: new Toggle(() => Win.StartsUp(n), on => Win.SetStartsUp(n, on)))),
            .. Win.SharedStartup().Select(e => new Item("\uE7E8", e.Name, e.Machine ? "For everybody on this PC" : "From your Startup folder", Control: new Toggle(() => Win.SharedStartsUp(e.Name, e.Key, e.Machine), on => Win.SetSharedStartsUp(e.Name, e.Key, e.Machine, on)))),
            .. (Win.Try(Win.StartupTasks) ?? []).Select(t => new Item("\uE71D", t.Name, "Store app", Control: Flag(t.Key, "State", 2, 1, false))),
        ]) { Parent = "apps", Fresh = true },

        new("accounts", "Accounts", "\uE77B", "Manage your account, sign-in options, and people who use this PC.", "Your accounts, email, sync, work, and family", () =>
        [
            new("\uE77B", "Your info", "Profile picture, name, and account details", "noir:info"),
            new("\uE715", "Email & accounts", "Accounts used by email, calendar, and contacts", "noir:emails"),
            new("\uE8D7", "Sign-in options", "Windows Hello, PIN, password, and dynamic lock", "noir:signin"),
            new("\uE821", "Access work or school", "Connect to your organization's resources", "noir:work"),
            new("\uE716", "Family & other users", "Add family members or other people to this PC", "noir:users"),
            new("\uE895", "Sync your settings", "Themes, passwords, and language across devices", "noir:sync"),
        ]),

        new("time", "Time & Language", "\uE775", "Set the date and time, region, language, speech, and typing preferences.", "Speech, region, date, time, and language settings", () =>
        [
            new("\uE787", "Date & time", "Automatic time, formats, and calendars", "noir:datetime"),
            new("\uE909", "Time zone", "Applies to every clock on this PC", Control: new Choice(
                () => (Zones.Select(z => z.DisplayName).ToList(), Zones.FindIndex(z => z.Id == TimeZoneInfo.Local.Id)), i => Win.SetTimeZone(Zones[i].Id))),
            new("\uE774", "Region", "Country and regional format", "noir:region"),
            new("\uE8C1", "Language", "Display language and keyboards", "noir:language"),
            new("\uE720", "Voice", "Used by programs that read text aloud", "noir:speech", new Choice(Win.Voices, Win.SetVoice), null,
                new Act("\uE768", "Test", () => Win.Run(() => Win.Speak("This is the voice you have chosen.")))),
            new("\uE765", "Text suggestions", "Show suggestions while typing on a keyboard", "noir:typing", Switch(Win.Typing, "EnableHwkbTextPrediction", missing: false)),
            new("\uE8AC", "Autocorrect", "Correct misspelled words while typing on a keyboard", Control: Switch(Win.Typing, "EnableHwkbAutocorrection", missing: false)),
            new("\uE8C1", "Multilingual suggestions", "Suggest words from all your languages", Control: Switch(Win.Typing, "MultilingualEnabled", missing: false)),
        ]),

        new("gaming", "Gaming", "\uE7FC", "Game Bar, captures, Game Mode, and gaming performance.", "Game Bar, captures, Game Mode, and gaming performance", () =>
        [
            new("\uE7FC", "Game Mode", "Put the game first when one is running", Control: Switch(Win.GameBar, "AutoGameModeEnabled")),
            new("\uE7F4", "Open Game Bar with a controller", "Use the Xbox button", Control: Switch(Win.GameBar, "UseNexusForGameBarEnabled")),
            new("\uE714", "Captures", "Record clips and screenshots with Game Bar", "noir:captures", Switch(Win.Captures, "AppCaptureEnabled")),
            new("\uE9D9", "Graphics performance", "Choose a graphics processor per app", "noir:graphics"),
            new("\uE774", "Xbox networking", "Check your connection for multiplayer", "noir:xbox"),
        ]),

        new("accessibility", "Accessibility", "\uE776", "Make your PC easier to use, see, hear, and control.", "Narrator, magnifier, high contrast, captions, and keyboard", () =>
        [
            new("\uE7F4", "Display", "Text size, scaling, and scroll bars", "noir:seeing"),
            new("\uE768", "Animations", "Movement when windows open and close", Control: new Toggle(() => Win.Parameter(0x1042) is { } v ? v != 0 : null, on => Win.SetParameter(0x1043, on ? 1 : 0))),
            new("\uE7C9", "Mouse pointer", "Pointer size and color", "noir:pointer"),
            new("\uE8E9", "Text cursor", "Cursor thickness and indicator", "noir:cursor"),
            new("\uE8A3", "Magnifier", "Zoom level and follow options", "noir:magnifier"),
            new("\uE790", "Color filters", "Make colors easier to tell apart", "noir:filters"),
            new("\uE793", "High contrast", "Themes with stronger contrast", "noir:contrast"),
            new("\uE7F5", "Narrator", "Voice, verbosity, and shortcuts", "noir:narrator"),
            new("\uE767", "Audio", "Mono audio and visual alerts", "noir:audio"),
            new("\uE7F0", "Closed captions", "Caption font, size, and color", "noir:captions"),
            new("\uE720", "Speech", "Dictation and voice control", "noir:speech"),
            new("\uE765", "Keyboard", "On-screen keyboard, sticky keys, and filter keys", "noir:keyboard"),
            new("\uE962", "Mouse", "Move the pointer with the keypad", "noir:mousekeys"),
            new("\uE7B3", "Eye control", "Use an eye tracker", "noir:eye"),
        ]) { Columns = 2 },

        new("search", "Search", "\uE721", "Control how Windows searches for content, apps, and files on your device.", "Find my files, Windows Search, permissions, and indexing", () =>
        [
            new("\uE72E", "Safe search", "Filter explicit content from web results", Control: new Choice(
                () => (["Off", "Moderate", "Strict"], Win.Number(Win.Search, "SafeSearchMode", 1)!.Value), i => Win.Number(Win.Search, "SafeSearchMode", i, true))),
            new("\uE81C", "Search history on this device", "Improve suggestions with what you searched before", Control: Switch(Win.Search, "IsDeviceSearchHistoryEnabled")),
            new("\uE753", "Microsoft account content", "Include OneDrive, Outlook, and Bing in results", Control: Switch(Win.Search, "IsMSACloudSearchEnabled")),
            new("\uE946", "Search highlights", "Suggestions in the search box", Control: Switch(Win.Search, "IsDynamicSearchBoxEnabled")),
            new("\uE8B7", "Searching Windows", "Which folders are indexed", "noir:indexing"),
        ]),

        new("privacy", "Privacy", "\uE72E", "Decide what apps and Windows may use.", "Location, camera, microphone, and app privacy", () =>
        [
            new("\uE722", "Camera", "Let apps use your camera", "noir:webcam", Capability("webcam")),
            new("\uE720", "Microphone", "Let apps use your microphone", "noir:microphone", Capability("microphone")),
            new("\uE81D", "Location", "Let apps use your location", "noir:location", Capability("location")),
            new("\uEA8F", "Notifications", "Let apps read your notifications", "noir:userNotificationListener", Capability("userNotificationListener")),
            new("\uE77B", "Account info", "Let apps read your name and picture", "noir:userAccountInformation", Capability("userAccountInformation")),
            new("\uE716", "Contacts", "Let apps read your contacts", "noir:contacts", Capability("contacts")),
            new("\uE787", "Calendar", "Let apps read your calendar", "noir:appointments", Capability("appointments")),
            new("\uE715", "Email", "Let apps read and send email", "noir:email", Capability("email")),
            new("\uE8A5", "Documents", "Let apps open your documents library", "noir:documentsLibrary", Capability("documentsLibrary")),
            new("\uE91B", "Pictures", "Let apps open your pictures library", "noir:picturesLibrary", Capability("picturesLibrary")),
            new("\uE8C7", "Advertising ID", "Let apps show ads based on what you do", Control: Switch(Win.Advertising, "Enabled")),
            new("\uE7C1", "Tailored experiences", "Tips and ads based on diagnostic data", "noir:diagnostics", Switch(Win.Tailored, "TailoredExperiencesWithDiagnosticDataEnabled")),
            new("\uE8FD", "Track app launches", "Needed for \"most used\", also in NOIR // LAUNCH", Control: Switch(Win.Explorer, "Start_TrackProgs")),
            .. Permissions.Where(p => p.Id is "phoneCall" or "phoneCallHistory" or "userDataTasks" or "chat" or "radios" or "bluetoothSync" or "appDiagnostics" or "videosLibrary" or "broadFileSystemAccess")
                .Select(p => new Item(p.Glyph, p.Name, "Let apps " + p.Detail, "noir:" + p.Id, Capability(p.Id))),
            new("\uE81C", "Activity history", "What this PC remembers about what you did", "noir:activity"),
        ]) { Columns = 2 },

        new("update", "Update & Security", "\uE777", "Windows Update, security, backup, recovery, and more.", "Windows Update, recovery, backup, and advanced security", () =>
        [
            new("\uE777", "Windows Update", "Download, install, and pause updates", "noir:winupdate"),
            new("\uE81C", "Update history", "Updates installed on this device", "noir:history"),
            new("\uE713", "Advanced options", "Optional updates, active hours, and more", "noir:options"),
            new("\uE896", "Delivery Optimization", "Get updates from other PCs", "noir:delivery"),
            new("\uEA18", "Windows Security", "Virus protection and the firewall", "noir:security"),
            new("\uE753", "Backup", "Back up your files to another drive", "noir:backup"),
            new("\uE777", "Recovery", "Reset this PC or go back to an earlier version", "noir:recovery"),
            new("\uE710", "Restore points", "Save your system before making changes", "noir:restore"),
            new("\uE8D7", "Activation", "License and product key", "noir:activation"),
            new("\uE90F", "Troubleshoot", "Find and fix common problems", "noir:troubleshoot"),
            new("\uE81D", "Find my device", "Track this PC if you lose it", "noir:findmydevice"),
            new("\uE943", "For developers", "Install apps from any source and more", "noir:developers"),
            new("\uE716", "Windows Insider Program", "Get preview builds of Windows", "noir:insider"),
        ]) { Columns = 2 },
    ];
}
