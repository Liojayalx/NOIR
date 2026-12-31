param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
$src = Get-Content tests\recover.ps1 -Raw
Add-Type ([regex]::Match($src, '(?s)\$helper = @"\r?\n(.*?)\r?\n"@').Groups[1].Value)
Add-Type 'using System; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices; public static class T { [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr h); [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k); static string Name(IntPtr h) { var a = new StringBuilder(99); var b = new StringBuilder(99); GetClassName(h, a, 99); GetWindowText(h, b, 99); return a + "/" + b; } public static string Follow(IntPtr drawer, int ms) { var t = Stopwatch.StartNew(); var old = ""; var all = ""; while (t.ElapsedMilliseconds < ms) { var held = ""; for (int i = 8; i < 255; i++) if (GetAsyncKeyState(i) < 0) held += " " + i.ToString("X"); var now = "drawer " + IsWindowVisible(drawer) + " hung " + IsHungAppWindow(drawer) + " front " + Name(GetForegroundWindow()) + " held" + held; if (now != old) { all += "\n   +" + t.ElapsedMilliseconds + " " + now; old = now; } System.Threading.Thread.Sleep(10); } return all; } }'
$none = [IntPtr]::Zero; $any = [NullString]::Value; $bad = 0
foreach ($round in 1..5) {
  Start-Process $Exe
  do { Start-Sleep -Milliseconds 200; $p = Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files) " } | Select-Object -First 1 } until ($p)
  Start-Sleep 3
  do { Start-Sleep -Milliseconds 200; $drawer = [R]::FindWindowEx($none, $none, $any, "NOIR // LAUNCH") } until ($drawer -ne $none)
  $h = (Get-Process -Id $p.ProcessId).Handle
  [void][R]::NtSuspendProcess($h); $t = [Diagnostics.Stopwatch]::StartNew()
  1..12 | ForEach-Object { if ($t.Elapsed.TotalSeconds -lt 8) { [R]::Press(0x87) } }
  [void][R]::NtResumeProcess($h); $stuck = $t.ElapsedMilliseconds
  Start-Sleep 2
  [R]::Press(0x5B); $log = [T]::Follow($drawer, 4000); $ok = [R]::IsWindowVisible($drawer)
  if (-not $ok) { $bad++ }
  Write-Output "ROUND $round stuck $stuck ms, opened $ok$log"
  if (-not $ok) { [R]::Press(0x5B); Write-Output "SECOND PRESS$([T]::Follow($drawer, 3000))" }
  Start-Process $Exe exit; Start-Sleep 5
}
Write-Output "::notice title=probe::$bad of 5 failed"
