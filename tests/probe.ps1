# Temporary: who sends ImmersiveColorSet again and again after a game changed the resolution?
param([switch]$Without)
$ErrorActionPreference = "Stop"
$src = [IO.File]::ReadAllText("$pwd\tests\game.ps1"); $i = $src.IndexOf("using System;"); $code = $src.Substring($i, $src.IndexOf("`n`"@", $i) - $i)
$code = $code.Replace('What += " " + w + (', 'What += " " + (Environment.TickCount - T0) + "/" + w + (').Replace('public static volatile string What = "";', 'public static volatile string What = ""; public static int T0;')
# While a message is being answered its sender still waits, and Windows can say for which window.
$code = $code.Replace('static IntPtr On(IntPtr h, int m, IntPtr w, IntPtr l) { if (m == 0x1A) { Told++;', @'
[DllImport("user32.dll")] static extern IntPtr GetSendMessageReceiver(int thread);
  static string Sender(IntPtr h) { var found = ""; foreach (var p in Process.GetProcesses()) { try { foreach (ProcessThread t in p.Threads) if (GetSendMessageReceiver(t.Id) == h) found += p.ProcessName + ":" + p.Id + "/" + t.Id + " "; } catch { } } return found.Trim(); }
  static IntPtr On(IntPtr h, int m, IntPtr w, IntPtr l) { if (m == 0x1A) { Told++; What += " {" + Sender(h) + "}";
'@)
Add-Type $code
$P = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"; $D = "HKCU:\Software\Microsoft\Windows\DWM"; $A = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"
function State {
  $p = Get-ItemProperty $P -ErrorAction Ignore; $d = Get-ItemProperty $D -ErrorAction Ignore; $a = Get-ItemProperty $A -ErrorAction Ignore
  "explorer $((Get-Process explorer -ErrorAction Ignore | Sort-Object Id | ForEach-Object Id) -join ',') | $((Get-Process NOIR, noir-shell, WerFault, sihost, ShellExperienceHost, StartMenuExperienceHost, SearchApp, SystemSettings -ErrorAction Ignore | Sort-Object ProcessName, Id | ForEach-Object { "$($_.ProcessName):$($_.Id)" }) -join ',') | light $($p.AppsUseLightTheme)$($p.SystemUsesLightTheme) prevalence $($d.ColorPrevalence) accent $('{0:x}' -f $d.AccentColor) inactive $('{0:x}' -f $d.AccentColorInactive) colorization $('{0:x}' -f $d.ColorizationColor) menu $('{0:x}' -f $a.AccentColorMenu)"
}
function Total($name) { $sum = 0; Get-Process $name -ErrorAction Ignore | ForEach-Object { $sum += $_.TotalProcessorTime.TotalMilliseconds }; $sum }
function Used($name, $seconds) { $a = Total $name; Start-Sleep $seconds; ((Total $name) - $a) / $seconds }
$last = ""; $t0 = [Diagnostics.Stopwatch]::StartNew()
function Watch($ms) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $busy = 0
  while ($t.ElapsedMilliseconds -lt $ms) {
    $s = State; if ($s -ne $script:last) { "  $([Environment]::TickCount - [G]::T0) ms state: $s"; $script:last = $s }
    if ([G]::What) { $w = [G]::What; [G]::What = ""; "  MESSAGE$w" }
    $now = Total "SearchApp", "RuntimeBroker", "ShellExperienceHost", "StartMenuExperienceHost"; if ($now - $script:was -gt 120) { "  $([Environment]::TickCount - [G]::T0) ms busy: Windows' own panels used $([int]($now - $script:was)) ms" }; $script:was = $now
    Start-Sleep -Milliseconds 200
  }
}
"machine up for $([int]((Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalSeconds) s"; [G]::T0 = [Environment]::TickCount; $was = Total "SearchApp", "RuntimeBroker", "ShellExperienceHost", "StartMenuExperienceHost"
"-- start"; if (-not $Without) { Start-Process out\NOIR.exe; Start-Sleep 5; for ($i = 0; $i -lt 10 -and (Used "NOIR" 2) -gt 1; $i++) { } } else { Start-Sleep 15 }
$game = [G]::Game(); Watch 2000; [G]::Front($game); "-- resolution $([G]::Resolution(1280, 720)) at $([Environment]::TickCount - [G]::T0) ms"; Watch 100000
"-- total $([G]::Told)"; [void][G]::Resolution(0, 0); Watch 2000
if (-not $Without) { "-- exit at $([Environment]::TickCount - [G]::T0) ms"; Start-Process out\NOIR.exe exit; Watch 5000 }
