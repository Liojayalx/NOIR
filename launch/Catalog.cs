using System.Text.Json;
using System.Text.Json.Serialization;

namespace NoirLaunch;

/// <summary>What apps.json holds, and how a target in it becomes a real path. No Windows UI code in here.</summary>
public sealed record Catalog
{
    public string Hotkey { get; init; } = "Alt+Space";
    public bool HideOnLaunch { get; init; } = true;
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

    /// <summary>Whether an app belongs on screen for the active tab and search text.</summary>
    public static bool Matches(Category c, string name, string tab, string search) =>
        (tab == "All" || string.Equals(c.Filter, tab, StringComparison.OrdinalIgnoreCase))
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
}
