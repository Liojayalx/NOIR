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


Add-Type @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class X {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, int m, IntPtr w, IntPtr l, int f, int ms, out IntPtr r);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  struct RECT { public int L, T, R, B; } [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r); [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  static string Front() { var h = GetForegroundWindow(); if (h == IntPtr.Zero) return "nothing"; var c = new System.Text.StringBuilder(60); var t = new System.Text.StringBuilder(30); GetClassName(h, c, 60); GetWindowText(h, t, 30); RECT r; GetWindowRect(h, out r); return c + "/" + t + "/" + Of(h) + (r.L <= 0 && r.T <= 0 && r.R >= GetSystemMetrics(0) && r.B >= GetSystemMetrics(1) ? " FULL" : ""); }
  static string Of(IntPtr h) { int p; GetWindowThreadProcessId(h, out p); try { return Process.GetProcessById(p).ProcessName.Replace("explorer", "E").Replace("noir-shell", "N") + p; } catch { return "gone" + p; } }
  public static string Watch(int seconds) {
    var w = Stopwatch.StartNew(); var log = new List<string>(); var last = ""; long since = 0; bool was = false;
    while (w.Elapsed.TotalSeconds < seconds) {
      var s = ""; var first = ""; bool shown = false, there = false;
      for (var h = IntPtr.Zero; (h = FindWindowEx(IntPtr.Zero, h, "Shell_TrayWnd", null)) != IntPtr.Zero; ) {
        var o = Of(h); if (first == "") first = o; bool v = IsWindowVisible(h); IntPtr r; bool e = o.StartsWith("E");
        var slow = e && SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 100, out r) == IntPtr.Zero;
        if (e) { there = true; shown |= v; } s += o + (e ? (v ? " shown" : " hidden") + (slow ? " busy" : "") : "") + ", ";
      }
      s += (GetShellWindow() != IntPtr.Zero ? "shell" : "no shell") + ", front " + Front();
      if (s != last) { log.Add(w.ElapsedMilliseconds + " " + s); last = s; }
      bool good = there && !shown && first.StartsWith("N"); if (good && !was) since = w.ElapsedMilliseconds; was = good;
      if (good && w.ElapsedMilliseconds - since > 4000) break;
      Thread.Sleep(20);
    }
    return (was ? "fine after " + since + " ms" : "NOT FINE") + ": " + string.Join(" | ", log);
  }
}
"@
Add-Type -ReferencedAssemblies System.Windows.Forms @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public class L : NativeWindow {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int RegisterWindowMessage(string s);
  static int created; public static Stopwatch W = Stopwatch.StartNew(); static List<string> at = new List<string>();
  protected override void WndProc(ref Message m) { if (m.Msg == created) lock (at) at.Add(W.ElapsedMilliseconds.ToString()); base.WndProc(ref m); }
  public static void Start() { created = RegisterWindowMessage("TaskbarCreated"); var t = new Thread(() => { var l = new L(); l.CreateHandle(new CreateParams { Caption = "listener", X = 0, Y = 0, Width = 1, Height = 1 }); Application.Run(); }); t.IsBackground = true; t.SetApartmentState(ApartmentState.STA); t.Start(); }
  public static string Said() { lock (at) { var s = string.Join(", ", at); at.Clear(); return s; } }
}
"@
[L]::Start(); $start = Get-Date
foreach ($mode in "A", "B", "C", "D", "E", "none") {
  $env:NOIR_PROBE = $mode; if ($mode -ne "none") { Start-Noir }; $died = 0; $all = @()
  foreach ($i in 1..4) {
    $old = (Get-Process explorer | Select-Object -First 1).Id; [void][L]::Said(); Stop-Process -Name explorer -Force; [L]::W.Restart(); $ids = @(); $at = @()
    while ([L]::W.Elapsed.TotalSeconds -lt 6) { $e = @(Trays "explorer"); if ($e.Count) { $id = 0; [void][R]::GetWindowThreadProcessId($e[0], [ref]$id); if ($id -ne $old -and $ids -notcontains $id) { $ids += $id; $at += [L]::W.ElapsedMilliseconds } }; Start-Sleep -Milliseconds 30 }
    $died += $ids.Count - 1; $all += "came at $($at -join ' ') and said so at $([L]::Said())"
  }
  "MODE $mode`: died $died of 4. $($all -join ' | ')"
  if ($mode -ne "none") { Stop-Noir }
}
Get-WinEvent -FilterHashtable @{ LogName = "Application"; ProviderName = "Application Error"; StartTime = $start } -ErrorAction Ignore | ForEach-Object { "CRASH " + $_.TimeCreated.ToString("HH:mm:ss.fff") + " " + ($_.Message -replace "\s+", " ").Substring(0, 200) }
