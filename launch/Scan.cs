using System.Diagnostics;
using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.Win32;

namespace NoirLaunch;

/// <summary>Finds the apps on this PC. Only ever reads, and nothing it reads leaves the PC. Call from an STA thread.</summary>
static class Scan
{
    static readonly string[] Programs = [".exe", ".bat", ".cmd", ".jar", ".msc", ".appref-ms"];

    public static List<Found> Everything(List<Found> startMenu)
    {
        var steam = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Valve\Steam", "SteamPath", null) as string;
        var epic = Environment.ExpandEnvironmentVariables(@"%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests");
        return [.. startMenu, .. Desktop(), .. steam == null ? [] : Steam(steam), .. Epic(epic)];
    }

    /// <summary>What the Start menu lists, Store apps included.</summary>
    public static List<Found> StartMenu()
    {
        var (found, games, uses) = (new List<Found>(), KnownGames(), Uses());
        var windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows) + "\\";
        Try(() =>
        {
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application")!)!;
            foreach (dynamic item in shell.NameSpace("shell:AppsFolder").Items()) Try(() =>
            {
                string name = item.Name, id = item.Path;
                string exe = item.ExtendedProperty("System.Link.TargetParsingPath") as string ?? "";
                string args = item.ExtendedProperty("System.Link.Arguments") as string ?? "";
                string? package = item.ExtendedProperty("System.AppUserModel.PackageInstallPath") as string;
                if (id.StartsWith("http", StringComparison.OrdinalIgnoreCase) || Same(exe, Environment.ProcessPath)) return;
                if (Path.GetExtension(exe) is { Length: > 0 } ext && !Programs.Contains(ext.ToLowerInvariant())) return; // Manuals and folders.
                found.Add(new(new() { Name = name, Target = "shell:AppsFolder\\" + id, Process = ProcessOf(exe, args) }, exe == "" ? id : exe)
                {
                    Game = IsGameUrl(id) || games.Contains(exe) || package != null && File.Exists(Path.Combine(package, "MicrosoftGame.config")),
                    // The two publisher ids are Windows itself and Microsoft's Store apps.
                    Windows = exe.StartsWith(windows, StringComparison.OrdinalIgnoreCase) || id.StartsWith("Microsoft.Windows.")
                        || id.Contains("_cw5n1h2txyewy!") || id.Contains("_8wekyb3d8bbwe!"),
                    Uses = Math.Max(uses.GetValueOrDefault(id), uses.GetValueOrDefault(exe)),
                });
            });
        });
        return found;
    }

    /// <summary>Portable apps often exist only on the desktop.</summary>
    static List<Found> Desktop()
    {
        var (found, games, uses) = (new List<Found>(), KnownGames(), Uses());
        foreach (var folder in new[] { Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.CommonDesktopDirectory })
            Try(() =>
            {
                foreach (var file in Directory.GetFiles(Environment.GetFolderPath(folder))) Try(() =>
                {
                    var (exe, args, ext) = (file, "", Path.GetExtension(file).ToLowerInvariant());
                    if (ext == ".url") exe = File.ReadLines(file).FirstOrDefault(l => l.StartsWith("URL="))?[4..] ?? "";
                    else if (ext == ".lnk")
                    {
                        dynamic link = ((dynamic)Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")!)!).CreateShortcut(file);
                        (exe, args) = ((string)link.TargetPath, (string)link.Arguments);
                    }
                    bool app = ext == ".url" ? IsGameUrl(exe) : Programs.Contains(Path.GetExtension(exe).ToLowerInvariant());
                    if (ext == ".exe" && Regex.IsMatch(file, @"(setup|install)[^\\]*$", RegexOptions.IgnoreCase)) return; // Downloads left there.
                    if (!app || Same(exe, Environment.ProcessPath)) return;
                    var name = Regex.Replace(Path.GetFileNameWithoutExtension(file), " - Shortcut$", "");
                    found.Add(new(new() { Name = name, Target = file, Process = ProcessOf(exe, args) }, exe)
                    {
                        Game = ext == ".url" || games.Contains(exe),
                        Uses = uses.GetValueOrDefault(exe),
                    });
                });
            });
        return found;
    }

    /// <summary>Installed Steam games, which need not have a shortcut anywhere.</summary>
    public static List<Found> Steam(string root)
    {
        var found = new List<Found>();
        Try(() =>
        {
            static string Value(string text, string key) => Regex.Match(text, $"\"{key}\"\\s+\"(.*?)\"", RegexOptions.IgnoreCase).Groups[1].Value;
            var libraries = Regex.Matches(File.ReadAllText(Path.Combine(root, "steamapps", "libraryfolders.vdf")), "\"path\"\\s+\"(.*?)\"");
            foreach (var library in libraries.Select(m => m.Groups[1].Value.Replace(@"\\", @"\")))
                Try(() =>
                {
                    foreach (var file in Directory.GetFiles(Path.Combine(library, "steamapps"), "appmanifest_*.acf")) Try(() =>
                    {
                        var text = File.ReadAllText(file);
                        if (!int.TryParse(Value(text, "StateFlags"), out int state) || (state & 4) == 0) return; // 4 is "fully installed".
                        var (id, folder) = (Value(text, "appid"), Path.Combine(library, "steamapps", "common", Value(text, "installdir")));
                        // shortcut: only looks for the icon in the game's top folder, search deeper if many games show Steam's small one.
                        var icon = Directory.Exists(folder)
                            ? new DirectoryInfo(folder).GetFiles("*.exe").Where(f => !f.Name.Contains("crash", StringComparison.OrdinalIgnoreCase)).MaxBy(f => f.Length)?.FullName : null;
                        icon ??= Catalog.Find(Path.Combine(root, "appcache", "librarycache", id + "_icon.jpg")).FirstOrDefault()
                            ?? Catalog.Find(Path.Combine(root, "appcache", "librarycache", id, "*.jpg")).FirstOrDefault(f => Path.GetFileNameWithoutExtension(f).Length == 40);
                        found.Add(new(new() { Name = Value(text, "name"), Target = "steam://rungameid/" + id, Icon = icon }, folder) { Game = true });
                    });
                });
        });
        return found;
    }

    /// <summary>Installed Epic games.</summary>
    public static List<Found> Epic(string manifests)
    {
        var found = new List<Found>();
        if (!Directory.Exists(manifests)) return found;
        foreach (var file in Directory.GetFiles(manifests, "*.item")) Try(() =>
        {
            using var json = JsonDocument.Parse(File.ReadAllText(file));
            string Value(string key) => json.RootElement.TryGetProperty(key, out var v) ? v.ToString() : "";
            var id = Value("AppName");
            if (Value("bIsIncompleteInstall") == "True" || Value("MainGameAppName") is { Length: > 0 } main && main != id) return; // Add-ons.
            var exe = Path.Combine(Value("InstallLocation"), Value("LaunchExecutable"));
            found.Add(new(new() { Name = Value("DisplayName"), Target = $"com.epicgames.launcher://apps/{id}?action=launch&silent=true", Icon = exe }, exe) { Game = true });
        });
        return found;
    }

    /// <summary>Programs Windows' own Game Mode has recognised as games.</summary>
    static HashSet<string> KnownGames()
    {
        var games = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        Try(() =>
        {
            using var children = Registry.CurrentUser.OpenSubKey(@"System\GameConfigStore\Children");
            foreach (var name in children?.GetSubKeyNames() ?? [])
            {
                using var child = children!.OpenSubKey(name);
                if (child?.GetValue("MatchedExeFullPath") is string exe) games.Add(exe);
            }
        });
        return games;
    }

    /// <summary>How often each app was started: the counters behind "Most used" in the Start menu.</summary>
    static Dictionary<string, int> Uses()
    {
        var uses = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        Try(() =>
        {
            using var key = Registry.CurrentUser.OpenSubKey(
                @"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count");
            foreach (var name in key?.GetValueNames() ?? [])
                if (key!.GetValue(name) is byte[] { Length: >= 8 } data) uses[Rot13(name)] = BitConverter.ToInt32(data, 4);
        });
        return uses;
    }

    /// <summary>Windows stores the names in that list this way.</summary>
    public static string Rot13(string s) => string.Concat(s.Select(c =>
        char.IsAsciiLetterUpper(c) ? (char)((c - 'A' + 13) % 26 + 'A') : char.IsAsciiLetterLower(c) ? (char)((c - 'a' + 13) % 26 + 'a') : c));

    /// <summary>Discord and others start through "Update.exe --processStart Discord.exe".</summary>
    public static string? ProcessOf(string exe, string args) =>
        Regex.Match(args, "--processStart[ =]\"?([^\"]+?\\.exe)").Groups[1].Value is { Length: > 0 } real ? real
        : exe.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? exe : null;

    static bool IsGameUrl(string url) =>
        url.StartsWith("steam://rungameid", StringComparison.OrdinalIgnoreCase) || url.StartsWith("com.epicgames.launcher://apps", StringComparison.OrdinalIgnoreCase);

    static bool Same(string a, string? b) => string.Equals(a, b, StringComparison.OrdinalIgnoreCase);

    /// <summary>One unreadable app, folder or registry key must not cost the user the rest.</summary>
    static void Try(Action read)
    {
        try { read(); }
        catch (Exception e) { Debug.WriteLine(e); }
    }
}
