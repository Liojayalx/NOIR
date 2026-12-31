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

    protected void Write(Action set) => Win.Run(() =>
    {
        try
        {
            set();
            Error = null;
        }
        catch (Exception e) { Error = (e as AggregateException)?.InnerException?.Message ?? e.Message; }
        Load();
    });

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
public sealed record Act(string Glyph, string Name, Action Run);

/// <summary>One setting. Open is a Windows settings page, a program, or "noir:" and a page of this app.</summary>
public sealed record Item(string Glyph, string Name, string Detail, string? Open = null, Control? Control = null, string? Art = null, params Act[] Acts)
{
    public System.Windows.Media.ImageSource? ArtSource => Art == null ? null : new System.Windows.Media.Imaging.BitmapImage(new($"pack://application:,,,/art/{Art}.png"));
    public bool InWindows => Open != null && !Open.StartsWith("noir:");
    public bool InNoir => Open?.StartsWith("noir:") == true;
    /// <summary>Set for search results, to say where the setting lives.</summary>
    public string? Where { get; init; }
}

public sealed record Page(string Id, string Name, string Glyph, string Detail, string Summary, Func<List<Item>> Build)
{
    List<Item>? items;
    /// <summary>Fixed pages keep their rows; lists of apps are read again on every visit.</summary>
    public List<Item> Items => items ??= Build();
    public bool Listed { get; init; } = true;
    public bool Fresh { get; init; }
    public int Columns { get; init; } = 1;
    public string Card => $"/art/{Id}.png";
    public void Renew() => items = Build();
}

static class Pages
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
        new("\uE752", "Sticky Keys", "Press shortcuts one key at a time", Control: new Toggle(Win.StickyKeys, Win.SetStickyKeys)),
    ];

    public static readonly List<Page> All =
    [
        new("home", "Home", "\uE80F", "Welcome to NOIR Settings. Tailor your system, boost performance, and stay secure.", "", () => []),

        new("system", "System", "\uE770", "Display, sound, notifications, power, storage, and more.", "Display, sound, notifications, power, and performance", () =>
        [
            new("\uE7F4", "Display", "Night light, HDR, scale, resolution, and multiple displays", "ms-settings:display", Art: "row-display"),
            new("\uE706", "Brightness", "The built-in screen", Control: new Range(0, 100, Win.Brightness, Win.SetBrightness, v => v + "%"), Art: "row-display"),
            new("\uE767", "Sound", "Volume, input and output devices, spatial sound", "ms-settings:sound", new Range(0, 100, Win.Volume, Win.SetVolume, v => v + "%"), "row-sound"),
            new("\uE74F", "Mute", "Silence everything", Control: new Toggle(Win.Muted, Win.SetMuted), Art: "row-sound"),
            new("\uEA8F", "Notifications", "Alerts from apps and other senders", "ms-settings:notifications", Art: "row-notifications"),
            new("\uE708", "Focus assist", "Choose when notifications may interrupt you", "ms-settings:quiethours", Art: "row-notifications"),
            new("\uE7E8", "Turn screen off after", "When plugged in", "ms-settings:powersleep", Timeout(Win.ScreenOff, false), "row-power"),
            new("\uE708", "Sleep after", "When plugged in", Control: Timeout(Win.Sleep, false), Art: "row-power"),
            new("\uE83F", "Turn screen off after", "On battery", Control: Timeout(Win.ScreenOff, true), Art: "row-power"),
            new("\uE83F", "Sleep after", "On battery", Control: Timeout(Win.Sleep, true), Art: "row-power"),
            new("\uEDA2", "Storage", "Storage usage, cleanup, and storage sense", "ms-settings:storagesense", null, "row-storage", new Act("\uE74D", "Clean up", () => Win.Open("cleanmgr.exe"))),
            new("\uE7C4", "Multitasking", "Snap windows when dragged to an edge", "ms-settings:multitasking",
                new Toggle(() => Win.Parameter(0x82) is { } v ? v != 0 : null, on => Win.SetParameter(0x83, on ? 1 : 0, first: true)), "row-multitasking"),
            new("\uE77F", "Clipboard", "Clipboard history and sync", "ms-settings:clipboard", Art: "row-multitasking"),
            new("\uEBC6", "Projecting to this PC", "Use this PC as a second screen", "ms-settings:project", Art: "row-display"),
            new("\uE8AF", "Remote Desktop", "Connect to this PC from another one", "ms-settings:remotedesktop", Art: "row-display"),
            new("\uE946", "About", "Device specifications, Windows specifications, and related settings", "ms-settings:about", Art: "row-about"),
        ]),

        new("devices", "Devices", "\uE772", "Manage your connected devices, peripherals, and input settings.", "Bluetooth, printers, mouse, and other devices", () =>
        [
            new("\uE702", "Bluetooth", "Connect, pair, and manage Bluetooth devices", "ms-settings:bluetooth", new Toggle(() => Win.RadioOn(RadioKind.Bluetooth), on => Win.SetRadio(RadioKind.Bluetooth, on))),
            new("\uE749", "Printers & scanners", "Add, remove, and manage printers and scanners", "ms-settings:printers"),
            new("\uE962", "Pointer speed", "How far the pointer moves", "ms-settings:mousetouchpad", new Range(1, 20, () => Win.Parameter(0x70), v => Win.SetParameter(0x71, v))),
            new("\uE8CB", "Scrolling", "Lines per notch of the wheel", Control: new Range(1, 20, () => Win.Parameter(0x68), v => Win.SetParameter(0x69, v, first: true))),
            new("\uE8AB", "Swap mouse buttons", "Make the right button the main one", Control: new Toggle(() => Win.LeftHanded, on => Win.SetParameter(0x21, on ? 1 : 0, first: true))),
            new("\uE765", "Key repeat", "How fast a held key repeats", "ms-settings:easeofaccess-keyboard", new Range(0, 31, () => Win.Parameter(0x0A), v => Win.SetParameter(0x0B, v, first: true))),
            new("\uE8C1", "Typing", "Spelling, suggestions, and advanced keyboard settings", "ms-settings:typing"),
            new("\uEFA5", "Touchpad", "Gestures, taps, scrolling, and sensitivity", "ms-settings:devices-touchpad"),
            new("\uE88E", "USB", "Notifications and power saving for USB devices", "ms-settings:usb"),
            new("\uE768", "AutoPlay", "What happens when a drive or card is plugged in", "ms-settings:autoplay"),
            new("\uEDC6", "Pen & Windows Ink", "Pen shortcuts and handwriting", "ms-settings:pen"),
            new("\uE964", "Additional mouse options", "Pointer schemes, precision, and wheel options", "main.cpl"),
        ]) { Columns = 2 },

        new("mobile", "Mobile devices", "\uE8EA", "Link your phone and keep it in sync with this PC.", "Link your Android or iPhone, and manage device sync", () =>
        [
            new("\uE8EA", "Phone", "Link an Android phone or iPhone to this PC", "ms-settings:mobile-devices"),
            new("\uE717", "Phone Link", "Texts, calls, and photos from your phone", "ms-phone:"),
            new("\uE8EB", "Shared experiences", "Continue on other devices and share nearby", "ms-settings:crossdevice"),
            new("\uE88A", "Mobile hotspot", "Share this PC's connection with your phone", "ms-settings:network-mobilehotspot", new Toggle(Win.Hotspot, Win.SetHotspot)),
        ]),

        new("network", "Network & Internet", "\uE774", "Connect, manage, and troubleshoot your network.", "Wi-Fi, Ethernet, VPN, hotspot, and proxy", () =>
        [
            new("\uE701", "Wi-Fi", "Connect to and manage wireless networks", "ms-settings:network-wifi", new Toggle(() => Win.RadioOn(RadioKind.WiFi), on => Win.SetRadio(RadioKind.WiFi, on))),
            new("\uE839", "Ethernet", "Wired connection, IP settings, and DNS", "ms-settings:network-ethernet"),
            new("\uE705", "VPN", "Add, connect, or manage VPN connections", "ms-settings:network-vpn"),
            new("\uE88A", "Mobile hotspot", "Share your internet connection", "ms-settings:network-mobilehotspot", new Toggle(Win.Hotspot, Win.SetHotspot)),
            new("\uE968", "Proxy", "Set up a proxy server", "ms-settings:network-proxy"),
            new("\uE9D2", "Data usage", "Usage per app, and limits", "ms-settings:datausage"),
            new("\uE709", "Airplane mode", "Turn all wireless communication off", "ms-settings:network-airplanemode"),
            new("\uE713", "Adapter options", "Every network adapter on this PC", "ncpa.cpl"),
        ]) { Columns = 2 },

        new("personalization", "Personalization", "\uE771", "Make Windows your own: change your background, colors, themes, and more.", "Background, lock screen, colors, themes, and more", () =>
        [
            new("\uE91B", "Background", "Choose a picture, slideshow, or solid color", "ms-settings:personalization-background", null, null, new Act("\uE8E5", "Choose picture", Live.PickWallpaper)),
            new("\uE790", "Colors", "Accent color and where it shows", "ms-settings:colors"),
            new("\uE708", "Dark apps", "Dark mode in apps", Control: Look("AppsUseLightTheme", inverted: true)),
            new("\uE7F4", "Dark Windows", "Dark taskbar, Start, and notifications", Control: Look("SystemUsesLightTheme", inverted: true)),
            new("\uE81E", "Transparency", "See-through taskbar and panels", Control: Look("EnableTransparency", inverted: false)),
            new("\uE771", "Themes", "Wallpapers, colors, sounds, and cursors together", "ms-settings:themes"),
            new("\uE72E", "Lock screen", "Background, apps, and status", "ms-settings:lockscreen"),
            new("\uE782", "Start", "Layout, pinned apps, and folders", "ms-settings:personalization-start"),
            new("\uE90E", "Taskbar", "Behavior, position, and system tray", "ms-settings:taskbar"),
            new("\uE8D2", "Fonts", "View, install, and manage fonts", "ms-settings:fonts"),
        ]),

        new("apps", "Apps", "\uE71D", "Manage your apps, installs, defaults, and app behavior.", "Install, uninstall, defaults, and optional features", () =>
        [
            new("\uE74C", "Installed programs", "See what takes space, and uninstall", "noir:installed"),
            new("\uE7E8", "Startup", "Choose what starts when you sign in", "noir:startup"),
            new("\uE71D", "Apps & features", "Store apps, repair, reset, and move", "ms-settings:appsfeatures"),
            new("\uE7AC", "Default apps", "Choose which apps open your files and links", "ms-settings:defaultapps"),
            new("\uE74C", "Optional features", "Add or remove parts of Windows", "ms-settings:optionalfeatures"),
            new("\uE707", "Offline maps", "Download maps to use without internet", "ms-settings:maps"),
            new("\uE71B", "Apps for websites", "Choose which apps can open websites", "ms-settings:appsforwebsites"),
            new("\uE714", "Video playback", "HDR, streaming quality, and battery options", "ms-settings:videoplayback"),
        ]),
        new("installed", "Installed programs", "\uE74C", "Uninstall opens the program's own uninstaller.", "", () => Win.Apps().Select(a => new Item("\uE74C", a.Name,
            string.Join("  •  ", new[] { a.Publisher, a.Bytes > 0 ? Logic.Size(a.Bytes) : "" }.Where(t => t != "")), Acts: new Act("\uE74D", "Uninstall", () => Live.Uninstall(a)))).ToList()) { Listed = false, Fresh = true },
        new("startup", "Startup", "\uE7E8", "Programs that start when you sign in to your account.", "", () =>
        [
            .. Win.Startup().Select(n => new Item("\uE7E8", n, "Starts when you sign in", Control: new Toggle(() => Win.StartsUp(n), on => Win.SetStartsUp(n, on)))),
            new("\uE71D", "Startup for all users and Store apps", "Entries that this page cannot change", "ms-settings:startupapps"),
        ]) { Listed = false, Fresh = true },

        new("accounts", "Accounts", "\uE77B", "Manage your account, sign-in options, and people who use this PC.", "Your accounts, email, sync, work, and family", () =>
        [
            new("\uE77B", "Your info", "Profile picture, name, and account details", "ms-settings:yourinfo"),
            new("\uE715", "Email & accounts", "Accounts used by email, calendar, and contacts", "ms-settings:emailandaccounts"),
            new("\uE8D7", "Sign-in options", "Windows Hello, PIN, password, and dynamic lock", "ms-settings:signinoptions"),
            new("\uE821", "Access work or school", "Connect to your organization's resources", "ms-settings:workplace"),
            new("\uE716", "Family & other users", "Add family members or other people to this PC", "ms-settings:otherusers"),
            new("\uE895", "Sync your settings", "Themes, passwords, and language across devices", "ms-settings:sync"),
        ]),

        new("time", "Time & Language", "\uE775", "Set the date and time, region, language, speech, and typing preferences.", "Speech, region, date, time, and language settings", () =>
        [
            new("\uE787", "Date & time", "Automatic time, formats, and calendars", "ms-settings:dateandtime"),
            new("\uE909", "Time zone", "Applies to every clock on this PC", Control: new Choice(
                () => (Zones.Select(z => z.DisplayName).ToList(), Zones.FindIndex(z => z.Id == TimeZoneInfo.Local.Id)), i => Win.SetTimeZone(Zones[i].Id))),
            new("\uE774", "Region", "Country and regional format", "ms-settings:regionformatting"),
            new("\uE8C1", "Language", "Display language and keyboards", "ms-settings:regionlanguage"),
            new("\uE720", "Voice", "Used by programs that read text aloud", "ms-settings:speech", new Choice(Win.Voices, Win.SetVoice), null,
                new Act("\uE768", "Test", () => Win.Run(() => Win.Speak("This is the voice you have chosen.")))),
            new("\uE765", "Text suggestions", "Show suggestions while typing on a keyboard", "ms-settings:typing", Switch(Win.Typing, "EnableHwkbTextPrediction", missing: false)),
            new("\uE8AC", "Autocorrect", "Correct misspelled words while typing on a keyboard", Control: Switch(Win.Typing, "EnableHwkbAutocorrection", missing: false)),
            new("\uE8C1", "Multilingual suggestions", "Suggest words from all your languages", Control: Switch(Win.Typing, "MultilingualEnabled", missing: false)),
        ]),

        new("gaming", "Gaming", "\uE7FC", "Game Bar, captures, Game Mode, and gaming performance.", "Game Bar, captures, Game Mode, and gaming performance", () =>
        [
            new("\uE7FC", "Game Mode", "Put the game first when one is running", "ms-settings:gaming-gamemode", Switch(Win.GameBar, "AutoGameModeEnabled")),
            new("\uE7F4", "Open Game Bar with a controller", "Use the Xbox button", "ms-settings:gaming-gamebar", Switch(Win.GameBar, "UseNexusForGameBarEnabled")),
            new("\uE714", "Captures", "Record clips and screenshots with Game Bar", "ms-settings:gaming-gamedvr", Switch(Win.Captures, "AppCaptureEnabled")),
            new("\uE9D9", "Graphics performance", "Choose a graphics processor per app", "ms-settings:display-advancedgraphics"),
            new("\uE774", "Xbox networking", "Check your connection for multiplayer", "ms-settings:gaming-xboxnetworking"),
        ]),

        new("accessibility", "Accessibility", "\uE776", "Make your PC easier to use, see, hear, and control.", "Narrator, magnifier, high contrast, captions, and keyboard", () =>
        [
            new("\uE7F4", "Display", "Text size, scaling, and scroll bars", "ms-settings:easeofaccess-display"),
            new("\uE768", "Animations", "Movement when windows open and close", Control: new Toggle(() => Win.Parameter(0x1042) is { } v ? v != 0 : null, on => Win.SetParameter(0x1043, on ? 1 : 0))),
            new("\uE7C9", "Mouse pointer", "Pointer size and color", "ms-settings:easeofaccess-mousepointer"),
            new("\uE8E9", "Text cursor", "Cursor thickness and indicator", "ms-settings:easeofaccess-cursor"),
            new("\uE8A3", "Magnifier", "Zoom level and follow options", "ms-settings:easeofaccess-magnifier"),
            new("\uE790", "Color filters", "Make colors easier to tell apart", "ms-settings:easeofaccess-colorfilter"),
            new("\uE793", "High contrast", "Themes with stronger contrast", "ms-settings:easeofaccess-highcontrast"),
            new("\uE7F5", "Narrator", "Voice, verbosity, and shortcuts", "ms-settings:easeofaccess-narrator"),
            new("\uE767", "Audio", "Mono audio and visual alerts", "ms-settings:easeofaccess-audio"),
            new("\uE7F0", "Closed captions", "Caption font, size, and color", "ms-settings:easeofaccess-closedcaptioning"),
            new("\uE720", "Speech", "Dictation and voice control", "ms-settings:easeofaccess-speechrecognition"),
            new("\uE765", "Keyboard", "On-screen keyboard, sticky keys, and filter keys", "ms-settings:easeofaccess-keyboard"),
            new("\uE962", "Mouse", "Move the pointer with the keypad", "ms-settings:easeofaccess-mouse"),
            new("\uE7B3", "Eye control", "Use an eye tracker", "ms-settings:easeofaccess-eyecontrol"),
        ]) { Columns = 2 },

        new("search", "Search", "\uE721", "Control how Windows searches for content, apps, and files on your device.", "Find my files, Windows Search, permissions, and indexing", () =>
        [
            new("\uE72E", "Safe search", "Filter explicit content from web results", "ms-settings:search-permissions", new Choice(
                () => (["Off", "Moderate", "Strict"], Win.Number(Win.Search, "SafeSearchMode", 1)!.Value), i => Win.Number(Win.Search, "SafeSearchMode", i, true))),
            new("\uE81C", "Search history on this device", "Improve suggestions with what you searched before", Control: Switch(Win.Search, "IsDeviceSearchHistoryEnabled")),
            new("\uE753", "Microsoft account content", "Include OneDrive, Outlook, and Bing in results", Control: Switch(Win.Search, "IsMSACloudSearchEnabled")),
            new("\uE946", "Search highlights", "Suggestions in the search box", Control: Switch(Win.Search, "IsDynamicSearchBoxEnabled")),
            new("\uE8B7", "Searching Windows", "Which folders are indexed", "ms-settings:cortana-windowssearch"),
            new("\uE72C", "Indexing options", "Locations, file types, and rebuilding the index", "control.exe srchadmin.dll"),
        ]),

        new("privacy", "Privacy", "\uE72E", "Decide what apps and Windows may use.", "Location, camera, microphone, and app privacy", () =>
        [
            new("\uE722", "Camera", "Let apps use your camera", "ms-settings:privacy-webcam", Capability("webcam")),
            new("\uE720", "Microphone", "Let apps use your microphone", "ms-settings:privacy-microphone", Capability("microphone")),
            new("\uE81D", "Location", "Let apps use your location", "ms-settings:privacy-location", Capability("location")),
            new("\uEA8F", "Notifications", "Let apps read your notifications", "ms-settings:privacy-notifications", Capability("userNotificationListener")),
            new("\uE77B", "Account info", "Let apps read your name and picture", "ms-settings:privacy-accountinfo", Capability("userAccountInformation")),
            new("\uE716", "Contacts", "Let apps read your contacts", "ms-settings:privacy-contacts", Capability("contacts")),
            new("\uE787", "Calendar", "Let apps read your calendar", "ms-settings:privacy-calendar", Capability("appointments")),
            new("\uE715", "Email", "Let apps read and send email", "ms-settings:privacy-email", Capability("email")),
            new("\uE8A5", "Documents", "Let apps open your documents library", "ms-settings:privacy-documents", Capability("documentsLibrary")),
            new("\uE91B", "Pictures", "Let apps open your pictures library", "ms-settings:privacy-pictures", Capability("picturesLibrary")),
            new("\uE8C7", "Advertising ID", "Let apps show ads based on what you do", "ms-settings:privacy", Switch(Win.Advertising, "Enabled")),
            new("\uE7C1", "Tailored experiences", "Tips and ads based on diagnostic data", "ms-settings:privacy-feedback", Switch(Win.Tailored, "TailoredExperiencesWithDiagnosticDataEnabled")),
            new("\uE8FD", "Track app launches", "Needed for \"most used\", also in NOIR // LAUNCH", Control: Switch(Win.Explorer, "Start_TrackProgs")),
            new("\uE81C", "Activity history", "What this PC remembers about what you did", "ms-settings:privacy-activityhistory"),
        ]) { Columns = 2 },

        new("update", "Update & Security", "\uE777", "Windows Update, security, backup, recovery, and more.", "Windows Update, recovery, backup, and advanced security", () =>
        [
            new("\uE777", "Windows Update", "Download, install, and pause updates", "ms-settings:windowsupdate"),
            new("\uE81C", "Update history", "Updates installed on this device", "ms-settings:windowsupdate-history"),
            new("\uE713", "Advanced options", "Optional updates, active hours, and more", "ms-settings:windowsupdate-options"),
            new("\uE896", "Delivery Optimization", "Get updates from other PCs", "ms-settings:delivery-optimization"),
            new("\uE753", "Backup", "Back up your files to another drive", "ms-settings:backup"),
            new("\uE777", "Recovery", "Reset this PC or go back to an earlier version", "ms-settings:recovery"),
            new("\uE710", "Restore points", "Save your system before making changes", "SystemPropertiesProtection.exe"),
            new("\uE8D7", "Activation", "License and product key", "ms-settings:activation"),
            new("\uE90F", "Troubleshoot", "Find and fix common problems", "ms-settings:troubleshoot"),
            new("\uE81D", "Find my device", "Track this PC if you lose it", "ms-settings:findmydevice"),
            new("\uE943", "For developers", "Install apps from any source and more", "ms-settings:developers"),
            new("\uE716", "Windows Insider Program", "Get preview builds of Windows", "ms-settings:windowsinsider"),
        ]) { Columns = 2 },
    ];
}
