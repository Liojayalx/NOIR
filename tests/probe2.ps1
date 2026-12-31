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
function Press($window, $like) { $t = Thing $window $like; if (-not $t) { return $false }; $t.Element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $true }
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
# Pictures for the message: themes on the whole screen, the panel with emoji, answers in the search.
$S = "NOIR Settings"; $none = [IntPtr]::Zero
function Root($name) { $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))) }
function In($window, $name) { $w = Root $window; if ($w) { $w.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))) } }
function Clicks($window, $name) { (Root $window).FindFirst("Descendants", (New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::IsInvokePatternAvailableProperty, $true)), (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))))) }
function Do($e) { if ($e) { $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $true } }
"screen: $([F]::Widest())"; Start-Sleep 3; (New-Object -ComObject Shell.Application).MinimizeAll(); $w = [F]::FindWindowEx($none, $none, "#32770", [NullString]::Value); if ($w -ne $none) { [void][F]::PostMessage($w, 0x10, $none, $none) }; Start-Sleep 2
$d = [F]::FindWindowEx($none, $none, [NullString]::Value, "NOIR // LAUNCH")
Start-Process $Exe "settings personalization"; [void](Until 30 { Root $S }); [void](Until 30 { In $S "Sunset" }); Start-Sleep 2; $h = [F]::FindWindowEx($none, $none, [NullString]::Value, $S)
foreach ($t in "Neon", "Emerald", "Frost", "Midnight", "Sakura", "Blood Moon") {
  [void][F]::ShowWindow($h, 9); Start-Sleep 1; [void](Do (Clicks $S $t)); Start-Sleep 4
  if ($t -eq "Neon") { Pic "settings" $none }
  [void][F]::ShowWindow($h, 6); Start-Sleep 1; [F]::Keys(0x5B); Start-Sleep 2; Pic ($t.ToLower() -replace " ") $none; [F]::Keys(0x1B); Start-Sleep 1
}
[void][F]::PostMessage($h, 0x10, $none, $none); Start-Sleep 1
function Search($text) { Start-Sleep -Milliseconds 400; if (-not [F]::IsWindowVisible($d)) { [F]::Keys(0x5B); [void](Until 5 { [F]::IsWindowVisible($d) }); Start-Sleep 1 }; (In "NOIR // LAUNCH" "Search apps and tools").GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep 1; $d }
$i = 0; foreach ($q in "5'11 in cm", "time in tokyo", "3 pm london in new york", "timer 25 min") { $i++; Pic "answer$i" (Search $q) }; [F]::Keys(0x1B); Start-Sleep 1
$E = "NOIR Emoji"; $pad = Notepad "Nice"; [F]::Front($pad.MainWindowHandle); [F]::Hold(0x5B); [F]::Keys(0xBE); [F]::Release(0x5B); [void](Until 10 { [F]::Shown($E) }); Start-Sleep 1
foreach ($tab in "Smileys", "Food", "Signs", "Faces") { [void](Press $E $tab); Start-Sleep 1; Pic $tab.ToLower() $E 0 }
[void](Press $E "Recent"); foreach ($k in 0x48, 0x45, 0x41, 0x52, 0x54) { [F]::Keys($k) }; Start-Sleep 1; Pic "heart" $E 0; [F]::Keys(0x1B); Stop-Process $pad; Start-Sleep 1
[void](Press "NOIR Bar" "NOIR Suite"); [void](Until 4 { [F]::Shown("NOIR Suite") }); Start-Sleep 1; Pic "suite" "NOIR Suite" 0
Start-Process $Exe exit; Start-Sleep 4
