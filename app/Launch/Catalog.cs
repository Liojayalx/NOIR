using System.Text.Json;
using System.Text.Json.Serialization;

namespace NoirLaunch;

/// <summary>What apps.json holds, and how a target in it becomes a real path. No Windows UI code in here.</summary>
public sealed record Catalog
{
    public string Hotkey { get; init; } = "Alt+Space";
    public bool HideOnLaunch { get; init; } = true;
    /// <summary>Where "Search the web" goes; what was typed is added.</summary>
    public string Web { get; init; } = "https://www.google.com/search?q=";
    /// <summary>Null in files written before the drawer could scan.</summary>
    public bool? Scan { get; init; }
    /// <summary>Scanned apps with one of these words in their name are left out.</summary>
    public List<string> Hide { get; init; } = [];
    public List<Category> Categories { get; init; } = [];
    public List<AppEntry> Scripts { get; init; } = [];

    static readonly JsonSerializerOptions Options = new()
    {
        PropertyNameCaseInsensitive = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        NumberHandling = JsonNumberHandling.AllowReadingFromString,
    };

    /// <exception cref="JsonException">The file is not valid; the message says where.</exception>
    public static Catalog Parse(string json) =>
        JsonSerializer.Deserialize<Catalog>(json, Options) ?? throw new JsonException("apps.json is empty");

    /// <summary>Sorts scanned apps into the categories, after the ones listed there by hand.</summary>
    public List<(Category Category, List<AppEntry> Apps)> Organize(IEnumerable<Found> scanned)
    {
        var apps = scanned.Where(f => f.App.Name != "" && !Hide.Any(w => HasWord(f.App.Name, w)))
            // The Start menu, the desktop and Steam often list the same app. An app's own "Settings" is not Windows' Settings though.
            .GroupBy(f => (Key(f.App.Name), f.Windows)).Select(g => g.First() with { Uses = g.Max(f => f.Uses) }).ToList();
        var byHand = Categories.Where(c => !c.Featured).SelectMany(c => c.Apps).Select(a => Key(a.Name)).ToHashSet();
        var sorted = apps.Where(f => !byHand.Contains(Key(f.App.Name))).ToLookup(Home);
        return Categories.Select(c =>
        {
            var pinned = c.Apps.Select(a => Key(a.Name)).ToHashSet();
            var most = apps.Where(f => f.Uses > 0 && !f.Windows && !pinned.Contains(Key(f.App.Name))).OrderByDescending(f => f.Uses).Take(c.MostUsed)
                .Select(f => f.App with { Status = "process", Badge = f.App.Name == "Discord" ? TitleBadge : null });
            return (c, (List<AppEntry>)[.. c.Apps, .. most, .. sorted[c].Select(f => f.App).OrderBy(a => a.Name, StringComparer.CurrentCultureIgnoreCase)]);
        }).ToList();
    }

    static readonly JsonElement TitleBadge = JsonSerializer.SerializeToElement("title");

    static string Key(string name) => name.Replace("\u2122", "").Replace("\u00AE", "").Trim().ToUpperInvariant();

    /// <summary>What known.txt says: an app of the same kind for each name.</summary>
    static readonly Lazy<Dictionary<string, string>> Known = new(() =>
    {
        using var file = new StreamReader(typeof(Catalog).Assembly.GetManifestResourceStream("known.txt")!);
        return file.ReadToEnd().Split('\n').Where(l => !l.StartsWith('#') && l.Contains(": ")).Select(l => l.Split(": ", 2))
            .SelectMany(l => l[1].Split(';').Select(name => (Name: Key(name), Kind: l[0]))).ToDictionary(k => k.Name, k => k.Kind);
    });

    /// <summary>An app of the same kind, for a name that is known or that begins with a known one, such as "KiCad 8.0". A short word can begin
    /// anything, as in "Control Panel", so after one there has to be a number, a version or a sign.</summary>
    static string? Kind(string name)
    {
        var words = Key(name).Split(' ', StringSplitOptions.RemoveEmptyEntries);
        for (int n = words.Length; n > 0; n--)
        {
            var start = string.Join(' ', words.Take(n));
            if (Known.Value.TryGetValue(start.TrimEnd(':', ',', '-'), out var kind) && (n == words.Length || n > 1 || start.Length > 9 || !words[n].All(char.IsLetter))) return kind;
        }
        return null;
    }

    /// <summary>An app's own name says most about it, then what is known about it, then what Windows, Steam or Epic know, then the folder it is in.</summary>
    Category? Home(Found f)
    {
        var profile = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile); // A user called Rider is not an IDE.
        var place = f.Location.StartsWith(profile, StringComparison.OrdinalIgnoreCase) ? f.Location[profile.Length..] : f.Location;
        var kind = Kind(f.App.Name) ?? "";
        return Categories.Find(c => c.Match.Any(w => HasWord(f.App.Name, w)))
        ?? Categories.Find(c => c.Match.Any(w => HasWord(kind, w)))
        ?? Categories.Find(c => f.Game && c.Match.Contains("@games") || f.Windows && c.Match.Contains("@windows"))
        ?? Categories.Find(c => c.Match.Any(w => HasWord(place, w)))
        ?? Categories.Find(c => c.Match.Contains("*"));
    }

    /// <summary>Whether the text holds the word on its own, so "Code" is not found in "Decoder".</summary>
    public static bool HasWord(string text, string word)
    {
        for (int i = 0; word != "" && (i = text.IndexOf(word, i, StringComparison.OrdinalIgnoreCase)) >= 0; i++)
            if ((i == 0 || !char.IsLetterOrDigit(text[i - 1])) && (i + word.Length == text.Length || !char.IsLetterOrDigit(text[i + word.Length])))
                return true;
        return false;
    }

    /// <summary>Whether an app belongs on screen for the active tab and search text.</summary>
    public static bool Matches(Category c, string name, string tab, string search) =>
        (tab == "All" ? !c.Quiet || search.Trim() != "" : string.Equals(c.Filter, tab, StringComparison.OrdinalIgnoreCase))
        && name.Contains(search.Trim(), StringComparison.OrdinalIgnoreCase);

    public static string Expand(string path) => Environment.ExpandEnvironmentVariables(path.Replace(
        "%DESKTOP%", Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), StringComparison.OrdinalIgnoreCase));

    /// <summary>Existing files matching a path whose folders or file name may contain *, newest first.</summary>
    public static List<string> Find(string path)
    {
        if (!path.Contains('*')) return Path.Exists(path) ? [path] : [];
        var parts = path.Split(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        IEnumerable<string> found = [parts[0] + Path.DirectorySeparatorChar];
        for (int i = 1; i < parts.Length; i++)
        {
            var (part, last) = (parts[i], i == parts.Length - 1);
            // Materialised per step, so an unreadable folder fails here and not somewhere in the UI.
            found = found.SelectMany(dir => Entries(dir, part, last)).ToList();
        }
        return found.OrderByDescending(File.GetLastWriteTimeUtc).ToList();
    }

    static IEnumerable<string> Entries(string dir, string part, bool file)
    {
        try
        {
            if (part.Contains('*')) return file ? Directory.GetFiles(dir, part) : Directory.GetDirectories(dir, part);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; }
        var path = Path.Combine(dir, part);
        return Path.Exists(path) ? [path] : [];
    }
}

public sealed record Category
{
    public string Name { get; init; } = "";
    public string? Filter { get; init; }
    public bool Featured { get; init; }
    /// <summary>Left out of the All tab until something is searched for.</summary>
    public bool Quiet { get; init; }
    /// <summary>How many of the most used apps to show here as well.</summary>
    public int MostUsed { get; init; }
    public List<string> Match { get; init; } = [];
    public List<AppEntry> Apps { get; init; } = [];
}

public sealed record AppEntry
{
    public string Name { get; init; } = "";
    public string? Target { get; init; }
    public string? Find { get; init; }
    public string? Args { get; init; }
    public string? Icon { get; init; }
    public string? Status { get; init; }
    /// <summary>A number or "title".</summary>
    public JsonElement? Badge { get; init; }
    /// <summary>The program to look for when showing Running or Idle. Filled in by the scan.</summary>
    [JsonIgnore] public string? Process { get; init; }
}

/// <summary>An app the scan came across. Location is its program, folder or Store id.</summary>
public sealed record Found(AppEntry App, string Location)
{
    public bool Game { get; init; }
    public bool Windows { get; init; }
    public int Uses { get; init; }
}
