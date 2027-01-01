# Uses NOIR's own parts the way a person does, with the mouse, the keyboard and a screen reader's view of them.
param([ValidateSet("bar", "layout", "sound", "media", "tray", "notes", "dock", "crowd", "menu", "band", "keys", "clip", "emoji", "drawer")][string]$Part, [string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
# They change what is pinned, the clipboard history, the keyboard layouts and more.
if (-not $env:CI -and $env:USERNAME -ne "WDAGUtilityAccount") { throw "These tests change settings, so they only run in Windows Sandbox: open tests\sandbox.cmd." }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -IgnoreWarnings -ReferencedAssemblies System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes @"
using System; using System.Collections.Generic; using System.Drawing; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms;
public static class F {
  public struct RECT { public int Left, Top, Right, Bottom; public override string ToString() { return Left + "," + Top + "," + Right + "," + Bottom; } }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool draw);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int n);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int r, int n);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
  [DllImport("user32.dll")] static extern void mouse_event(int flags, int x, int y, int data, IntPtr extra);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool FlashWindow(IntPtr h, bool b);
  [DllImport("shell32.dll")] static extern int SHQueryUserNotificationState(out int s);
  public static int State() { int s; SHQueryUserNotificationState(out s); return s; }
  public static IntPtr Noir(string t) { return FindWindowEx(IntPtr.Zero, IntPtr.Zero, "NOIR", t); }
  public static bool Shown(string t) { var h = Noir(t); return h != IntPtr.Zero && IsWindowVisible(h); }
  public static RECT Rect(IntPtr h) { RECT r; if (DwmGetWindowAttribute(h, 9, out r, 16) != 0) GetWindowRect(h, out r); return r; }
  // What is written in a window of Notepad.
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Each f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, int m, IntPtr w, StringBuilder s);
  public static string TextIn(IntPtr h) {
    var text = ""; EnumChildWindows(h, (c, l) => { var s = new StringBuilder(4000); GetClassName(c, s, 100); if (!s.ToString().StartsWith("Edit") && !s.ToString().StartsWith("RichEdit")) return true; SendMessage(c, 13, (IntPtr)4000, s); text = s.ToString(); return false; }, IntPtr.Zero); return text.Trim();
  }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Title(IntPtr h) { var s = new StringBuilder(200); GetWindowText(h, s, 200); return s.ToString(); }
  [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k);
  public static string Pressed() { var s = ""; for (int k = 1; k < 255; k++) if (GetAsyncKeyState(k) < 0) s += k.ToString("X2") + " "; return s; }
  public static int Cloaked(IntPtr h) { int c; DwmGetWindowAttribute(h, 14, out c, 4); return c; }
  public static bool Topmost(IntPtr h) { return (GetWindowLong(h, -20) & 8) != 0; }
  static void Key(byte k, bool up) { keybd_event(k, 0, (up ? 2 : 0) | (k == 0x5B || k >= 0x21 && k <= 0x2E ? 1 : 0), IntPtr.Zero); }
  public static void Hold(byte k) { Key(k, false); Thread.Sleep(30); }
  public static void Release(byte k) { Key(k, true); Thread.Sleep(30); }
  public static void Keys(params byte[] ks) { foreach (var k in ks) Hold(k); Array.Reverse(ks); foreach (var k in ks) Release(k); }
  public static void Move(int x, int y) { SetCursorPos(x, y); mouse_event(1, 0, 0, 0, IntPtr.Zero); Thread.Sleep(40); }
  public static void Click(int down) { mouse_event(down, 0, 0, 0, IntPtr.Zero); Thread.Sleep(40); mouse_event(down * 2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(40); }
  public static void Down() { mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(60); }
  public static void Up() { mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(60); }
  public static void Wheel(int n) { mouse_event(0x800, 0, 0, n, IntPtr.Zero); Thread.Sleep(40); }
  // Windows now and then refuses once.
  public static int Refused;
  public static void Front(IntPtr h) { for (int i = 0; i < 5; i++) { Keys(0x87); SetForegroundWindow(h); Thread.Sleep(300); if (GetForegroundWindow() == h) return; Refused++; } }
  public static void Pump(int ms) { var t = System.Diagnostics.Stopwatch.StartNew(); while (t.ElapsedMilliseconds < ms) { Application.DoEvents(); Thread.Sleep(5); } }

  [ComImport, Guid("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface ITaskbarList3 {
    [PreserveSig] int HrInit(); [PreserveSig] int AddTab(IntPtr h); [PreserveSig] int DeleteTab(IntPtr h); [PreserveSig] int ActivateTab(IntPtr h); [PreserveSig] int SetActiveAlt(IntPtr h);
    [PreserveSig] int MarkFullscreen(IntPtr h, bool f); [PreserveSig] int SetProgressValue(IntPtr h, ulong a, ulong b); [PreserveSig] int SetProgressState(IntPtr h, int s);
    [PreserveSig] int RegisterTab(IntPtr a, IntPtr b); [PreserveSig] int UnregisterTab(IntPtr a); [PreserveSig] int SetTabOrder(IntPtr a, IntPtr b); [PreserveSig] int SetTabActive(IntPtr a, IntPtr b, int c);
    [PreserveSig] int ThumbBarAddButtons(IntPtr h, int n, IntPtr b); [PreserveSig] int ThumbBarUpdateButtons(IntPtr h, int n, IntPtr b); [PreserveSig] int ThumbBarSetImageList(IntPtr h, IntPtr l);
    [PreserveSig] int SetOverlayIcon(IntPtr h, IntPtr icon, [MarshalAs(UnmanagedType.LPWStr)] string t);
  }
  [ComImport, Guid("56fdf344-fd6d-11d0-958a-006097c9a090")] class TaskbarList { }
  static ITaskbarList3 bar;
  public static int Init() { bar = (ITaskbarList3)new TaskbarList(); return bar.HrInit(); }
  public static int Progress(IntPtr h, int state, ulong part) { int r = part > 0 ? bar.SetProgressValue(h, part, 100) : 0; return r != 0 ? r : bar.SetProgressState(h, state); }
  public static int Badge(IntPtr h, bool on) { return bar.SetOverlayIcon(h, on ? SystemIcons.Error.Handle : IntPtr.Zero, "bad"); }
  public static int Tab(IntPtr h, bool on) { return on ? bar.AddTab(h) : bar.DeleteTab(h); }

  // Tray icons, and what they are told.
  public static List<string> Told = new List<string>();
  static List<NotifyIcon> icons = new List<NotifyIcon>();
  public static void Tray(int n) {
    for (; n > 0; n--) {
      int k = icons.Count; var b = new Bitmap(16, 16); using (var g = Graphics.FromImage(b)) { g.Clear(Color.Transparent); g.FillEllipse(Brushes.White, 1, 1, 14, 14); g.DrawString(((char)('A' + k % 26)).ToString(), new Font("Arial", 7), Brushes.Black, 3, 2); }
      var t = new NotifyIcon { Icon = Icon.FromHandle(b.GetHicon()), Text = "Probe " + k, Visible = true };
      t.MouseClick += (s, e) => Told.Add("click " + k + " " + e.Button); t.MouseDoubleClick += (s, e) => Told.Add("double " + k); t.MouseMove += (s, e) => { if (!Told.Contains("move " + k)) Told.Add("move " + k); };
      icons.Add(t);
    }
  }
  public static void Untray(int n) { for (; n > 0; n--) { icons[icons.Count - 1].Dispose(); icons.RemoveAt(icons.Count - 1); } }
  struct ID { public int Size; public IntPtr H; public int Uid; public Guid G; }
  [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref ID id, out RECT r);
  public static string IconRect(int i) {
    var w = (NativeWindow)typeof(NotifyIcon).GetField("window", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance).GetValue(icons[i]);
    var id = new ID { H = w.Handle, Uid = (int)typeof(NotifyIcon).GetField("id", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance).GetValue(icons[i]) }; id.Size = Marshal.SizeOf(id);
    RECT r; int e = Shell_NotifyIconGetRect(ref id, out r); return e + " " + r;
  }
  // Windows made the plain way: one that belongs to an empty one, as Delphi makes them, and one with a hidden owner.
  class Plain : NativeWindow { public Plain(string title, int style, int size, IntPtr owner) { CreateHandle(new CreateParams { Caption = title, Style = style, X = 100, Y = 100, Width = size, Height = size, Parent = owner }); } }
  static List<NativeWindow> plain = new List<NativeWindow>();
  public static void Owned(bool hidden) {
    var o = new Plain("Owner", unchecked((int)0x80000000) | (hidden ? 0 : 0x10000000), hidden ? 300 : 0, IntPtr.Zero); plain.Add(o);
    plain.Add(new Plain(hidden ? "Hidden owner" : "Empty owner", 0x10CF0000, 300, o.Handle));
  }
  public static void NoneOwned() { plain.Reverse(); foreach (var w in plain) w.DestroyHandle(); plain.Clear(); }
  // Windows' animations, which servers have off and every other PC on.
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(int what, int a, IntPtr on, int save);
  public static void Animate() { SystemParametersInfo(0x1043, 0, (IntPtr)1, 0); }
  // What a screen reader hears when the focus moves.
  public static List<string> Heard = new List<string>();
  public static void Hear() { System.Windows.Automation.Automation.AddAutomationFocusChangedEventHandler((s, e) => { try { var n = ((System.Windows.Automation.AutomationElement)s).Current.Name; lock (Heard) Heard.Add(n); } catch { } }); }
  // Another program that listens to the keyboard, as many do.
  delegate IntPtr Hook(int n, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, Hook p, IntPtr m, int t);
  [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int n, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr GetModuleHandle(string n);
  static Hook hears = (n, w, l) => CallNextHookEx(IntPtr.Zero, n, w, l);
  public static void Listen() { var t = new Thread(() => { SetWindowsHookEx(13, hears, GetModuleHandle(null), 0); Application.Run(); }); t.IsBackground = true; t.Start(); Thread.Sleep(500); }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] public static extern void SHAddToRecentDocs(int kind, string path);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettings(byte[] mode, int flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int n, byte[] mode);
  // The usual size of a screen, if this one can have it.
  public static string Widest() {
    var best = new byte[220]; best[68] = 220; int w = 0, h = 0; var m = (byte[])best.Clone();
    for (int n = 0; EnumDisplaySettings(null, n, m); n++) { int x = BitConverter.ToInt32(m, 172), y = BitConverter.ToInt32(m, 176); if (x <= 1920 && y <= 1080 && x * y > w * h) { w = x; h = y; best = (byte[])m.Clone(); } }
    return w + "x" + h + " " + ChangeDisplaySettings(best, 4);
  }

  // Lets Windows' own search know a folder, as it knows the user's on every PC that is not a server.
  public static string Index(string folder) {
    ISearchCatalogManager c; ((ISearchManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("7D096C5F-AC08-4F1F-BEB7-5C22C517CE39")))).GetCatalog("SystemIndex", out c);
    ISearchCrawlScopeManager s; c.GetCrawlScopeManager(out s); s.AddUserScopeRule("file:///" + folder + "\\", 1, 1, 1); s.SaveAll();
    int n; c.NumberOfItems(out n); return n + " items";
  }
}
[ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF69"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISearchManager { void A(); void B(); void C(); void D(); void E(); void F(); void G(); void GetCatalog([MarshalAs(UnmanagedType.LPWStr)] string name, out ISearchCatalogManager catalog); }
[ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF50"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISearchCatalogManager {
  void A(); void B(); void C(); void D(); void E(); void Reindex(); void G(); void H(); void I(); void J(); void K(); void L(); void NumberOfItems(out int count);
  void X(); void M(); void N(); void O(); void P(); void Q(); void R(); void S(); void T(); void U(); void V(); void W(); void GetCrawlScopeManager(out ISearchCrawlScopeManager scope);
}
[ComImport, Guid("AB310581-AC80-11D1-8DF3-00C04FB6EF55"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISearchCrawlScopeManager { void A(); void B(); void C(); void D(); void E(); void AddUserScopeRule([MarshalAs(UnmanagedType.LPWStr)] string url, int include, int overrideChildren, int follow); void F1(); void F2(); void F(); void G(); void H(); void I(); void J(); void SaveAll(); }
"@
$failed = $false; $none = [IntPtr]::Zero; $A = [Windows.Automation.AutomationElement]; $pad = $null
function Check($what, $ok) {
  if ($ok) { Write-Output "::notice title=features $Part::ok: $what" } else { Write-Output "::error title=features $Part::FAILED: $what"; $script:failed = $true }
}
function Until($seconds, [scriptblock]$ok) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $ok) { return $true }; [F]::Pump(100) }; [bool](& $ok) }
# Everything in one of NOIR's windows, as a screen reader gets it.
function Things($window) {
  $h = [F]::Noir($window); if ($h -eq $none -or -not [F]::IsWindowVisible($h)) { return }
  $A::FromHandle($h).FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $c = $_.Current; [pscustomobject]@{ Name = $c.Name; Help = $c.HelpText; Rect = $c.BoundingRectangle; Button = $c.ControlType -eq [Windows.Automation.ControlType]::Button; Focus = $c.HasKeyboardFocus; Element = $_ } }
}
function Thing($window, $like) { Things $window | Where-Object { $_.Name -like $like -or $_.Help -like $like } | Select-Object -First 1 }
# A window that has only just opened may not have drawn anything yet, so it looks twice.
function Press($window, $like) { $t = Thing $window $like; if (-not $t) { [F]::Pump(500); $t = Thing $window $like }; if (-not $t) { return $false }; $t.Element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $true }
function Point($t) { [F]::Move([int]($t.Rect.X + $t.Rect.Width / 2), [int]($t.Rect.Y + $t.Rect.Height / 2)) }
function Names($window) { (Things $window | ForEach-Object { $_.Name }) -join " | " }
function Overlaps($window) { $b = @(Things $window | Where-Object Button | Sort-Object { $_.Rect.X }); (1..($b.Count - 1) | Where-Object { $b[$_].Rect.X -lt $b[$_ - 1].Rect.X + $b[$_ - 1].Rect.Width - 1 } | ForEach-Object { "$($b[$_ - 1].Name) and $($b[$_].Name)" }) -join "; " }
function Notepad($text) { Set-Content "$env:TEMP\$text.txt" $text; $p = Start-Process notepad "$env:TEMP\$text.txt" -PassThru; [void](Until 10 { $p.Refresh(); $p.MainWindowHandle -ne $none }); $p }
function Pins($keys) { [void](New-Item HKCU:\Software\NOIR -Force); Set-ItemProperty HKCU:\Software\NOIR Pins ($keys -join "|") }

# Windows 11 holds notifications back by itself on a new installation.
function Quiet { Things "NOIR Notifications" | Where-Object { $_.Name -in "Focus assist", "Do not disturb" } }
function Loud {
  [void](Press "NOIR Bar" "*otification*"); [void](Until 10 { Quiet }); Start-Sleep 1; $q = Quiet; Write-Output "$($q.Name): $($q.Help)"
  if ($q.Help -eq "On") { [void](Press "NOIR Notifications" $q.Name); Start-Sleep 3; Check "do not disturb can be turned off, and the bell knows: $((Thing 'NOIR Bar' '*otification*').Name) $((Thing 'NOIR Bar' '*otification*').Help)" ((Quiet).Help -eq "Off" -and -not (Thing "NOIR Bar" "*do not pop up*")) }
  [F]::Keys(0x1B); Start-Sleep 1
}

$state = [F]::State(); [F]::Animate()
if ($env:CI -and $Part -in "tray", "media") { Write-Output "screen: $([F]::Widest())" }
# Services that are off on servers, and on everywhere else. Returns whether it runs.
function Service($name) { try { if ((Get-Service $name).Status -ne "Running") { Set-Service $name -StartupType Manual; Start-Service $name } } catch { Write-Output "$name`: $_" | Out-Host }; (Get-Service $name -ErrorAction Ignore).Status -eq "Running" }
if ($Part -eq "media") { [void](Service Audiosrv) }
if ($Part -in "dock", "menu", "band") { Pins "noir:launcher", "noir:files", "$env:windir\System32\notepad.exe", "$env:windir\System32\charmap.exe", "noir:suite", "shell:RecycleBinFolder" }
if ($Part -eq "layout") { [void](New-Item HKCU:\Software\NOIR -Force); Set-ItemProperty HKCU:\Software\NOIR Seconds 1; Set-ItemProperty HKCU:\Software\NOIR Load 0 }
if ($Part -eq "notes") { $k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener"; [void](New-Item $k -Force); Set-ItemProperty $k Value Allow }
if ($Part -eq "clip") { [void](New-Item HKCU:\Software\Microsoft\Clipboard -Force); Set-ItemProperty HKCU:\Software\Microsoft\Clipboard EnableClipboardHistory 0 }
function Desktop { @(Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files)" } | ForEach-Object ProcessId) -join "," }
if ($Part -eq "crowd") { Pins (@("$env:windir\System32\charmap.exe") + (Get-ChildItem "$env:windir\System32\*.exe" | Select-Object -First 39 | ForEach-Object FullName)) }
Start-Process $Exe; [void](Until 90 { [F]::Shown("NOIR Bar") -and [F]::Shown("NOIR Dock") }); Start-Sleep 5; $began = Desktop

if ($Part -eq "bar") {
  $all = @(Things "NOIR Bar")
  Check "a screen reader finds the bar's buttons: $(($all | ForEach-Object Name) -join ' | ')" ($all.Count -ge 9 -and -not ($all | Where-Object { $_.Button -and -not $_.Name }))
  Check "nothing in the bar overlaps: $(Overlaps 'NOIR Bar')" (-not (Overlaps "NOIR Bar"))
  $pad = Notepad "in use"; [F]::Front($pad.MainWindowHandle)
  $clock = Thing "NOIR Bar" "*$((Get-Date).Year)*"; Point $clock
  Check "the clock's tip is the whole date: $(if (Until 3 { [F]::Shown('NOIR Tip') }) { Names 'NOIR Tip' })" ((Names "NOIR Tip") -like "*$((Get-Date).Year)*")
  [F]::Click(2)
  Check "a click on the clock opens the calendar: $(if (Until 4 { [F]::Shown('NOIR Calendar') }) { Names 'NOIR Calendar' })" ((Names "NOIR Calendar") -like "*$((Get-Date).ToString('MMMM yyyy'))*")
  $r = [F]::Rect([F]::Noir("NOIR Calendar")); $c = $clock.Rect.X + $clock.Rect.Width / 2
  Check "it hangs below the clock: $r" ($r.Top -ge 28 -and $r.Top -lt 60 -and $r.Left -lt $c -and $r.Right -gt $c)
  Start-Sleep 1
  [void](Press "NOIR Calendar" "Next month"); Start-Sleep 1
  Check "next month" ((Names "NOIR Calendar") -like "*$((Get-Date -Day 1).AddMonths(1).ToString('MMMM yyyy'))*")
  [F]::Keys(0x22); [F]::Keys(0x22); Start-Sleep 1
  Check "Page Down goes two months on" ((Names "NOIR Calendar") -like "*$((Get-Date -Day 1).AddMonths(3).ToString('MMMM yyyy'))*")
  [F]::Hear(); Start-Sleep 1; $slow = 0; 1..12 | ForEach-Object { $t = [Diagnostics.Stopwatch]::StartNew(); [F]::Keys(0x09); [void](Names "NOIR Calendar"); $slow = [math]::Max($slow, $t.ElapsedMilliseconds) }; Start-Sleep 1
  Check "a screen reader hears where Tab goes, the slowest after $slow ms: $([F]::Heard -join ', ')" (([F]::Heard -contains "Next month") -and ([F]::Heard -contains "Previous month") -and $slow -lt 1000)
  [F]::Keys(0x1B); Check "Esc closes it, and Notepad has the focus again" ((Until 3 { -not [F]::Shown("NOIR Calendar") }) -and [F]::GetForegroundWindow() -eq $pad.MainWindowHandle)
  [void](Press "NOIR Bar" "*$((Get-Date).Year)*"); [void](Until 4 { [F]::Shown("NOIR Calendar") }); [F]::Move(300, 500); [F]::Click(2)
  Check "a click elsewhere closes it too" (Until 3 { -not [F]::Shown("NOIR Calendar") })
  [void](Press "NOIR Bar" "Sound*"); Check "the sound panel opens: $(if (Until 4 { [F]::Shown('NOIR Sound') }) { Start-Sleep 1; Names 'NOIR Sound' })" ((Names "NOIR Sound") -like "*Volume*")
  [void](Press "NOIR Bar" "Sound*"); Check "and closes with the same button" (Until 3 { -not [F]::Shown("NOIR Sound") })
  $t = Thing "NOIR Bar" "NOIR Suite"; [F]::Move([int]($t.Rect.X - 420), 14); [F]::Click(8)
  Check "a right click opens a menu: $(if (Until 4 { [F]::Shown('NOIR Menu') }) { Names 'NOIR Menu' })" ((Names "NOIR Menu") -like "*Task Manager*NOIR Settings*" -and [F]::Rect([F]::Noir("NOIR Menu")).Top -ge 28)
  [F]::Keys(0x28); [F]::Keys(0x28); Start-Sleep 1
  Check "the arrow keys move through it" ((Things "NOIR Menu" | Where-Object Focus).Name -eq "Task Manager")
  [F]::Keys(0x1B)
}
if ($Part -eq "dock") {
  Check "the dock's names: $(Names 'NOIR Dock')" ((Names "NOIR Dock") -like "*Notepad*Character Map*Recycle Bin*")
  $one = Notepad "first"; $two = Notepad "second"; Start-Sleep 2; $icon = Thing "NOIR Dock" "Notepad, 2 windows"
  Check "two windows of a pinned program share its place" ($null -ne $icon)
  Point $icon; Check "previews: $(if (Until 4 { [F]::Shown('NOIR Preview') }) { Start-Sleep 1; Names 'NOIR Preview' })" ((Names "NOIR Preview") -like "*first*second*" -or (Names "NOIR Preview") -like "*second*first*")
  $r = [F]::Rect([F]::Noir("NOIR Preview")); Check "above the dock: $r" ($r.Bottom -le $icon.Rect.Y + 4 -and $r.Bottom -gt $icon.Rect.Y - 60)
  Point (Thing "NOIR Preview" "first*"); Start-Sleep 1; Check "they stay while the mouse is on them" ([F]::Shown("NOIR Preview")); [F]::Click(2)
  Check "a click brings that window to the front, and the previews go" ((Until 3 { -not [F]::Shown("NOIR Preview") }) -and [F]::GetForegroundWindow() -eq $one.MainWindowHandle)
  [F]::Move(20, 400); Start-Sleep 1; Point $icon; [void](Until 4 { [F]::Shown("NOIR Preview") }); Start-Sleep 1; [void](Press "NOIR Preview" "Close second*")
  Check "the cross closes the window" (Until 5 { $two.HasExited }); Check "and its picture" (Until 3 { (Names "NOIR Preview") -notlike "*second*" })
  [F]::Move(20, 400); Check "without the mouse they go" (Until 3 { -not [F]::Shown("NOIR Preview") })
  $icon = Thing "NOIR Dock" "first*"; Point $icon; [F]::Click(2); Check "a click on the app in use minimises it" (Until 3 { [F]::IsIconic($one.MainWindowHandle) })
  Start-Sleep 1; [F]::Click(2); Check "and another brings it back" (Until 3 { -not [F]::IsIconic($one.MainWindowHandle) -and [F]::GetForegroundWindow() -eq $one.MainWindowHandle })
  [F]::ShowWindow($one.MainWindowHandle, 6) | Out-Null; [F]::Move(20, 400); Start-Sleep 1; Point $icon; [void](Until 4 { [F]::Shown("NOIR Preview") }); Start-Sleep 1
  # Moving an app to another place.
  [F]::Move(20, 400); Start-Sleep 1; $map = Thing "NOIR Dock" "Character Map"; $first = Thing "NOIR Dock" "Apps"
  Point $map; [F]::Down(); foreach ($i in 1..12) { [F]::Move([int]($map.Rect.X + 20 + ($first.Rect.X - $map.Rect.X) * $i / 12), [int]($map.Rect.Y + 20)) }; [F]::Up(); Start-Sleep 1
  $pins = (Get-ItemProperty HKCU:\Software\NOIR).Pins; Check "an app can be dragged to another place: $pins" ($pins -like "*charmap.exe|noir:launcher|noir:files*")
  Check "and nothing was started by that" (-not (Get-Process charmap -ErrorAction Ignore))
  [void](Press "NOIR Dock" "Character Map"); Check "it still starts" (Until 6 { Get-Process charmap -ErrorAction Ignore }); Stop-Process -Name charmap
}
if ($Part -eq "crowd") {
  $r = [F]::Rect([F]::Noir("NOIR Dock")); $w = [Windows.Forms.SystemInformation]::PrimaryMonitorSize.Width; $b = @(Things "NOIR Dock" | Where-Object Button); $inside = @($b | Where-Object { $_.Rect.X -ge 0 -and $_.Rect.X + $_.Rect.Width -le $w }).Count
  Check "40 pinned apps fit on a screen $w wide: $r, $inside places" ($r.Left -ge 0 -and $r.Right -le $w -and $inside -ge 40)
  [void](Press "NOIR Dock" "Character Map"); Check "and still start" (Until 6 { Get-Process charmap -ErrorAction Ignore }); Stop-Process -Name charmap
}
if ($Part -eq "menu") {
  1..3 | ForEach-Object { $f = "$env:USERPROFILE\Documents\Lately $_.txt"; Set-Content $f $_; [F]::SHAddToRecentDocs(3, $f); Start-Sleep 1 }; Start-Sleep 2
  Write-Output "recent: $((Get-ChildItem "$env:APPDATA\Microsoft\Windows\Recent" -ErrorAction Ignore).Name -join ', ')"
  Point (Thing "NOIR Dock" "Notepad"); [F]::Click(8)
  Check "an app's menu: $(if (Until 6 { [F]::Shown('NOIR Menu') }) { Names 'NOIR Menu' })" ((Names "NOIR Menu") -like "*Lately*.txt*Run as administrator*Open file location*Unpin from dock*")
  [void](Press "NOIR Menu" "Lately 2.txt"); Check "a file opened lately opens again" (Until 6 { Get-Process notepad -ErrorAction Ignore | Where-Object MainWindowTitle -like "Lately 2*" })
  Get-Process notepad | Stop-Process; Start-Sleep 1
  Point (Thing "NOIR Dock" "Notepad"); [F]::Click(8); [void](Until 6 { [F]::Shown("NOIR Menu") }); [void](Press "NOIR Menu" "Unpin*"); Start-Sleep 2
  Check "unpinned" ((Names "NOIR Dock") -notlike "*Notepad*")
  $p = Notepad "again"; Start-Sleep 2; Point (Thing "NOIR Dock" "again*"); [F]::Click(8); [void](Until 6 { [F]::Shown("NOIR Menu") }); [void](Press "NOIR Menu" "Pin to dock"); Start-Sleep 4
  $pins = (Get-ItemProperty HKCU:\Software\NOIR).Pins; Check "pinned again, by its shortcut if it has one: $pins" ($pins -like "*notepad*")
  Point (Thing "NOIR Dock" "again*"); [F]::Click(8); [void](Until 6 { [F]::Shown("NOIR Menu") }); [void](Press "NOIR Menu" "Close window"); Check "closed from the menu" (Until 5 { $p.HasExited })
  Point (Thing "NOIR Dock" "Recycle Bin"); [F]::Click(8); Check "the Recycle Bin's menu: $(if (Until 6 { [F]::Shown('NOIR Menu') }) { Names 'NOIR Menu' })" ((Names "NOIR Menu") -like "Open*Empty Recycle Bin*"); [F]::Keys(0x1B)
}
if ($Part -eq "band") {
  Check "programs can ask whether a notification is welcome: $state before NOIR, $([F]::State()) now" ([F]::State() -eq $state -and $state -ne 0)
  $f = New-Object Windows.Forms.Form; $f.Text = "Probe app"; $f.Show(); [F]::Pump(2500)
  $r = [F]::Init(); Check "the taskbar answers programs: 0x$($r.ToString('X'))" ($r -eq 0)
  function Shot { $t = Thing "NOIR Dock" "Probe app"; $b = New-Object Drawing.Bitmap ([int]$t.Rect.Width), ([int]$t.Rect.Height); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen([int]$t.Rect.X, [int]$t.Rect.Y, 0, 0, $b.Size); $b }
  function Differ($x, $y, $top, $bottom) { $n = 0; for ($i = 0; $i -lt $x.Width; $i++) { for ($j = [int]($x.Height * $top); $j -lt $x.Height * $bottom; $j++) { $p = $x.GetPixel($i, $j); $q = $y.GetPixel($i, $j); if ([math]::Abs($p.R - $q.R) + [math]::Abs($p.G - $q.G) + [math]::Abs($p.B - $q.B) -gt 60) { $n++ } } }; $n }
  $plain = Shot
  $r = [F]::Progress($f.Handle, 2, 60); [F]::Pump(800); $half = Shot; $n = Differ $plain $half 0.75 1; Check "progress shows on its place: 0x$($r.ToString('X')), $n pixels" ($r -eq 0 -and $n -gt 20)
  [void][F]::Progress($f.Handle, 4, 0); [F]::Pump(800); $n = Differ $half (Shot) 0.75 1; Check "in another colour after an error: $n pixels" ($n -gt 15)
  $r = [F]::Badge($f.Handle, $true); [F]::Pump(800); $n = Differ $half (Shot) 0 0.5; Check "a badge shows: 0x$($r.ToString('X')), $n pixels" ($r -eq 0 -and $n -gt 20)
  [void][F]::Badge($f.Handle, $false); [void][F]::Progress($f.Handle, 0, 0); [F]::Pump(800); $n = Differ $plain (Shot) 0 1; Check "and both go again: $n pixels" ($n -lt 12)
  [void][F]::Tab($f.Handle, $false); Check "a program can take its place away" (Until 3 { -not (Thing "NOIR Dock" "Probe app") }); [void][F]::Tab($f.Handle, $true); Check "and give it back" (Until 3 { Thing "NOIR Dock" "Probe app" })
  $pad = Notepad "in front"; [F]::Front($pad.MainWindowHandle); [F]::Pump(1000); $plain = Shot; [void][F]::FlashWindow($f.Handle, $true); [F]::Pump(1000); $n = Differ $plain (Shot) 0 1; Check "a window that wants attention stands out: $n pixels" ($n -gt 100)
  [F]::Front($f.Handle); [F]::Pump(500); [F]::Front($pad.MainWindowHandle); [F]::Pump(1000); $n = Differ $plain (Shot) 0 1; Check "until it had the focus: $n pixels" ($n -lt 12)
  [F]::Owned($false); [F]::Owned($true); [F]::Pump(2500); $t = Thing "NOIR Dock" "*2 windows"; Point $t; [void](Until 4 { [F]::Shown("NOIR Preview") }); [F]::Pump(800)
  Check "a main window with an empty owner has a place, one with a hidden owner asks for none: $(Names 'NOIR Preview')" ((Names "NOIR Preview") -like "*Empty owner*" -and (Names "NOIR Preview") -notlike "*Hidden owner*")
  [F]::NoneOwned(); $f.Close()
}
if ($Part -eq "notes") {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
  function Toast($title, $more = "", $actions = "<action content='Open display' activationType='protocol' arguments='ms-settings:display'/><action content='Later' activationType='system' arguments='dismiss'/>", [switch]$Silent) {
    $x = New-Object Windows.Data.Xml.Dom.XmlDocument
    $x.LoadXml("<toast launch='ms-settings:about' activationType='protocol'><visual><binding template='ToastGeneric'><text>$title</text><text>A line that is long enough to need more than one line in the pop-up, so that it wraps</text>$more</binding></visual><actions>$actions</actions></toast>")
    [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show((New-Object Windows.UI.Notifications.ToastNotification $x -Property @{ SuppressPopup = [bool]$Silent }))
  }
  function Windows { $h = $none; while (($h = [F]::FindWindowEx($none, $h, "Windows.UI.Core.CoreWindow", "New notification")) -ne $none) { if ([F]::IsWindowVisible($h) -and [F]::Cloaked($h) -eq 0) { return $true } }; $false }
  function Settings { $ok = Until 8 { Get-Process SystemSettings -ErrorAction Ignore }; Start-Sleep 1; Get-Process SystemSettings -ErrorAction Ignore | Stop-Process -Force; $ok }
  $old = Thing "NOIR Bar" "*otification*"; Check "the bell: $($old.Name) $($old.Help)" ($null -ne $old); Loud
  Toast "One"; $seen = Until 8 { [F]::Shown("NOIR Notification") }; Start-Sleep 1; Check "a notification pops up in NOIR's style: $(Names 'NOIR Notification')" ($seen -and (Names "NOIR Notification") -like "*One*A line*Open display*Later*")
  Check "and Windows' own does not" (-not (Windows))
  [void](Press "NOIR Notification" "*One*"); Check "a click on it does what the app wants" (Settings); Check "it goes" (Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Two"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Open display"); Check "its buttons work" (Settings); [void](Until 4 { -not [F]::Shown("NOIR Notification") })
  $pad = Notepad "typed"; $h = $pad.MainWindowHandle; [F]::Front($h)
  Toast "Three"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Dismiss"); Start-Sleep -Milliseconds 300; [F]::Keys(0x58); Check "the cross sends it away" (Until 4 { -not [F]::Shown("NOIR Notification") })
  Check "and the window in use keeps the keyboard: $([F]::TextIn($h))" (Until 2 { [F]::TextIn($h) -like "x*" })
  Toast "Answer me" "" "<input id='t' type='text' placeHolderContent='Reply'/><action content='Send' arguments='x'/>"; $w = Until 8 { Windows }; Check "one with a field to type in is left to Windows" ($w -and -not [F]::Shown("NOIR Notification"))
  # With the keyboard in that field, Windows gives it to no panel that opens without a click. It has to come back with the next one.
  function InIt($property, $value) { $A::RootElement.FindAll("Children", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, "New notification"))) | ForEach-Object { $_.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($property, $value))) } | Select-Object -First 1 }
  $e = InIt $A::ControlTypeProperty ([Windows.Automation.ControlType]::Edit); if ($e) { $e.SetFocus(); Start-Sleep 1 }; $had = [F]::Title([F]::GetForegroundWindow())
  foreach ($i in 1..2) { [void](Press "NOIR Bar" "*otification*"); Start-Sleep 1 }
  $e = InIt $A::AutomationIdProperty "DismissButton"; if ($e) { $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }; [void](Until 12 { -not (Windows) }); Start-Sleep 1
  [void](Press "NOIR Bar" "*otification*"); [void](Until 4 { [F]::Shown("NOIR Notifications") }); Start-Sleep 1; [F]::Keys(0x1B); Check "a panel has the keyboard, also after one for which Windows kept it ($had)" (Until 3 { -not [F]::Shown("NOIR Notifications") })
  Toast "Four"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Check "without a click it goes by itself" (Until 15 { -not [F]::Shown("NOIR Notification") })
  Toast "Uno"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Dismiss"); [void](Until 4 { -not [F]::Shown("NOIR Notification") }); Toast "Due"
  $twice = $false; $again = $false; $seen = Until 12 { if (Windows) { $script:twice = $true }; $n = if ([F]::Shown("NOIR Notification")) { Names "NOIR Notification" }; if ($n -like "*Uno*") { $script:again = $true }; $n -like "*Due*" }; 1..20 | ForEach-Object { if (Windows) { $twice = $true }; Start-Sleep -Milliseconds 100 }
  Check "one right after one that was dismissed shows once, in NOIR's style: Windows' own too $twice, the old one again $again" ($seen -and -not $twice -and -not $again)
  function Count { [int](Thing "NOIR Bar" "*otification*").Name }
  1..4 | ForEach-Object { Toast "Silent $_" -Silent }; [void](Until 8 { (Count) -ge 9 })
  Check "the bell counts them: $((Thing 'NOIR Bar' '*otification*').Name)" (Until 8 { $b = Thing "NOIR Bar" "*otification*"; $b.Name -match "^\d+$" -and $b.Help -eq "$($b.Name) notifications" })
  [void](Press "NOIR Bar" "*otification*"); Check "the list: $(if (Until 4 { [F]::Shown('NOIR Notifications') }) { Start-Sleep 1; Names 'NOIR Notifications' })" ((Names "NOIR Notifications") -like "*Clear all*Silent 4*Due*")
  # The list shows five of them and a half at a time. Each is called "app, a dot, when, title, text".
  $n = Count; $at = @(1..(3 * $n + 12) | ForEach-Object { [F]::Keys(0x28); [F]::Pump(40); Things "NOIR Notifications" | Where-Object { $_.Focus -and $_.Name -like "*$([char]0x2022)*" } | ForEach-Object { ($_.Name -split ", ")[1] } } | Select-Object -Unique)
  Check "the arrow keys get to each of them: $($at -join ', '), of $n" ($n -ge 9 -and $at.Count -eq $n)
  [void](Press "NOIR Notifications" "Dismiss"); Check "one can be removed" (Until 6 { (Count) -eq $n - 1 })
  [void](Press "NOIR Notifications" "Clear all"); Check "or all: $(if (Until 6 { (Names 'NOIR Notifications') -like '*Nothing new*' }) { 'none left' } else { Names 'NOIR Notifications' })" ((Names "NOIR Notifications") -like "*Nothing new*"); [F]::Keys(0x1B)
  # The switches above the list. This PC may have none of them, so one is made for the test: how Windows keeps the night light, off.
  $k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default`$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"; $was = (Get-ItemProperty $k -ErrorAction Ignore).Data
  if (-not $was) { [void](New-Item $k -Force); Set-ItemProperty $k Data ([byte[]](0x43, 0x42, 0x01, 0, 0x0A, 0x02, 0x01, 0, 0x2A, 0x06, 0xB1, 0xC1, 0xE2, 0xA7, 0x06, 0x2A, 0x2B, 0x0E, 0x13, 0x43, 0x42, 0x01, 0, 0xD0, 0x0A, 0x02, 0xC6, 0x14, 0xAC, 0xE7, 0x82, 0xAF, 0xE1, 0xB5, 0xE9, 0xEC, 0x01, 0, 0, 0, 0)) -Type Binary }
  function Night { (Get-ItemProperty $k).Data[18] -eq 0x15 }
  $on = Night; [void](Press "NOIR Bar" "*otification*"); [void](Until 4 { [F]::Shown("NOIR Notifications") }); Check "the switches this PC has: $(if (Until 10 { Thing 'NOIR Notifications' 'Night light' }) { Names 'NOIR Notifications' })" ($null -ne (Thing "NOIR Notifications" "Night light") -and $null -ne (Thing "NOIR Notifications" "Screenshot"))
  [void](Press "NOIR Notifications" "Night light"); Check "a click flips one: was $on" (Until 6 { (Night) -ne $on }); $t = [Diagnostics.Stopwatch]::StartNew(); $seen = Until 3 { (Thing "NOIR Notifications" "Night light").Help -eq $(if ($on) { "Off" } else { "On" }) }; Check "and it shows, $($t.ElapsedMilliseconds) ms later" $seen
  Start-Sleep 1; [void](Press "NOIR Notifications" "Night light"); Check "and back" (Until 6 { (Night) -eq $on }); [F]::Keys(0x1B)
  # NOIR ends while a notification is up: Windows shows the next one itself.
  Toast "Five"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " guard " } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
  Start-Sleep 9; Toast "Six"; Check "Windows' own are back when NOIR has gone" (Until 8 { Windows })
}
if ($Part -eq "keys") {
  $one = Notepad "one"; $two = Notepad "two"; [F]::Front($one.MainWindowHandle); [F]::Front($two.MainWindowHandle); [F]::Move(5, 400)
  [F]::Hold(0x12); [F]::Keys(0x09); $seen = Until 3 { [F]::Shown("NOIR Switcher") }; Start-Sleep 1; Check "Alt+Tab shows the windows: $(Names 'NOIR Switcher')" ($seen -and (Names "NOIR Switcher") -like "*two*one*")
  [F]::Release(0x12); Check "letting go goes to the one before" ((Until 3 { -not [F]::Shown("NOIR Switcher") }) -and (Until 2 { [F]::GetForegroundWindow() -eq $one.MainWindowHandle }))
  [F]::Hold(0x12); [F]::Keys(0x09); [void](Until 3 { [F]::Shown("NOIR Switcher") }); [F]::Keys(0x1B); [F]::Release(0x12); Check "Esc stays with the same one" ((Until 3 { -not [F]::Shown("NOIR Switcher") }) -and [F]::GetForegroundWindow() -eq $one.MainWindowHandle)
  [F]::Keys(0x5B, 0x09); $seen = Until 4 { [F]::Shown("NOIR Switcher") }; Start-Sleep 1; Check "Win+Tab shows all windows and desktops, and stays: $(Names 'NOIR Switcher')" ($seen -and [F]::Shown("NOIR Switcher") -and (Names "NOIR Switcher") -like "*Desktop 1*New*two*")
  [F]::Keys(0x27); [F]::Keys(0x0D); Check "the arrow keys and Enter choose" ((Until 3 { -not [F]::Shown("NOIR Switcher") }) -and (Until 2 { [F]::GetForegroundWindow() -eq $two.MainWindowHandle }))
  [F]::Keys(0x5B, 0x09); [void](Until 4 { [F]::Shown("NOIR Switcher") }); Start-Sleep 1; Point (Thing "NOIR Switcher" "one*"); Start-Sleep 1; [void](Press "NOIR Switcher" "Close one*"); Check "a window can be closed there" ((Until 5 { $one.HasExited }) -and (Until 3 { (Names "NOIR Switcher") -notlike "*one -*" })); [F]::Keys(0x1B)
  [F]::Front($two.MainWindowHandle); $area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  [F]::Keys(0x5B, 0x5A); $seen = Until 4 { [F]::Shown("NOIR Layouts") }; Start-Sleep 1; Check "Win+Z shows the layouts" $seen
  [void](Press "NOIR Layouts" "Layout 4, part 4"); [void](Until 3 { -not [F]::Shown("NOIR Layouts") }); Start-Sleep 1; $r = [F]::Rect($two.MainWindowHandle)
  Check "and puts the window in a quarter of the screen: $r" ([math]::Abs($r.Left - 512) -le 2 -and [math]::Abs($r.Right - 1024) -le 2 -and [math]::Abs($r.Bottom - 708) -le 2 -and [math]::Abs($r.Top - 368) -le 2)
  [void][F]::ShowWindow($two.MainWindowHandle, 3); Start-Sleep 1; [F]::Keys(0x5B, 0x5A); [void](Until 4 { [F]::Shown("NOIR Layouts") }); Start-Sleep 1; [void](Press "NOIR Layouts" "Layout 1, part 1"); Start-Sleep 2; $r = [F]::Rect($two.MainWindowHandle)
  Check "a maximised one too: $r" (-not [F]::IsZoomed($two.MainWindowHandle) -and [math]::Abs($r.Left) -le 2 -and [math]::Abs($r.Right - 512) -le 2 -and [math]::Abs($r.Top - 28) -le 2)
  [F]::Front($two.MainWindowHandle); [F]::Keys(0x5B, 0x11, 0x54); $seen = Until 3 { (Names "NOIR Volume") -like "*on top*" }; Check "Win+Ctrl+T keeps a window on top, and says so: $(Names 'NOIR Volume')" ($seen -and [F]::Topmost($two.MainWindowHandle) -and (Names "NOIR Volume") -like "*Always on top*")
  [F]::Keys(0x5B, 0x11, 0x54); Start-Sleep 1; Check "and again lets it go" (-not [F]::Topmost($two.MainWindowHandle))
  [F]::Front($two.MainWindowHandle); [F]::Hold(0x5B); $all = 1..25 | ForEach-Object { [F]::Hold(0x5A); [F]::Shown("NOIR Layouts") }; [F]::Release(0x5A); [F]::Release(0x5B); Start-Sleep 1
  Check "a shortcut that is held opens its panel once: $(($all | ForEach-Object { [int]$_ }) -join '')" ([F]::Shown("NOIR Layouts") -and ($all -join "") -notmatch "TrueFalse"); [F]::Keys(0x1B); Start-Sleep 1
  $d = [F]::FindWindowEx($none, $none, [NullString]::Value, "NOIR // LAUNCH"); [F]::Hold(0x5B); [F]::Keys(0x5A); Start-Sleep 2; [F]::Keys(0x5B); $seen = Until 3 { [F]::GetForegroundWindow() -eq $d }
  Check "a Windows key whose release got lost, as on the lock screen, opens the drawer the next time: shown $([F]::IsWindowVisible($d)), in front '$([F]::Title([F]::GetForegroundWindow()))', keys down $([F]::Pressed())" $seen; Start-Sleep 1; [F]::Keys(0x1B)
  Check "Esc gives the keyboard to the window in use, not to the panel that was open before" (Until 3 { [F]::GetForegroundWindow() -eq $two.MainWindowHandle })
  [F]::Listen(); $t = [Diagnostics.Stopwatch]::StartNew(); [F]::Keys(0x5B); $seen = Until 5 { [F]::GetForegroundWindow() -eq $d }
  Check "with another program listening to the keyboard, the Windows key still opens the drawer: $($t.ElapsedMilliseconds) ms, shown $([F]::IsWindowVisible($d))" ($seen -and $t.ElapsedMilliseconds -lt 1500); [F]::Keys(0x1B); Start-Sleep 1
  [F]::Hold(0x5B); [F]::Keys(0x5A); [F]::Release(0x5B); Check "and shortcuts work" (Until 3 { [F]::Shown("NOIR Layouts") }); [F]::Keys(0x1B)
}
if ($Part -eq "clip") {
  $pad = Notepad "paste here"; [F]::Front($pad.MainWindowHandle); [F]::Hold(0x5B); [F]::Keys(0x56); [F]::Release(0x5B)
  Check "Win+V offers to turn the history on: $(if (Until 4 { [F]::Shown('NOIR Clipboard') }) { Start-Sleep 1; Names 'NOIR Clipboard' })" ((Names "NOIR Clipboard") -like "*Turn on*")
  [void](Press "NOIR Clipboard" "Turn on"); $on = Until 4 { (Names "NOIR Clipboard") -notlike "*Turn on*" }; $say = Names "NOIR Clipboard"; Check "which does so, or says why not: $say" ($on -and $say)
  [F]::Keys(0x1B); Start-Sleep 1; [void][Windows.ApplicationModel.DataTransfer.Clipboard, Windows.ApplicationModel.DataTransfer, ContentType = WindowsRuntime]
  if (-not [Windows.ApplicationModel.DataTransfer.Clipboard]::IsHistoryEnabled()) {
    Check "that is what Windows says too" ($say -like "*Windows does not keep*"); Write-Output "::notice title=features clip::skipped: listing and pasting, as Windows keeps no history on this machine"
  } else {
    "first line", "second line", "third line" | ForEach-Object { Set-Clipboard $_; Start-Sleep 1 }; $b = New-Object Drawing.Bitmap 60, 40; [Drawing.Graphics]::FromImage($b).Clear([Drawing.Color]::Red); [Windows.Forms.Clipboard]::SetImage($b); Start-Sleep 1
    [F]::Front($pad.MainWindowHandle); [F]::Hold(0x5B); [F]::Keys(0x56); [F]::Release(0x5B); [void](Until 4 { [F]::Shown("NOIR Clipboard") }); Start-Sleep 2
    Check "it lists what was copied: $(Names 'NOIR Clipboard')" ((Names "NOIR Clipboard") -like "*Picture*third line*second line*first line*")
    [void](Press "NOIR Clipboard" "*second line*"); Start-Sleep 2; $t = [F]::TextIn($pad.MainWindowHandle); Check "and pastes it into the window in use: '$t'" ($t -like "*second line*")
  }
}
if ($Part -eq "emoji") {
  $E = "NOIR Emoji"; $pad = Notepad "typed"; [F]::Front($pad.MainWindowHandle); [F]::Keys(0x11, 0x23) <# To the end of the text. #>
  function Typed { [F]::TextIn($pad.MainWindowHandle) }
  function Panel { [F]::Front($pad.MainWindowHandle); [F]::Hold(0x5B); [F]::Keys(0xBE); [F]::Release(0x5B); $ok = Until 10 { [F]::Shown($E) }; Start-Sleep 1; $ok }
  function Letters($text) { $text.ToUpper().ToCharArray() | ForEach-Object { [F]::Keys([byte]$_) }; Start-Sleep 1 }
  function At { (Things $E | Where-Object Focus).Name }
  function Is($codes) { ($codes | ForEach-Object { [char]::ConvertFromUtf32($_) }) -join "" }
  $t = [Diagnostics.Stopwatch]::StartNew(); $ok = Panel; Check "Win+. opens the panel after $($t.ElapsedMilliseconds - 1000) ms: $((Names $E).Substring(0, 300))" ($ok -and (Names $E) -like "*grinning face*")
  Letters "fire"; Check "typing searches: $(At)" ((At) -eq "fire"); [F]::Keys(0x0D); Check "Enter types it into Notepad" (Until 3 { (Typed).EndsWith((Is 0x1F525)) -and -not [F]::Shown($E) })
  [F]::Hear(); [void](Panel); Check "it comes first the next time: $(At)" ((At) -eq "fire")
  [void](Press $E "People"); Start-Sleep 1; [F]::Keys(0x27); Start-Sleep -Milliseconds 300; [F]::Keys(0x28); Start-Sleep 1; $down = At; [F]::Keys(0x26); [F]::Keys(0x25); Start-Sleep 1
  Check "the arrow keys go through the rows, from $down back to $(At), and a screen reader hears it: $([F]::Heard -join ', ')" ((At) -eq "waving hand" -and $down -and $down -ne "waving hand" -and [F]::Heard -contains $down)
  [void](Press $E "Skin tone*"); Start-Sleep 1; [void](Press $E "waving hand"); Check "hands come in the skin tone chosen" (Until 3 { (Typed).EndsWith((Is 0x1F44B, 0x1F3FB)) })
  [void](Panel); [void](Press $E "Food"); Start-Sleep 1; $first = @(Things $E | Where-Object Button | ForEach-Object Name); [F]::Move([int](Thing $E "grapes").Rect.X + 20, [int](Thing $E "grapes").Rect.Y + 20); [F]::Wheel(-240); Start-Sleep 1
  Check "the wheel scrolls: $(($first | Select-Object -Last 1)), then $((Things $E | Where-Object Button | Select-Object -Last 1).Name)" ((Things $E | Where-Object Button | Select-Object -Last 1).Name -ne ($first | Select-Object -Last 1)); [F]::Wheel(480); Start-Sleep 1
  $was = Typed; [F]::Hold(0x10); Point (Thing $E "melon"); [F]::Click(2); Point (Thing $E "lemon"); [F]::Click(2); [F]::Release(0x10); Start-Sleep 1; Check "with Shift the panel stays" ([F]::Shown($E) -and (Typed) -eq $was)
  [F]::Click(2); Check "and all of them are typed with the last" (Until 3 { (Typed).EndsWith((Is 0x1F348, 0x1F34B, 0x1F34B)) })
  [void](Panel); Letters "shrug"; [void](Press $E "shrug"); $ok = Until 3 { (Typed).EndsWith([char]0xAF + "\_(" + [char]0x30C4 + ")_/" + [char]0xAF) }; Check "text faces too: $((Typed).Substring([math]::Max(0, (Typed).Length - 9)))" $ok
  $places = 260, 330, 420 | ForEach-Object { [void][F]::MoveWindow($pad.MainWindowHandle, 300, $_, 500, 300, $true); [void](Panel); $r = [F]::Rect([F]::Noir($E)); [F]::Keys(0x1B); Start-Sleep 1; $r }
  Check "wherever the text is, all of the panel is on the screen: $($places -join ' and ')" (@($places | Where-Object { $_.Top -ge 28 -and $_.Bottom -le 768 -and $_.Left -ge 0 -and $_.Right -le 1024 }).Count -eq 3)
  $was = Typed; [void](Panel); Letters "xyzzy"; Check "nothing found says so" ((Names $E) -like "*Nothing goes by that name*"); [F]::Keys(0x1B)
  Check "Esc closes it, and Notepad has the focus as before" ((Until 3 { -not [F]::Shown($E) }) -and [F]::GetForegroundWindow() -eq $pad.MainWindowHandle -and (Typed) -eq $was)
}
if ($Part -eq "media") {
  $page = "$env:TEMP\song.html"
  Set-Content $page '<body><script>
    var r = 44100, n = r * 20, b = new ArrayBuffer(44 + n * 2), v = new DataView(b), s = (p, t) => [...t].forEach((x, i) => v.setUint8(p + i, x.charCodeAt(0)));
    s(0, "RIFF"); v.setUint32(4, 36 + n * 2, true); s(8, "WAVEfmt "); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, r, true); v.setUint32(28, r * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); s(36, "data"); v.setUint32(40, n * 2, true);
    for (var i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.sin(i / 20) * 8000, true);
    var a = new Audio(URL.createObjectURL(new Blob([b], { type: "audio/wav" }))); a.loop = true;
    var c = document.createElement("canvas"); c.width = c.height = 256; var x = c.getContext("2d"); x.fillStyle = "#c33"; x.fillRect(0, 0, 256, 256); x.fillStyle = "#fff"; x.fillRect(64, 64, 128, 128);
    navigator.mediaSession.metadata = new MediaMetadata({ title: "Probe song", artist: "Probe artist", artwork: [{ src: c.toDataURL(), sizes: "256x256", type: "image/png" }] });
    a.onplay = () => document.title = "playing"; a.onpause = () => document.title = "paused"; a.play();
  </script></body>'
  $chrome = "C:\Program Files\Google\Chrome\Application\chrome.exe", "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1; $browser = [IO.Path]::GetFileNameWithoutExtension($chrome)
  Start-Process $chrome "--no-first-run --no-default-browser-check --user-data-dir=$env:TEMP\chrome --autoplay-policy=no-user-gesture-required file:///$($page -replace '\\', '/')"
  $seen = Until 25 { Thing "NOIR Bar" "Probe song*" }; Check "the bar says what is playing: $((Thing 'NOIR Bar' 'Probe song*').Name)" ((Thing "NOIR Bar" "Probe song*").Name -eq "Probe song  $([char]0x2022)  Probe artist")
  function Title { (Get-Process $browser -ErrorAction Ignore | Where-Object MainWindowTitle | Select-Object -First 1).MainWindowTitle }
  [void](Press "NOIR Bar" "Pause"); Check "pause: $(if (Until 6 { (Title) -like 'paused*' }) { Title })" ((Title) -like "paused*"); Check "the button is for playing now" (Until 4 { Thing "NOIR Bar" "Play" })
  [void](Press "NOIR Bar" "Probe song*"); [void](Until 4 { [F]::Shown("NOIR Sound") }); Start-Sleep 2; Check "the sound panel has it too: $(Names 'NOIR Sound')" ((Names "NOIR Sound") -like "*Previous*Play*Next*Probe song*Probe artist*")
  [void](Press "NOIR Sound" "Play"); Check "play: $(if (Until 6 { (Title) -like 'playing*' }) { Title })" ((Title) -like "playing*")
  Get-Process $browser | Stop-Process -Force; Check "gone with the browser" (Until 10 { -not (Thing "NOIR Bar" "Probe song*") })
}
if ($Part -eq "layout") {
  Set-WinUserLanguageList en-US, de-DE -Force; $pad = Notepad "typing"; [F]::Front($pad.MainWindowHandle)
  $seen = Until 8 { Thing "NOIR Bar" "ENG" }; Check "the bar shows the keyboard layout: $((Thing 'NOIR Bar' 'Keyboard layout*').Name)" $seen
  Check "nothing in the bar overlaps with that: $(Overlaps 'NOIR Bar')" (-not (Overlaps "NOIR Bar"))
  $clocks = 1..24 | ForEach-Object { (Things "NOIR Bar" | Where-Object Name -match "\d:\d\d:\d\d").Name; Start-Sleep -Milliseconds 200 } | Select-Object -Unique; Check "the clock has seconds and no CPU next to it, if set so: $($clocks -join ' | ')" (@($clocks).Count -ge 4 -and -not (Thing "NOIR Bar" "*CPU*"))
  [void](Press "NOIR Bar" "ENG"); Check "a click on it takes the next one" (Until 6 { Thing "NOIR Bar" "DEU" }); [void](Press "NOIR Bar" "DEU"); Check "and the first again" (Until 6 { Thing "NOIR Bar" "ENG" })
}
if ($Part -eq "sound") {
  $b = Thing "NOIR Bar" "Sound*"
  if ($b.Name -eq "No audio") { Write-Output "::notice title=features sound::skipped: this machine has no sound device" } else {
    Check "the volume shows: $($b.Name)" ($b.Name -match "^\d+%$|^Muted$"); Point $b; [F]::Wheel(120); Start-Sleep 1; $old = [int]((Thing "NOIR Bar" "Sound*").Name -replace "%"); $way = if ($old -gt 50) { -1 } else { 1 }
    1..3 | ForEach-Object { [F]::Wheel(120 * $way); Start-Sleep -Milliseconds 300 }; Start-Sleep 1; $new = [int]((Thing "NOIR Bar" "Sound*").Name -replace "%"); Check "the wheel changes it by 2 a notch: $old to $new" ($new - $old -eq 6 * $way); Check "and the overlay shows it" ([F]::Shown("NOIR Volume"))
    1..5 | ForEach-Object { [F]::Wheel(12) }; Start-Sleep 1; $n = (Thing "NOIR Bar" "Sound*").Name; Check "a touchpad's small steps add up and do not mute: $n" ($n -match "^\d+%$" -and [int]($n -replace "%") -ge $new)
    [F]::Click(0x20); Check "a middle click mutes" (Until 3 { (Thing "NOIR Bar" "Sound*").Name -eq "Muted" }); [F]::Wheel(120); Check "turning it up can be heard again" (Until 3 { (Thing "NOIR Bar" "Sound*").Name -match "%" })
    $p = Start-Process powershell '-NoProfile -Command "$p = New-Object Media.SoundPlayer C:\Windows\Media\Alarm01.wav; $p.PlayLooping(); Start-Sleep 60"' -PassThru -WindowStyle Hidden; Start-Sleep 4
    [void](Press "NOIR Bar" "Sound*"); [void](Until 4 { [F]::Shown("NOIR Sound") }); $seen = Until 6 { (Names "NOIR Sound") -like "*Volume of Windows PowerShell*" }; Check "the panel lists the app that plays: $(Names 'NOIR Sound')" $seen; Start-Sleep 1
    function Level($name) { $t = Things "NOIR Sound"; $s = $t | Where-Object Name -eq $name; [int](($t | Where-Object { $_.Name -match "^\d+$" -and [math]::Abs($_.Rect.Y + $_.Rect.Height / 2 - $s.Rect.Y - $s.Rect.Height / 2) -lt 14 } | Select-Object -First 1).Name) }
    $s = Thing "NOIR Sound" "Volume of Windows PowerShell"; [F]::Move([int]($s.Rect.X + 7), [int]($s.Rect.Y + $s.Rect.Height / 2)); [F]::Down(); 1..10 | ForEach-Object { [F]::Move([int]($s.Rect.X + 7 + ($s.Rect.Width - 14) * 0.05 * $_), [int]($s.Rect.Y + 10)) }; [F]::Up(); Start-Sleep 1
    $v = Level "Volume of Windows PowerShell"; Check "its slider can be dragged to the middle: $v" ([math]::Abs($v - 50) -le 3)
    $s = Thing "NOIR Sound" "Volume"; [F]::Move([int]($s.Rect.X + 7 + ($s.Rect.Width - 14) * 0.25), [int]($s.Rect.Y + $s.Rect.Height / 2)); [F]::Click(2); Start-Sleep 1; $n = (Thing "NOIR Bar" "Sound*").Name; Check "and the one for everything, which the bar shows: $n" ([math]::Abs([int]($n -replace "%") - 25) -le 2)
    [void](Press "NOIR Sound" "Mute Windows PowerShell"); Check "one app can be muted" (Until 4 { Thing "NOIR Sound" "Turn on Windows PowerShell" }); Stop-Process $p
  }
}
if ($Part -eq "drawer") {
  $D = "NOIR // LAUNCH"; function Drawer { $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $D))) }
  function Find($name, $from) { $from.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))) }
  function Search($text) { $h = [F]::FindWindowEx($none, $none, [NullString]::Value, $D); Start-Sleep -Milliseconds 400 <# It fades out for a moment. #>; if (-not [F]::IsWindowVisible($h)) { [F]::Keys(0x5B); [void](Until 5 { [F]::IsWindowVisible($h) }); Start-Sleep 1 }; (Find "Search apps and tools" (Drawer)).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep 1 }
  function All { ((Drawer).FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique) -join " | " }
  $buttons = New-Object Windows.Automation.PropertyCondition($A::IsInvokePatternAvailableProperty, $true)
  function Button($name) { (Drawer).FindFirst("Descendants", (New-Object Windows.Automation.AndCondition($buttons, (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))))) }
  function Hit($name) { $e = Button $name; if ($e) { $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $true } }
  $index = Service WSearch; if ($index) { Start-Sleep 3; try { Write-Output "index: $([F]::Index("$env:USERPROFILE\Documents"))" } catch { $index = $false; Write-Output "index: $_" } }
  Set-Content "$env:USERPROFILE\Documents\Quarterly zebra plan.txt" "x"
  function Title { $r = [F]::Rect([F]::FindWindowEx($none, $none, [NullString]::Value, $D)); $b = New-Object Drawing.Bitmap 180, 30; [Drawing.Graphics]::FromImage($b).CopyFromScreen($r.Left + 24, $r.Top + 30, 0, 0, $b.Size); foreach ($y in 0..29) { foreach ($x in 0..179) { if ($b.GetPixel($x, $y).R -gt 190) { "$x,$y" } } } }
  Start-Sleep 6; Search "12 * (3 + 4)"; $title = @(Title); Check "a sum: $(All)" ($null -ne (Find "= 84" (Drawer))); [F]::Keys(0x0D); Start-Sleep 1; Check "Enter copies the result: $([Windows.Forms.Clipboard]::GetText())" ([Windows.Forms.Clipboard]::GetText() -eq "84")
  Search "10 km in miles"; Check "another unit: $(All)" ($null -ne (Find "= 6.213712 miles" (Drawer))); [F]::Keys(0x0D); Start-Sleep 1; Check "Enter copies the number: $([Windows.Forms.Clipboard]::GetText())" ([Windows.Forms.Clipboard]::GetText() -eq "6.213712")
  Search "time in tokyo"; $tokyo = [TimeZoneInfo]::ConvertTimeBySystemTimeZoneId([DateTime]::UtcNow, "UTC", "Tokyo Standard Time"); $shown = All; Check "the time in Tokyo, which is $($tokyo.ToShortTimeString()): $shown" ($shown -match "\b$($tokyo.Hour % 12 + $(if ($tokyo.Hour % 12) { 0 } else { 12 })):\d\d.+ in Tokyo \|")
  Loud; Search "timer 2 s"; [F]::Keys(0x0D); $said = Until 12 { (Names "NOIR Notification") -like "*Time is up: 2 s*" }; Check "a timer says when the time is up: $(Names 'NOIR Notification')" $said
  $pad = Notepad "faces"; [F]::Front($pad.MainWindowHandle); Search "emoji"; [void](Hit "Emoji and signs"); $seen = Until 5 { [F]::Shown("NOIR Emoji") }; Start-Sleep 1; [F]::Keys(0x48); [F]::Keys(0x49); Start-Sleep 1; [F]::Keys(0x1B); Start-Sleep 1
  Check "the search opens the panel with emoji, for the window that was in use" ($seen -and [F]::GetForegroundWindow() -eq $pad.MainWindowHandle -and [F]::TextIn($pad.MainWindowHandle) -eq "faces"); Stop-Process $pad
  [F]::Hold(0x5B); [F]::Keys(0x49); [F]::Release(0x5B); [void](Until 15 { [F]::FindWindowEx($none, $none, [NullString]::Value, "NOIR Settings") -ne $none }); $h = [F]::FindWindowEx($none, $none, [NullString]::Value, "NOIR Settings"); Start-Sleep 2; [void][F]::ShowWindow($h, 3); Start-Sleep 3
  $r = [F]::Rect($h); $area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea; Check "a maximised settings window leaves room for the bar and the dock: $r of $area" ([F]::Shown("NOIR Bar") -and [F]::Shown("NOIR Dock") -and $r.Top -eq $area.Top -and $r.Bottom -eq $area.Bottom -and $r.Left -eq $area.Left -and $r.Right -eq $area.Right)
  [void][F]::PostMessage($h, 0x10, $none, $none); Start-Sleep 1
  # The strongest color above the middle of the search field, where the line around it is.
  function Line { $r = (Find "Search apps and tools" (Drawer)).Current.BoundingRectangle; $b = New-Object Drawing.Bitmap 1, 24; [Drawing.Graphics]::FromImage($b).CopyFromScreen([int]($r.X + $r.Width / 2), [int]$r.Y - 22, 0, 0, $b.Size); 0..23 | ForEach-Object { $b.GetPixel(0, $_) } | Sort-Object { [math]::Max($_.R, [math]::Max($_.G, $_.B)) - [math]::Min($_.R, [math]::Min($_.G, $_.B)) } | Select-Object -Last 1 }
  Search "x"; $old = Line; [F]::Keys(0x1B); Start-Sleep 1; [void](Press "NOIR Bar" "NOIR Suite"); [void](Until 4 { [F]::Shown("NOIR Suite") }); Start-Sleep 1; [void](Press "NOIR Suite" "Toxic"); Start-Sleep 2; [void](Press "NOIR Suite" "Close"); Start-Sleep 1; Search "x"; $new = Line
  Check "a theme from the gear's panel colors the drawer too: from $($old.R) $($old.G) $($old.B) to $($new.R) $($new.G) $($new.B)" ($old.B -gt $old.G + 30 -and $new.G -gt $new.B + 60)
  Search "zzqx nothing"; Check "the web is there for the rest: $(All)" ($null -ne (Find "Search the web" (Drawer)) -and (All) -like "*Press Enter to run*")
  Search "mono audio"; Check "a setting: $(All)" ($null -ne (Find "Mono audio" (Drawer))); $drawn = (All) -split " \| "; [void](Hit "Mono audio")
  $S = $null; $seen = Until 15 { $script:S = $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, "NOIR Settings"))); $script:S -and (Find "Mono audio" $script:S) }; Check "opens where it is" $seen
  $code = @($drawn + @($S.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) | Where-Object { $_ -match "Noir(Launch|Settings)|\{ |System\." }); Check "a screen reader hears names, not code: $($code -join ' ~ ')" ($code.Count -eq 0)
  Search "restart"; Check "a command, before the settings that mention it: $(All)" ((All) -match "COMMANDS.*SETTINGS" -and $null -ne (Find "Restart" (Drawer))); [void](Hit "Restart"); $seen = Until 5 { $A::RootElement.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, "Restart now?"))) }; Check "which asks first" $seen; Start-Sleep 1; [F]::Keys(0x1B); Start-Sleep 1; $front = $A::FromHandle([F]::GetForegroundWindow()).Current.Name; Check "after a no, the drawer is gone, and the window in use before has the keyboard again: $front" ($front -eq "NOIR Settings" -and -not [F]::IsWindowVisible([F]::FindWindowEx($none, $none, [NullString]::Value, $D)))
  Search "ping localhost -n 9"; $same = @(Title | Where-Object { $_ -in $title }).Count; Check "the drawer can be seen after that: $same of $($title.Count) bright points of its title" ($title.Count -gt 60 -and $same -gt $title.Count * 0.8); $seen = Until 6 { Find "ping localhost -n 9" (Drawer) }; Check "a program with arguments: $(All)" $seen; [F]::Keys(0x0D); Check "runs" (Until 6 { Get-Process ping -ErrorAction Ignore })
  $t = [Diagnostics.Stopwatch]::StartNew(); "\\10.255.255.1\share\x", "\\10.255.255.1\share\xy" | ForEach-Object { Search $_ }; [void](All); Check "a network folder that does not answer does not hold up the drawer: $($t.ElapsedMilliseconds) ms" ($t.ElapsedMilliseconds -lt 6000)
  $id = (Get-Process NOIR).Id; ("x" * 4000), ("(" * 3000), ("-" * 3000 + "1"), '\\?\<>|*"', '"', '%PATH% 1 ^ 2', '..\..\', '::{0}' | ForEach-Object { Search $_ }; Check "odd things in the search do not end NOIR" ((Get-Process NOIR -ErrorAction Ignore).Id -eq $id)
  Search "no such program"; [F]::Keys(0x0D); Start-Sleep 2; $said = if (Drawer) { All }; Check "what cannot be opened says so: $said" ($said -like "*cannot find*")
  function PinIt($name) {
    Search $name; $e = Button $name; $r = $e.Current.BoundingRectangle; [F]::Move([int]($r.X + $r.Width / 2), [int]($r.Y + 20)); [F]::Click(8); Start-Sleep 1
    $m = $A::RootElement.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, "Pin to dock"))); if ($m) { $m.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 3 }
    @(Things "NOIR Dock" | Where-Object Name -eq $name).Count
  }
  $n = PinIt "Character Map"; $pins = (Get-ItemProperty HKCU:\Software\NOIR).Pins; Check "an app has a menu in the drawer, which pins it to the dock: $n, $pins" ($n -eq 1 -and $pins -like "*AppsFolder*charmap*")
  $n = PinIt "Microsoft Edge"; Check "one that is there already is not pinned again: $n" ($n -eq 1)
  if (-not $index) { Write-Output "::notice title=features drawer::skipped: finding files, as Windows Search does not run on this machine" }
  $seen = $index -and (Until 150 { Search "zebra quar"; $null -ne (Find "Quarterly zebra plan.txt" (Drawer)) }); if ($index) { Check "a file, by the beginnings of words in its name: $(All)" $seen }; if ($seen) { [void](Hit "Quarterly zebra plan.txt"); Check "opens" (Until 6 { Get-Process notepad -ErrorAction Ignore | Where-Object MainWindowTitle -like "Quarterly zebra*" }) }
}
if ($Part -eq "tray") {
  [F]::Tray(3); [F]::Pump(1500); $t = Thing "NOIR Bar" "Probe 1"; Check "tray icons have their names: $(Names 'NOIR Bar')" ($null -ne $t)
  # Other programs add and remove icons too, so each time where it is now.
  function AtIt { Point (Thing "NOIR Bar" "Probe 1"); [F]::Pump(300) }
  AtIt; [F]::Click(2); [F]::Pump(900); AtIt; [F]::Click(8); [F]::Pump(900); AtIt; [F]::Click(2); [F]::Click(2); [F]::Pump(900)
  Check "the app hears of moves, clicks and double clicks: $([F]::Told -join ', ')" (([F]::Told -join ", ") -like "*move 1*click 1 Left*click 1 Right*double 1*")
  $t = Thing "NOIR Bar" "Probe 1"; $r = [F]::IconRect(1); $x = "0 $([int]$t.Rect.X),$([int]$t.Rect.Y),$([int]($t.Rect.X + $t.Rect.Width)),$([int]($t.Rect.Y + $t.Rect.Height))"; Check "and can ask where its icon is: $r" ($r -eq $x)
  [F]::Tray(40); [F]::Pump(2500); $clock = Thing "NOIR Bar" "*$((Get-Date).Year)*"; $over = @(Things "NOIR Bar" | Where-Object { $_.Name -like "Probe*" -and $_.Rect.X -lt $clock.Rect.X + $clock.Rect.Width }).Count
  Check "many icons do not run into the clock: $over do" ($over -eq 0 -and (Thing "NOIR Bar" "More icons"))
  # By name, because one can move from the bar to the panel in between.
  function Probes { @(@(Things "NOIR Tray") + @(Things "NOIR Bar") | Where-Object Name -like "Probe*" | Select-Object -ExpandProperty Name -Unique).Count }
  [void](Press "NOIR Bar" "More icons"); [void](Until 4 { [F]::Shown("NOIR Tray") }); [F]::Pump(800); $seen = Until 4 { (Probes) -eq 43 }; Check "the rest is behind a button, $(Probes) in all" $seen
  Point (Thing "NOIR Tray" "Probe*"); [F]::Untray(20); $seen = Until 4 { (Probes) -eq 23 }; Check "icons that go while the panel is open leave it too: $(Probes)" $seen
  [F]::Untray(23); [F]::Pump(500); Check "and it closes with the last of them" (Until 3 { -not [F]::Shown("NOIR Tray") })
}
if ($pad) { Stop-Process -Id $pad.Id -Force -ErrorAction Ignore }; Get-Process notepad -ErrorAction Ignore | Stop-Process -Force
if ([F]::Refused) { Write-Output "::notice title=features $Part::a window of the test did not come to the front at once: $([F]::Refused) times" }
$now = Desktop; Check "the desktop never had to start again: $began, $now" ($now -eq $(if ($Part -eq "notes") { "" } else { $began }))
Start-Process $Exe exit; Start-Sleep 4
if ($failed) { exit 1 }
