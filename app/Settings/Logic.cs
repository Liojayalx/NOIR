using System.Text.RegularExpressions;

namespace NoirSettings;

/// <summary>Rules that need no Windows to run, so the tests can check them anywhere.</summary>
public static class Logic
{
    /// <summary>What Windows accepts: 1 to 15 letters, digits and hyphens, not only digits. Also keeps a name safe inside a command.</summary>
    public static bool ValidPcName(string name) =>
        Regex.IsMatch(name, @"\A[A-Za-z0-9](?:[A-Za-z0-9-]{0,13}[A-Za-z0-9])?\z") && !name.All(char.IsAsciiDigit);

    /// <summary>Splits an UninstallString from the registry, which may or may not have quotes, into program and arguments.</summary>
    public static (string File, string Args) SplitCommand(string command)
    {
        command = Environment.ExpandEnvironmentVariables(command.Trim());
        var m = Regex.Match(command, @"\A""([^""]+)""\s*(.*)\z");
        if (!m.Success) m = Regex.Match(command, @"\A(.+?\.exe)(?:\s+(.*))?\z", RegexOptions.IgnoreCase);
        if (!m.Success) return (command, "");
        var (file, args) = (m.Groups[1].Value, m.Groups[2].Value);
        // Windows Installer entries often say "repair or change" (/I) where the button says uninstall.
        if (Regex.IsMatch(file, @"msiexec(\.exe)?\z", RegexOptions.IgnoreCase)) args = Regex.Replace(args, @"/I\s*(?=\{)", "/X", RegexOptions.IgnoreCase);
        return (file, args);
    }

    /// <summary>A PowerShell string that means exactly this text. PowerShell also accepts curly quotes, so those are doubled too.</summary>
    public static string Quote(string text) => "'" + Regex.Replace(text, "['\u2018\u2019\u201A\u201B]", "$0$0") + "'";

    public static bool IsAddress(string text) => System.Net.IPAddress.TryParse(text, out var a) && a.ToString() == text;

    /// <summary>
    /// Night light is stored as a small packed record. Byte 18 says whether it is on; when it is, two more bytes follow at 23.
    /// Null when the record does not look the way it should, so a future Windows is left alone.
    /// </summary>
    public static bool? NightLight(byte[]? data) => data is { Length: > 24 } ? data[18] switch { 0x15 => true, 0x13 => false, _ => null } : null;
    public static byte[] NightLight(byte[] data, bool on)
    {
        if (NightLight(data) is not { } was || was == on) return data;
        List<byte> next = [.. data];
        next[18] = (byte)(on ? 0x15 : 0x13);
        if (on) next.InsertRange(23, [0x10, 0]);
        else next.RemoveRange(23, 2);
        for (int i = 10; i < 15; i++) // The time stamp: only a newer record is taken over.
            if (next[i] != 0xFF)
            {
                next[i]++;
                break;
            }
        return [.. next];
    }

    /// <summary>Every word typed must appear somewhere in the setting's name, description or page.</summary>
    public static bool Matches(string search, params string[] texts) =>
        search.Split(' ', StringSplitOptions.RemoveEmptyEntries).All(w => texts.Any(t => t.Contains(w, StringComparison.OrdinalIgnoreCase)));

    public static string Size(double bytes)
    {
        string[] units = ["B", "KB", "MB", "GB", "TB"];
        int u = 0;
        for (; bytes >= 1000 && u < 4; u++) bytes /= 1024;
        return $"{bytes.ToString(u < 3 || bytes >= 100 ? "0" : "0.#")} {units[u]}";
    }

    public static string Speed(double bytesPerSecond)
    {
        double bits = bytesPerSecond * 8;
        return bits >= 1e6 ? $"{bits / 1e6:0.0} Mbps" : $"{bits / 1e3:0} Kbps";
    }

    public static string Greeting(int hour) => hour switch { >= 5 and < 12 => "Good Morning", >= 12 and < 18 => "Good Afternoon", _ => "Good Evening" };

    /// <summary>Screen and sleep timeouts in minutes, 0 for never, with the current one added if it is unusual.</summary>
    public static List<int> Timeouts(int current) =>
        new[] { 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120, 180, 240, 300, 0, current }.Distinct().OrderBy(m => m == 0 ? int.MaxValue : m).ToList();

    public static string Minutes(int m) => m switch { 0 => "Never", 1 => "1 minute", < 60 => $"{m} minutes", 60 => "1 hour", _ when m % 60 == 0 => $"{m / 60} hours", _ => $"{m} minutes" };
}
