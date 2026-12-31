param([string]$What, [string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
$src = Get-Content tests\recover.ps1 -Raw
$helper = [regex]::Match($src, '(?s)\$helper = @"\r?\n(.*?)\r?\n"@').Groups[1].Value
Add-Type $helper
$none = [IntPtr]::Zero; $any = [NullString]::Value
function Say($x) { Write-Output "::notice title=probe::$x" }
if ($What -like "hook*") {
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
  if ($What -eq "hook1") { Say ([H]::Run(5, 0)); Say ([H]::Run(20, 0)); Say ([H]::Run(60, 0)) }
  if ($What -eq "hook2") { Say ([H]::Run(5, 500)); Say ([H]::Run(20, 500)); Say ([H]::Run(20, 1500)) }
}
if ($What -like "explorer*") {
  function Tray { $h = $none; while (($h = [R]::FindWindowEx($none, $h, "Shell_TrayWnd", $any)) -ne $none) { $id = 0; [void][R]::GetWindowThreadProcessId($h, [ref]$id); if ((Get-Process -Id $id -ErrorAction Ignore).ProcessName -eq "explorer") { $h } } }
  function Count { ([byte[]](Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops -ErrorAction Ignore).VirtualDesktopIDs).Count / 16 }
  function Look($when) {
    $p = Start-Process notepad -PassThru; Start-Sleep 2; $p.Refresh()
    $d = [R]::DesktopOf($p.MainWindowHandle)
    $c = Count; [R]::Press(0x5B, 0x11, 0x44); Start-Sleep 2; $c2 = Count
    $d2 = [R]::DesktopOf($p.MainWindowHandle)
    [R]::Press(0x5B, 0x11, 0x73); Start-Sleep 1
    Start-Process ms-settings:about; Start-Sleep 5
    $s = @(Get-Process SystemSettings -ErrorAction Ignore).Count
    Get-Process SystemSettings, notepad -ErrorAction Ignore | Stop-Process -Force
    Say "$($when): window on $d, then $d2; desktops $c to $c2; Settings app $s; shell window $([R]::GetShellWindow()); trays $(@(Tray).Count)"
  }
  if ($What -ne "explorer-none") { Start-Process $Exe; Start-Sleep 9 }
  Look "$What before"
  $t = [Diagnostics.Stopwatch]::StartNew(); $old = Tray
  Stop-Process -Name explorer -Force
  while ($t.Elapsed.TotalSeconds -lt 30 -and -not (@(Tray) | Where-Object { $_ -ne $old })) { Start-Sleep -Milliseconds 50 }
  Say "$($What): new taskbar after $($t.ElapsedMilliseconds) ms"
  Start-Sleep 8
  Look "$What after"
}
if ($What -like "winui*") {
  $d = New-Item "$env:TEMP\w" -ItemType Directory -Force
  Set-Content "$d\w.csproj" '<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>WinExe</OutputType><TargetFramework>net8.0-windows10.0.19041.0</TargetFramework><UseWinUI>true</UseWinUI><EnableMsixTooling>true</EnableMsixTooling><WindowsPackageType>None</WindowsPackageType><WindowsAppSDKSelfContained>true</WindowsAppSDKSelfContained><RuntimeIdentifier>win-x64</RuntimeIdentifier><Platforms>x64</Platforms><Platform>x64</Platform><DefineConstants>DISABLE_XAML_GENERATED_MAIN</DefineConstants></PropertyGroup><ItemGroup><PackageReference Include="Microsoft.WindowsAppSDK" Version="1.6.250602001" /></ItemGroup></Project>'
  Set-Content "$d\p.cs" 'using Microsoft.UI.Xaml; class P : Application { Window w; [System.STAThread] static void Main() { Start(a => new P()); } protected override void OnLaunched(LaunchActivatedEventArgs a) { w = new Window { Title = "WinUI probe" }; w.Activate(); } }'
  dotnet build $d -c Release -o "$d\out" 2>&1 | Select-String "error" | Select-Object -First 4
  Start-Process $Exe; Start-Sleep 9
  $pad = Start-Process notepad -PassThru; Start-Sleep 2; $pad.Refresh()
  $bar = $none
  while (($bar = [R]::FindWindowEx($none, $bar, "NOIR", $any)) -ne $none) { $r = New-Object R+RECT; [void][R]::GetWindowRect($bar, [ref]$r); if ([R]::IsWindowVisible($bar) -and $r.Top -eq 0 -and $r.Bottom -lt 100) { break } }
  Say "$($What): before, bar over Notepad $([R]::Above($bar, $pad.MainWindowHandle))"
  $w = Start-Process "$d\out\w.exe" -PassThru
  $line = foreach ($i in 1..12) { Start-Sleep -Milliseconds 500; $w.Refresh(); if ($w.HasExited) { "exited $($w.ExitCode)"; break }; "$([R]::Above($bar, $pad.MainWindowHandle))/$(if ($w.MainWindowHandle -ne $none) { [R]::Above($bar, $w.MainWindowHandle) })" }
  Say "$($What): bar over Notepad/over the WinUI app every 0.5 s: $line"
}
