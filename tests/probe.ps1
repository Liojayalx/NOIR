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
    for (int i = 0; i < n; i++) {
      var b = new Bitmap(16, 16); using (var g = Graphics.FromImage(b)) { g.Clear(Color.Transparent); g.FillEllipse(Brushes.White, 1, 1, 14, 14); g.DrawString(((char)('A' + i % 26)).ToString(), new Font("Arial", 7), Brushes.Black, 3, 2); }
      var t = new NotifyIcon { Icon = Icon.FromHandle(b.GetHicon()), Text = "Probe " + i, Visible = true }; int k = i;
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


$codec = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"; $quality = New-Object Drawing.Imaging.EncoderParameters 1; $quality.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 82L
function Pic($name, $h, $margin = 6) {
  if ($h -is [string]) { $h = [F]::Noir($h) }
  if ($h -eq [IntPtr]::Zero) { $r = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $x, $y, $w, $hh = $r.X, $r.Y, $r.Width, $r.Height } else { $r = [F]::Rect($h); $x, $y, $w, $hh = ($r.Left - $margin), ($r.Top - $margin), ($r.Right - $r.Left + 2 * $margin), ($r.Bottom - $r.Top + 2 * $margin) }
  $b = New-Object Drawing.Bitmap $w, $hh; [Drawing.Graphics]::FromImage($b).CopyFromScreen($x, $y, 0, 0, $b.Size); $m = New-Object IO.MemoryStream; $b.Save($m, $codec, $quality)
  $t = [Convert]::ToBase64String($m.ToArray()); for ($i = 0; $i -lt $t.Length; $i += 8000) { "PIC ${name}: " + $t.Substring($i, [math]::Min(8000, $t.Length - $i)) }
}
Add-Type @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class T {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int r, int n);
  static readonly Stopwatch w = Stopwatch.StartNew(); static readonly List<string> log = new List<string>(); static volatile bool on;
  static IntPtr Noir(string t) { return FindWindowEx(IntPtr.Zero, IntPtr.Zero, "NOIR", t); }
  public static void Say(string s) { lock (log) log.Add("[" + s + "]"); }
  public static void Start() { lock (log) log.Clear(); w.Restart(); on = true; new Thread(() => { var last = ""; while (on) {
    var f = GetForegroundWindow(); var t = new StringBuilder(60); var c = new StringBuilder(60); GetWindowText(f, t, 60); GetClassName(f, c, 60);
    var b = FindWindowEx(IntPtr.Zero, IntPtr.Zero, "Windows.UI.Core.CoreWindow", "New notification"); int cl = 0; if (b != IntPtr.Zero) DwmGetWindowAttribute(b, 14, out cl, 4);
    var now = (IsWindowVisible(Noir("NOIR Notifications")) ? "PANEL " : "") + (IsWindowVisible(Noir("NOIR Notification")) ? "popup " : "") + "banner:" + (b == IntPtr.Zero ? "none" : (IsWindowVisible(b) ? "shown" : "hidden") + (cl != 0 ? "+" + cl : "")) + " keyboard:" + c + "/" + t;
    if (now != last) { lock (log) log.Add(w.ElapsedMilliseconds + " " + now); last = now; } Thread.Sleep(3); } }).Start(); }
  public static string Stop() { on = false; Thread.Sleep(30); lock (log) return string.Join(" | ", log); }
}
"@
if ($true) {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
  function Toast($title, $more = "", $actions = "<action content='Open display' activationType='protocol' arguments='ms-settings:display'/><action content='Later' activationType='system' arguments='dismiss'/>") {
    $x = New-Object Windows.Data.Xml.Dom.XmlDocument
    $x.LoadXml("<toast launch='ms-settings:about' activationType='protocol'><visual><binding template='ToastGeneric'><text>$title</text><text>A line that is long enough to need more than one line in the pop-up, so that it wraps</text>$more</binding></visual><actions>$actions</actions></toast>")
    [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show((New-Object Windows.UI.Notifications.ToastNotification $x))
  }
  function Windows { $h = $none; while (($h = [F]::FindWindowEx($none, $h, "Windows.UI.Core.CoreWindow", "New notification")) -ne $none) { if ([F]::IsWindowVisible($h) -and [F]::Cloaked($h) -eq 0) { return $true } }; $false }
  function Settings { $ok = Until 8 { Get-Process SystemSettings -ErrorAction Ignore }; Start-Sleep 1; Get-Process SystemSettings -ErrorAction Ignore | Stop-Process -Force; $ok }
  $old = Thing "NOIR Bar" "*otification*"; Check "the bell: $($old.Name) $($old.Help)" ($null -ne $old); Loud
  Toast "One"; $seen = Until 8 { [F]::Shown("NOIR Notification") }; Start-Sleep 1; Check "a notification pops up in NOIR's style: $(Names 'NOIR Notification')" ($seen -and (Names "NOIR Notification") -like "*One*A line*Open display*Later*")
  Check "and Windows' own does not" (-not (Windows))
  [void](Press "NOIR Notification" "*One*"); Check "a click on it does what the app wants" (Settings); Check "it goes" (Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Two"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Open display"); Check "its buttons work" (Settings); [void](Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Three"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Dismiss"); Check "the cross sends it away" (Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Answer me" "" "<input id='t' type='text' placeHolderContent='Reply'/><action content='Send' arguments='x'/>"; $w = Until 8 { Windows }; Check "one with a field to type in is left to Windows" ($w -and -not [F]::Shown("NOIR Notification"))
  [void](Until 12 { -not (Windows) }); Start-Sleep 1
  Toast "Four"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Check "without a click it goes by itself" (Until 15 { -not [F]::Shown("NOIR Notification") })
  Toast "Uno"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Dismiss"); [void](Until 4 { -not [F]::Shown("NOIR Notification") }); Toast "Due"
  $twice = $false; $again = $false; $seen = Until 12 { if (Windows) { $script:twice = $true }; $n = if ([F]::Shown("NOIR Notification")) { Names "NOIR Notification" }; if ($n -like "*Uno*") { $script:again = $true }; $n -like "*Due*" }; 1..20 | ForEach-Object { if (Windows) { $twice = $true }; Start-Sleep -Milliseconds 100 }
  Check "one right after one that was dismissed shows once, in NOIR's style: Windows' own too $twice, the old one again $again" ($seen -and -not $twice -and -not $again)
  Check "the bell counts them: $((Thing 'NOIR Bar' '*otification*').Name)" (Until 8 { $b = Thing "NOIR Bar" "*otification*"; $b.Name -match "^\d+$" -and $b.Help -eq "$($b.Name) notifications" })
  [void](Press "NOIR Bar" "*otification*"); Check "the list: $(if (Until 4 { [F]::Shown('NOIR Notifications') }) { Start-Sleep 1; Names 'NOIR Notifications' })" ((Names "NOIR Notifications") -like "*Four*Clear all*" -or (Names "NOIR Notifications") -like "*Clear all*Four*")
  $n = @(Things "NOIR Notifications" | Where-Object Name -eq "Dismiss").Count; [void](Press "NOIR Notifications" "Dismiss"); Check "one can be removed" (Until 6 { @(Things "NOIR Notifications" | Where-Object Name -eq "Dismiss").Count -eq $n - 1 })
  [T]::Start(); [T]::Say("clear")
  [void](Press "NOIR Notifications" "Clear all"); Check "or all: $(if (Until 6 { (Names 'NOIR Notifications') -like '*Nothing new*' }) { 'none left' } else { Names 'NOIR Notifications' })" ((Names "NOIR Notifications") -like "*Nothing new*"); [T]::Say("esc"); [F]::Keys(0x1B); [T]::Say("esc sent")
  # The switches above the list. This PC may have none of them, so one is made for the test: how Windows keeps the night light, off.
  $k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default`$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"; $was = (Get-ItemProperty $k -ErrorAction Ignore).Data
  if (-not $was) { [void](New-Item $k -Force); Set-ItemProperty $k Data ([byte[]](0x43, 0x42, 0x01, 0, 0x0A, 0x02, 0x01, 0, 0x2A, 0x06, 0xB1, 0xC1, 0xE2, 0xA7, 0x06, 0x2A, 0x2B, 0x0E, 0x13, 0x43, 0x42, 0x01, 0, 0xD0, 0x0A, 0x02, 0xC6, 0x14, 0xAC, 0xE7, 0x82, 0xAF, 0xE1, 0xB5, 0xE9, 0xEC, 0x01, 0, 0, 0, 0)) -Type Binary }
  function Night { (Get-ItemProperty $k).Data[18] -eq 0x15 }
  [T]::Say("open again")
  $on = Night; [void](Press "NOIR Bar" "*otification*"); [void](Until 4 { [F]::Shown("NOIR Notifications") }); Check "the switches this PC has: $(if (Until 10 { Thing 'NOIR Notifications' 'Night light' }) { Names 'NOIR Notifications' })" ($null -ne (Thing "NOIR Notifications" "Night light") -and $null -ne (Thing "NOIR Notifications" "Screenshot"))
  "LOG $([T]::Stop())"; "NOW shown $([F]::Shown('NOIR Notifications')): $(Names 'NOIR Notifications')"; "DATA $((Get-ItemProperty $k).Data -join ',')"
  [void](Press "NOIR Notifications" "Night light"); Check "a click flips one: was $on" (Until 6 { (Night) -ne $on }); $t = [Diagnostics.Stopwatch]::StartNew(); $seen = Until 3 { (Thing "NOIR Notifications" "Night light").Help -eq $(if ($on) { "Off" } else { "On" }) }; Check "and it shows, $($t.ElapsedMilliseconds) ms later" $seen
  Start-Sleep 1; [void](Press "NOIR Notifications" "Night light"); Check "and back" (Until 6 { (Night) -eq $on }); [F]::Keys(0x1B)
  # NOIR ends while a notification is up: Windows shows the next one itself.
  Toast "Five"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " guard " } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
  Start-Sleep 9; Toast "Six"; Check "Windows' own are back when NOIR has gone" (Until 8 { Windows })
}
Start-Process $Exe exit; Start-Sleep 3
