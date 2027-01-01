# Drives the published drawer on a real Windows desktop through UI Automation.
param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class K {
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  public static void Key(byte k) { keybd_event(k,0,0,UIntPtr.Zero); keybd_event(k,0,2,UIntPtr.Zero); }
  public static void AltSpace() { keybd_event(0x12,0,0,UIntPtr.Zero); keybd_event(0x20,0,0,UIntPtr.Zero); keybd_event(0x20,0,2,UIntPtr.Zero); keybd_event(0x12,0,2,UIntPtr.Zero); }
}
"@
$failed = $false
function Check($what, $ok) {
  if ($ok) { Write-Output "ok: $what" } else { Write-Output "::error title=launch::FAILED: $what"; $script:failed = $true }
}
$dir = Split-Path (Resolve-Path $Exe); $desktop = [Environment]::GetFolderPath("Desktop"); $proof = Join-Path $env:TEMP "noir-proof.txt"
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$desktop\Test Shortcut.lnk")
$link.TargetPath = "$env:windir\System32\charmap.exe"; $link.Save()
Set-Content "$desktop\apply_custom.ps1" "Set-Content '$proof' done"
Remove-Item $proof, "$dir\apps*.json" -ErrorAction Ignore
'{ "categories": [ { "name": "FROM BEFORE", "apps": [ { "name": "Old" } ] } ] }' | Set-Content "$dir\apps.json" # The first version's format.

$app = Start-Process $Exe launcher -PassThru
for ($i = 0; $i -lt 100 -and -not (Test-Path "$dir\apps.old-*.json"); $i++) { Start-Sleep 1 } # The first start on a new machine is slow.
Start-Sleep 10
Check "running" (-not $app.HasExited)
Check "fixed list from before is kept and replaced" ((Get-Content "$dir\apps.old-*.json" -Raw) -match "FROM BEFORE" -and (Get-Content "$dir\apps.json" -Raw) -match '"scan": true')
$h = [K]::FindWindow([NullString]::Value, "NOIR // LAUNCH") # A plain $null would arrive as "".
if ($h -eq [IntPtr]::Zero) { throw "drawer window not found" }
Check "drawer visible" ([K]::IsWindowVisible($h))
Check "no taskbar or Alt+Tab entry" (([K]::GetWindowLong($h, -20) -band 0x80) -ne 0)

function Tile($name) {
  $w = [Windows.Automation.AutomationElement]::FromHandle($h)
  # Its place in the list has the same name, but cannot be pressed.
  $place = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::DataItem)
  $w.FindFirst("Descendants", (New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $name)), (New-Object Windows.Automation.NotCondition($place)))))
}
function Press($name) { (Tile $name).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }
function Listing {
  $all = [Windows.Automation.AutomationElement]::FromHandle($h).FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition)
  ($all | Where-Object { $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -or ($_.Current.Name -ceq $_.Current.Name.ToUpper()) } | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join " | "
}
Write-Output "::notice title=scan::$(Listing)"
Check "scan found an installed app nobody listed" ($null -ne (Tile "Microsoft Edge"))
Check "scan found a desktop shortcut" ($null -ne (Tile "Test Shortcut"))
[K]::AltSpace(); Start-Sleep 1; for ($i = 0; $i -lt 20 -and [K]::IsWindowVisible($h); $i++) { Start-Sleep -Milliseconds 200 }
Check "Alt+Space hides it" (-not [K]::IsWindowVisible($h))

Copy-Item "$desktop\Test Shortcut.lnk" "$desktop\Brand New.lnk"
[K]::AltSpace(); Start-Sleep 5
Check "a new app shows up without a restart" ($null -ne (Tile "Brand New"))
[K]::AltSpace(); Start-Sleep 1

@'
{ "scan": false, "categories": [ { "name": "TEST", "apps": [
  { "name": "Test Shortcut" }, { "name": "Internet Explorer", "find": "Windows PowerShell" }, { "name": "Not Installed" },
  { "name": "Windows Settings", "target": "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel" } ] } ],
  "scripts": [ { "name": "Apply Custom", "target": "%DESKTOP%\\apply_cust*.ps1" } ] }
'@ | Set-Content "$dir\apps.json"
[K]::AltSpace(); Start-Sleep 4
Check "Alt+Space shows it" ([K]::IsWindowVisible($h))

Check "edited apps.json was loaded" ($null -ne (Tile "Not Installed"))
Check "missing app says so" ((Tile "Not Installed").Current.HelpText -like "Not found*")
Check "desktop shortcut found by name" ((Tile "Test Shortcut").Current.HelpText -eq "")
Check "installed app found by name" ((Tile "Internet Explorer").Current.HelpText -eq "")
Press "Windows Settings"
for ($i = 0; $i -lt 100 -and [K]::FindWindow([NullString]::Value, "NOIR Settings") -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200 }
Check "the tile of Windows' Settings opens NOIR's own, after $($i / 5) s" ($i -lt 100 -and -not [K]::IsWindowVisible($h))
Check "Windows' own Settings stays closed" (-not (Get-Process SystemSettings -ErrorAction Ignore))
Start-Sleep 1; [K]::AltSpace(); Start-Sleep 2 # Within a quarter of a second of closing, the drawer stays closed.
Press "Test Shortcut"; Start-Sleep 3
Check "tile launches its app" ($null -ne (Get-Process charmap -ErrorAction Ignore))
Check "drawer hides after launching" (-not [K]::IsWindowVisible($h))
[K]::AltSpace(); Start-Sleep 2
Press "Apply Custom"; Start-Sleep 5
Check "script button runs the script" (Test-Path $proof)
Start-Process $Exe launcher; Start-Sleep 3
Check "second start reuses the first" (@(Get-Process NOIR).Count -eq 1 -and [K]::IsWindowVisible($h))
Press "Power"; Start-Sleep 1
$menu = [Windows.Automation.AutomationElement]::RootElement.FindFirst("Descendants", (New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, "Shut down")), (New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty, $app.Id)))))
Check "power menu opens" ($null -ne $menu)
[K]::Key(0x1B); Start-Sleep 1
if (-not [K]::IsWindowVisible($h)) { [K]::AltSpace(); Start-Sleep 2 }
(Tile "Search apps and tools").GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("winver.exe"); Start-Sleep 1
[K]::Key(0x0D); Start-Sleep 3
Check "Enter runs what was typed" ($null -ne (Get-Process winver -ErrorAction Ignore))
Stop-Process -Name winver -ErrorAction Ignore
$cpu = (Get-Process -Id $app.Id).TotalProcessorTime.TotalMilliseconds; Start-Sleep 5; $p = Get-Process -Id $app.Id
$idle = "idle: $([int]($p.TotalProcessorTime.TotalMilliseconds - $cpu)) ms CPU in 5 s, $([int]($p.PrivateMemorySize64 / 1MB)) MB private"; Write-Output "::notice title=launch::$idle"
Check $idle ($p.TotalProcessorTime.TotalMilliseconds - $cpu -lt 250)
Stop-Process -Id $app.Id; Stop-Process -Name charmap -ErrorAction Ignore
if ($failed) { exit 1 }
