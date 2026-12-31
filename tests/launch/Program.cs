using System.Text.Json;
using NoirLaunch;

static void Check(bool ok, string what)
{
    Console.WriteLine($"{(ok ? "ok  " : "FAIL")} {what}");
    if (!ok) Environment.ExitCode = 1;
}

// The starter file is what every new user gets, so it has to parse and hold the agreed tiles.
using var stream = typeof(Catalog).Assembly.GetManifestResourceStream("apps.json")!;
var c = Catalog.Parse(new StreamReader(stream).ReadToEnd());
Check(c.Categories.Select(x => x.Apps.Count).SequenceEqual([4, 4, 8, 7]), "starter categories hold 4, 4, 8 and 7 apps");
Check(c.Scripts.Count == 2 && c.Hotkey == "Alt+Space" && c.HideOnLaunch, "starter scripts and settings");
Check(c.Categories[0].Featured && c.Categories[0].Apps[3].Badge?.ToString() == "title", "favourites are featured");
Check(c.Categories.Skip(1).Select(x => x.Filter).SequenceEqual(["Dev", "Games", "Tools"]), "every other category has a tab");

Check(Catalog.Matches(c.Categories[2], "Roblox Studio", "All", " STUDIO "), "search ignores case and spaces");
Check(Catalog.Matches(c.Categories[2], "Steam", "Games", "") && !Catalog.Matches(c.Categories[2], "Steam", "Dev", ""), "tabs filter by category");
Check(!Catalog.Matches(c.Categories[0], "Spotify", "Games", ""), "favourites only show under All");

try { Catalog.Parse("{ \"hotkey\": }"); Check(false, "broken JSON is reported"); }
catch (JsonException e) { Check(e.Message.Contains("LineNumber"), "broken JSON is reported with its line"); }

var dir = Directory.CreateTempSubdirectory("noir-launch-").FullName;
try
{
    string Make(string v, DateTime when)
    {
        var f = Path.Combine(Directory.CreateDirectory(Path.Combine(dir, v)).FullName, "Player.exe");
        File.WriteAllText(f, "");
        File.SetLastWriteTimeUtc(f, when);
        return f;
    }
    Make("version-a", new(2026, 1, 1));
    var newest = Make("version-b", new(2026, 6, 1));
    Directory.CreateDirectory(Path.Combine(dir, "version-empty"));
    var found = Catalog.Find(Path.Combine(dir, "version-*", "Player.exe"));
    Check(found.Count == 2 && found[0] == newest, "* in a folder finds the newest version");
    Check(Catalog.Find(Path.Combine(dir, "version-a", "Pl*.exe")).Count == 1, "* in a file name");
    Check(Catalog.Find(Path.Combine(dir, "nope*", "x.exe")).Count == 0 && Catalog.Find(Path.Combine(dir, "nope")).Count == 0, "nothing found is not an error");
}
finally { Directory.Delete(dir, true); }
