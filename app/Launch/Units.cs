using System.Globalization;
using System.Text.RegularExpressions;

namespace NoirLaunch;

/// <summary>Turns "10 km in miles", "5'11\" in cm", "72 f in c" or "255 in hex" into the other unit.</summary>
public static class Units
{
    // Kind, then each unit: how many of the kind's plain unit it is, and what it is called.
    static readonly Dictionary<string, (string Kind, double Size)> all = Read("""
        length|1 m meter meters metre metres|0.001 mm millimeter millimeters millimetre millimetres|0.01 cm centimeter centimeters centimetre centimetres|0.1 dm decimeter decimeters|1000 km kilometer kilometers kilometre kilometres|1e-6 um µm micron microns micrometer micrometers|1e-9 nm nanometer nanometers|0.0254 in inch inches|0.3048 ft foot feet|0.9144 yd yard yards|1609.344 mi mile miles|1852 nmi|149597870700 au|9.4607304725808e15 ly lightyear lightyears|3.0856775814913673e16 pc parsec parsecs|1.8288 fathom fathoms|201.168 furlong furlongs
        weight|1 g gram grams gramme grammes|0.001 mg milligram milligrams|1e-6 ug µg microgram micrograms|1000 kg kilo kilos kilogram kilograms|1e6 t tonne tonnes|28.349523125 oz ounce ounces|453.59237 lb lbs pound pounds|6350.29318 st stone stones|907184.74 ton tons|0.2 ct carat carats|0.06479891 gr grain grains
        volume|1 l liter liters litre litres|0.001 ml milliliter milliliters millilitre millilitres|0.01 cl centiliter centiliters|0.1 dl deciliter deciliters|1000 m3 m³|0.001 cm3 cm³ cc|100 hl hectoliter hectoliters|0.00492892159375 tsp teaspoon teaspoons|0.01478676478125 tbsp tablespoon tablespoons|0.0295735295625 floz|0.2365882365 cup cups|0.473176473 pt pint pints|0.946352946 qt quart quarts|3.785411784 gal gallon gallons|4.54609 ukgal|0.56826125 ukpt|28.316846592 ft3 ft³ cuft|0.016387064 in3 in³ cuin|158.987294928 bbl barrel barrels
        area|1 m2 m² sqm|1e-6 mm2 mm²|1e-4 cm2 cm²|1e6 km2 km²|1e4 ha hectare hectares|4046.8564224 ac acre acres|0.09290304 ft2 ft² sqft|0.00064516 in2 in² sqin|0.83612736 yd2 yd² sqyd|2589988.110336 mi2 mi² sqmi
        speed|1 m/s mps|0.2777777777777778 km/h kmh kph|0.44704 mph|0.5144444444444445 kn knot knots|0.3048 ft/s fps|340.29 mach
        time|1 s sec second seconds|0.001 ms millisecond milliseconds|1e-6 us µs microsecond microseconds|1e-9 ns nanosecond nanoseconds|60 min mins minute minutes|3600 h hr hrs hour hours|86400 d day days|604800 wk week weeks|1209600 fortnight fortnights|2629746 month months|31556952 y yr year years|315569520 decade decades|3155695200 century centuries
        data|1 b byte bytes|0.125 bit bits|1e3 kb kilobyte kilobytes|1e6 mb megabyte megabytes|1e9 gb gigabyte gigabytes|1e12 tb terabyte terabytes|1e15 pb petabyte petabytes|1024 kib|1048576 mib|1073741824 gib|1099511627776 tib|125 kbit kilobit kilobits|125000 mbit megabit megabits|1.25e8 gbit gigabit gigabits
        data speed|1 b/s|0.125 bps bit/s|125 kbps kbit/s|125000 mbps mbit/s|1.25e8 gbps gbit/s|1e3 kb/s|1e6 mb/s|1e9 gb/s
        energy|1 j joule joules|1e3 kj kilojoule kilojoules|4.184 cal calorie calories|4184 kcal|3600 wh|3.6e6 kwh|1055.05585262 btu|1.602176634e-19 ev
        power|1 w watt watts|1e3 kw kilowatt kilowatts|1e6 mw megawatt megawatts|745.6998715822702 hp horsepower|735.49875 ps
        pressure|1 pa pascal pascals|100 hpa mbar millibar|1e3 kpa|1e6 mpa|1e5 bar bars|6894.757293168361 psi|101325 atm atmosphere atmospheres|133.322387415 mmhg torr
        angle|1 deg degree degrees °|57.29577951308232 rad radian radians|0.9 grad grads gon|360 turn turns|0.016666666666666666 arcmin|0.0002777777777777778 arcsec
        frequency|1 hz hertz|1e3 khz|1e6 mhz|1e9 ghz|0.016666666666666666 rpm
        temperature|1 k kelvin|1 c °c celsius|1 f °f fahrenheit
        fuel|1 km/l kmpl|1 l/100km|0.42514370743 mpg|0.35400618997 ukmpg
        """);

    static Dictionary<string, (string, double)> Read(string table) => table.Split('\n').Select(l => l.Trim().Split('|'))
        .SelectMany(l => l[1..].Select(u => u.Split(' ')).SelectMany(u => u[1..].Select(name => (name, (l[0], double.Parse(u[0], CultureInfo.InvariantCulture)))))).ToDictionary(u => u.name, u => u.Item2);

    const string Number = @"[-+]?(?:\d[\d.,]*|[.,]\d+)";

    /// <summary>The number to show and its unit, or null if the text asks for nothing of the kind.</summary>
    public static (string Value, string Unit)? Of(string text)
    {
        if (text.Length > 100 || !Regex.IsMatch(text, " (in|to|as|into) ", RegexOptions.IgnoreCase) || Regex.Match(Plain(text), @"\A(?:convert )?(.+?) (?:in|to|as|into) (\S+)\z") is not { Success: true } m) return null;
        var (from, to) = (m.Groups[1].Value, m.Groups[2].Value);
        if (Base(from, to) is { } digits) return (digits, "");
        if (!all.TryGetValue(to, out var goal)) return null;
        // One amount, or two as in "5 ft 11 in". Without a number it is one of them.
        var parts = Regex.Match(from, $@"\A(?:({Number}) ?)?([^\d\s.,+-]\S*)(?: ({Number}) ?([^\d\s.,+-]\S*))?\z");
        if (!parts.Success) return null;
        double sum = 0;
        for (int i = 1; i <= 3; i += 2)
        {
            if (i == 3 && !parts.Groups[4].Success) break;
            double v = 1;
            if (!all.TryGetValue(parts.Groups[i + 1].Value, out var unit) || unit.Kind != goal.Kind) return null;
            if (parts.Groups[i].Success && !double.TryParse(Sum.Plain(parts.Groups[i].Value), NumberStyles.Float, CultureInfo.InvariantCulture, out v)) return null;
            sum += There(v, parts.Groups[i + 1].Value, unit.Size);
        }
        var result = Back(sum, to, goal.Size);
        return double.IsFinite(result) ? (Show(result), to) : null;
    }

    /// <summary>"timer 10 min" or "1 h 30 min timer". Plain numbers are minutes.</summary>
    public static (string Name, TimeSpan Time)? Timer(string text)
    {
        if (text.Length > 100 || Regex.Match(text.Trim(), @"\A(?:(?:set a )?timer (?:for )?(.+)|(.+) timer)\z", RegexOptions.IgnoreCase) is not { Success: true } m) return null;
        var name = m.Groups[1].Value + m.Groups[2].Value;
        if (double.TryParse(name, out _)) name += " min";
        var spelled = Regex.Replace(Regex.Replace(name, @"(\p{L})(\d)", "$1 $2"), @"(?<=\d ?)m\b", "min", RegexOptions.IgnoreCase); // 1h30m
        // Up to a day, as it ends with NOIR.
        return Of(spelled + " in s") is var (seconds, _) && double.TryParse(seconds, out var s) && s is >= 1 and <= 86400 ? (name, TimeSpan.FromSeconds(s)) : null;
    }

    /// <summary>Small letters, single spaces, and each unit as one word.</summary>
    static string Plain(string text)
    {
        text = Regex.Replace(text.Trim().TrimEnd('?', '=').ToLowerInvariant().Replace('\u03BC', '\u00B5'), @"\s+", " ");
        text = Regex.Replace(text, @"(\d) ?(?:'|\u2019) ?(\d[\d.,]*)(?: ?(?:""|''|\u201D))?", "$1 ft $2 in"); // 5'11"
        text = Regex.Replace(text, @"(\d) ?(?:""|\u201D)", "$1 in");
        text = Regex.Replace(text, @"(\d) ?(?:'|\u2019)", "$1 ft");
        foreach (var (many, one) in new[]
        {
            (@"(?:fl\.? ?oz|fluid ounces?)", "floz"), (@"(?:uk|imperial) (?:gallons?|gal)", "ukgal"), (@"us (?:gallons?|gal)", "gal"), (@"(?:uk|imperial) (?:pints?|pt)", "ukpt"), (@"(?:uk|imperial) mpg", "ukmpg"),
            (@"nautical miles?", "nmi"), (@"light years?", "lightyears"), (@"miles? per hour", "mph"), (@"(?:km|kilomet(?:er|re)s?) per hour", "km/h"), (@"met(?:er|re)s? per second", "m/s"), (@"liters? per 100 ?km", "l/100km"), (@"miles? per gallon", "mpg"),
            (@"metric tons?", "tonnes"), (@"(?:deg(?:rees?)?|\u00B0) ?(c|f)(?:elsius|ahrenheit)?\b", "$1"),
        }) text = Regex.Replace(text, $@"(?<![\p{{L}}])(?:{many})(?![\p{{L}}])", one);
        // "square feet" is sqft, "cubic meters" m3.
        text = Regex.Replace(text, @"\b(?:square|sq\.?) (\p{L}+)", u => all.TryGetValue(u.Groups[1].Value, out _) ? Short(u.Groups[1].Value) + "2" : u.Value);
        return Regex.Replace(text, @"\b(?:cubic|cu\.?) (\p{L}+)", u => all.TryGetValue(u.Groups[1].Value, out _) ? Short(u.Groups[1].Value) + "3" : u.Value);
    }

    static string Short(string unit) => all.First(u => u.Value == all[unit]).Key;

    // Temperatures start elsewhere, and litres per 100 km run the other way.
    static double There(double v, string unit, double size) => unit switch
    {
        "c" or "°c" or "celsius" => v + 273.15,
        "f" or "°f" or "fahrenheit" => (v + 459.67) * 5 / 9,
        "l/100km" => 100 / v,
        _ => v * size,
    };

    static double Back(double v, string unit, double size) => unit switch
    {
        "c" or "°c" or "celsius" => v - 273.15,
        "f" or "°f" or "fahrenheit" => v * 9 / 5 - 459.67,
        "l/100km" => 100 / v,
        _ => v / size,
    };

    /// <summary>Seven digits that matter, and all of those before the point.</summary>
    static string Show(double v)
    {
        if (Math.Abs(v) is < 1e-6 and > 0 or > 1e15) return v.ToString("G7", CultureInfo.CurrentCulture);
        int digits = v == 0 ? 0 : Math.Clamp(6 - (int)Math.Floor(Math.Log10(Math.Abs(v))), 0, 15);
        return Math.Round(v, digits).ToString("0.###############", CultureInfo.CurrentCulture);
    }

    /// <summary>Whole numbers as programmers write them: 255, 0xff and 0b11111111.</summary>
    static string? Base(string from, string to)
    {
        int b = to switch { "hex" or "hexadecimal" => 16, "binary" or "bin" => 2, "octal" or "oct" => 8, "decimal" or "dec" => 10, _ => 0 };
        if (b == 0) return null;
        try
        {
            long v = from.StartsWith("0x") ? Convert.ToInt64(from[2..], 16) : from.StartsWith("0b") ? Convert.ToInt64(from[2..], 2) : from.StartsWith("0o") ? Convert.ToInt64(from[2..], 8)
                : long.Parse(from, NumberStyles.None, CultureInfo.InvariantCulture);
            return b switch { 16 => "0x", 2 => "0b", 8 => "0o", _ => "" } + Convert.ToString(v, b).ToUpperInvariant();
        }
        catch (Exception e) when (e is FormatException or OverflowException or ArgumentException) { return null; }
    }
}
