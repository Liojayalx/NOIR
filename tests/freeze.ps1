# NOIR's desktop and Files window have to keep answering while something else on the PC is stuck.
param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class F {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SendMessageTimeout(IntPtr h, int m, IntPtr w, IntPtr l, int flags, int ms, out IntPtr r);
  [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr h);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] public static extern bool DefineDosDevice(int flags, string drive, string target);
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr p);
  [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr p);
  public static List<IntPtr> Windows(int pid) {
    var all = new List<IntPtr>();
    EnumWindows((h, l) => { int p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) all.Add(h); return true; }, IntPtr.Zero);
    return all;
  }
  // The longest time, in ms, that a visible window took to answer. -1: there never was one. A program that waits for
  // another one still answers this message, so Windows' own verdict counts too: 5 s without looking at its input.
  public static int Slowest(int pid, int seconds) {
    var total = Stopwatch.StartNew(); int worst = -1;
    while (total.ElapsedMilliseconds < seconds * 1000) {
      foreach (var h in Windows(pid)) {
        IntPtr r; var one = Stopwatch.StartNew();
        SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 0, 8000, out r);
        worst = Math.Max(worst, (int)one.ElapsedMilliseconds);
        if (IsHungAppWindow(h)) worst = Math.Max(worst, 5000);
        break; // They share one thread.
      }
      Thread.Sleep(20);
    }
    return worst;
  }
}
"@
$failed = $false
function Check($what, $ms) {
  if ($ms -ge 0 -and $ms -lt 1000) { Write-Output "::notice title=freeze::ok: $what, slowest answer $ms ms" }
  else { Write-Output "::error title=freeze::FAILED: $what, slowest answer $ms ms"; $script:failed = $true }
}
function Desktop {
  for ($i = 0; $i -lt 100; $i++) {
    $p = Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files) " } | Select-Object -First 1
    if ($p) { return $p.ProcessId }
    Start-Sleep -Milliseconds 100
  }
  throw "the desktop did not start"
}

Start-Process $Exe
$id = Desktop
Check "a normal start" ([F]::Slowest($id, 10))
Start-Process $Exe exit; Start-Sleep 4

# A pinned app on a network share that is gone. 192.0.2.0/24 is reserved for examples: nothing ever answers there.
$gone = "\\192.0.2.1\share"
[void](New-Item HKCU:\Software\NOIR -Force -ErrorAction Ignore)
Set-ItemProperty HKCU:\Software\NOIR Pins "noir:launcher|noir:files|$gone\app.exe"
Start-Process $Exe
$id = Desktop
Check "a pinned app that is not reachable" ([F]::Slowest($id, 15))
Remove-ItemProperty HKCU:\Software\NOIR Pins
Start-Process $Exe exit; Start-Sleep 4

# A program that shows a window and then hangs.
$stuck = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-Command', 'Add-Type -A System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Show(); [Windows.Forms.Application]::DoEvents(); [Threading.Thread]::CurrentThread.Suspend()'
Start-Sleep 4
Start-Process $Exe
$id = Desktop
Check "a start while another program hangs" ([F]::Slowest($id, 12))
Stop-Process -Id $stuck.Id -Force

# Explorer stands still while programs add and change tray icons.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$icons = 1..8 | ForEach-Object { $n = New-Object Windows.Forms.NotifyIcon; $n.Icon = [Drawing.SystemIcons]::Shield; $n.Text = "$_"; $n }
$explorer = Get-Process explorer
$explorer | ForEach-Object { [void][F]::NtSuspendProcess($_.Handle) }
try {
  $adding = [PowerShell]::Create().AddScript({ param($icons) $icons | ForEach-Object { $_.Visible = $true } }).AddArgument($icons)
  $wait = $adding.BeginInvoke()
  Check "Explorer stands still" ([F]::Slowest($id, 12))
} finally { $explorer | ForEach-Object { [void][F]::NtResumeProcess($_.Handle) } }
[void]$adding.EndInvoke($wait); $icons | ForEach-Object { $_.Dispose() }

$shell = "$env:LocalAppData\NOIR\noir-shell.exe"
[void][F]::DefineDosDevice(1, "Z:", "\??\UNC\192.0.2.1\share") # What a mapped drive looks like when its server is off.
$files = Start-Process $shell -PassThru -ArgumentList 'files'
Start-Sleep 1
Check "Files with a network drive that is gone" ([F]::Slowest($files.Id, 15))
Stop-Process -Id $files.Id -Force -ErrorAction Ignore
[void][F]::DefineDosDevice(3, "Z:", $null)

$files = Start-Process $shell -PassThru -ArgumentList 'files', $gone
Start-Sleep 1
Check "Files opens a network folder that does not answer" ([F]::Slowest($files.Id, 10))
Stop-Process -Id $files.Id -Force -ErrorAction Ignore

Start-Process $Exe exit; Start-Sleep 4
if (Get-Process noir-shell -ErrorAction Ignore) { Write-Output "::error title=freeze::FAILED: still running after exit"; $failed = $true }
if ($failed) { exit 1 }
