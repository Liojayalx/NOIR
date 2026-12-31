# What NOIR does while a fullscreen game runs: as little as possible, and nothing in front of it.
param([ValidateSet("quiet", "busy", "settings", "keys", "cover")][string]$Part, [string]$Exe = "out\NOIR.exe", [switch]$Without)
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
  public static volatile int Told; // Settings changes the game heard of; each one can make it stop and look.
  static IntPtr On(IntPtr h, int m, IntPtr w, IntPtr l) { if (m == 0x1A) { Told++; What += " " + w + (l == IntPtr.Zero ? "" : ":" + Marshal.PtrToStringUni(l)); } if (m == 0x7E && h == game) SetWindowPos(h, IntPtr.Zero, 0, 0, (int)l & 0xffff, (int)((long)l >> 16) & 0xffff, 0x14); return DefWindowProc(h, m, w, l); }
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
if (-not $Without) {
  Start-Process $Exe; Start-Sleep 5
  for ($i = 0; $i -lt 20 -and (Look 2).App -gt 1; $i++) { } # The first look for apps takes a while on a slow PC.
}

Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class E {
  delegate void Hook(IntPtr k, int ev, IntPtr h, int obj, int child, int thread, int time);
  [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(int a, int b, IntPtr m, Hook f, int p, int t, int flags);
  [DllImport("user32.dll")] static extern int GetMessage(byte[] m, IntPtr h, int a, int b);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, int f);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  public static Dictionary<string, int> Seen = new Dictionary<string, int>();
  static Hook f = On;
  static void On(IntPtr k, int ev, IntPtr h, int obj, int child, int thread, int time) {
    if (obj != 0 || child != 0) return;
    var root = GetAncestor(h, 2) == h; var c = new StringBuilder(99); GetClassName(h, c, 99); int pid; GetWindowThreadProcessId(h, out pid);
    var s = ev.ToString("X") + " root=" + root + " " + c + " ex=" + GetWindowLong(h, -20).ToString("X") + " visible=" + IsWindowVisible(h) + " pid=" + pid;
    lock (Seen) { int n; Seen.TryGetValue(s, out n); Seen[s] = n + 1; }
  }
  public static void Start() { new Thread(() => { SetWinEventHook(3, 3, IntPtr.Zero, f, 0, 0, 0); SetWinEventHook(0x8000, 0x8003, IntPtr.Zero, f, 0, 0, 0); SetWinEventHook(0x8017, 0x8018, IntPtr.Zero, f, 0, 0, 0); var m = new byte[64]; while (GetMessage(m, IntPtr.Zero, 0, 0) > 0) DispatchMessage(m); }) { IsBackground = true }.Start(); }
  [DllImport("user32.dll")] static extern IntPtr DispatchMessage(byte[] m);
}
"@
[E]::Start(); Start-Sleep 1
$r = Look 5; Write-Output "idle: $($r.Text)"; [E]::Seen.GetEnumerator() | ForEach-Object { "IDLE $($_.Value) x $($_.Key)" }; [E]::Seen.Clear()
$r = Look 8 { [G]::Churn(8) }; Write-Output "churn: $($r.Text)"; [E]::Seen.GetEnumerator() | Sort-Object Value | ForEach-Object { "CHURN $($_.Value) x $($_.Key)" }
Get-Process | ForEach-Object { "pid $($_.Id) $($_.ProcessName)" } | Select-String "noir|powershell|pwsh|explorer|Terminal|conhost"
