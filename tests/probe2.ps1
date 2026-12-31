param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
$src = Get-Content tests\recover.ps1 -Raw
Add-Type ([regex]::Match($src, '(?s)\$helper = @"\r?\n(.*?)\r?\n"@').Groups[1].Value)
Add-Type 'using System; using System.Text; using System.Runtime.InteropServices; public static class T { [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n); public static string Name(IntPtr h) { var a = new StringBuilder(99); var b = new StringBuilder(99); GetClassName(h, a, 99); GetWindowText(h, b, 99); return a + " / " + b; } [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k); public static string Held() { var s = ""; for (int i = 1; i < 255; i++) if (GetAsyncKeyState(i) < 0) s += " " + i.ToString("X"); return s; } }'
$none = [IntPtr]::Zero; $any = [NullString]::Value
Start-Process $Exe; Start-Sleep 12
$drawer = [R]::FindWindowEx($none, $none, $any, "NOIR // LAUNCH")
function Win($n) { foreach ($i in 1..$n) { [R]::Press(0x5B); foreach ($t in 1..4) { Start-Sleep -Milliseconds 400; Write-Output "press $i +$($t * 400): drawer $([R]::IsWindowVisible($drawer)) front $([T]::Name([R]::GetForegroundWindow())) held$([T]::Held())" } } }
Write-Output "--- before"; Win 4
$p = Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files) " } | Select-Object -First 1
$h = (Get-Process -Id $p.ProcessId).Handle
[void][R]::NtSuspendProcess($h); $t = [Diagnostics.Stopwatch]::StartNew()
1..12 | ForEach-Object { if ($t.Elapsed.TotalSeconds -lt 8) { [R]::Press(0x87) } }
[void][R]::NtResumeProcess($h); Write-Output "--- stuck for $($t.ElapsedMilliseconds) ms, held$([T]::Held())"
Start-Sleep 2; Win 5
Get-Process noir-shell | ForEach-Object { "$($_.Id) started $($_.StartTime)" }; "was $($p.ProcessId)"
