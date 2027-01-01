# Temporary: who sends ImmersiveColorSet again and again after a game changed the resolution?
param([switch]$Without)
$ErrorActionPreference = "Stop"
$src = [IO.File]::ReadAllText("$pwd\tests\game.ps1"); $i = $src.IndexOf("using System;"); $code = $src.Substring($i, $src.IndexOf("`n`"@", $i) - $i)
$code = $code.Replace('What += " " + w + (', 'What += " " + (Environment.TickCount - T0) + "/" + w + (').Replace('public static volatile string What = "";', 'public static volatile string What = ""; public static int T0;')
Add-Type $code
$P = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"; $D = "HKCU:\Software\Microsoft\Windows\DWM"; $A = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"
function State {
  $e = (Get-Process explorer -ErrorAction Ignore | Sort-Object Id | ForEach-Object { "$($_.Id)$(if (-not $_.Responding) { '-hangs' })" }) -join ","
  $n = (Get-Process NOIR, noir-shell, WerFault, dwm, sihost, ShellExperienceHost, StartMenuExperienceHost, SearchApp, SystemSettings, ApplicationFrameHost -ErrorAction Ignore | Sort-Object ProcessName, Id | ForEach-Object { "$($_.ProcessName):$($_.Id)" }) -join ","
  $p = Get-ItemProperty $P -ErrorAction Ignore; $d = Get-ItemProperty $D -ErrorAction Ignore; $a = Get-ItemProperty $A -ErrorAction Ignore
  "explorer $e | $n | light $($p.AppsUseLightTheme)$($p.SystemUsesLightTheme) prevalence $($d.ColorPrevalence) accent $('{0:x}' -f $d.AccentColor) inactive $('{0:x}' -f $d.AccentColorInactive) colorization $('{0:x}' -f $d.ColorizationColor) menu $('{0:x}' -f $a.AccentColorMenu) start $('{0:x}' -f $a.StartColorMenu) auto $((Get-ItemProperty 'HKCU:\Control Panel\Desktop' -ErrorAction Ignore).AutoColorization)"
}
$last = ""
function Watch($ms) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt $ms) { $s = State; if ($s -ne $script:last) { "    $([Environment]::TickCount - [G]::T0) ms: $s"; $script:last = $s }; Start-Sleep -Milliseconds 120 } }
function Cpu { $r = @{}; Get-Process | ForEach-Object { try { $r["$($_.ProcessName):$($_.Id)"] = $_.TotalProcessorTime.TotalMilliseconds } catch { } }; $r }
function Used($name, $seconds) { $a = (Get-Process $name -ErrorAction Ignore | Measure-Object { $_.TotalProcessorTime.TotalMilliseconds } -Sum).Sum; Start-Sleep $seconds; ((Get-Process $name -ErrorAction Ignore | Measure-Object { $_.TotalProcessorTime.TotalMilliseconds } -Sum).Sum - $a) / $seconds }
$begin = Get-Date; "machine up for $([int]((Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalSeconds) s"; [G]::T0 = [Environment]::TickCount; State
$game = [IntPtr]::Zero
foreach ($trial in 1..3) {
  $script:last = ""; [G]::What = ""; [G]::T0 = [Environment]::TickCount
  if (-not $Without) { Start-Process out\NOIR.exe; Start-Sleep 5; for ($i = 0; $i -lt 10 -and (Used "NOIR" 2) -gt 1; $i++) { } } else { Start-Sleep 3 }
  if ($game -eq [IntPtr]::Zero) { $game = [G]::Game(); Start-Sleep 2; $other = [G]::Show(0x80, "", 300, 300, 200, 100); Start-Sleep 2 } else { [G]::Front($other); Start-Sleep 1 }
  [G]::Front($game); Start-Sleep 1
  $before = [G]::What; [G]::What = ""; [G]::T0 = [Environment]::TickCount; $told = [G]::Told; $cpu = Cpu
  $r = [G]::Resolution(1280, 720); $lines = @(Watch 2000); $first = [G]::Told - $told; $told = [G]::Told; $lines += @(Watch 8000); $more = [G]::Told - $told
  $now = Cpu; $busy = ($now.Keys | ForEach-Object { [pscustomobject]@{ Name = $_; Ms = [int]($now[$_] - $(if ($cpu.ContainsKey($_)) { $cpu[$_] } else { 0 })) } } | Sort-Object Ms -Descending | Select-Object -First 7 | ForEach-Object { "$($_.Name)=$($_.Ms)" }) -join " "
  "$(if ($more) { 'CAUGHT' } else { 'quiet' }) trial $trial`: result $r, $first at the switch, $more later. Before:$before. Messages:$([G]::What)"
  if ($more -or $first -ne 2 -or $trial -eq 1) { $lines; "    busy: $busy" }
  [void][G]::Resolution(0, 0); Start-Sleep 2
  if (-not $Without) { Start-Process out\NOIR.exe exit; Start-Sleep 4 }
}
Get-WinEvent -FilterHashtable @{ LogName = "Application", "System"; StartTime = $begin.AddMinutes(-3) } -ErrorAction Ignore | Where-Object { $_.ProviderName -match "Application Error|Application Hang|Windows Error|Winlogon|Dwm|Desktop Window" -or $_.Message -match "explorer.exe|noir" } | Select-Object -First 12 | ForEach-Object { "EVENT $($_.TimeCreated.ToString('HH:mm:ss')) $($_.ProviderName) $($_.Id): $(($_.Message -replace '\s+', ' ').Substring(0, [math]::Min(230, ($_.Message -replace '\s+', ' ').Length)))" }
