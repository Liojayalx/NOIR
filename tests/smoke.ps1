# Runs NOIR on a real Windows desktop and checks that the taskbar is gone, stays gone on hover, and comes back.
param([string]$Exe = "target\release\noir.exe")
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
Check "NOIR still running" (-not $noir.HasExited)
Stop-Process -Id $noir.Id -Force
Start-Sleep 3
Check "taskbar visible again after NOIR is killed" ([W]::IsWindowVisible($bar))
Check "taskbar region restored" ([W]::GetWindowRgn($bar, [W]::CreateRectRgn(0,0,0,0)) -eq 0)
if ($failed) { exit 1 }
