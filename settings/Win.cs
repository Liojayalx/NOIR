using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Security.Principal;
using Microsoft.Win32;
using Windows.Devices.Enumeration;
using Windows.Devices.Radios;
using Windows.Networking.Connectivity;
using Windows.Networking.NetworkOperators;

namespace NoirSettings;

/// <summary>
/// Everything that reads or changes Windows. Changes only ever happen in answer to a click, and use the same calls
/// and per-user values as Windows' own Settings. Reading returns null when this PC does not have the feature.
/// </summary>
static class Win
{
    /// <summary>Runs on a thread of its own: several of these calls are slow, and the COM ones want a thread like this.</summary>
    public static void Run(Action work)
    {
        var t = new Thread(() =>
        {
            try { work(); }
            catch (Exception e) { Debug.WriteLine(e); }
        })
        { IsBackground = true };
        t.SetApartmentState(ApartmentState.STA);
        t.Start();
    }

    public static T? Try<T>(Func<T?> read)
    {
        try { return read(); }
        catch (Exception e) { Debug.WriteLine(e); return default; }
    }

    public static void Open(string target, string args = "", bool admin = false)
    {
        try { Process.Start(new ProcessStartInfo(target, args) { UseShellExecute = true, Verb = admin ? "runas" : "" })?.Dispose(); }
        catch (Win32Exception e) when (e.NativeErrorCode == 1223) { } // The user said no to the UAC prompt.
    }

    // ---- Per-user values --------------------------------------------------------------------------------------------

    const string Current = @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\";
    public const string Personalize = Current + @"Themes\Personalize", Search = Current + "SearchSettings",
        Typing = @"HKEY_CURRENT_USER\Software\Microsoft\Input\Settings", GameBar = @"HKEY_CURRENT_USER\Software\Microsoft\GameBar",
        Captures = Current + "GameDVR", Advertising = Current + "AdvertisingInfo", Explorer = Current + @"Explorer\Advanced",
        Consent = Current + @"CapabilityAccessManager\ConsentStore\", Tailored = Current + "Privacy";

    public static int? Number(string key, string name, int missing) => Registry.GetValue(key, name, missing) as int? ?? missing;
    public static void Number(string key, string name, int value, bool _) => Registry.SetValue(key, name, value, RegistryValueKind.DWord);

    public static bool? Allowed(string capability) =>
        Registry.GetValue(Consent + capability, "Value", null) is string s ? s == "Allow" : null;
    public static void Allow(string capability, bool on) => Registry.SetValue(Consent + capability, "Value", on ? "Allow" : "Deny");

    // ---- Look -------------------------------------------------------------------------------------------------------

    public static void SetPersonalize(string name, bool on)
    {
        Number(Personalize, name, on ? 1 : 0, true);
        Announce();
    }

    /// <summary>Tells running programs to read the colours again.</summary>
    static void Announce()
    {
        SendMessageTimeout(0xFFFF, 0x1A, 0, "ImmersiveColorSet", 2, 500, out _);
        SendMessageTimeout(0xFFFF, 0x31A, 0, null, 2, 500, out _); // WM_THEMECHANGED
    }

    public static (byte R, byte G, byte B) Accent()
    {
        int abgr = Number(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\DWM", "AccentColor", unchecked((int)0xFFD77800))!.Value;
        return ((byte)abgr, (byte)(abgr >> 8), (byte)(abgr >> 16));
    }

    public static void SetAccent(byte r, byte g, byte b)
    {
        // Windows keeps the accent with three lighter and three darker shades beside it.
        double[] shades = [0.6, 0.4, 0.2, 0, -0.2, -0.4, -0.6, 0];
        var palette = shades.SelectMany(s => new[] { r, g, b }.Select(c => (byte)(s > 0 ? c + (255 - c) * s : c * (1 + s))).Append((byte)0)).ToArray();
        int Abgr(int shade) => unchecked((int)0xFF000000) | palette[shade * 4 + 2] << 16 | palette[shade * 4 + 1] << 8 | palette[shade * 4];
        const string accent = Current + @"Explorer\Accent", dwm = @"HKEY_CURRENT_USER\Software\Microsoft\Windows\DWM";
        Registry.SetValue(accent, "AccentPalette", palette, RegistryValueKind.Binary);
        Number(accent, "AccentColorMenu", Abgr(3), true);
        Number(accent, "StartColorMenu", Abgr(4), true);
        Number(dwm, "AccentColor", Abgr(3), true);
        int argb = unchecked((int)0xC4000000) | r << 16 | g << 8 | b;
        Number(dwm, "ColorizationColor", argb, true);
        Number(dwm, "ColorizationAfterglow", argb, true);
        Announce();
    }

    public static string? Wallpaper()
    {
        var path = new char[520];
        SystemParametersInfo(0x73, path.Length, path, 0);
        var s = new string(path).TrimEnd('\0');
        return File.Exists(s) ? s : null;
    }

    public static void SetWallpaper(string path) => Check(SystemParametersInfo(0x14, 0, path, 3));

    // ---- SystemParametersInfo ---------------------------------------------------------------------------------------

    public static int? Parameter(int get)
    {
        int value = 0;
        return SystemParametersInfo(get, 0, ref value, 0) ? value : null;
    }

    /// <summary>Depending on the parameter Windows reads the number from one argument or the other.</summary>
    public static void SetParameter(int set, int value, bool first = false) => Check(SystemParametersInfo(set, first ? value : 0, first ? 0 : (IntPtr)value, 3));

    public static bool? StickyKeys()
    {
        var k = new STICKYKEYS { Size = 8 };
        return SystemParametersInfo(0x3A, 8, ref k, 0) ? (k.Flags & 1) != 0 : null;
    }

    public static void SetStickyKeys(bool on)
    {
        var k = new STICKYKEYS { Size = 8 };
        Check(SystemParametersInfo(0x3A, 8, ref k, 0));
        k.Flags = on ? k.Flags | 1 : k.Flags & ~1;
        Check(SystemParametersInfo(0x3B, 8, ref k, 3));
    }

    public static bool LeftHanded => GetSystemMetrics(23) != 0;

    static void Check(bool ok)
    {
        if (!ok) throw new Win32Exception();
    }

    // ---- Tools that run beside everything else ------------------------------------------------------------------------

    public static bool? Running(string program)
    {
        var found = Process.GetProcessesByName(program);
        foreach (var p in found) p.Dispose();
        return found.Length > 0;
    }

    public static void SetRunning(string program, bool on)
    {
        if (on) Open(Path.Combine(Environment.SystemDirectory, program + ".exe"));
        else
            foreach (var p in Process.GetProcessesByName(program))
                using (p)
                    if (!p.CloseMainWindow() || !p.WaitForExit(1500)) p.Kill();
        Thread.Sleep(700); // So the switch shows what really happened.
    }

    // ---- Sound and screen -------------------------------------------------------------------------------------------

    static IAudioEndpointVolume Speakers()
    {
        var devices = (IMMDeviceEnumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(new("BCDE0395-E52F-467C-8E3D-C4579291692E"))!)!;
        devices.GetDefaultAudioEndpoint(0, 1, out var device);
        var id = typeof(IAudioEndpointVolume).GUID;
        device.Activate(ref id, 23, 0, out var volume);
        return (IAudioEndpointVolume)volume;
    }

    public static int? Volume()
    {
        Speakers().GetMasterVolumeLevelScalar(out float v);
        return (int)Math.Round(v * 100);
    }
    public static void SetVolume(int v) => Speakers().SetMasterVolumeLevelScalar(v / 100f, 0);
    public static bool? Muted()
    {
        Speakers().GetMute(out int m);
        return m != 0;
    }
    public static void SetMuted(bool m) => Speakers().SetMute(m ? 1 : 0, 0);

    static IEnumerable<dynamic> Wmi(string space, string type)
    {
        foreach (dynamic o in ((dynamic)Marshal.BindToMoniker(@"winmgmts:\\.\root\" + space)).InstancesOf(type)) yield return o;
    }

    /// <summary>Built-in screens only; most desktop monitors do not listen.</summary>
    public static int? Brightness() => Wmi("wmi", "WmiMonitorBrightness").Select(m => (int?)m.CurrentBrightness).FirstOrDefault();
    public static void SetBrightness(int v)
    {
        foreach (var m in Wmi("wmi", "WmiMonitorBrightnessMethods")) m.WmiSetBrightness(1, v);
    }

    // ---- Power ------------------------------------------------------------------------------------------------------

    public static readonly (Guid Group, Guid Setting) ScreenOff = (new("7516b95f-f776-4464-8c53-06167f40cc99"), new("3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e")),
        Sleep = (new("238c9fa8-0aad-41ed-83f4-97be242c8f20"), new("29f6c1db-86da-48c5-9fdb-f2b67b1f44da"));

    public static int Timeout((Guid Group, Guid Setting) what, bool battery)
    {
        PowerCheck(PowerGetActiveScheme(0, out var scheme));
        try
        {
            var plan = Marshal.PtrToStructure<Guid>(scheme);
            uint seconds;
            PowerCheck(battery ? PowerReadDCValueIndex(0, ref plan, ref what.Group, ref what.Setting, out seconds)
                : PowerReadACValueIndex(0, ref plan, ref what.Group, ref what.Setting, out seconds));
            return (int)(seconds / 60);
        }
        finally { LocalFree(scheme); }
    }

    public static void SetTimeout((Guid Group, Guid Setting) what, bool battery, int minutes)
    {
        PowerCheck(PowerGetActiveScheme(0, out var scheme));
        try
        {
            var plan = Marshal.PtrToStructure<Guid>(scheme);
            uint seconds = (uint)minutes * 60;
            PowerCheck(battery ? PowerWriteDCValueIndex(0, ref plan, ref what.Group, ref what.Setting, seconds)
                : PowerWriteACValueIndex(0, ref plan, ref what.Group, ref what.Setting, seconds));
            PowerCheck(PowerSetActiveScheme(0, ref plan));
        }
        finally { LocalFree(scheme); }
    }

    static void PowerCheck(uint error)
    {
        if (error != 0) throw new Win32Exception((int)error);
    }

    public static bool HasBattery => GetSystemPowerStatus(out var s) && (s.Flags & 128) == 0 && s.Flags != 255;

    // ---- Radios and network -------------------------------------------------------------------------------------------

    static Radio? Find(RadioKind kind) => Radio.GetRadiosAsync().AsTask().Result.FirstOrDefault(r => r.Kind == kind);
    public static bool? RadioOn(RadioKind kind) => Find(kind) is { } r ? r.State == RadioState.On : null;
    public static void SetRadio(RadioKind kind, bool on)
    {
        if (Radio.RequestAccessAsync().AsTask().Result != RadioAccessStatus.Allowed) throw new InvalidOperationException("Windows does not let apps control this. Check Privacy > Radios.");
        Find(kind)?.SetStateAsync(on ? RadioState.On : RadioState.Off).AsTask().Wait();
        Thread.Sleep(300);
    }

    static NetworkOperatorTetheringManager? Tethering() =>
        NetworkInformation.GetInternetConnectionProfile() is { } p && NetworkOperatorTetheringManager.GetTetheringCapabilityFromConnectionProfile(p) == TetheringCapability.Enabled
            ? NetworkOperatorTetheringManager.CreateFromConnectionProfile(p) : null;
    public static bool? Hotspot() => Tethering() is { } t ? t.TetheringOperationalState == TetheringOperationalState.On : null;
    public static void SetHotspot(bool on)
    {
        var t = Tethering() ?? throw new InvalidOperationException("No connection to share.");
        var result = (on ? t.StartTetheringAsync() : t.StopTetheringAsync()).AsTask().Result;
        if (result.Status != TetheringOperationStatus.Success) throw new InvalidOperationException($"Windows says: {result.Status}");
    }

    public static (string Name, bool Wifi, bool Online, string Security)? Network()
    {
        if (NetworkInformation.GetInternetConnectionProfile() is not { } p) return null;
        var security = p.NetworkSecuritySettings?.NetworkAuthenticationType switch
        {
            NetworkAuthenticationType.RsnaPsk => "WPA2-Personal",
            NetworkAuthenticationType.Wpa3Sae => "WPA3-Personal",
            NetworkAuthenticationType.Rsna => "WPA2-Enterprise",
            NetworkAuthenticationType.WpaPsk => "WPA-Personal",
            NetworkAuthenticationType.Open80211 => p.IsWlanConnectionProfile ? "Open" : "Wired",
            null or NetworkAuthenticationType.None or NetworkAuthenticationType.Unknown => p.IsWlanConnectionProfile ? "Unknown" : "Wired",
            var other => other.ToString()!,
        };
        return (p.ProfileName, p.IsWlanConnectionProfile, p.GetNetworkConnectivityLevel() == NetworkConnectivityLevel.InternetAccess, security);
    }

    /// <summary>What is plugged in or paired and connected, as whole devices rather than single drivers.</summary>
    public static List<(string Name, string Kind, int? Battery)> Devices()
    {
        const string category = "System.Devices.Category", battery = "System.Devices.BatteryLife", local = "System.Devices.LocalMachine";
        var all = DeviceInformation.FindAllAsync("System.Devices.Connected:=System.StructuredQueryType.Boolean#True",
            [category, battery, local], DeviceInformationKind.DeviceContainer).AsTask().Result;
        return all.Where(d => d.Name != "" && d.Properties.GetValueOrDefault(local) is not true).Select(d => (
            d.Name,
            (d.Properties.GetValueOrDefault(category) as string[])?.FirstOrDefault()?.Split('.').Last() ?? "Device",
            d.Properties.GetValueOrDefault(battery) is byte b ? (int?)b : null)).DistinctBy(d => d.Name).ToList();
    }

    /// <summary>Installed printers, the default one first.</summary>
    public static List<string> Printers(out string standard)
    {
        const string key = @"Software\Microsoft\Windows NT\CurrentVersion\";
        using var devices = Registry.CurrentUser.OpenSubKey(key + "Devices");
        using var windows = Registry.CurrentUser.OpenSubKey(key + "Windows");
        var first = standard = (windows?.GetValue("Device") as string)?.Split(',')[0] ?? "";
        return (devices?.GetValueNames() ?? []).OrderBy(p => p != first).ToList();
    }

    // ---- Apps -------------------------------------------------------------------------------------------------------

    public sealed record InstalledApp(string Name, string Publisher, long Bytes, string Uninstall);

    /// <summary>Desktop programs, the ones with their own uninstaller. Store apps are managed by Windows.</summary>
    public static List<InstalledApp> Apps()
    {
        var apps = new List<InstalledApp>();
        foreach (var (hive, view) in new[] { (RegistryHive.LocalMachine, RegistryView.Registry64), (RegistryHive.LocalMachine, RegistryView.Registry32), (RegistryHive.CurrentUser, RegistryView.Default) })
        {
            using var root = RegistryKey.OpenBaseKey(hive, view);
            using var list = root.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Uninstall");
            foreach (var id in list?.GetSubKeyNames() ?? [])
            {
                using var app = Try(() => list!.OpenSubKey(id));
                if (app?.GetValue("DisplayName") is string { Length: > 0 } name && app.GetValue("UninstallString") is string { Length: > 0 } uninstall
                    && app.GetValue("SystemComponent") is not 1 && app.GetValue("ParentKeyName") == null)
                    apps.Add(new(name, app.GetValue("Publisher") as string ?? "", (app.GetValue("EstimatedSize") as int? ?? 0) * 1024L, uninstall));
            }
        }
        return apps.DistinctBy(a => a.Name).OrderBy(a => a.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
    }

    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run", ApprovedKey = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    /// <summary>Programs that start with this user account.</summary>
    public static List<string> Startup()
    {
        using var run = Registry.CurrentUser.OpenSubKey(RunKey);
        return (run?.GetValueNames() ?? []).Where(n => n != "").Order().ToList();
    }

    // Task Manager's format: the first byte is even when the entry is on.
    public static bool? StartsUp(string name)
    {
        using var approved = Registry.CurrentUser.OpenSubKey(ApprovedKey);
        return approved?.GetValue(name) is not byte[] { Length: > 0 } b || b[0] % 2 == 0;
    }
    public static void SetStartsUp(string name, bool on)
    {
        using var approved = Registry.CurrentUser.CreateSubKey(ApprovedKey);
        approved.SetValue(name, on ? [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] : (byte[])[3, 0, 0, 0, .. BitConverter.GetBytes(DateTime.UtcNow.ToFileTimeUtc())], RegistryValueKind.Binary);
    }

    // ---- This PC and this person ------------------------------------------------------------------------------------

    const string Version = @"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion";

    public static (string Name, string Version) Edition()
    {
        var name = Registry.GetValue(Version, "ProductName", null) as string ?? "Windows";
        if (Environment.OSVersion.Version.Build >= 22000) name = name.Replace("Windows 10", "Windows 11"); // Windows 11 still calls itself 10 here.
        return (name, $"Version {Registry.GetValue(Version, "DisplayVersion", "?")} (Build {Environment.OSVersion.Version.Build}.{Number(Version, "UBR", 0)})");
    }

    public static string Processor => (Registry.GetValue(@"HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString", "") as string ?? "").Trim();
    public static string Graphics => string.Join(", ", Wmi("cimv2", "Win32_VideoController").Select(g => (string)g.Name));

    public static string FullName()
    {
        const string logon = @"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI";
        bool mine = (Registry.GetValue(logon, "LastLoggedOnSAMUser", "") as string ?? "").EndsWith("\\" + Environment.UserName, StringComparison.OrdinalIgnoreCase);
        return mine && Registry.GetValue(logon, "LastLoggedOnDisplayName", "") is string { Length: > 0 } name ? name : Environment.UserName;
    }

    /// <summary>The Microsoft account this user signs in with, or null for a local account.</summary>
    public static string? Email()
    {
        using var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\IdentityCRL\UserExtendedProperties");
        return key?.GetSubKeyNames().FirstOrDefault(n => n.Contains('@'));
    }

    public static string? Picture()
    {
        using var me = WindowsIdentity.GetCurrent();
        var path = Registry.GetValue($@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{me.User}", "Image208", null) as string;
        return File.Exists(path) ? path : null;
    }

    public static bool Administrator()
    {
        using var me = WindowsIdentity.GetCurrent();
        return me.Claims.Any(c => c.Value == "S-1-5-32-544"); // Also true before the UAC prompt, unlike IsInRole.
    }

    public static (long Used, long Total) Memory()
    {
        var m = new MEMORYSTATUSEX { Length = 64 };
        Check(GlobalMemoryStatusEx(ref m));
        return ((long)(m.Total - m.Available), (long)m.Total);
    }

    // ---- Time and speech --------------------------------------------------------------------------------------------

    public static void SetTimeZone(string id)
    {
        using var p = Process.Start(new ProcessStartInfo("tzutil.exe") { ArgumentList = { "/s", id }, CreateNoWindow = true })!;
        p.WaitForExit();
        if (p.ExitCode != 0) throw new InvalidOperationException("Windows did not accept the time zone.");
        TimeZoneInfo.ClearCachedData();
        CultureInfo.CurrentCulture.ClearCachedData();
    }

    static dynamic VoiceList()
    {
        dynamic category = Activator.CreateInstance(Type.GetTypeFromProgID("SAPI.SpObjectTokenCategory")!)!;
        category.SetId(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices");
        return category;
    }

    public static (List<string>, int)? Voices()
    {
        dynamic list = VoiceList();
        var (names, chosen) = (new List<string>(), -1);
        foreach (dynamic v in list.EnumerateTokens())
        {
            if ((string)v.Id == (string)list.Default) chosen = names.Count;
            names.Add((string)v.GetDescription());
        }
        return names.Count > 0 ? (names, chosen) : null;
    }

    public static void SetVoice(int i)
    {
        dynamic list = VoiceList();
        list.Default = list.EnumerateTokens().Item(i).Id;
    }

    public static void Speak(string text) => ((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("SAPI.SpVoice")!)!).Speak(text);

    // ---- Search index, updates, security ------------------------------------------------------------------------------

    public static (int Items, int Waiting) Index()
    {
        var search = (ISearchManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new("7D096C5F-AC08-4F1F-BEB7-5C22C517CE39"))!)!;
        search.GetCatalog("SystemIndex", out var catalog);
        catalog.NumberOfItems(out int items);
        catalog.NumberOfItemsToIndex(out int waiting, out _, out _);
        return (items, waiting);
    }

    public static DateTime? LastUpdateCheck()
    {
        dynamic update = Activator.CreateInstance(Type.GetTypeFromProgID("Microsoft.Update.AutoUpdate")!)!;
        return update.Results.LastSearchSuccessDate is DateTime d ? DateTime.SpecifyKind(d, DateTimeKind.Utc).ToLocalTime() : null;
    }

    /// <summary>Names of updates that are not installed yet. Asking Microsoft can take a minute; the last answer is quick.</summary>
    public static List<string> Updates(bool online)
    {
        dynamic searcher = ((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("Microsoft.Update.Session")!)!).CreateUpdateSearcher();
        searcher.Online = online;
        var names = new List<string>();
        foreach (dynamic u in searcher.Search("IsInstalled=0 and IsHidden=0").Updates) names.Add((string)u.Title);
        return names;
    }

    public static bool RestartNeeded => (bool)((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("Microsoft.Update.SystemInfo")!)!).RebootRequired;

    /// <summary>Windows Security Center's own verdict: true for good, false for needs attention, null for no answer.</summary>
    public static bool? Healthy(int provider) => WscGetSecurityProviderHealth(provider, out int health) != 0 ? null : health == 0 ? true : health is 1 or 2 or 3 ? false : null;

    // ---- Declarations -------------------------------------------------------------------------------------------------

    [StructLayout(LayoutKind.Sequential)] struct STICKYKEYS { public int Size, Flags; }
    [StructLayout(LayoutKind.Sequential)] struct POWERSTATUS { public byte Line, Flags, Percent, Saver; public int Life, FullLife; }
    [StructLayout(LayoutKind.Sequential)] struct MEMORYSTATUSEX { public int Length, Load; public ulong Total, Available, A, B, C, D, E; }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator { void EnumAudioEndpoints(); void GetDefaultAudioEndpoint(int flow, int role, out IMMDevice device); }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice { void Activate(ref Guid id, int context, IntPtr options, [MarshalAs(UnmanagedType.IUnknown)] out object result); }
    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioEndpointVolume
    {
        void A(); void B(); void C(); void D();
        void SetMasterVolumeLevelScalar(float level, IntPtr context);
        void E();
        void GetMasterVolumeLevelScalar(out float level);
        void F(); void G(); void H(); void I();
        void SetMute(int mute, IntPtr context);
        void GetMute(out int mute);
    }
    [ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF69"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISearchManager { void A(); void B(); void C(); void D(); void E(); void F(); void G(); void GetCatalog([MarshalAs(UnmanagedType.LPWStr)] string name, out ISearchCatalogManager catalog); }
    [ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF50"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISearchCatalogManager
    {
        void A(); void B(); void C(); void D(); void E(); void F(); void G(); void H(); void I(); void J(); void K(); void L();
        void NumberOfItems(out int count);
        void NumberOfItemsToIndex(out int waiting, out int notifications, out int priority);
    }

    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SystemParametersInfo(int action, int a, ref int b, int save);
    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SystemParametersInfo(int action, int a, IntPtr b, int save);
    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SystemParametersInfo(int action, int a, ref STICKYKEYS b, int save);
    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SystemParametersInfo(int action, int a, [Out] char[] b, int save);
    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SystemParametersInfo(int action, int a, string b, int save);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageTimeoutW")] static extern IntPtr SendMessageTimeout(IntPtr window, int message, IntPtr w, string? l, int flags, int timeout, out IntPtr result);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("kernel32.dll")] static extern bool GetSystemPowerStatus(out POWERSTATUS status);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX status);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr memory);
    [DllImport("powrprof.dll")] static extern uint PowerGetActiveScheme(IntPtr root, out IntPtr scheme);
    [DllImport("powrprof.dll")] static extern uint PowerSetActiveScheme(IntPtr root, ref Guid scheme);
    [DllImport("powrprof.dll")] static extern uint PowerReadACValueIndex(IntPtr root, ref Guid scheme, ref Guid group, ref Guid setting, out uint value);
    [DllImport("powrprof.dll")] static extern uint PowerReadDCValueIndex(IntPtr root, ref Guid scheme, ref Guid group, ref Guid setting, out uint value);
    [DllImport("powrprof.dll")] static extern uint PowerWriteACValueIndex(IntPtr root, ref Guid scheme, ref Guid group, ref Guid setting, uint value);
    [DllImport("powrprof.dll")] static extern uint PowerWriteDCValueIndex(IntPtr root, ref Guid scheme, ref Guid group, ref Guid setting, uint value);
    [DllImport("wscapi.dll")] static extern int WscGetSecurityProviderHealth(int provider, out int health);
}

/// <summary>Windows' performance counters: the numbers behind Task Manager.</summary>
sealed class Counters
{
    readonly IntPtr query, cpu, gpu, down, up;

    public Counters()
    {
        PdhOpenQuery(null, 0, out query);
        PdhAddEnglishCounter(query, @"\Processor(_Total)\% Processor Time", 0, out cpu);
        PdhAddEnglishCounter(query, @"\GPU Engine(*engtype_3D)\Utilization Percentage", 0, out gpu);
        PdhAddEnglishCounter(query, @"\Network Interface(*)\Bytes Received/sec", 0, out down);
        PdhAddEnglishCounter(query, @"\Network Interface(*)\Bytes Sent/sec", 0, out up);
        PdhCollectQueryData(query);
    }

    /// <summary>Averages since the previous call. Null where this PC has no such counter.</summary>
    public (double? Cpu, double? Gpu, double? Down, double? Up) Read()
    {
        PdhCollectQueryData(query);
        return (Sum(cpu), Sum(gpu) is { } g ? Math.Min(g, 100) : null, Sum(down), Sum(up));
    }

    static double? Sum(IntPtr counter)
    {
        int size = 0;
        PdhGetFormattedCounterArray(counter, 0x200, ref size, out _, 0);
        if (size == 0) return null;
        var buffer = Marshal.AllocHGlobal(size);
        try
        {
            if (PdhGetFormattedCounterArray(counter, 0x200, ref size, out int count, buffer) != 0) return null;
            double sum = 0;
            for (int i = 0; i < count; i++) // Name pointer, status, value: 24 bytes on 64-bit Windows.
                if (Marshal.ReadInt32(buffer, i * 24 + 8) is 0 or 1) sum += BitConverter.Int64BitsToDouble(Marshal.ReadInt64(buffer, i * 24 + 16));
            return sum;
        }
        finally { Marshal.FreeHGlobal(buffer); }
    }

    [DllImport("pdh.dll", CharSet = CharSet.Unicode, EntryPoint = "PdhOpenQueryW")] static extern int PdhOpenQuery(string? source, IntPtr user, out IntPtr query);
    [DllImport("pdh.dll", CharSet = CharSet.Unicode, EntryPoint = "PdhAddEnglishCounterW")] static extern int PdhAddEnglishCounter(IntPtr query, string path, IntPtr user, out IntPtr counter);
    [DllImport("pdh.dll")] static extern int PdhCollectQueryData(IntPtr query);
    [DllImport("pdh.dll", EntryPoint = "PdhGetFormattedCounterArrayW")] static extern int PdhGetFormattedCounterArray(IntPtr counter, int format, ref int size, out int count, IntPtr buffer);
}
