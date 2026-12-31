# Runs all of NOIR on a real Windows desktop and checks that the taskbar is gone, stays gone on hover, and comes back.
param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] public static extern int GetWindowRgn(IntPtr h, IntPtr r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  public static void Press(params byte[] keys) {
    foreach (var k in keys) keybd_event(k, 0, 0, UIntPtr.Zero);
    Array.Reverse(keys);
    foreach (var k in keys) keybd_event(k, 0, 2, UIntPtr.Zero);
  }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("gdi32.dll")] public static extern IntPtr CreateRectRgn(int a, int b, int c, int d);
}
"@
function Taskbar {
  $h = [IntPtr]::Zero
  while (($h = [W]::FindWindowEx([IntPtr]::Zero, $h, "Shell_TrayWnd", $null)) -ne [IntPtr]::Zero) {
    $id = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$id)
    if ((Get-Process -Id $id).ProcessName -eq "explorer") { return $h }
  }
  throw "no Explorer taskbar on this machine"
}
function Check($what, $ok) {
  if ($ok) { Write-Output "::notice title=smoke::ok: $what" } else { Write-Output "::error title=smoke::FAILED: $what"; $script:failed = $true }
}
$failed = $false
$bar = Taskbar
Check "taskbar visible before NOIR" ([W]::IsWindowVisible($bar))
$noir = Start-Process $Exe -PassThru
for ($i = 0; $i -lt 300 -and [W]::IsWindowVisible($bar); $i++) { Start-Sleep -Milliseconds 200 } # A slow PC takes its time.
Start-Sleep 5
Check "NOIR is running" (-not $noir.HasExited)
Check "taskbar hidden" (-not [W]::IsWindowVisible($bar))
[void][W]::SetCursorPos(400, [W]::GetSystemMetrics(1) - 1)
Start-Sleep 2
Check "taskbar still hidden while hovering its edge" (-not [W]::IsWindowVisible($bar))
[void][W]::ShowWindow($bar, 5)
Start-Sleep 2
Check "taskbar hidden again after being forced to show" (-not [W]::IsWindowVisible($bar))
Check "taskbar has an empty region" ([W]::GetWindowRgn($bar, [W]::CreateRectRgn(0,0,0,0)) -eq 1)
Add-Type -AssemblyName System.Windows.Forms
$screen = [System.Windows.Forms.Screen]::PrimaryScreen
$before = "$($screen.Bounds) work $($screen.WorkingArea)"
Check "maximised windows leave room for bar and dock: $before" ($screen.WorkingArea.Top -eq 28 -and $screen.WorkingArea.Bottom -eq $screen.Bounds.Height - 60)

# One app: the desktop, the drawer and the settings know each other.
for ($i = 0; $i -lt 400 -and ($drawer = [W]::FindWindow([NullString]::Value, "NOIR // LAUNCH")) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200 } # A slow PC takes its time.
Check "drawer waits in the background" ($drawer -ne [IntPtr]::Zero -and -not [W]::IsWindowVisible($drawer))
[W]::Press(0x5B); Start-Sleep 3
Check "Win opens the drawer, in front" ([W]::IsWindowVisible($drawer) -and [W]::GetForegroundWindow() -eq $drawer)
$r = New-Object W+RECT; [void][W]::GetWindowRect($drawer, [ref]$r)
Check "drawer fits between bar and bottom: $($r.Top) to $($r.Bottom)" ($r.Top -ge 28 -and $r.Bottom -le $screen.WorkingArea.Bottom)
[W]::Press(0x5B); Start-Sleep 2
Check "Win closes the drawer" (-not [W]::IsWindowVisible($drawer))
[W]::Press(0x5B, 0x49)
for ($i = 0; $i -lt 100 -and [W]::FindWindow([NullString]::Value, "NOIR Settings") -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200 }
Start-Sleep 2
$settings = [W]::FindWindow([NullString]::Value, "NOIR Settings")
Check "Win+I opens NOIR Settings, in front, after $($i / 5) s" ($settings -ne [IntPtr]::Zero -and [W]::GetForegroundWindow() -eq $settings)
Check "Windows Settings stays closed" (-not (Get-Process SystemSettings -ErrorAction Ignore))
Check "one app process" (@(Get-Process NOIR).Count -eq 1)

Start-Process $Exe exit; Start-Sleep 5
Check "exit closes everything" ($noir.HasExited -and -not (Get-Process NOIR, noir-shell -ErrorAction Ignore))
Check "taskbar visible again after exit" ([W]::IsWindowVisible($bar))
$noir = Start-Process $Exe -PassThru; Start-Sleep 7
Check "taskbar hidden by the second run" (-not [W]::IsWindowVisible($bar))
Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " guard " } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep 3
Check "taskbar visible again after the desktop is killed" ([W]::IsWindowVisible($bar))
Check "taskbar region restored" ([W]::GetWindowRgn($bar, [W]::CreateRectRgn(0,0,0,0)) -eq 0)
Start-Process $Exe; Start-Sleep 5
Check "starting NOIR again brings the desktop back" (-not [W]::IsWindowVisible($bar))
Start-Process $Exe exit; Start-Sleep 4
if ($failed) { exit 1 }
