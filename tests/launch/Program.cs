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
Check(c.Scan == true && c.Scripts.Count == 2 && c.Hotkey == "Alt+Space" && c.HideOnLaunch, "starter settings");
Check(c.Categories.SelectMany(x => x.Apps).Select(a => a.Name).SequenceEqual(["Recycle Bin"]), "starter names no app that only some PCs have");

// Sorting, with the starter rules.
var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
Found F(string name, string at = "", bool game = false, bool windows = false, int uses = 0) =>
    new(new() { Name = name, Target = name }, at) { Game = game, Windows = windows, Uses = uses };
Found[] pc =
[
    F("Visual Studio Code", uses: 9), F("Blender 5.3"), F("Roblox Player", uses: 30), F("Hollow Knight", game: true), F("Odd Game", @"D:\steamapps\common\Odd\odd.exe"),
    F("Discord", uses: 20), F("DISCORD "), F("Excel"), F("Access", @"C:\Program Files\Microsoft Office\root\MSACCESS.EXE"), F("Adobe Acrobat"), F("WinRAR", uses: 1),
    F("Claude"), F("Proton VPN"), F("My Own Tool", home + "/x.exe"), F("Character Map", @"C:\Windows\System32\charmap.exe", windows: true, uses: 99),
    F("Wallpaper Engine", game: true), F("Uninstall Blender"), F("VLC media player"), F("VLC media player skinned"), F("Decoder"),
    F("Settings", @"C:\Program Files\TortoiseSVN\bin\p.exe"), F("Settings", windows: true),
];
var o = c.Organize(pc);
string In(string category) => string.Join(", ", o.Single(x => x.Category.Name.StartsWith(category)).Apps.Select(a => a.Name));
Check(In("FAV") == "Recycle Bin, Roblox Player, Discord, Visual Studio Code", $"favourites are the most used apps: {In("FAV")}");
Check(In("DEV") == "Blender 5.3, Settings, Visual Studio Code", $"dev: {In("DEV")}");
Check(In("GAM") == "Hollow Knight, Odd Game, Roblox Player", $"games: {In("GAM")}");
Check(In("WEB") == "Discord, VLC media player", $"web, chat and media: {In("WEB")}");
Check(In("OFF") == "Access, Adobe Acrobat, Excel", $"office: {In("OFF")}");
Check(In("AI") == "Claude, Decoder, My Own Tool, Proton VPN, Wallpaper Engine, WinRAR", $"everything else: {In("AI")}");
Check(In("WINDOWS") == "Character Map, Settings", "Windows' own tools stay together");
var pinned = Catalog.Parse("""{ "scan": true, "categories": [ { "name": "A", "match": ["*"], "apps": [ { "name": "claude", "icon": "x.png" } ] } ] }""").Organize([F("Claude"), F("Zed")]);
Check(pinned[0].Apps.Select(a => a.Name).SequenceEqual(["claude", "Zed"]) && pinned[0].Apps[0].Icon == "x.png", "an app listed by hand replaces the scanned one");

var (games, win) = (c.Categories.Single(x => x.Filter == "Games"), c.Categories.Single(x => x.Quiet));
Check(Catalog.Matches(games, "Roblox Studio", "All", " STUDIO "), "search ignores case and spaces");
Check(Catalog.Matches(games, "Steam", "Games", "") && !Catalog.Matches(games, "Steam", "Dev", ""), "tabs filter by category");
Check(!Catalog.Matches(win, "Paint", "All", "") && Catalog.Matches(win, "Paint", "All", "pai") && Catalog.Matches(win, "Paint", "Tools", ""), "Windows' own tools wait for a search or their tab");

Check(Scan.Rot13(@"{6Q809377}\Fcbgvsl.rkr") == @"{6D809377}\Spotify.exe", "usage names are readable");
Check(Scan.ProcessOf(@"C:\Update.exe", "--processStart Discord.exe") == "Discord.exe" && Scan.ProcessOf("a.jar", "") == null, "the real program behind an updater");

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

    var apps = Directory.CreateDirectory(Path.Combine(dir, "steamapps")).FullName;
    var game = Directory.CreateDirectory(Path.Combine(apps, "common", "HK")).FullName;
    File.WriteAllText(Path.Combine(game, "UnityCrashHandler64.exe"), "much larger than the game");
    File.WriteAllText(Path.Combine(game, "hk.exe"), "game");
    File.WriteAllText(Path.Combine(apps, "libraryfolders.vdf"), $"\"libraryfolders\" {{ \"0\" {{ \"path\" \"{dir.Replace("\\", "\\\\")}\" }} \"1\" {{ \"path\" \"/gone\" }} }}");
    File.WriteAllText(Path.Combine(apps, "appmanifest_1.acf"), "\"AppState\" { \"appid\" \"367520\" \"name\" \"Hollow Knight\" \"StateFlags\" \"4\" \"installdir\" \"HK\" }");
    File.WriteAllText(Path.Combine(apps, "appmanifest_2.acf"), "\"AppState\" { \"appid\" \"2\" \"name\" \"Half Downloaded\" \"StateFlags\" \"1026\" \"installdir\" \"X\" }");
    var steam = Scan.Steam(dir);
    Check(steam.Count == 1 && steam[0].App is { Name: "Hollow Knight", Target: "steam://rungameid/367520" } g && g.Icon == Path.Combine(game, "hk.exe"), "installed Steam games");

    File.WriteAllText(Path.Combine(dir, "a.item"), """{ "AppName": "Abc", "MainGameAppName": "Abc", "DisplayName": "Some Game", "InstallLocation": "/g", "LaunchExecutable": "b.exe", "bIsIncompleteInstall": false }""");
    File.WriteAllText(Path.Combine(dir, "b.item"), """{ "AppName": "Dlc", "MainGameAppName": "Abc", "DisplayName": "Add-on" }""");
    File.WriteAllText(Path.Combine(dir, "c.item"), "broken");
    Check(Scan.Epic(dir).Select(f => f.App.Name).SequenceEqual(["Some Game"]), "installed Epic games, without add-ons");
}
finally { Directory.Delete(dir, true); }

// Sums, in a country with a decimal point and in one with a decimal comma.
string Says(string text) => Sum.Of(text) is { } v ? Sum.Show(v) : "-";
void Sums(string country, params (string Text, string Result)[] all)
{
    System.Globalization.CultureInfo.CurrentCulture = new(country);
    var wrong = all.Where(s => Says(s.Text) != s.Result).Select(s => $"{s.Text} gave {Says(s.Text)}, not {s.Result}").ToList();
    Check(wrong.Count == 0, $"sums in {country}: {(wrong.Count == 0 ? $"all {all.Length}" : string.Join("; ", wrong))}");
}
Sums("en-US", ("2+2*2", "6"), ("(2+2)*2", "8"), ("0.1+0.2", "0.3"), ("10/4", "2.5"), ("2^10", "1024"), ("2^3^2", "512"), ("-2^2", "-4"), ("-3+5", "2"), ("2*-3", "-6"), ("200*15%", "30"),
    ("1,000*3", "3000"), ("50000*50000", "2500000000"), ("sqrt(2)^2", "2"), ("2*pi", "6.2831853072"), ("7 \u00D7 6", "42"), ("9 \u00F7 3", "3"), (".5+.5", "1"), ("1e3+1", "-"),
    ("1/0", "-"), ("7", "-"), ("-7", "-"), ("7-Zip", "-"), ("3D-Coat", "-"), ("(2+3", "-"), ("2+", "-"), ("2 3", "-"), ("", "-"), ("+", "-"), ("()", "-"), ("notepad++", "-"), ("pi", "-"), (new string('(', 900), "-"), (new string('-', 90000) + "1", "-"));
Sums("de-DE", ("2,5*2", "5"), ("10/4", "2,5"), ("1,5+1.5", "3"));
