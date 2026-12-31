using NoirSettings;

static void Check(bool ok, string what)
{
    Console.WriteLine($"{(ok ? "ok  " : "FAIL")} {what}");
    if (!ok) Environment.ExitCode = 1;
}

Check(new[] { "NOIR", "Noir-PC", "a", "PC1", "ABCDEFGHIJKLMNO" }.All(Logic.ValidPcName), "good PC names");
Check(!new[] { "", "12345", "-PC", "PC-", "my pc", "ABCDEFGHIJKLMNOP", "a'; calc; '", "PC\n", "é" }.Any(Logic.ValidPcName), "bad PC names, commands included");

Check(Logic.SplitCommand("\"C:\\Program Files\\A B\\un.exe\" /S") == ("C:\\Program Files\\A B\\un.exe", "/S"), "quoted uninstaller");
Check(Logic.SplitCommand("C:\\Program Files\\A B\\un.exe --x \"y z\"") == ("C:\\Program Files\\A B\\un.exe", "--x \"y z\""), "uninstaller with spaces and no quotes");
Check(Logic.SplitCommand("MsiExec.exe /I{12-34}") == ("MsiExec.exe", "/X{12-34}"), "Windows Installer entries uninstall");
Check(Logic.SplitCommand("C:\\un.exe") == ("C:\\un.exe", "") && Logic.SplitCommand("rundll32 x") == ("rundll32 x", ""), "nothing to split");

Check(Logic.Matches("blue tooth", "Bluetooth") && Logic.Matches("dark apps", "Dark apps") && Logic.Matches("wifi devices", "wifi", "Devices") && !Logic.Matches("mouse wheel", "mouse"), "every word must match");
Check(Logic.Size(0) == "0 B" && Logic.Size(1536) == "2 KB" && Logic.Size(249_108_103_168) == "232 GB" && Logic.Size(1_649_267_441_664) == "1.5 TB", "sizes");
Check(Logic.Speed(125_000) == "1.0 Mbps" && Logic.Speed(1000) == "8 Kbps", "speeds");
Check(Logic.Greeting(4) == "Good Evening" && Logic.Greeting(5) == "Good Morning" && Logic.Greeting(12) == "Good Afternoon" && Logic.Greeting(18) == "Good Evening", "greeting");
Check(Logic.Timeouts(7) is var t && t.Contains(7) && t[^1] == 0 && Logic.Timeouts(10).Count == 16, "timeouts keep an unusual value and end with never");
Check(Logic.Minutes(0) == "Never" && Logic.Minutes(90) == "90 minutes" && Logic.Minutes(120) == "2 hours", "timeouts read well");

Check(Logic.Quote("it's \u2019x\u2019") == "'it''s \u2019\u2019x\u2019\u2019'", "text cannot leave its quotes in PowerShell");
Check(Logic.IsAddress("192.168.1.20") && Logic.IsAddress("fe80::1") && !Logic.IsAddress("192.168.1") && !Logic.IsAddress("1.1.1.1; calc"), "addresses");
byte[] off = [.. Enumerable.Range(0, 43).Select(i => (byte)(i == 18 ? 0x13 : i))], on = Logic.NightLight(off, true);
Check(Logic.NightLight(off) == false && Logic.NightLight(on) == true && on.Length == 45 && on[10] == 11, "night light on");
Check(Logic.NightLight(on, false) is var back && back.Length == 43 && back[10] == 12 && back[23..].SequenceEqual(off[23..]), "night light off again");
Check(Logic.NightLight(new byte[43]) == null && Logic.NightLight((byte[]?)null) == null, "unknown night light records are left alone");
