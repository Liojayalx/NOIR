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
Func<string, string> In = category => string.Join(", ", o.Single(x => x.Category.Name.StartsWith(category)).Apps.Select(a => a.Name));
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

// Names that no rule in apps.json has.
var more = c.Organize([F("ELDEN RING\u2122"), F("Clair Obscur: Expedition 33"), F("Rust"), F("KiCad 8.0"), F("MATLAB R2026b"), F("Vesktop"), F("Access 2024"), F("calibre - E-book management"), F("Control"), F("NVIDIA Control Panel"),
    F("Volume Control"), F("Control Center"), F("Line"), F("Line In Monitor"), F("RPG Maker MZ", game: true), F("Some New Game", game: true)]);
In = category => string.Join(", ", more.Single(x => x.Category.Name.StartsWith(category)).Apps.Select(a => a.Name));
Check(In("GAM") == "Clair Obscur: Expedition 33, Control, ELDEN RING\u2122, Rust, Some New Game", $"known games: {In("GAM")}");
Check(In("DEV") == "KiCad 8.0, MATLAB R2026b, RPG Maker MZ" && In("WEB") == "Line, Vesktop" && In("OFF") == "Access 2024, calibre - E-book management", $"other known apps: {In("DEV")} | {In("WEB")} | {In("OFF")}");
Check(In("AI") == "Control Center, Line In Monitor, NVIDIA Control Panel, Volume Control", $"a short name inside another says nothing: {In("AI")}");

// Sums, in a country with a decimal point and in one with a decimal comma. Then units.
void Answers(string what, string country, Func<string, string> says, params (string Text, string Result)[] all)
{
    System.Globalization.CultureInfo.CurrentCulture = new(country);
    var wrong = all.Where(s => says(s.Text) != s.Result).Select(s => $"{s.Text} gave {says(s.Text)}, not {s.Result}").ToList();
    Check(wrong.Count == 0, $"{what} in {country}: {(wrong.Count == 0 ? $"all {all.Length}" : string.Join("; ", wrong))}");
}
void Sums(string country, params (string, string)[] all) => Answers("sums", country, text => Sum.Of(text) is { } v ? Sum.Show(v) : "-", all);
void Converts(string country, params (string, string)[] all) => Answers("units", country, text => Units.Of(text) is var (value, unit) ? $"{value} {unit}".Trim() : "-", all);
Sums("en-US", ("2+2*2", "6"), ("(2+2)*2", "8"), ("0.1+0.2", "0.3"), ("10/4", "2.5"), ("2^10", "1024"), ("2^3^2", "512"), ("-2^2", "-4"), ("-3+5", "2"), ("2*-3", "-6"), ("200*15%", "30"),
    ("1,000*3", "3000"), ("50000*50000", "2500000000"), ("sqrt(2)^2", "2"), ("2*pi", "6.2831853072"), ("7 \u00D7 6", "42"), ("9 \u00F7 3", "3"), (".5+.5", "1"), ("1e3+1", "-"),
    ("1/0", "-"), ("7", "-"), ("-7", "-"), ("7-Zip", "-"), ("3D-Coat", "-"), ("(2+3", "-"), ("2+", "-"), ("2 3", "-"), ("", "-"), ("+", "-"), ("()", "-"), ("notepad++", "-"), ("pi", "-"), (new string('(', 900), "-"), (new string('-', 90000) + "1", "-"));
Sums("de-DE", ("2,5*2", "5"), ("10/4", "2,5"), ("1,5+1.5", "3"));
Converts("en-US", ("10 km in miles", "6.213712 miles"), ("10km to mi", "6.213712 mi"), ("1 mile in m", "1609.344 m"), ("5'11\" in cm", "180.34 cm"), ("5'11 in cm", "180.34 cm"), ("5 ft 11 in in cm", "180.34 cm"), ("180 cm in feet", "5.905512 feet"),
    ("72 f in c", "22.22222 c"), ("100 \u00B0C to \u00B0F", "212 f"), ("-40 celsius in fahrenheit", "-40 fahrenheit"), ("0 k in c", "-273.15 c"), ("30 mpg in l/100km", "7.840486 l/100km"), ("5 l/100km in km/l", "20 km/l"),
    ("1,500 m in km", "1.5 km"), ("1 tb in bytes", "1000000000000 bytes"), ("1 gib in mib", "1024 mib"), ("100 mbps in mb/s", "12.5 mb/s"), ("60 mph in km/h", "96.56064 km/h"), ("2 cups in ml", "473.1765 ml"), ("3 fl oz in ml", "88.72059 ml"),
    ("90 min in hours", "1.5 hours"), ("1 h 30 min in minutes", "90 minutes"), ("100 square feet in m2", "9.290304 m2"), ("2 cubic meters in liters", "2000 liters"), ("1 kwh in kj", "3600 kj"), ("km in miles", "0.6213712 miles"), ("5 in in mm", "127 mm"),
    ("10 stone in kg", "63.50293 kg"), ("1 light year in km", "9460730472581 km"), ("90 deg in rad", "1.570796 rad"), ("1 nm in ly", "1.057001E-25 ly"), ("255 in hex", "0xFF"), ("0xff to decimal", "255"), ("0b1010 in dec", "10"), ("10 to binary", "0b1010"),
    ("10 km in kg", "-"), ("10 km in", "-"), ("km", "-"), ("word in pdf", "-"), ("made in abyss", "-"), ("1.2.3 km in m", "-"), ("ff in hex", "-"), ("99999999999999999999 in hex", "-"), ("", "-"), (new string('1', 500) + " km in m", "-"));
Converts("de-DE", ("1,5 km in m", "1500 m"), ("10 km in miles", "6,213712 miles"));
Answers("timers", "en-US", text => Units.Timer(text) is var (name, time) ? $"{name} {time.TotalSeconds}" : "-", ("timer 10 min", "10 min 600"), ("Timer 1 h 30 min", "1 h 30 min 5400"), ("5 timer", "5 min 300"), ("timer 10m", "10m 600"), ("timer 1h30m", "1h30m 5400"), ("set a timer for 90 seconds", "90 seconds 90"),
    ("timer", "-"), ("timer 10 km", "-"), ("timer 3 days", "-"), ("egg timer", "-"), ("timer 0 s", "-"));

// The time elsewhere, seen from Berlin on an evening in winter.
System.Globalization.CultureInfo.CurrentCulture = new("de-DE");
var evening = new DateTimeOffset(2027, 1, 15, 21, 30, 0, TimeSpan.FromHours(1));
var unknown = Places.All.Value.Where(p => Places.Zone(p) == null).Select(p => p.Zone).Distinct().ToList();
Check(Places.All.Value.Count > 3400 && unknown.Count == 0, $"{Places.All.Value.Count} places, zones unknown here: {string.Join(", ", unknown)}");
string When(string text) => string.Join(" / ", Places.Of(text, evening).Select(p => $"{p.Time} ({p.About})"));
foreach (var (text, result) in new[]
{
    ("time in tokyo", "05:30 in Tokyo (Japan • the next day • 8 hours ahead)"), ("Tokyo time", "05:30 in Tokyo (Japan • the next day • 8 hours ahead)"), ("what time is it in Berlin?", "21:30 in Berlin (Germany • Freitag • the same as here)"), ("time in london", "20:30 in London (United Kingdom • Freitag • 1 hour behind) / 15:30 in London (Canada • Freitag • 6 hours behind)"),
    ("time in sao pau", "17:30 in S\u00E3o Paulo (Brazil • Freitag • 4 hours behind)"), ("time in nepal", "02:15 in Kathmandu (Nepal • the next day • 4:45 hours ahead)"), ("time in the uk", "20:30 in London (United Kingdom • Freitag • 1 hour behind)"),
    ("time in new york", "15:30 in New York (United States • Freitag • 6 hours behind)"), ("time in paris", "21:30 in Paris (France • Freitag • the same as here)"), ("time in st louis", "14:30 in St. Louis (United States • Freitag • 7 hours behind)"),
    ("3 pm london in tokyo", "00:00 in Tokyo (Japan • the next day • when it is 15:00 in London)"), ("9:15 est to cet", "15:15 in CET (Central European Time • Freitag • when it is 09:15 in EST)"), ("noon in new york", "06:00 in New York (United States • Freitag • when it is 12:00 here)"),
    ("8 am california in my time", "17:00 here (When it is 08:00 in California)"), ("time & language", ""), ("time zone", ""), ("time", ""), ("screen time", ""), ("10 km in miles", ""), ("25 london in paris", ""), ("13 pm london in paris", ""), ("time in xyzzy", ""), ("", ""),
}) Check(When(text) == result, $"{text}: {When(text)}{(When(text) == result ? "" : $", not {result}")}");
Check(Places.Of("time in victoria", evening).Count == 3 && Places.Of("time in georgia", evening).Count == 2, "places that share a name are all shown");
