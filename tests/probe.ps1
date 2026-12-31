# What NOIR does while a fullscreen game runs: as little as possible, and nothing in front of it.
param([ValidateSet("quiet", "busy", "settings", "keys", "cover", "area", "hook1", "hook2")][string]$Part, [string]$Exe = "out\NOIR.exe", [switch]$Without)
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class G {
  delegate IntPtr Proc(IntPtr h, int m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct WNDCLASS { public int Style; public Proc Run; public int A, B; public IntPtr Instance, Icon, Cursor, Brush; public string Menu, Name; }
  struct MSG { public IntPtr H; public int M; public IntPtr W, L; public int T, X, Y; }
  public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern ushort RegisterClass(ref WNDCLASS c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(int ex, string c, string t, int style, int x, int y, int w, int h, IntPtr p, IntPtr menu, IntPtr i, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr DefWindowProc(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetMessage(out MSG m, IntPtr h, int a, int b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessage(ref MSG m);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettings(byte[] mode, int flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int n, byte[] mode);
  [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr p, out ulong cycles);
  // Exact, where the usual processor time only counts what happens to run when the clock ticks.
  public static double Cycles(IntPtr p) { ulong c; QueryProcessCycleTime(p, out c); return c; }
  static readonly Proc run = On;
  public static volatile string What = "";
  static readonly Stopwatch clock = Stopwatch.StartNew();
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(int a, int b, out RECT r, int c);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  static string Rect(RECT r) { return r.Left + "," + r.Top + "," + r.Right + "," + r.Bottom; }
  static string State() {
    RECT w, g; SystemParametersInfo(0x30, 0, out w, 0); GetWindowRect(game, out g);
    var bars = ""; var t = IntPtr.Zero; while ((t = FindWindowEx(IntPtr.Zero, t, "Shell_TrayWnd", null)) != IntPtr.Zero) { RECT b; GetWindowRect(t, out b); bars += (IsWindowVisible(t) ? " SHOWN " : " hidden ") + Rect(b); }
    return "work " + Rect(w) + " screen " + GetSystemMetrics(0) + "x" + GetSystemMetrics(1) + " game " + Rect(g) + (GetForegroundWindow() == game ? " focused" : " NOT focused") + " bars" + bars + " noir '" + Shown() + "'";
  }
  static readonly object gate = new object();
  public static void Log(string s) { lock (gate) What += "\n" + clock.ElapsedMilliseconds + " " + s; }
  // Every change of anything, every 10 ms.
  public static void Watch() { new Thread(() => { var old = ""; while (true) { var now = State(); if (now != old) { Log(now); old = now; } Thread.Sleep(10); } }) { IsBackground = true }.Start(); }
  public static volatile int Told; // Settings changes the game heard of; each one can make it stop and look.
  static IntPtr On(IntPtr h, int m, IntPtr w, IntPtr l) { if (m == 0x1A) { Told++; Log("told " + w + (l == IntPtr.Zero ? "" : ":" + Marshal.PtrToStringUni(l))); } if (m == 0x7E && h == game) SetWindowPos(h, IntPtr.Zero, 0, 0, (int)l & 0xffff, (int)((long)l >> 16) & 0xffff, 0x14); return DefWindowProc(h, m, w, l); }
  static IntPtr Make(int ex, string title, int x, int y, int w, int h) {
    var c = new WNDCLASS { Run = run, Name = "NoirGame", Brush = (IntPtr)5 }; RegisterClass(ref c);
    return CreateWindowEx(ex, "NoirGame", title, unchecked((int)0x90000000), x, y, w, h, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
  }
  public static IntPtr Show(int ex, string title, int x, int y, int w, int h) {
    var made = IntPtr.Zero; var ready = new ManualResetEvent(false);
    var t = new Thread(() => { made = Make(ex, title, x, y, w, h); ready.Set(); MSG m; while (GetMessage(out m, IntPtr.Zero, 0, 0)) DispatchMessage(ref m); }) { IsBackground = true };
    t.SetApartmentState(ApartmentState.STA); t.Start(); ready.WaitOne(); Front(made); return made;
  }
  public static void Front(IntPtr h) { keybd_event(0x87, 0, 0, IntPtr.Zero); keybd_event(0x87, 0, 2, IntPtr.Zero); SetForegroundWindow(h); }
  static IntPtr game;
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, int flags);
  public static IntPtr Game() { return game = Show(0, "Game", 0, 0, GetSystemMetrics(0), GetSystemMetrics(1)); }
  // Small windows that come and go, as overlays, tooltips and chat programs make them.
  public static void Churn(int seconds) {
    var t = Stopwatch.StartNew();
    while (t.ElapsedMilliseconds < seconds * 1000) { var h = Make(0x08000080, "", 5, 5, 20, 20); Thread.Sleep(60); DestroyWindow(h); Thread.Sleep(60); }
  }
  public static string Shown() {
    var v = new List<string>(); var h = IntPtr.Zero;
    foreach (var n in new[] { "NOIR Bar", "NOIR Dock" }) if ((h = FindWindowEx(IntPtr.Zero, IntPtr.Zero, "NOIR", n)) != IntPtr.Zero && IsWindowVisible(h)) v.Add(n);
    return string.Join(", ", v.ToArray());
  }
  // How long each key takes to get through, in ms, while every core is busy: middle, slowest twentieth, slowest.
  public static double[] Keys(int count) {
    var stop = false; var all = new List<Thread>();
    for (int i = 0; i < Environment.ProcessorCount * 3; i++) { var t = new Thread(() => { while (!stop) Thread.SpinWait(1000); }) { IsBackground = true }; t.Start(); all.Add(t); }
    Thread.CurrentThread.Priority = ThreadPriority.Highest;
    var ms = new List<double>(); var total = Stopwatch.StartNew();
    for (int i = 0; i < count && (i % 2 == 1 || total.ElapsedMilliseconds < 25000); i++) { var w = Stopwatch.StartNew(); keybd_event(0x87, 0, i % 2 * 2, IntPtr.Zero); ms.Add(w.Elapsed.TotalMilliseconds); Thread.Sleep(20); }
    stop = true; Thread.CurrentThread.Priority = ThreadPriority.Normal;
    foreach (var t in all) t.Join();
    ms.Sort(); count = ms.Count; return new[] { Math.Round(ms[count / 2], 2), Math.Round(ms[count * 95 / 100], 2), Math.Round(ms[count - 1], 2), count };
  }
  public static int Resolution(int w, int h) {
    if (w == 0) return ChangeDisplaySettings(null, 0);
    var m = new byte[220]; m[68] = 220;
    for (int n = 0; EnumDisplaySettings(null, n, m); n++)
      if (BitConverter.ToInt32(m, 172) == w && BitConverter.ToInt32(m, 176) == h) return ChangeDisplaySettings(m, 4);
    return 99;
  }
}
"@
$failed = $false
function Check($what, $ok) {
  if ($ok) { Write-Output "::notice title=game $Part::ok: $what" } else { Write-Output "::error title=game $Part::FAILED: $what"; $script:failed = $true }
}
# Processor time NOIR takes per second.
$mhz = (Get-CimInstance Win32_Processor | Select-Object -First 1).MaxClockSpeed
function Look($seconds, [scriptblock]$during) {
  function One {
    $ms = @{ "noir-shell" = 0.0; "NOIR" = 0.0 }
    Get-Process NOIR, noir-shell -ErrorAction Ignore | ForEach-Object { $ms[$_.ProcessName] += [G]::Cycles($_.Handle) / $mhz / 1000 }
    @{ Shell = $ms["noir-shell"]; App = $ms["NOIR"] }
  }
  $told = [G]::Told; $a = One; $t = [Diagnostics.Stopwatch]::StartNew()
  if ($during) { & $during } else { Start-Sleep $seconds }
  $s = $t.Elapsed.TotalSeconds; $b = One
  $r = @{ Shell = [math]::Round(($b.Shell - $a.Shell) / $s, 2); App = [math]::Round(($b.App - $a.App) / $s, 2); Told = [G]::Told - $told }
  $r.Text = "desktop $($r.Shell) ms and drawer/settings $($r.App) ms of processor time a second, $($r.Told) settings changes sent to the game"
  $r
}
if ($Part -eq "area") { [G]::Watch(); Start-Sleep 1; Start-Process $Exe; Start-Sleep 12; [G]::Log("=== an app opens"); Start-Process notepad; Start-Sleep 6; Write-Output ([G]::What) }
elseif ($Part -like "hook*") { }
elseif (-not $Without) { Start-Process $Exe; Start-Sleep 9 }

if ($Part -like "hook*") {
  Add-Type @"
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class H {
  delegate IntPtr Hook(int c, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, Hook f, IntPtr m, int t);
  [DllImport("user32.dll")] static extern int GetMessage(byte[] m, IntPtr h, int a, int b);
  [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int c, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
  [DllImport("kernel32.dll")] static extern int GetCurrentThreadId();
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(int a, bool i, int id);
  [DllImport("kernel32.dll")] static extern int SuspendThread(IntPtr h);
  [DllImport("kernel32.dll")] static extern int ResumeThread(IntPtr h);
  static volatile int seen, late; static volatile int slow; static int tid; static Hook f = On;
  static IntPtr On(int c, IntPtr w, IntPtr l) {
    seen++; int t = Marshal.ReadInt32(l, 12); if (Environment.TickCount - t > 200) late++;
    if (slow > 0) Thread.Sleep(slow);
    return CallNextHookEx(IntPtr.Zero, c, w, l);
  }
  static void Key() { keybd_event(0x87, 0, 0, IntPtr.Zero); keybd_event(0x87, 0, 2, IntPtr.Zero); }
  public static string Run(int keys, int slowMs) {
    seen = late = 0; slow = 0;
    var th = new Thread(() => { tid = GetCurrentThreadId(); SetWindowsHookEx(13, f, IntPtr.Zero, 0); var m = new byte[64]; while (GetMessage(m, IntPtr.Zero, 0, 0) > 0) ; }) { IsBackground = true };
    th.Start(); Thread.Sleep(500);
    Key(); Thread.Sleep(200); int before = seen;
    var h = OpenThread(2, false, tid); var t = Stopwatch.StartNew();
    if (slowMs > 0) slow = slowMs; else SuspendThread(h);
    for (int i = 0; i < keys; i++) Key();
    long sent = t.ElapsedMilliseconds;
    if (slowMs == 0) ResumeThread(h);
    Thread.Sleep(slowMs > 0 ? 3000 : 1500); slow = 0; Thread.Sleep(slowMs); int mid = seen, midLate = late;
    Key(); Thread.Sleep(300);
    return keys + " keys, slow " + slowMs + ": " + before + " before, sent in " + sent + " ms, " + (mid - before) + " arrived (" + midLate + " late), afterwards " + (seen - mid) + " of 2";
  }
}
"@
  if ($Part -eq "hook1") { Write-Output "::notice title=probe::$([H]::Run(5, 0))"; Write-Output "::notice title=probe::$([H]::Run(20, 0))"; Write-Output "::notice title=probe::$([H]::Run(60, 0))" }
  if ($Part -eq "hook2") { Write-Output "::notice title=probe::$([H]::Run(5, 500))"; Write-Output "::notice title=probe::$([H]::Run(20, 500))"; Write-Output "::notice title=probe::$([H]::Run(20, 1500))" }
}

if ($Part -eq "quiet") {
  $r = Look 10; Write-Output "::notice title=game $Part::desktop in use: $($r.Text)"
  $game = [G]::Game(); Start-Sleep 3
  Check "bar and dock are away" ([G]::Shown() -eq "")
  $r = Look 15; Check "a game in front: $($r.Text)" ($r.Shell -le 1 -and $r.App -le 1 -and $r.Told -eq 0)
}
if ($Part -eq "busy") {
  $game = [G]::Game(); Start-Sleep 3
  $r = Look 15 { [G]::Churn(15) }; Check "a game, and small windows that come and go: $($r.Text)" ($r.Shell -le 10 -and $r.App -le 1 -and $r.Told -eq 0)
}
if ($Part -eq "settings") {
  Start-Process $Exe settings; Start-Sleep 12
  $r = Look 8; Write-Output "::notice title=game $Part::Settings in use: $($r.Text)"
  $game = [G]::Game(); Start-Sleep 3
  $r = Look 15; Check "Settings left open behind a game: $($r.Text)" ($r.App -le 2)
}
if ($Part -eq "keys") {
  $game = [G]::Game(); Start-Sleep 2
  $k = [G]::Keys(200); Check "keys while every core is busy: usually $($k[0]) ms, slowest twentieth $($k[1]) ms, slowest $($k[2]) ms, $($k[3]) of 200 sent" ($k[1] -le 5)
}
if ($Part -eq "cover") {
  $game = [G]::Game(); Start-Sleep 2
  $other = [G]::Show(0x80, "", 300, 300, 200, 100); Start-Sleep 2
  Check "an overlay has the focus: bar and dock stay away from the game, shown: '$([G]::Shown())'" ([G]::GetForegroundWindow() -eq $other -and [G]::Shown() -eq "")
  [G]::Front($game); Start-Sleep 1
  $app = [G]::Show(0, "Ordinary", 200, 200, 300, 200)
  [G]::Watch(); $counts = @()
  foreach ($round in 1..12) {
    [G]::Front($app); Start-Sleep -Milliseconds 2500; [G]::Front($game); Start-Sleep 2
    [G]::What = ""; $told = [G]::Told; $r = [G]::Resolution(1280, 720); [G]::Log("done $r"); Start-Sleep 9
    $n = [G]::Told - $told; $counts += $n
    if ($n -gt 4) { Write-Output "ROUND $round"; Write-Output ([G]::What) }
    [void][G]::Resolution(0, 0); Start-Sleep 2
  }
  Write-Output "::notice title=probe::messages per round: $counts"
  [void][G]::Resolution(0, 0); Start-Sleep 1
}
if (-not $Without) { Start-Process $Exe exit; Start-Sleep 4 }
if ($failed) { exit 1 }
