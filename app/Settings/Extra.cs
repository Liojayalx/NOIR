using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Principal;
using Microsoft.Win32;
using Windows.ApplicationModel;
using Windows.Management.Deployment;

namespace NoirSettings;

/// <summary>More of Windows, for the detailed pages.</summary>
static partial class Win
{
    public const string Machine = @"HKEY_LOCAL_MACHINE\", Policies = @"SOFTWARE\Policies\Microsoft\", Desktop = @"HKEY_CURRENT_USER\Control Panel\Desktop",
        Notify = Current + @"Notifications\Settings", Content = Current + "ContentDeliveryManager", Bar = Current + @"Explorer\Advanced";

    public static string Text(string key, string name, string missing = "") => Registry.GetValue(key, name, null) as string ?? missing;
    public static void SetText(string key, string name, string value) => Registry.SetValue(key, name, value, RegistryValueKind.String);

    /// <summary>Tells programs which group of settings changed.</summary>
    public static void Tell(string group) => SendMessageTimeout(0xFFFF, 0x1A, 0, group, 2, 500, out _);

    /// <summary>Runs a Windows tool without a window. Arguments are passed one by one, so names cannot turn into options.</summary>
    public static string Tool(string file, params string[] args)
    {
        var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, file)) { CreateNoWindow = true, RedirectStandardOutput = true };
        foreach (var a in args) start.ArgumentList.Add(a);
        using var p = Process.Start(start)!;
        var text = p.StandardOutput.ReadToEnd().Trim();
        p.WaitForExit();
        return p.ExitCode == 0 ? text : throw new InvalidOperationException(text == "" ? $"{file} stopped with error {p.ExitCode}" : text);
    }

    public static string Sid
    {
        get
        {
            using var me = WindowsIdentity.GetCurrent();
            return me.User!.Value;
        }
    }

    // ---- Mouse, pointer, text cursor ------------------------------------------------------------------------------------

    /// <summary>"Enhance pointer precision" is the last of three numbers.</summary>
    public static bool? Precision()
    {
        var m = new int[3];
        return SystemParametersInfo(3, 0, m, 0) ? m[2] != 0 : null;
    }
    public static void SetPrecision(bool on) => Check(SystemParametersInfo(4, 0, on ? [6, 10, 1] : new int[3], 3));

    public static int DoubleClick => GetDoubleClickTime();

    const string Cursors = @"Control Panel\Cursors", MachineSchemes = @"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Schemes";
    static readonly string[] Pointers = ["Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS", "SizeWE", "SizeNWSE", "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person"];

    static List<(string Name, string Files)> Schemes()
    {
        using var mine = Registry.CurrentUser.OpenSubKey(Cursors + @"\Schemes");
        using var all = Registry.LocalMachine.OpenSubKey(MachineSchemes);
        return new[] { mine, all }.SelectMany(k => (k?.GetValueNames() ?? []).Select(n => (n, k!.GetValue(n) as string ?? ""))).Where(s => s.n != "").DistinctBy(s => s.n).OrderBy(s => s.n).ToList();
    }

    public static (List<string>, int)? PointerScheme() => Schemes() is { Count: > 0 } all ? (all.Select(s => s.Name).ToList(), all.FindIndex(s => s.Name == Text(@"HKEY_CURRENT_USER\" + Cursors, ""))) : null;
    public static void SetPointerScheme(int index)
    {
        var (name, files) = Schemes()[index];
        var list = files.Split(',');
        for (int i = 0; i < Pointers.Length; i++) Registry.SetValue(@"HKEY_CURRENT_USER\" + Cursors, Pointers[i], list.ElementAtOrDefault(i)?.Trim() ?? "", RegistryValueKind.ExpandString);
        SetText(@"HKEY_CURRENT_USER\" + Cursors, "", name);
        Check(SystemParametersInfo(0x57, 0, 0, 0));
    }

    /// <summary>1 to 15, as in Windows' own slider. The call that applies it is not documented.</summary>
    public static void SetPointerSize(int size)
    {
        Number(@"HKEY_CURRENT_USER\Software\Microsoft\Accessibility", "CursorSize", size, true);
        Number(@"HKEY_CURRENT_USER\" + Cursors, "CursorBaseSize", 16 + size * 16, true);
        Check(SystemParametersInfo(0x2029, 0, 16 + size * 16, 1));
    }

    // ---- Themes, desktop, lock screen --------------------------------------------------------------------------------------

    public static List<(string Name, string Path)> Themes()
    {
        var mine = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Microsoft\Windows\Themes");
        var windows = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), @"Resources");
        return new[] { Path.Combine(windows, "Themes"), Path.Combine(windows, "Ease of Access Themes"), mine }.Where(Directory.Exists)
            .SelectMany(f => Directory.EnumerateFiles(f, "*.theme", new EnumerationOptions { RecurseSubdirectories = true, IgnoreInaccessible = true, MaxRecursionDepth = 1 }))
            .Select(f => (ThemeName(f), f)).ToList();
    }

    static string ThemeName(string file)
    {
        var line = File.ReadLines(file).FirstOrDefault(l => l.StartsWith("DisplayName=", StringComparison.OrdinalIgnoreCase))?[12..].Trim() ?? "";
        var text = new char[260];
        if (line.StartsWith('@') && SHLoadIndirectString(line, text, text.Length, 0) == 0) line = new string(text).Split('\0')[0]; // A name in the user's language.
        return line is "" or ['@', ..] ? Path.GetFileNameWithoutExtension(file) : line;
    }

    public static string Theme => Text(Current + "Themes", "CurrentTheme");
    /// <summary>Not documented; opening the file instead would bring up Windows' Settings.</summary>
    public static void SetTheme(string path) => ((IThemeManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new("C04B329E-5823-4415-9C93-BA44688947B0"))!)!).ApplyTheme(path);

    static IDesktopWallpaper Backgrounds => (IDesktopWallpaper)Activator.CreateInstance(Type.GetTypeFromCLSID(new("C2CF3110-460E-4FC1-B9D0-8A1C0C9CC4BD"))!)!;
    public static readonly string[] Fits = ["Center", "Tile", "Stretch", "Fit", "Fill", "Span"];
    public static (List<string>, int)? Fit()
    {
        Backgrounds.GetPosition(out int fit);
        return ([.. Fits], fit);
    }
    public static void SetFit(int fit) => Backgrounds.SetPosition(fit);

    public static void SetSolid(byte r, byte g, byte b)
    {
        Backgrounds.SetBackgroundColor(b << 16 | g << 8 | r);
        Backgrounds.Enable(false); // Hides the picture until the next one is chosen.
    }

    public static void SetSlideshow(string folder, int minutes, bool shuffle)
    {
        var item = typeof(IShellItem).GUID;
        SHCreateItemFromParsingName(folder, 0, ref item, out var shell);
        var list = typeof(IShellItemArray).GUID;
        SHCreateShellItemArrayFromShellItem(shell, ref list, out var array);
        var d = Backgrounds;
        d.Enable(true);
        d.SetSlideshow(array);
        d.SetSlideshowOptions(shuffle ? 1 : 0, minutes * 60_000);
    }

    public static void ShowIcon(string id, bool on)
    {
        Number(Current + @"Explorer\HideDesktopIcons\NewStartPanel", id, on ? 0 : 1, true);
        SHChangeNotify(0x8000000, 0, 0, 0);
    }

    public static void SetLockPicture(string path)
    {
        var file = global::Windows.Storage.StorageFile.GetFileFromPathAsync(path).AsTask().Result;
        global::Windows.System.UserProfile.LockScreen.SetImageFileAsync(file).AsTask().Wait();
    }

    /// <summary>Turns high contrast on or off with the theme Windows remembers for it.</summary>
    public static bool? Contrast() => Access(0x42, 16, 1);
    public static void SetContrast(bool on)
    {
        SetAccess(0x42, 16, 1, on);
        Thread.Sleep(1500); // Windows changes the whole look before it answers again.
    }

    const string Filter = @"HKEY_CURRENT_USER\Software\Microsoft\ColorFiltering";
    public static bool? ColorFilter() => Number(Filter, "Active", 0) != 0;
    /// <summary>Windows only offers the switch behind its keyboard shortcut, so this sends the same request.</summary>
    public static void SetColorFilter(bool on)
    {
        if (ColorFilter() == on) return;
        var hotkey = Number(Filter, "HotkeyEnabled", 0)!.Value;
        Number(Filter, "HotkeyEnabled", 1, true);
        Process.Start(new ProcessStartInfo("AtBroker.exe", "/colorfiltershortcut /resettransferkeys"))!.WaitForExit(5000); // Its exit code means nothing.
        Thread.Sleep(800);
        Number(Filter, "HotkeyEnabled", hotkey, true);
        if (ColorFilter() != on) throw new InvalidOperationException("Windows did not switch the filter. Its own shortcut is Win+Ctrl+C.");
    }

    // ---- Taskbar --------------------------------------------------------------------------------------------------------

    public static bool? AutoHide() => (SHAppBarMessage(4, new APPBARDATA { Size = 48 }) & 1) != 0;
    public static void SetAutoHide(bool on) => SHAppBarMessage(10, new APPBARDATA { Size = 48, Window = FindWindow("Shell_TrayWnd", null), State = on ? 1 : 2 });

    /// <summary>The position is inside Explorer's record of the bar, which it only reads when it starts.</summary>
    const string BarRecord = Current + @"Explorer\StuckRects3";
    public static (List<string>, int)? BarSide() => Registry.GetValue(BarRecord, "Settings", null) is byte[] { Length: > 12 } b && b[12] < 4 ? (["Left", "Top", "Right", "Bottom"], b[12]) : null;
    public static void SetBarSide(int side)
    {
        var b = (byte[])Registry.GetValue(BarRecord, "Settings", null)!;
        b[12] = (byte)side;
        Registry.SetValue(BarRecord, "Settings", b, RegistryValueKind.Binary);
        RestartExplorer();
    }

    public static void RestartExplorer()
    {
        foreach (var p in Process.GetProcessesByName("explorer"))
            using (p)
            {
                p.Kill();
                p.WaitForExit(3000);
            }
        Thread.Sleep(2000); // Windows starts it again by itself.
        if (FindWindow("Shell_TrayWnd", null) == 0) Open(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"));
    }

    // ---- Notifications ---------------------------------------------------------------------------------------------------

    static readonly string[] Quiet = ["Microsoft.QuietHoursProfile.Unrestricted", "Microsoft.QuietHoursProfile.PriorityOnly", "Microsoft.QuietHoursProfile.AlarmsOnly"];
    static IQuietHours QuietHours => (IQuietHours)Activator.CreateInstance(Type.GetTypeFromCLSID(new("F53321FA-34F8-4B7F-B9A3-361877CB94CF"))!)!;
    public static (List<string>, int)? Focus()
    {
        QuietHours.GetProfile(out var now);
        return (["Off", "Priority only", "Alarms only"], Array.IndexOf(Quiet, now));
    }
    public static void SetFocus(int index) => QuietHours.SetProfile(Quiet[index]);

    /// <summary>The name of an app from the id it registers for notifications, or null when it is not installed any more.</summary>
    public static string? AppName(string id) =>
        ((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application")!)!).NameSpace("shell:AppsFolder")?.ParseName(id)?.Name as string;

    // ---- Storage ----------------------------------------------------------------------------------------------------------

    static IEnumerable<FileInfo> OldTemp() => new DirectoryInfo(Path.GetTempPath()).EnumerateFiles("*", new EnumerationOptions { RecurseSubdirectories = true, IgnoreInaccessible = true })
        .Where(f => f.LastWriteTimeUtc < DateTime.UtcNow.AddDays(-1) && f.CreationTimeUtc < DateTime.UtcNow.AddDays(-1));
    public static long TempSize() => OldTemp().Sum(f => f.Length);
    /// <summary>Only what nobody touched for a day; files in use refuse to go.</summary>
    public static void ClearTemp()
    {
        foreach (var f in OldTemp().ToList())
            try { f.Delete(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    public static (long Bytes, long Items) Bin()
    {
        var info = new BININFO { Size = 24 };
        return SHQueryRecycleBin(null, ref info) == 0 ? (info.Bytes, info.Items) : (0, 0);
    }
    public static void EmptyBin() => SHEmptyRecycleBin(0, null, 7);

    // ---- Apps ---------------------------------------------------------------------------------------------------------------

    public static List<Package> StoreApps() => new PackageManager().FindPackagesForUserWithPackageTypes("", PackageTypes.Main)
        .Where(p => Try(() => !p.IsFramework && p.SignatureKind != PackageSignatureKind.System && !string.IsNullOrEmpty(p.DisplayName)))
        .OrderBy(p => p.DisplayName, StringComparer.CurrentCultureIgnoreCase).ToList();

    public static void RemoveStoreApp(string name)
    {
        var result = new PackageManager().RemovePackageAsync(name).AsTask().Result;
        if (result.ExtendedErrorCode is { } e) throw new InvalidOperationException(result.ErrorText is { Length: > 0 } t ? t : e.Message);
    }

    /// <summary>The program that opens a kind of file ("." and its ending) or link ("https").</summary>
    public static string DefaultApp(string kind)
    {
        var name = new char[260];
        int size = name.Length;
        return AssocQueryString(0, 4, kind, null, name, ref size) == 0 ? new string(name).Split('\0')[0] : "Not set";
    }

    /// <summary>Windows only lets people change a default themselves, in this one dialog.</summary>
    public static void ChooseDefault(IntPtr owner, string kind)
    {
        var info = new OPENASINFO { File = kind, Flags = kind.StartsWith('.') ? 0xB : 0x2B }; // Register, always, and for links: "this is a protocol".
        int error = SHOpenWithDialog(owner, ref info);
        if (error < 0 && error != unchecked((int)0x800704C7)) throw new Win32Exception(error);
    }

    const string Approved = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\", Tasks = @"HKEY_CURRENT_USER\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\";
    /// <summary>Programs that start for everybody, or from the Startup folders. Key is where Windows notes whether they may.</summary>
    public static List<(string Name, string Key, bool Machine)> SharedStartup()
    {
        var all = new List<(string, string, bool)>();
        foreach (var (view, key) in new[] { (RegistryView.Registry64, "Run"), (RegistryView.Registry32, "Run32") })
        {
            using var root = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, view);
            using var run = root.OpenSubKey(RunKey);
            all.AddRange((run?.GetValueNames() ?? []).Where(n => n != "").Select(n => (n, Approved + key, true)));
        }
        foreach (var (folder, machine) in new[] { (Environment.SpecialFolder.Startup, false), (Environment.SpecialFolder.CommonStartup, true) })
            all.AddRange(Directory.EnumerateFiles(Environment.GetFolderPath(folder)).Select(f => Path.GetFileName(f)!).Where(f => f != "desktop.ini").Select(f => (f, Approved + "StartupFolder", machine)));
        return all;
    }
    public static bool? SharedStartsUp(string name, string key, bool machine)
    {
        using var approved = (machine ? Registry.LocalMachine : Registry.CurrentUser).OpenSubKey(key);
        return approved?.GetValue(name) is not byte[] { Length: > 0 } b || b[0] % 2 == 0;
    }
    public static void SetSharedStartsUp(string name, string key, bool machine, bool on)
    {
        var data = (on ? "02" : "03") + new string('0', 22);
        if (machine) Admin.Run($"Native reg.exe add {Logic.Quote(@"HKLM\" + key)} /v {Logic.Quote(name)} /t REG_BINARY /d {data} /f /reg:64");
        else Registry.SetValue(@"HKEY_CURRENT_USER\" + key, name, Convert.FromHexString(data), RegistryValueKind.Binary);
    }

    /// <summary>Store apps that asked to start by themselves.</summary>
    public static List<(string Name, string Key)> StartupTasks()
    {
        var all = new List<(string, string)>();
        foreach (var p in new PackageManager().FindPackagesForUserWithPackageTypes("", PackageTypes.Main))
        {
            using var app = Registry.CurrentUser.OpenSubKey(Tasks[18..] + p.Id.FamilyName);
            foreach (var task in app?.GetSubKeyNames() ?? [])
                if (Registry.GetValue(Tasks + p.Id.FamilyName + "\\" + task, "State", null) is int) all.Add((Try(() => p.DisplayName) is { Length: > 0 } n ? n : p.Id.Name, Tasks + p.Id.FamilyName + "\\" + task));
        }
        return all;
    }

    /// <summary>Loads or unloads a font for every program.</summary>
    public static void FontChanged(string file, bool add)
    {
        if (add && AddFontResource(file) == 0) throw new InvalidOperationException("Windows does not accept this font.");
        if (!add) RemoveFontResource(file);
        SendMessageTimeout(0xFFFF, 0x1D, 0, null, 2, 500, out _);
    }

    public static List<(string Title, DateTime When, bool Ok)> UpdateHistory()
    {
        dynamic searcher = ((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("Microsoft.Update.Session")!)!).CreateUpdateSearcher();
        int count = Math.Min(60, (int)searcher.GetTotalHistoryCount());
        var all = new List<(string, DateTime, bool)>();
        if (count > 0) foreach (dynamic u in searcher.QueryHistory(0, count)) all.Add(((string)u.Title, DateTime.SpecifyKind((DateTime)u.Date, DateTimeKind.Utc), (int)u.ResultCode is 2 or 3));
        return all;
    }

    // ---- Search index --------------------------------------------------------------------------------------------------------

    static ISearchCrawlScopeManager Scope()
    {
        Catalog().GetCrawlScopeManager(out var scope);
        return scope;
    }
    static ISearchCatalogManager Catalog()
    {
        ((ISearchManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new("7D096C5F-AC08-4F1F-BEB7-5C22C517CE39"))!)!).GetCatalog("SystemIndex", out var catalog);
        return catalog;
    }

    /// <summary>Folders on this PC with a rule of their own.</summary>
    public static List<(string Url, bool Included)> Indexed()
    {
        Scope().EnumerateScopeRules(out var rules);
        var all = new List<(string, bool)>();
        while (rules.Next(1, out var rule, out int got) == 0 && got == 1)
        {
            rule.PatternOrURL(out var url);
            rule.IsIncluded(out int included);
            if (url.StartsWith("file:///") && !url.Contains('*')) all.Add((url, included != 0));
        }
        return all.DistinctBy(r => r.Item1).ToList();
    }
    public static void SetIndexed(string url, bool on)
    {
        var scope = Scope();
        scope.AddUserScopeRule(url, on ? 1 : 0, 1, 1);
        scope.SaveAll();
    }
    public static void Reindex() => Catalog().Reindex();

    // ---- Network ----------------------------------------------------------------------------------------------------------------

    const string Internet = Current + "Internet Settings", Blob = Internet + @"\Connections";
    /// <summary>Tells programs that use Windows' proxy settings to read them again.</summary>
    public static void ProxyChanged()
    {
        InternetSetOption(0, 39, 0, 0);
        InternetSetOption(0, 37, 0, 0);
    }
    // The ninth byte of the record holds flags: 8 is "detect settings by itself".
    public static bool? ProxyDetect() => Registry.GetValue(Blob, "DefaultConnectionSettings", null) is byte[] { Length: > 8 } b ? (b[8] & 8) != 0 : null;
    public static void SetProxyDetect(bool on)
    {
        var b = (byte[])Registry.GetValue(Blob, "DefaultConnectionSettings", null)!;
        b[8] = (byte)(on ? b[8] | 8 : b[8] & ~8);
        b[4]++; // A counter, so programs notice.
        Registry.SetValue(Blob, "DefaultConnectionSettings", b, RegistryValueKind.Binary);
        ProxyChanged();
    }

    // ---- Accounts -----------------------------------------------------------------------------------------------------------------

    /// <summary>Changes the password of a local account, which needs the old one and no administrator.</summary>
    public static void SetPassword(string old, string next)
    {
        int error = NetUserChangePassword(Environment.MachineName, Environment.UserName, old, next);
        if (error != 0) throw new InvalidOperationException(error switch { 86 => "The current password is wrong.", 2245 => "The new password is too short or too simple for this PC.", _ => new Win32Exception(error).Message });
    }

    // ---- File History ---------------------------------------------------------------------------------------------------------------

    static IFhConfigMgr History()
    {
        var h = (IFhConfigMgr)Activator.CreateInstance(Type.GetTypeFromCLSID(new("ED43BB3C-09E9-498A-9DF6-2177244C6DB4"))!)!;
        try { h.LoadConfiguration(); }
        catch (Exception) { h.CreateDefaultConfiguration(false); } // The first time there is nothing to load.
        return h;
    }
    public static bool? Backup()
    {
        History().GetBackupStatus(out int status);
        return status == 2;
    }
    public static void SetBackup(bool on) => Save(h => h.SetBackupStatus(on ? 2 : 0));
    static readonly int[] Hours = [10, 15, 20, 30, 60, 180, 360, 720, 1440];
    public static (List<string>, int)? BackupEvery()
    {
        History().GetLocalPolicy(0, out long seconds);
        return (Hours.Select(m => m == 1440 ? "Every day" : m % 60 == 0 ? $"Every {m / 60} h" : $"Every {m} min").ToList(), Array.IndexOf(Hours, (int)(seconds / 60)));
    }
    public static void SetBackupEvery(int index) => Save(h => h.SetLocalPolicy(0, Hours[index] * 60L));
    public static void SetBackupDrive(string path) => Save(h =>
    {
        h.ValidateTarget(path, out int answer);
        if (answer is not (3 or 4 or 6)) throw new InvalidOperationException("This drive cannot be used for backups.");
        h.ProvisionAndSetNewTarget(path, new DriveInfo(path) is { IsReady: true, VolumeLabel.Length: > 0 } d ? d.VolumeLabel : path);
        h.SetBackupStatus(2);
    });
    static void Save(Action<IFhConfigMgr> change)
    {
        var h = History();
        change(h);
        h.SaveConfiguration();
        if (FhServiceOpenPipe(true, out var pipe) != 0) return;
        FhServiceReloadConfiguration(pipe);
        FhServiceClosePipe(pipe);
    }
    public static void BackupNow()
    {
        Marshal.ThrowExceptionForHR(FhServiceOpenPipe(true, out var pipe));
        try { Marshal.ThrowExceptionForHR(FhServiceStartBackup(pipe, false)); }
        finally { FhServiceClosePipe(pipe); }
    }

    // ---- Declarations -------------------------------------------------------------------------------------------------------------------

    [StructLayout(LayoutKind.Sequential)] sealed class APPBARDATA { public int Size; public IntPtr Window; public int Message, Edge, Left, Top, Right, Bottom; public IntPtr State; }
    [StructLayout(LayoutKind.Sequential)] struct BININFO { public int Size; public long Bytes, Items; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct OPENASINFO { public string File; public string? Class; public int Flags; }

    [ComImport, Guid("0646EBBE-C1B7-4045-8FD0-FFD65D3FC792"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IThemeManager { void CurrentTheme(out IntPtr theme); void ApplyTheme([MarshalAs(UnmanagedType.BStr)] string path); }
    [ComImport, Guid("6BFF4732-81EC-4FFB-AE67-B6C1BC29631F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IQuietHours { void GetProfile([MarshalAs(UnmanagedType.LPWStr)] out string id); void SetProfile([MarshalAs(UnmanagedType.LPWStr)] string id); }
    [ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IShellItem;
    [ComImport, Guid("B63EA76D-1F85-456F-A19C-48159EFA858B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IShellItemArray;
    [ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDesktopWallpaper
    {
        void A(); void B(); void C(); void D(); void E();
        void SetBackgroundColor(int color);
        void F();
        void SetPosition(int fit);
        void GetPosition(out int fit);
        void SetSlideshow(IShellItemArray items);
        void G();
        void SetSlideshowOptions(int options, int milliseconds);
        void H(); void I(); void J();
        void Enable([MarshalAs(UnmanagedType.Bool)] bool on);
    }
    [ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF55"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISearchCrawlScopeManager
    {
        void A(); void B(); void C(); void D(); void E();
        void AddUserScopeRule([MarshalAs(UnmanagedType.LPWStr)] string url, int include, int overrideChildren, int follow);
        void RemoveScopeRule([MarshalAs(UnmanagedType.LPWStr)] string rule);
        void EnumerateScopeRules(out IEnumSearchScopeRules rules);
        void F(); void G(); void H(); void I(); void J();
        void SaveAll();
    }
    [ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF54"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IEnumSearchScopeRules { [PreserveSig] int Next(int count, out ISearchScopeRule rule, out int got); }
    [ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF53"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISearchScopeRule { void PatternOrURL([MarshalAs(UnmanagedType.LPWStr)] out string url); void IsIncluded(out int included); }
    [ComImport, Guid("6A5FEA5B-BF8F-4EE5-B8C3-44D8A0D7331C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IFhConfigMgr
    {
        void LoadConfiguration();
        void CreateDefaultConfiguration([MarshalAs(UnmanagedType.Bool)] bool overwrite);
        void SaveConfiguration();
        void A(); void B();
        void GetLocalPolicy(int policy, out long value);
        void SetLocalPolicy(int policy, long value);
        void GetBackupStatus(out int status);
        void SetBackupStatus(int status);
        void C();
        void ValidateTarget([MarshalAs(UnmanagedType.BStr)] string url, out int answer);
        void ProvisionAndSetNewTarget([MarshalAs(UnmanagedType.BStr)] string url, [MarshalAs(UnmanagedType.BStr)] string name);
    }

    [DllImport("gdi32.dll", CharSet = CharSet.Unicode, EntryPoint = "AddFontResourceW")] static extern int AddFontResource(string file);
    [DllImport("gdi32.dll", CharSet = CharSet.Unicode, EntryPoint = "RemoveFontResourceW")] static extern bool RemoveFontResource(string file);
    [DllImport("user32.dll")] static extern int GetDoubleClickTime();
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowW")] static extern IntPtr FindWindow(string name, string? title);
    [DllImport("shell32.dll")] static extern IntPtr SHAppBarMessage(int message, [In, Out] APPBARDATA data);
    [DllImport("shell32.dll")] static extern void SHChangeNotify(int what, int flags, IntPtr a, IntPtr b);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, EntryPoint = "SHQueryRecycleBinW")] static extern int SHQueryRecycleBin(string? drive, ref BININFO info);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, EntryPoint = "SHEmptyRecycleBinW")] static extern int SHEmptyRecycleBin(IntPtr window, string? drive, int flags);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void SHCreateItemFromParsingName(string path, IntPtr context, ref Guid id, out IShellItem item);
    [DllImport("shell32.dll", PreserveSig = false)] static extern void SHCreateShellItemArrayFromShellItem(IShellItem item, ref Guid id, out IShellItemArray array);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHOpenWithDialog(IntPtr owner, ref OPENASINFO info);
    [DllImport("shlwapi.dll", CharSet = CharSet.Unicode)] static extern int SHLoadIndirectString(string source, [Out] char[] text, int size, IntPtr reserved);
    [DllImport("shlwapi.dll", CharSet = CharSet.Unicode, EntryPoint = "AssocQueryStringW")] static extern int AssocQueryString(int flags, int what, string kind, string? extra, [Out] char[] text, ref int size);
    [DllImport("wininet.dll", EntryPoint = "InternetSetOptionW")] static extern bool InternetSetOption(IntPtr handle, int option, IntPtr data, int size);
    [DllImport("netapi32.dll", CharSet = CharSet.Unicode)] static extern int NetUserChangePassword(string pc, string user, string old, string next);
    [DllImport("fhsvcctl.dll")] static extern int FhServiceOpenPipe([MarshalAs(UnmanagedType.Bool)] bool start, out IntPtr pipe);
    [DllImport("fhsvcctl.dll")] static extern int FhServiceClosePipe(IntPtr pipe);
    [DllImport("fhsvcctl.dll")] static extern int FhServiceReloadConfiguration(IntPtr pipe);
    [DllImport("fhsvcctl.dll")] static extern int FhServiceStartBackup(IntPtr pipe, [MarshalAs(UnmanagedType.Bool)] bool low);
}
