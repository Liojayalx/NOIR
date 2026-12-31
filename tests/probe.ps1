param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
$src = Get-Content tests\recover.ps1 -Raw
Add-Type ([regex]::Match($src, '(?s)\$helper = @"\r?\n(.*?)\r?\n"@').Groups[1].Value)
Add-Type 'using System; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices; public static class T { [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr h); [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k); static string Name(IntPtr h) { var a = new StringBuilder(99); var b = new StringBuilder(99); GetClassName(h, a, 99); GetWindowText(h, b, 99); return a + "/" + b; } public static string Follow(IntPtr drawer, int ms) { var t = Stopwatch.StartNew(); var old = ""; var all = ""; while (t.ElapsedMilliseconds < ms) { var held = ""; for (int i = 8; i < 255; i++) if (GetAsyncKeyState(i) < 0) held += " " + i.ToString("X"); var now = "drawer " + IsWindowVisible(drawer) + " hung " + IsHungAppWindow(drawer) + " front " + Name(GetForegroundWindow()) + " held" + held; if (now != old) { all += "\n   +" + t.ElapsedMilliseconds + " " + now; old = now; } System.Threading.Thread.Sleep(10); } return all; } }'
$none = [IntPtr]::Zero; $any = [NullString]::Value; $bad = 0
Start-Process $Exe; Start-Sleep 12
$file = "$env:TEMP\noir-hook.txt"; function Log { "[" + ((Get-Content $file -ErrorAction Ignore) -join "; ") + "]" }
$drawer = [R]::FindWindowEx($none, $none, $any, "NOIR // LAUNCH")
Write-Output "at the start $(Log)"
1..40 | ForEach-Object { [R]::Press(0x87); Start-Sleep -Milliseconds (Get-Random -Maximum 700) }
[R]::Press(0x5B); Start-Sleep 2; $a = [R]::IsWindowVisible($drawer); [R]::Press(0x5B); Start-Sleep 2; $b = [R]::IsWindowVisible($drawer)
Write-Output "::notice title=probe::40 keys: drawer opened $a, closed $(-not $b); repairs without need: $(Log)"
[R]::Press(0x86); Start-Sleep 2
Write-Output "::notice title=probe::hook dropped: $(Log)"
[R]::Press(0x87); Start-Sleep 2
[R]::Press(0x5B); Write-Output ([T]::Follow($drawer, 2500))
Write-Output "::notice title=probe::after one key and 2 s, Win opens the drawer: $([R]::IsWindowVisible($drawer)) $(Log)"
Start-Process $Exe exit; Start-Sleep 3
