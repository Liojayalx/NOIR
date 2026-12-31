# Opens every main page of the published app on real Windows, flips every switch there and back, and checks the results.
param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class N {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool SystemParametersInfoW(int a, int b, StringBuilder c, int d);
  [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(int a, int b, ref int c, int d);
}
"@
$failed = $false; $flipped = 0
function Check($what, $ok) {
  if ($ok) { Write-Output "ok: $what" } else { Write-Output "::error title=settings::FAILED: $what"; $script:failed = $true }
}
$A = [Windows.Automation.AutomationElement]
function All($type) { $script:w.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $type))) }
# A row's place in the list has the same name, but cannot be pressed.
$place = New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::DataItem)
function Named($name) { $script:w.FindFirst("Descendants", (New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name)), (New-Object Windows.Automation.NotCondition($place))))) }
function Press($e) { $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }
function State($e) { $e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState }

# Every icon has to be in Windows' icon font, or a small box shows up in its place.
Add-Type -AssemblyName PresentationCore
$font = (New-Object Windows.Media.GlyphTypeface ([Uri]"$env:windir\Fonts\segmdl2.ttf")).CharacterToGlyphMap
$used = [regex]::Matches((Get-Content app\*.xaml, app\*\*.xaml, app\*\*.cs, app\Launch\apps.json, src\*.rs, src\views\*.rs -Raw), '(?i)(?:\\u\{?|&#x|glyph:)(e[0-9a-f]{3}|f[0-8][0-9a-f]{2})\b') | ForEach-Object { $_.Groups[1].Value.ToUpper() } | Sort-Object -Unique
$boxes = $used | Where-Object { -not $font.ContainsKey([Convert]::ToInt32($_, 16)) }
Check "all $($used.Count) icons exist, missing: $($boxes -join ', ')" (-not $boxes)

$app = Start-Process $Exe settings -PassThru
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not ($w = $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, "NOIR Settings")))) -and $clock.Elapsed.TotalSeconds -lt 40) { Start-Sleep -Milliseconds 200 }
$ready = [math]::Round($clock.Elapsed.TotalSeconds, 1); Start-Sleep 2
Start-Sleep 4
Check "running" (-not $app.HasExited)
Check "PC name shown" ($null -ne (Named $env:COMPUTERNAME))
Check "Windows edition shown" ($null -ne (Named (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion").ProductName))
Check "meters run" ([bool](All ([Windows.Automation.ControlType]::Text) | Where-Object { $_.Current.Name -match '^\d+%$' }))

$report = @()
foreach ($page in "System","Devices","Mobile devices","Network & Internet","Personalization","Apps","Accounts","Time & Language","Gaming","Accessibility","Search","Privacy","Update & Security") {
  while ($back = Named "Back") { Press $back; Start-Sleep -Milliseconds 300 }
  Press (All ([Windows.Automation.ControlType]::Button) | Where-Object { $_.Current.Name -eq $page }); Start-Sleep 3
  $rows = @(All ([Windows.Automation.ControlType]::Button)).Count
  $names = @()
  foreach ($t in @(All ([Windows.Automation.ControlType]::Button) | Where-Object { $_.GetSupportedPatterns().ProgrammaticName -contains "TogglePatternIdentifiers.Pattern" })) {
    $name = $t.Current.Name; $was = State $t; $toggle = $t.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle(); Start-Sleep -Milliseconds 700; $now = State $t
    $toggle.Toggle(); Start-Sleep -Milliseconds 700; $end = State $t
    # The app reads each value back from Windows after a change, so the switch only stays where Windows agrees.
    Check "$page > ${name}: $was, $now, $end" ($was -ne $now -and $was -eq $end)
    $names += $name; $flipped++
  }
  $report += "$page [$rows] $($names -join ', ')"
  Check "$page opens" ($rows -ge 8 -and -not $app.HasExited)
  if ($page -eq "Devices") {
    $s = All ([Windows.Automation.ControlType]::Slider) | Where-Object { $_.Current.Name -eq "Pointer speed" }
    $v = $s.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern); $was = $v.Current.Value; $v.SetValue(14); Start-Sleep 1
    $real = 0; [void][N]::SystemParametersInfoW(0x70, 0, [ref]$real, 0); Check "pointer speed reaches Windows: $real" ($real -eq 14); $v.SetValue($was); Start-Sleep 1
  }
  if ($page -eq "Personalization") {
    Press (Named "Blood Moon"); Start-Sleep 5
    $sb = New-Object Text.StringBuilder 520; [void][N]::SystemParametersInfoW(0x73, 520, $sb, 0)
    Check "quick theme sets the wallpaper" ($sb.ToString() -like "*Blood Moon Halo.png")
    [void][Windows.UI.ViewManagement.UISettings, Windows.UI.ViewManagement, ContentType = WindowsRuntime]
    $c = (New-Object Windows.UI.ViewManagement.UISettings).GetColorValue([Windows.UI.ViewManagement.UIColorType]::Accent)
    Check "quick theme sets the accent Windows reports: $($c.R) $($c.G) $($c.B)" ($c.R -eq 0xE5 -and $c.G -eq 0x64 -and $c.B -eq 0x6E)
    Check "and NOIR's own colors" ((Get-ItemProperty HKCU:\Software\NOIR).Theme -eq 1)
  }
  if ($page -eq "Accessibility") {
    Press (Named "On-Screen Keyboard"); Start-Sleep 3; $on = [bool](Get-Process osk -ErrorAction Ignore)
    Press (Named "On-Screen Keyboard"); Start-Sleep 4; Check "on-screen keyboard starts and stops" ($on -and -not (Get-Process osk -ErrorAction Ignore))
  }
  if ($page -eq "Apps") { Press (Named "Apps & features"); Start-Sleep 4; Check "programs are listed" (@(All ([Windows.Automation.ControlType]::Button) | Where-Object { $_.Current.Name -eq "Uninstall" }).Count -gt 5) }
}
(Named "Find a setting").GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("camera"); Start-Sleep 2
Check "search finds a setting" ($null -ne (Named "Let apps use your camera"))
Check "$flipped switches flipped" ($flipped -gt 15)

# Rows stay inside NOIR. The exceptions are sign-ins and setups that Windows only allows in its own window.
$out = @([regex]::Matches((Get-Content app\Settings\*.cs, app\Settings\*.xaml, app\Launch\*.cs, src\*.rs, src\views\*.rs -Raw), 'ms-settings:([a-z-]+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
Check "only known pages open in Windows: $($out -join ', ')" (-not ($out | Where-Object { $_ -notin "emailandaccounts", "signinoptions", "easeofaccess-eyecontrol", "windowsinsider" }))
Write-Output "::notice title=pages::window after $ready s | $($report -join ' | ')"
Stop-Process -Id $app.Id
if ($failed) { exit 1 }
