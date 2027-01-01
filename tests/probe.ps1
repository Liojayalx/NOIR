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


$code = @'
using System; using System.Diagnostics; using System.IO; using System.Runtime.InteropServices; using System.Windows.Forms;
public static class K {
  [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, Proc f, IntPtr m, int t);
  [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int c, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr GetModuleHandle(string s);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  delegate IntPtr Proc(int c, IntPtr w, IntPtr l); static Proc keep;
  public static void Listen(string file) {
    keep = (c, w, l) => { int vk = Marshal.ReadInt32(l), time = Marshal.ReadInt32(l, 12); File.AppendAllText(file, vk.ToString("X") + ((int)w == 0x100 || (int)w == 0x104 ? "down" : "up") + "+" + (Environment.TickCount - time) + " "); return CallNextHookEx(IntPtr.Zero, c, w, l); };
    var h = SetWindowsHookEx(13, keep, GetModuleHandle(null), 0); File.AppendAllText(file, "set " + (h != IntPtr.Zero) + " "); Application.Run();
  }
}
'@
$file = "$env:TEMP\k.cs"; Set-Content $file $code
function Other($what) { $o = "$env:TEMP\other.txt"; Remove-Item $o -ErrorAction Ignore; Start-Process powershell -Wait -WindowStyle Hidden -ArgumentList "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", "Add-Type -Path '$file' -ReferencedAssemblies System.Windows.Forms; $what | Set-Content '$o'"; Get-Content $o }
Add-Type -Path $file -ReferencedAssemblies System.Windows.Forms
[void][K]::GetAsyncKeyState(0x87); [R]::Press(0x87); "ASKED: here alone $([K]::GetAsyncKeyState(0x87)), again $([K]::GetAsyncKeyState(0x87))"
[R]::Press(0x87); "ASKED: another program first $(Other '[K]::GetAsyncKeyState(0x87)'), then here $([K]::GetAsyncKeyState(0x87))"
foreach ($n in 3, 6, 10, 12, 20) {
  $log = "$env:TEMP\hook$n.txt"; Remove-Item $log -ErrorAction Ignore
  $p = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", "Add-Type -Path '$file' -ReferencedAssemblies System.Windows.Forms; [K]::Listen('$log')"
  [void](Until 30 { (Get-Content $log -ErrorAction Ignore) -like "*set*" }); Start-Sleep 1; [R]::Press(0x86); Start-Sleep 1
  [void][R]::NtSuspendProcess($p.Handle); $took = @(1..$n | ForEach-Object { $t = [Diagnostics.Stopwatch]::StartNew(); [R]::Press(0x87); $t.ElapsedMilliseconds }); [void][R]::NtResumeProcess($p.Handle)
  Start-Sleep 2; [R]::Press(0x85); Start-Sleep 1; $all = (Get-Content $log) -join " "
  "HOOK after $n presses while frozen: still there $($all -like '*85down*'). Each press took $($took -join ', ') ms. $all"; Stop-Process -Id $p.Id -Force
}
