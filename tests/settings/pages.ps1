# Opens every page of the settings on real Windows, and flips every switch there and back. The pages are split over several runs.
param([string]$Exe = "out\NOIR.exe", [int]$Part = 0, [int]$Parts = 1)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class M {
  struct Data { public IntPtr Kind; public int Size; public IntPtr Text; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, int m, IntPtr w, ref Data l);
  public static void Ask(string s) {
    var d = new Data { Size = s.Length * 2, Text = Marshal.StringToHGlobalUni(s) };
    SendMessageW(FindWindowExW((IntPtr)(-3), IntPtr.Zero, null, "NOIR.App"), 0x4A, IntPtr.Zero, ref d);
  }
}
"@
$failed = $false; $A = [Windows.Automation.AutomationElement]; $TP = [Windows.Automation.TogglePattern]
function Check($what, $ok) { if (-not $ok) { Write-Output "::error title=pages::FAILED: $what"; $script:failed = $true } }
function All($type) { @($script:w.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $type)))) }
function Id($id) { $script:w.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($A::AutomationIdProperty, $id))) }
function State($e) { $e.GetCurrentPattern($TP::Pattern).Current.ToggleState }
# Waits for a switch to say what is expected; Windows can take a moment.
function Settles($e, $want) { for ($i = 0; $i -lt 25; $i++) { Start-Sleep -Milliseconds 120; if ((State $e) -eq $want) { return $true } }; $false }

# Would cut this machine off, need hardware it does not have, or install parts of Windows for minutes.
$leave = "features", "capabilities", "proxy", "adapters", "wifi", "remote", "bluetooth", "hotspot"
$source = Get-Content app\Settings\More.cs -Raw
$ids = @([regex]::Matches($source, 'Sub\("\w+", "(\w+)"') | ForEach-Object { $_.Groups[1].Value }) + @([regex]::Matches(($source -split 'Permissions =')[1].Split(';')[0], '\("(\w+)", "[^"]+", "\\u') | ForEach-Object { $_.Groups[1].Value })
if ($ids.Count -lt 80) { throw "only $($ids.Count) pages found" }

Set-TimeZone "Pacific Standard Time" # This machine's own has no daylight saving time.
$app = Start-Process $Exe settings -PassThru
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not ($w = $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, "NOIR Settings")))) -and $clock.Elapsed.TotalSeconds -lt 40) { Start-Sleep -Milliseconds 200 }
$ready = [math]::Round($clock.Elapsed.TotalSeconds, 1); Start-Sleep 2
$report = @(); $flips = 0
for ($n = $Part; $n -lt $ids.Count; $n += $Parts) {
  $id = $ids[$n]; $clock = [Diagnostics.Stopwatch]::StartNew()
  if ($id -eq "indexing") { Set-Service WSearch -StartupType Manual; Start-Service WSearch } # Off on servers, on everywhere else. It keeps the machine busy.
  Write-Output "$id"; [M]::Ask("settings $id"); Start-Sleep -Milliseconds 700
  while ((Id "Notice") -and (Id "Notice").Current.Name -eq "Reading..." -and $clock.Elapsed.TotalSeconds -lt 120) { Start-Sleep -Milliseconds 300 }
  $took = [int]$clock.Elapsed.TotalSeconds
  if ($app.HasExited) { Check "$id closed the app" $false; break }
  $notice = if (Id "Notice") { (Id "Notice").Current.Name } else { "" }
  Check "${id}: $notice" ($notice -eq "" -or $notice -like "*not supported on this operating system*") # Servers have no restore points.
  $buttons = All ([Windows.Automation.ControlType]::Button); $off = @(); Start-Sleep -Milliseconds 400
  if ($id -notin $leave) {
    foreach ($t in $buttons | Where-Object { $_.GetSupportedPatterns().ProgrammaticName -contains "TogglePatternIdentifiers.Pattern" }) {
      $name = $t.Current.Name; $was = State $t; $other = if ($was -eq "On") { "Off" } else { "On" }
      $t.GetCurrentPattern($TP::Pattern).Toggle(); $there = Settles $t $other
      $t.GetCurrentPattern($TP::Pattern).Toggle(); $back = Settles $t $was
      $flips++; if (-not ($there -and $back)) { $off += $name }
    }
  }
  $why = @(All ([Windows.Automation.ControlType]::Text) | Where-Object { $_.Current.AutomationId -eq "Problem" -and $_.Current.Name } | ForEach-Object { $_.Current.Name })
  Check "$id > $($off -join ', ') did not switch there and back. $($why -join ' / ')" ($off.Count -eq 0)
  $report += "$id $($buttons.Count)b ${took}s"
}
Check "running at the end" (-not $app.HasExited)
Write-Output "::notice title=pages $Part::window after $ready s, $flips switches; $($report -join ', ')"
if (-not $app.HasExited) { Stop-Process -Id $app.Id }
if ($failed) { exit 1 }
