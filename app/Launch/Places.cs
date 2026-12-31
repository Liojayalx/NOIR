using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace NoirLaunch;

/// <summary>What time it is elsewhere: "time in tokyo", "london time", "3 pm in new york", "15:30 berlin in tokyo".</summary>
public static class Places
{
    public sealed record Place(string Name, string Country, string Zone, bool Capital)
    {
        public string Plain { get; } = Simple(Name);
        public string PlainCountry { get; } = Simple(Country);
    }

    public static readonly Lazy<List<Place>> All = new(() =>
    {
        using var file = new StreamReader(typeof(Places).Assembly.GetManifestResourceStream("places.txt")!);
        return [.. file.ReadToEnd().Split('\n').Where(l => l.Contains('\t')).Select(l => l.TrimEnd().Split('\t')).Select(p => new Place(p[0].TrimEnd('*'), p[1], p[2], p[0].EndsWith('*')))];
    });

    /// <summary>Small letters without accents, dots and dashes.</summary>
    static string Simple(string text)
    {
        text = string.Concat(text.Trim().ToLowerInvariant().Normalize(NormalizationForm.FormD).Where(c => CharUnicodeInfo.GetUnicodeCategory(c) != UnicodeCategory.NonSpacingMark));
        foreach (var (from, to) in new[] { ("ł", "l"), ("ø", "o"), ("ß", "ss"), ("æ", "ae"), ("đ", "d"), ("ı", "i"), ("\u2019", "'"), ("-", " ") }) text = text.Replace(from, to);
        return Regex.Replace(Regex.Replace(text, @"(?<!\d)\.|\.(?!\d)|,", ""), @"\s+", " ");
    }

    /// <summary>Each time that fits the text, and more about it. Nothing if the text does not ask for one.</summary>
    public static List<(string Time, string About)> Of(string text, DateTimeOffset now)
    {
        if (text.Length > 100) return [];
        text = Simple(text).TrimEnd('?', ' ');
        var m = Regex.Match(text, @"\A(?:(\d{1,2})(?:[:.](\d\d))? ?(am|pm)?|(noon)|(midnight))(?: (?:in )?(.+?))? (?:in|to) (.+)\z");
        if (!m.Success)
        {
            // Settings have "time" in their names too, so without "in" the whole name of the place has to be there.
            m = Regex.Match(text, @"\A(?:what )?time (?:is it )?(in |at )?(.+)\z|\A(.+) time\z");
            return m.Success ? Say(Find(m.Groups[2].Value + m.Groups[3].Value, m.Groups[1].Success), now) : [];
        }
        int hour = m.Groups[4].Success ? 12 : m.Groups[5].Success ? 0 : int.Parse(m.Groups[1].Value), minute = m.Groups[2].Success ? int.Parse(m.Groups[2].Value) : 0;
        if (m.Groups[3].Success && hour is < 1 or > 12 || hour > 23 || minute > 59) return [];
        if (m.Groups[3].Success) hour = hour % 12 + (m.Groups[3].Value == "pm" ? 12 : 0);
        var from = m.Groups[6].Success ? Find(m.Groups[6].Value, false).FirstOrDefault() : null;
        var zone = from == null ? null : Zone(from);
        if (m.Groups[6].Success && zone == null) return [];
        var day = (zone == null ? now : TimeZoneInfo.ConvertTime(now, zone)).Date.AddHours(hour).AddMinutes(minute);
        var when = new DateTimeOffset(day, zone?.GetUtcOffset(day) ?? now.Offset);
        if (from != null && m.Groups[7].Value is "here" or "my time" or "local time") return [($"{when.ToOffset(now.Offset):t} here", $"When it is {when:t} in {from!.Name}")];
        return Say(Find(m.Groups[7].Value, false), when, $"when it is {when:t} {(from == null ? "here" : "in " + from.Name)}");
    }

    /// <summary>The places of that name and the capital of a country called so, or, while it is still being typed, what begins like that.</summary>
    static List<Place> Find(string name, bool begins)
    {
        name = Regex.Replace(name, @"\Athe ", "") switch
        {
            "us" or "usa" or "america" => "united states",
            "uk" or "britain" or "great britain" => "united kingdom",
            "uae" or "emirates" => "united arab emirates",
            "holland" => "netherlands",
            "korea" => "south korea",
            "burma" => "myanmar",
            "czech republic" => "czechia",
            var n => n,
        };
        var fit = All.Value.Where(p => p.Plain == name || p.Capital && p.PlainCountry == name || name == $"{p.Plain} {p.PlainCountry}").ToList();
        if (fit.Count == 0 && begins && name.Length > 2) fit = All.Value.Where(p => p.Plain.StartsWith(name)).ToList();
        return fit.DistinctBy(p => (p.Zone, p.Country)).Take(3).ToList();
    }

    /// <summary>Null for a zone that this version of Windows does not know.</summary>
    public static TimeZoneInfo? Zone(Place p) => TimeZoneInfo.TryFindSystemTimeZoneById(p.Zone, out var zone) ? zone : null;

    static List<(string, string)> Say(List<Place> places, DateTimeOffset when, string? note = null)
    {
        var all = new List<(string, string)>();
        foreach (var p in places)
        {
            if (Zone(p) is not { } zone) continue;
            var there = TimeZoneInfo.ConvertTime(when, zone);
            var (gap, days) = (there.Offset - when.Offset, (there.Date - when.Date).Days);
            var far = gap.Duration();
            var hours = far.TotalHours == 1 ? "1 hour" : far.Minutes == 0 ? $"{far.TotalHours} hours" : $"{(int)far.TotalHours}:{far.Minutes:00} hours";
            var more = note ?? (gap == TimeSpan.Zero ? "the same as here" : $"{hours} {(gap > TimeSpan.Zero ? "ahead" : "behind")}");
            var day = days > 0 ? " • the next day" : days < 0 ? " • the day before" : note == null ? $" • {there:dddd}" : "";
            all.Add(($"{there:t} in {p.Name}", $"{p.Country}{day} • {more}"));
        }
        return all;
    }
}
