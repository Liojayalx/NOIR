using System.Globalization;
using System.Text.RegularExpressions;

namespace NoirLaunch;

/// <summary>Works out sums typed into the search: + - * / ^ %, brackets, sqrt and pi.</summary>
public static class Sum
{
    /// <summary>What it comes to, or null if the text is not a sum.</summary>
    public static double? Of(string text)
    {
        // Longer than anyone types. Every bracket and sign goes one call deeper, and too many would end the program.
        if (text.Length > 500) return null;
        text = Regex.Replace(Plain(text), @"\s+", "").ToLowerInvariant().Replace('\u00D7', '*').Replace('\u00F7', '/').Replace('\u2212', '-');
        if (!Regex.IsMatch(text, @"\d|pi") || !Regex.IsMatch(text, @"[-+*/^%(]") || Regex.IsMatch(text, @"\A-[\d.]+\z")) return null;
        int at = 0;
        try { return Add(text, ref at) is var v && at == text.Length && double.IsFinite(v) ? v : null; }
        catch (FormatException) { return null; }
    }

    /// <summary>Numbers as programs write them. In "1,000" the comma only groups digits, unless this is a country where it starts the decimals.</summary>
    public static string Plain(string text)
    {
        var decimals = CultureInfo.CurrentCulture.NumberFormat.NumberDecimalSeparator == ",";
        return Regex.Replace(text, decimals ? "," : @",(?=\d{3}(?!\d))", decimals ? "." : "");
    }

    public static string Show(double v) => Math.Round(v, 10).ToString("G12", CultureInfo.CurrentCulture);

    static bool Take(string s, ref int at, char c)
    {
        if (at >= s.Length || s[at] != c) return false;
        at++;
        return true;
    }

    static double Add(string s, ref int at)
    {
        for (var v = Multiply(s, ref at); ;)
            if (Take(s, ref at, '+')) v += Multiply(s, ref at);
            else if (Take(s, ref at, '-')) v -= Multiply(s, ref at);
            else return v;
    }

    static double Multiply(string s, ref int at)
    {
        for (var v = Signed(s, ref at); ;)
            if (Take(s, ref at, '*')) v *= Signed(s, ref at);
            else if (Take(s, ref at, '/')) v /= Signed(s, ref at);
            else return v;
    }

    static double Signed(string s, ref int at)
    {
        if (Take(s, ref at, '-')) return -Signed(s, ref at);
        if (Take(s, ref at, '+')) return Signed(s, ref at);
        var v = Value(s, ref at);
        while (Take(s, ref at, '%')) v /= 100;
        return Take(s, ref at, '^') ? Math.Pow(v, Signed(s, ref at)) : v;
    }

    static double Value(string s, ref int at)
    {
        bool root = string.CompareOrdinal(s, at, "sqrt(", 0, 5) == 0;
        if (root) at += 4;
        if (Take(s, ref at, '('))
        {
            var v = Add(s, ref at);
            if (!Take(s, ref at, ')')) throw new FormatException();
            return root ? Math.Sqrt(v) : v;
        }
        if (string.CompareOrdinal(s, at, "pi", 0, 2) == 0)
        {
            at += 2;
            return Math.PI;
        }
        var number = Regex.Match(s[at..], @"\A(\d+\.?\d*|\.\d+)").Value;
        at += number.Length;
        return double.Parse(number, CultureInfo.InvariantCulture);
    }
}
