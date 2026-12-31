param([string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Continue"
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
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static string Hung(int pid, bool ask) { foreach (var h in Windows(pid)) {
    IntPtr r; if (ask) SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 0, 8000, out r);
    if (IsHungAppWindow(h)) { var t = new System.Text.StringBuilder(99); GetWindowText(h, t, 99); return "[" + t + "]"; } } return null; }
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
function Desktop {
  for ($i = 0; $i -lt 100; $i++) {
    $p = Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files) " } | Select-Object -First 1
    if ($p) { return $p.ProcessId }
    Start-Sleep -Milliseconds 100
  }
  throw "the desktop did not start"
}


$cdb = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe", "C:\Program Files\Windows Kits\10\Debuggers\x64\cdb.exe" -ErrorAction Ignore | Select-Object -First 1
"cdb: $cdb"
$stuck = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-Command', 'Add-Type -A System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Show(); [Windows.Forms.Application]::DoEvents(); [Threading.Thread]::CurrentThread.Suspend()'
Start-Sleep 4
Start-Process $Exe; $id = Desktop; Start-Sleep 10
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
"slowest with a stuck program: $([F]::Slowest($id, 5))"; Stop-Process -Id $stuck.Id -Force
$icons = 1..8 | ForEach-Object { $n = New-Object Windows.Forms.NotifyIcon; $n.Icon = [Drawing.SystemIcons]::Shield; $n.Text = "$_"; $n }
$explorer = Get-Process explorer
$explorer | ForEach-Object { [void][F]::NtSuspendProcess($_.Handle) }
function Look($what, $ask) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt 12) {
    $w = [F]::Hung($id, $ask)
    if ($w) {
      "== $what`: hung $w after $($t.Elapsed.TotalSeconds) s"
      & $cdb -pv -p $id -y "srv*C:\sym*https://msdl.microsoft.com/download/symbols" -c "~*k 40;q" 2>&1 | Select-String -NotMatch "ModLoad|^$" | ForEach-Object { "S| $_" }
      return
    }
    Start-Sleep -Milliseconds 50
  }
  "== $what`: fine"
}
$adding = [PowerShell]::Create().AddScript({ param($icons) $icons | ForEach-Object { $_.Visible = $true } }).AddArgument($icons)
$wait = $adding.BeginInvoke()
Look "icons, asking" $true
Look "icons, only looking" $false
$explorer | ForEach-Object { [void][F]::NtResumeProcess($_.Handle) }
Look "Explorer is back" $true
Start-Process $Exe exit; Start-Sleep 3
