# What NOIR has to survive: crashes, hangs, a restarted Explorer, a changed screen, and what Windows and other apps do to it.
param([ValidateSet("apps", "keys", "explorer", "screen", "hang", "crash")][string]$Part, [string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
$helper = @"
using System; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class R {
  public delegate IntPtr Proc(IntPtr h, int m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct WNDCLASS { public int Style; public Proc Run; public int A, B; public IntPtr Instance, Icon, Cursor, Brush; public string Menu, Name; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern ushort RegisterClass(ref WNDCLASS c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(int ex, string c, string t, int style, int x, int y, int w, int h, IntPtr p, IntPtr menu, IntPtr i, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr DefWindowProc(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool GetMessage(out MSG m, IntPtr h, int a, int b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessage(ref MSG m);
  public struct MSG { public IntPtr H; public int M; public IntPtr W, L; public int T, X, Y; }
  public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, int flags);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr p);
  [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr p);
  [DllImport("kernel32.dll")] public static extern bool TerminateProcess(IntPtr p, uint code);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettings(byte[] mode, int flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int n, byte[] mode);
  [ComImport, Guid("a5cd92ff-29be-454c-8d04-d82879fb3f1b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IVirtualDesktopManager { [PreserveSig] int IsOnCurrent(IntPtr h, out int yes); [PreserveSig] int GetId(IntPtr h, out Guid id); }
  [ComImport, Guid("aa509086-5ca9-4c25-8f95-589d3c07b48a")] class Desktops { }
  public static string DesktopOf(IntPtr h) { Guid id; int r = ((IVirtualDesktopManager)new Desktops()).GetId(h, out id); return r == 0 ? id.ToString() : "error 0x" + r.ToString("X"); }
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(int a, int b, out RECT r, int c);
  // .NET's Screen class keeps the size from before a change.
  public static string Screen() { return GetSystemMetrics(0) + "x" + GetSystemMetrics(1); }
  public static string Work() { RECT r; SystemParametersInfo(0x30, 0, out r, 0); return r.Left + "," + r.Top + " to " + r.Right + "," + r.Bottom; }
  public static void Press(params byte[] keys) {
    foreach (var k in keys) keybd_event(k, 0, 0, IntPtr.Zero);
    Array.Reverse(keys);
    foreach (var k in keys) keybd_event(k, 0, 2, IntPtr.Zero);
  }
  public static bool Above(IntPtr a, IntPtr b) {
    for (var h = b; h != IntPtr.Zero; h = GetWindow(h, 3)) if (h == a) return true;
    return false;
  }
  // 0 means it worked. The first DEVMODEW size with the wanted resolution is used.
  public static int Resolution(int w, int h) {
    var m = new byte[220]; m[68] = 220;
    for (int n = 0; EnumDisplaySettings(null, n, m); n++)
      if (BitConverter.ToInt32(m, 172) == w && BitConverter.ToInt32(m, 176) == h) return ChangeDisplaySettings(m, 0);
    return 99;
  }
  // A window of any class, shown behind the one in use.
  static readonly Proc run = DefWindowProc;
  public static void Host(string name, string title) {
    var c = new WNDCLASS { Run = run, Name = name }; RegisterClass(ref c);
    var h = CreateWindowEx(0, name, title, 0x00CF0000, 100, 100, 400, 300, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
    ShowWindow(h, 4); SetWindowPos(h, (IntPtr)1, 0, 0, 0, 0, 0x13);
    MSG m; while (GetMessage(out m, IntPtr.Zero, 0, 0)) DispatchMessage(ref m);
  }
}
"@
Add-Type $helper
$none = [IntPtr]::Zero; $any = [NullString]::Value
$failed = $false
function Check($what, $ok) {
  if ($ok) { Write-Output "::notice title=recover::ok: $what" } else { Write-Output "::error title=recover::FAILED: $what"; $script:failed = $true }
}
# Waits until something is true, for at most so many seconds.
function Until($seconds, $test) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $test) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Trays($owner) { # The taskbar windows of one program; there can be two of the class.
  $h = $none
  while (($h = [R]::FindWindowEx($none, $h, "Shell_TrayWnd", $any)) -ne $none) {
    $id = 0; [void][R]::GetWindowThreadProcessId($h, [ref]$id)
    if ((Get-Process -Id $id -ErrorAction Ignore).ProcessName -eq $owner) { $h }
  }
}
function Desktop { # The desktop's process, without its guard and Files windows.
  $p = Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files) " } | Select-Object -First 1
  if ($p) { $p.ProcessId }
}
function TaskbarShown { $t = @(Trays "explorer"); $t.Count -gt 0 -and [R]::IsWindowVisible($t[0]) }
function Start-Noir { Start-Process $Exe; if (-not (Until 20 { (Desktop) -and -not (TaskbarShown) })) { throw "NOIR did not start" }; Start-Sleep 3 }
function Stop-Noir { Start-Process $Exe exit; [void](Until 15 { -not (Get-Process NOIR, noir-shell -ErrorAction Ignore) }); Start-Sleep 1 }
function Work { [R]::Work() }
function Notepad { $p = Start-Process notepad -PassThru; [void](Until 10 { $p.Refresh(); $p.MainWindowHandle -ne $none }); $p }
$work = Work
$tmp = Join-Path $env:TEMP "noir-recover"; [void](New-Item $tmp -ItemType Directory -Force)

if ($Part -eq "apps") {
# ---- Apps get the variables Windows has now ----
Set-Content "$tmp\env.cmd" "@echo %NOIR_TEST%> `"$tmp\env.txt`""
[void](New-Item HKCU:\Software\NOIR -Force -ErrorAction Ignore)
Set-ItemProperty HKCU:\Software\NOIR Pins "$tmp\env.cmd|noir:launcher"
Start-Noir
[Environment]::SetEnvironmentVariable("NOIR_TEST", "fresh", "User")
Start-Sleep 1
[R]::Press(0x5B, 0x31)
[void](Until 10 { Test-Path "$tmp\env.txt" }); Start-Sleep 1
$got = Get-Content "$tmp\env.txt" -ErrorAction Ignore
Check "an app from the dock sees a changed variable: '$got'" ("$got".Trim() -eq "fresh")
[Environment]::SetEnvironmentVariable("NOIR_TEST", $null, "User")
Remove-ItemProperty HKCU:\Software\NOIR Pins

# ---- A question from Windows that waits in the background ----
$pad = Notepad
Set-Content "$tmp\host.ps1" "Add-Type @'`n$helper`n'@`n[R]::Host('`$`$`$Secure UAP Dummy Window Class For Interim Dialog', 'User Account Control')"
$ask = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "$tmp\host.ps1"
$q = $none
[void](Until 20 { $script:q = [R]::FindWindowEx($none, $none, $any, "User Account Control"); $script:q -ne $none })
Check "an admin question in the background comes to the front" (Until 5 { [R]::GetForegroundWindow() -eq $q })
Stop-Process -Id $ask.Id -Force

# ---- The bar falls behind other windows ----
$bar = $none
while (($bar = [R]::FindWindowEx($none, $bar, "NOIR", $any)) -ne $none) {
  $r = New-Object R+RECT; [void][R]::GetWindowRect($bar, [ref]$r)
  if ([R]::IsWindowVisible($bar) -and $r.Top -eq 0 -and $r.Bottom -lt 100) { break }
}
[void][R]::SetWindowPos($bar, [IntPtr](-2), 0, 0, 0, 0, 0x13)
[void][R]::SetWindowPos($pad.MainWindowHandle, $none, 0, 0, 800, 600, 0x10)
Check "the bar comes back in front of apps" (Until 5 { [R]::Above($bar, $pad.MainWindowHandle) })

Stop-Process -Id $pad.Id -Force
}

if ($Part -eq "keys") {
Start-Noir
# ---- Windows drops a keyboard hook that answers too late ----
[void](Until 30 { $script:drawer = [R]::FindWindowEx($none, $none, $any, "NOIR // LAUNCH"); $script:drawer -ne $none })
$p = Get-Process -Id (Desktop)
[void][R]::NtSuspendProcess($p.Handle)
$t = [Diagnostics.Stopwatch]::StartNew()
1..12 | ForEach-Object { if ($t.Elapsed.TotalSeconds -lt 8) { [R]::Press(0x87) } }
# Windows tells only one program that a key was pressed meanwhile, and here that is not NOIR.
[void][R]::GetAsyncKeyState(0x87)
[void][R]::NtResumeProcess($p.Handle)
Start-Sleep 2
[R]::Press(0x5B)
Check "the Win key works after the desktop was too slow for $([int]$t.Elapsed.TotalSeconds) s" (Until 5 { [R]::IsWindowVisible($drawer) })
}

if ($Part -eq "explorer") {
Start-Noir
# ---- Explorer restarts ----
$old = @(Trays "explorer")[0]
Stop-Process -Name explorer -Force
$back = Until 30 { $t = @(Trays "explorer"); $t.Count -gt 0 -and $t[0] -ne $old }
function Owner { $id = 0; if ($t = @(Trays "explorer")) { [void][R]::GetWindowThreadProcessId($t[0], [ref]$id) }; $id }
Check "Explorer comes back" $back; $new = Owner
Start-Sleep 12
Check "and does not crash" ($new -ne 0 -and (Owner) -eq $new)
Check "its taskbar is hidden" (-not (TaskbarShown))
Check "it is the shell" ([R]::GetShellWindow() -ne $none)
$id = 0; [void][R]::GetWindowThreadProcessId([R]::FindWindowEx($none, $none, "Shell_TrayWnd", $any), [ref]$id)
Check "tray icons go to NOIR first" ((Get-Process -Id $id).ProcessName -eq "noir-shell")
$pad2 = Notepad; Start-Sleep 2
$d = [R]::DesktopOf($pad2.MainWindowHandle)
Check "a new window is on a virtual desktop: $d" ($d -notmatch "error|^0000")
Stop-Process -Id $pad2.Id -Force
Stop-Noir
Check "the work area is back: $(Work)" ((Work) -eq $work)
# ---- NOIR starts while Explorer does, as after signing in ----
$old = @(Trays "explorer")[0]
Stop-Process -Name explorer -Force; [void](Until 30 { $t = @(Trays "explorer"); $t.Count -gt 0 -and $t[0] -ne $old }); $new = Owner
Start-Process $Exe; Start-Sleep 12
Check "both can start at once" ($new -ne 0 -and (Owner) -eq $new -and (Desktop) -and -not (TaskbarShown))
$id = 0; [void][R]::GetWindowThreadProcessId([R]::FindWindowEx($none, $none, "Shell_TrayWnd", $any), [ref]$id)
Check "and tray icons go to NOIR then too" ((Get-Process -Id $id).ProcessName -eq "noir-shell")
Stop-Noir
}

if ($Part -eq "screen") {
# ---- The screen changes while NOIR runs ----
$before = [R]::Screen()
Start-Noir
$r = [R]::Resolution(1280, 720)
if ($r -ne 0 -and -not $env:CI) { Write-Output "skipped: this screen cannot change its resolution, as in Windows Sandbox"; Stop-Noir; exit }
Start-Sleep 5
$now = [R]::Screen()
Check "the resolution changed ($r): $before to $now" ($r -eq 0 -and $now -eq "1280x720")
Stop-Noir; Start-Sleep 2
$t = New-Object R+RECT; [void][R]::GetWindowRect(@(Trays "explorer")[0], [ref]$t)
Check "the work area fits the new screen: $(Work), taskbar from $($t.Top)" ((Work) -eq "0,0 to 1280,$($t.Top)")
[void][R]::Resolution(1024, 768)
}

if ($Part -eq "hang") {
# ---- The desktop hangs ----
Start-Noir
$first = Desktop
[void][R]::NtSuspendProcess((Get-Process -Id $first).Handle)
$t = [Diagnostics.Stopwatch]::StartNew()
Check "a desktop that hangs is replaced" (Until 45 { $n = Desktop; $n -and $n -ne $first })
Write-Output "after $([int]$t.Elapsed.TotalSeconds) s"
if ((Desktop) -eq $first) { [void][R]::NtResumeProcess((Get-Process -Id $first).Handle) }
}

if ($Part -eq "crash") {
# ---- The desktop crashes ----
Start-Noir
foreach ($n in 1..3) {
  $first = Desktop
  if (-not $first) { break }
  [void][R]::TerminateProcess((Get-Process -Id $first).Handle, 3221225477)
  if ($n -lt 3) {
    Check "crash $($n): the desktop starts again" (Until 10 { $x = Desktop; $x -and $x -ne $first })
    Check "crash $($n): the taskbar stays away" (Until 10 { -not (TaskbarShown) })
    Start-Sleep 3
  }
}
Start-Sleep 6
Check "crash 3: NOIR gives up and Windows is back" (-not (Desktop) -and (TaskbarShown) -and (Work) -eq $work)
}
Stop-Noir
if ($failed) { exit 1 }
