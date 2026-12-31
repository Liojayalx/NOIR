# Uses NOIR's own parts the way a person does, with the mouse, the keyboard and a screen reader's view of them.
param([ValidateSet("bar", "dock", "menu", "band", "notes", "keys", "clip", "media", "tray")][string]$Part, [string]$Exe = "out\NOIR.exe")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -IgnoreWarnings -ReferencedAssemblies System.Windows.Forms, System.Drawing @"
using System; using System.Collections.Generic; using System.Drawing; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms;
public static class F {
  public struct RECT { public int Left, Top, Right, Bottom; public override string ToString() { return Left + "," + Top + "," + Right + "," + Bottom; } }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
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
  public static void Front(IntPtr h) { Keys(0x87); SetForegroundWindow(h); Thread.Sleep(300); }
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
  public static void Blank(int i, bool on) { icons[i].Icon = on ? icons[(i + 1) % icons.Count].Icon : null; }
  struct ID { public int Size; public IntPtr H; public int Uid; public Guid G; }
  [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref ID id, out RECT r);
  public static string IconRect(int i) {
    var w = (NativeWindow)typeof(NotifyIcon).GetField("window", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance).GetValue(icons[i]);
    var id = new ID { H = w.Handle, Uid = (int)typeof(NotifyIcon).GetField("id", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance).GetValue(icons[i]) }; id.Size = Marshal.SizeOf(id);
    RECT r; int e = Shell_NotifyIconGetRect(ref id, out r); return e + " " + r;
  }
  // A main window that belongs to an empty one, as Delphi makes them.
  public static Form Owned(bool hidden) {
    var o = new Form { Text = "Owner", FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual, Left = 0, Top = 0 }; if (hidden) { var x = o.Handle; } else { o.Show(); o.MinimumSize = new Size(0, 0); SetWindowPos(o.Handle, IntPtr.Zero, 0, 0, 0, 0, 4); }
    var f = new Form { Text = hidden ? "Hidden owner" : "Empty owner", Owner = o }; f.Show(o); return f;
  }
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int hh, int f);
}
"@
$failed = $false; $none = [IntPtr]::Zero; $A = [Windows.Automation.AutomationElement]; $pad = $null
function Check($what, $ok) {
  if ($ok) { Write-Output "::notice title=features $Part::ok: $what" } else { Write-Output "::error title=features $Part::FAILED: $what"; $script:failed = $true }
}
function Until($seconds, [scriptblock]$ok) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $ok) { return $true }; [F]::Pump(100) }; [bool](& $ok) }
# Everything in one of NOIR's windows, as a screen reader gets it.
function Things($window) {
  $h = [F]::Noir($window); if ($h -eq $none -or -not [F]::IsWindowVisible($h)) { return }
  $A::FromHandle($h).FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $c = $_.Current; [pscustomobject]@{ Name = $c.Name; Rect = $c.BoundingRectangle; Button = $c.ControlType -eq [Windows.Automation.ControlType]::Button; Focus = $c.HasKeyboardFocus; Element = $_ } }
}
function Thing($window, $like) { Things $window | Where-Object { $_.Name -like $like } | Select-Object -First 1 }
function Press($window, $like) { $t = Thing $window $like; if (-not $t) { return $false }; $t.Element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $true }
function Point($t) { [F]::Move([int]($t.Rect.X + $t.Rect.Width / 2), [int]($t.Rect.Y + $t.Rect.Height / 2)) }
function Names($window) { (Things $window | ForEach-Object { $_.Name }) -join " | " }
function Look($name) { if (Test-Path tests\look.ps1) { . tests\look.ps1 $name } }
function Notepad($text) { Set-Content "$env:TEMP\$text.txt" $text; $p = Start-Process notepad "$env:TEMP\$text.txt" -PassThru; [void](Until 10 { $p.Refresh(); $p.MainWindowHandle -ne $none }); $p }
function Pins($keys) { [void](New-Item HKCU:\Software\NOIR -Force); Set-ItemProperty HKCU:\Software\NOIR Pins ($keys -join "|") }

$state = [F]::State()
if ($Part -in "dock", "menu", "band") { Pins "noir:launcher", "noir:files", "$env:windir\System32\notepad.exe", "$env:windir\System32\charmap.exe", "noir:suite", "shell:RecycleBinFolder" }
if ($Part -eq "notes") { $k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener"; [void](New-Item $k -Force); Set-ItemProperty $k Value Allow }
if ($Part -eq "clip") { [void](New-Item HKCU:\Software\Microsoft\Clipboard -Force); Set-ItemProperty HKCU:\Software\Microsoft\Clipboard EnableClipboardHistory 0 }
Start-Process $Exe; [void](Until 20 { [F]::Shown("NOIR Bar") -and [F]::Shown("NOIR Dock") }); Start-Sleep 5

if ($Part -eq "bar") {
  $all = @(Things "NOIR Bar")
  Check "a screen reader finds the bar's buttons: $(($all | ForEach-Object Name) -join ' | ')" ($all.Count -ge 9 -and -not ($all | Where-Object { $_.Button -and -not $_.Name }))
  Look "bar"
  $pad = Notepad "in use"; [F]::Front($pad.MainWindowHandle)
  $clock = Thing "NOIR Bar" "*$((Get-Date).Year)*"; Point $clock
  Check "the clock's tip is the whole date: $(if (Until 3 { [F]::Shown('NOIR Tip') }) { Names 'NOIR Tip' })" ((Names "NOIR Tip") -like "*$((Get-Date).Year)*")
  Look "tip"; [F]::Click(2)
  Check "a click on the clock opens the calendar: $(if (Until 4 { [F]::Shown('NOIR Calendar') }) { Names 'NOIR Calendar' })" ((Names "NOIR Calendar") -like "*$((Get-Date).ToString('MMMM yyyy'))*")
  $r = [F]::Rect([F]::Noir("NOIR Calendar")); $c = $clock.Rect.X + $clock.Rect.Width / 2
  Check "it hangs below the clock: $r" ($r.Top -ge 28 -and $r.Top -lt 60 -and $r.Left -lt $c -and $r.Right -gt $c)
  Start-Sleep 1; Look "calendar"
  [void](Press "NOIR Calendar" "Next month"); Start-Sleep 1
  Check "next month" ((Names "NOIR Calendar") -like "*$((Get-Date -Day 1).AddMonths(1).ToString('MMMM yyyy'))*")
  [F]::Keys(0x22); [F]::Keys(0x22); Start-Sleep 1
  Check "Page Down goes two months on" ((Names "NOIR Calendar") -like "*$((Get-Date -Day 1).AddMonths(3).ToString('MMMM yyyy'))*")
  [F]::Keys(0x1B); Check "Esc closes it, and Notepad has the focus again" ((Until 3 { -not [F]::Shown("NOIR Calendar") }) -and [F]::GetForegroundWindow() -eq $pad.MainWindowHandle)
  [void](Press "NOIR Bar" "*$((Get-Date).Year)*"); [void](Until 4 { [F]::Shown("NOIR Calendar") }); [F]::Move(300, 500); [F]::Click(2)
  Check "a click elsewhere closes it too" (Until 3 { -not [F]::Shown("NOIR Calendar") })
  [void](Press "NOIR Bar" "Sound*"); Check "the sound panel opens: $(if (Until 4 { [F]::Shown('NOIR Sound') }) { Start-Sleep 1; Names 'NOIR Sound' })" ((Names "NOIR Sound") -like "*Volume*")
  Look "sound"; [void](Press "NOIR Bar" "Sound*"); Check "and closes with the same button" (Until 3 { -not [F]::Shown("NOIR Sound") })
  $t = Thing "NOIR Bar" "NOIR Suite"; [F]::Move([int]($t.Rect.X - 420), 14); [F]::Click(8)
  Check "a right click opens a menu: $(if (Until 4 { [F]::Shown('NOIR Menu') }) { Names 'NOIR Menu' })" ((Names "NOIR Menu") -like "*Task Manager*NOIR Settings*")
  Look "barmenu"; [F]::Keys(0x28); [F]::Keys(0x28); Start-Sleep 1
  Check "the arrow keys move through it" ((Things "NOIR Menu" | Where-Object Focus).Name -eq "Task Manager")
  [F]::Keys(0x1B)
}
if ($Part -eq "dock") {
  Check "the dock's names: $(Names 'NOIR Dock')" ((Names "NOIR Dock") -like "*Notepad*Character Map*Recycle Bin*")
  $one = Notepad "first"; $two = Notepad "second"; Start-Sleep 2; $icon = Thing "NOIR Dock" "Notepad, 2 windows"; Look "dock"
  Check "two windows of a pinned program share its place" ($null -ne $icon)
  Point $icon; Check "previews: $(if (Until 4 { [F]::Shown('NOIR Preview') }) { Start-Sleep 1; Names 'NOIR Preview' })" ((Names "NOIR Preview") -like "*first*second*" -or (Names "NOIR Preview") -like "*second*first*")
  Look "preview"; $r = [F]::Rect([F]::Noir("NOIR Preview")); Check "above the dock: $r" ($r.Bottom -le $icon.Rect.Y + 4 -and $r.Bottom -gt $icon.Rect.Y - 60)
  Point (Thing "NOIR Preview" "first*"); Start-Sleep 1; Check "they stay while the mouse is on them" ([F]::Shown("NOIR Preview")); [F]::Click(2)
  Check "a click brings that window to the front, and the previews go" ((Until 3 { -not [F]::Shown("NOIR Preview") }) -and [F]::GetForegroundWindow() -eq $one.MainWindowHandle)
  [F]::Move(20, 400); Start-Sleep 1; Point $icon; [void](Until 4 { [F]::Shown("NOIR Preview") }); Start-Sleep 1; [void](Press "NOIR Preview" "Close second*")
  Check "the cross closes the window" (Until 5 { $two.HasExited }); Check "and its picture" (Until 3 { (Names "NOIR Preview") -notlike "*second*" })
  [F]::Move(20, 400); Check "without the mouse they go" (Until 3 { -not [F]::Shown("NOIR Preview") })
  $icon = Thing "NOIR Dock" "first*"; Point $icon; [F]::Click(2); Check "a click on the app in use minimises it" (Until 3 { [F]::IsIconic($one.MainWindowHandle) })
  Start-Sleep 1; [F]::Click(2); Check "and another brings it back" (Until 3 { -not [F]::IsIconic($one.MainWindowHandle) -and [F]::GetForegroundWindow() -eq $one.MainWindowHandle })
  [F]::ShowWindow($one.MainWindowHandle, 6) | Out-Null; [F]::Move(20, 400); Start-Sleep 1; Point $icon; [void](Until 4 { [F]::Shown("NOIR Preview") }); Start-Sleep 1; Look "minimised"
  # Moving an app to another place.
  [F]::Move(20, 400); Start-Sleep 1; $map = Thing "NOIR Dock" "Character Map"; $first = Thing "NOIR Dock" "Apps"
  Point $map; [F]::Down(); foreach ($i in 1..12) { [F]::Move([int]($map.Rect.X + 20 + ($first.Rect.X - $map.Rect.X) * $i / 12), [int]($map.Rect.Y + 20)) }; Look "drag"; [F]::Up(); Start-Sleep 1
  $pins = (Get-ItemProperty HKCU:\Software\NOIR).Pins; Check "an app can be dragged to another place: $pins" ($pins -like "*charmap.exe|noir:launcher|noir:files*")
  Check "and nothing was started by that" (-not (Get-Process charmap -ErrorAction Ignore))
  [void](Press "NOIR Dock" "Character Map"); Check "it still starts" (Until 6 { Get-Process charmap -ErrorAction Ignore }); Stop-Process -Name charmap
  $map = 1..30 | ForEach-Object { Start-Process mspaint -PassThru } | Select-Object -First 0
}
if ($Part -eq "menu") {
  1..3 | ForEach-Object { $f = "$env:USERPROFILE\Documents\Lately $_.txt"; Set-Content $f $_; Start-Process $f; Start-Sleep 1 }; Start-Sleep 2; Get-Process notepad | Stop-Process
  Point (Thing "NOIR Dock" "Notepad"); [F]::Click(8)
  Check "an app's menu: $(if (Until 6 { [F]::Shown('NOIR Menu') }) { Names 'NOIR Menu' })" ((Names "NOIR Menu") -like "*Lately*.txt*Run as administrator*Open file location*Unpin from dock*")
  Look "appmenu"; [void](Press "NOIR Menu" "Lately 2.txt"); Check "a file opened lately opens again" (Until 6 { Get-Process notepad -ErrorAction Ignore | Where-Object MainWindowTitle -like "Lately 2*" })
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
  $r = [F]::Progress($f.Handle, 2, 60); [F]::Pump(800); $half = Shot; $n = Differ $plain $half 0.75 1; Check "progress shows on its place: 0x$($r.ToString('X')), $n pixels" ($r -eq 0 -and $n -gt 20); Look "progress"
  [void][F]::Progress($f.Handle, 4, 0); [F]::Pump(800); $n = Differ $half (Shot) 0.75 1; Check "in another colour after an error: $n pixels" ($n -gt 15)
  $r = [F]::Badge($f.Handle, $true); [F]::Pump(800); $n = Differ $half (Shot) 0 0.5; Check "a badge shows: 0x$($r.ToString('X')), $n pixels" ($r -eq 0 -and $n -gt 20); Look "badge"
  [void][F]::Badge($f.Handle, $false); [void][F]::Progress($f.Handle, 0, 0); [F]::Pump(800); $n = Differ $plain (Shot) 0 1; Check "and both go again: $n pixels" ($n -lt 12)
  [void][F]::Tab($f.Handle, $false); Check "a program can take its place away" (Until 3 { -not (Thing "NOIR Dock" "Probe app") }); [void][F]::Tab($f.Handle, $true); Check "and give it back" (Until 3 { Thing "NOIR Dock" "Probe app" })
  $pad = Notepad "in front"; [F]::Front($pad.MainWindowHandle); [F]::Pump(1000); $plain = Shot; [void][F]::FlashWindow($f.Handle, $true); [F]::Pump(1000); $n = Differ $plain (Shot) 0 1; Check "a window that wants attention stands out: $n pixels" ($n -gt 100); Look "attention"
  [F]::Front($f.Handle); [F]::Pump(500); [F]::Front($pad.MainWindowHandle); [F]::Pump(1000); $n = Differ $plain (Shot) 0 1; Check "until it had the focus: $n pixels" ($n -lt 12)
  $x = [F]::Owned($false); $y = [F]::Owned($true); [F]::Pump(2000)
  Check "a main window with an empty owner has a place, one that asks for none has none: $(Names 'NOIR Dock')" ((Names "NOIR Dock") -like "*Empty owner*" -and (Names "NOIR Dock") -notlike "*Hidden owner*")
  $x.Close(); $y.Close(); $f.Close()
}
if ($Part -eq "notes") {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
  function Toast($title, $more = "", $actions = "<action content='Open display' activationType='protocol' arguments='ms-settings:display'/><action content='Later' activationType='system' arguments='dismiss'/>") {
    $x = New-Object Windows.Data.Xml.Dom.XmlDocument
    $x.LoadXml("<toast launch='ms-settings:about' activationType='protocol'><visual><binding template='ToastGeneric'><text>$title</text><text>A line that is long enough to need more than one line in the pop-up, so that it wraps</text>$more</binding></visual><actions>$actions</actions></toast>")
    [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show((New-Object Windows.UI.Notifications.ToastNotification $x))
  }
  function Windows { $h = $none; while (($h = [F]::FindWindowEx($none, $h, "Windows.UI.Core.CoreWindow", "New notification")) -ne $none) { if ([F]::IsWindowVisible($h) -and [F]::Cloaked($h) -eq 0) { return $true } }; $false }
  function Settings { $ok = Until 8 { Get-Process SystemSettings -ErrorAction Ignore }; Start-Sleep 1; Get-Process SystemSettings -ErrorAction Ignore | Stop-Process -Force; $ok }
  $old = Thing "NOIR Bar" "*otification*"; Check "the bell: $($old.Name)" ($null -ne $old)
  Toast "One"; $seen = Until 8 { [F]::Shown("NOIR Notification") }; Start-Sleep 1; Check "a notification pops up in NOIR's style: $(Names 'NOIR Notification')" ($seen -and (Names "NOIR Notification") -like "*One*A line*Open display*Later*"); Look "toast"
  Check "and Windows' own does not" (-not (Windows))
  [void](Press "NOIR Notification" "*One*"); Check "a click on it does what the app wants" (Settings); Check "it goes" (Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Two"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Open display"); Check "its buttons work" (Settings); [void](Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Three"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Start-Sleep 1; [void](Press "NOIR Notification" "Dismiss"); Check "the cross sends it away" (Until 4 { -not [F]::Shown("NOIR Notification") })
  Toast "Answer me" "" "<input id='t' type='text' placeHolderContent='Reply'/><action content='Send' arguments='x'/>"; $w = Until 8 { Windows }; Check "one with a field to type in is left to Windows" ($w -and -not [F]::Shown("NOIR Notification")); Look "reply"
  [void](Until 12 { -not (Windows) }); Start-Sleep 1
  Toast "Four"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Check "without a click it goes by itself" (Until 15 { -not [F]::Shown("NOIR Notification") })
  Check "the bell counts them: $((Thing 'NOIR Bar' '*otification*').Name)" (Until 8 { (Thing "NOIR Bar" "*otification*").Name -match "^\d+ notifications" })
  [void](Press "NOIR Bar" "*otification*"); Check "the list: $(if (Until 4 { [F]::Shown('NOIR Notifications') }) { Start-Sleep 1; Names 'NOIR Notifications' })" ((Names "NOIR Notifications") -like "*Four*Clear all*" -or (Names "NOIR Notifications") -like "*Clear all*Four*"); Look "notes"
  $n = @(Things "NOIR Notifications" | Where-Object Name -eq "Dismiss").Count; [void](Press "NOIR Notifications" "Dismiss"); Check "one can be removed" (Until 6 { @(Things "NOIR Notifications" | Where-Object Name -eq "Dismiss").Count -eq $n - 1 })
  [void](Press "NOIR Notifications" "Clear all"); Check "or all: $(if (Until 6 { (Names 'NOIR Notifications') -like '*Nothing new*' }) { 'none left' })" ((Names "NOIR Notifications") -like "*Nothing new*"); [F]::Keys(0x1B)
  # NOIR ends while a notification is up: Windows shows the next one itself.
  Toast "Five"; [void](Until 8 { [F]::Shown("NOIR Notification") }); Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " guard " } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
  Start-Sleep 9; Toast "Six"; Check "Windows' own are back when NOIR has gone" (Until 8 { Windows })
}
if ($Part -eq "keys") {
  $one = Notepad "one"; $two = Notepad "two"; [F]::Front($one.MainWindowHandle); [F]::Front($two.MainWindowHandle); [F]::Move(5, 400)
  [F]::Hold(0x12); [F]::Keys(0x09); $seen = Until 3 { [F]::Shown("NOIR Switcher") }; Start-Sleep 1; Check "Alt+Tab shows the windows: $(Names 'NOIR Switcher')" ($seen -and (Names "NOIR Switcher") -like "*two*one*"); Look "alttab"
  [F]::Release(0x12); Check "letting go goes to the one before" ((Until 3 { -not [F]::Shown("NOIR Switcher") }) -and (Until 2 { [F]::GetForegroundWindow() -eq $one.MainWindowHandle }))
  [F]::Hold(0x12); [F]::Keys(0x09); [void](Until 3 { [F]::Shown("NOIR Switcher") }); [F]::Keys(0x1B); [F]::Release(0x12); Check "Esc stays with the same one" ((Until 3 { -not [F]::Shown("NOIR Switcher") }) -and [F]::GetForegroundWindow() -eq $one.MainWindowHandle)
  [F]::Keys(0x5B, 0x09); $seen = Until 4 { [F]::Shown("NOIR Switcher") }; Start-Sleep 1; Check "Win+Tab shows all windows and desktops, and stays: $(Names 'NOIR Switcher')" ($seen -and [F]::Shown("NOIR Switcher") -and (Names "NOIR Switcher") -like "*Desktop 1*New*two*"); Look "overview"
  [F]::Keys(0x27); [F]::Keys(0x0D); Check "the arrow keys and Enter choose" ((Until 3 { -not [F]::Shown("NOIR Switcher") }) -and (Until 2 { [F]::GetForegroundWindow() -eq $two.MainWindowHandle }))
  [F]::Keys(0x5B, 0x09); [void](Until 4 { [F]::Shown("NOIR Switcher") }); Start-Sleep 1; Point (Thing "NOIR Switcher" "one*"); Start-Sleep 1; [void](Press "NOIR Switcher" "Close one*"); Check "a window can be closed there" ((Until 5 { $one.HasExited }) -and (Until 3 { (Names "NOIR Switcher") -notlike "*one -*" })); [F]::Keys(0x1B)
  [F]::Front($two.MainWindowHandle); $area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  [F]::Keys(0x5B, 0x5A); $seen = Until 4 { [F]::Shown("NOIR Layouts") }; Start-Sleep 1; Check "Win+Z shows the layouts" $seen; Look "layouts"
  [void](Press "NOIR Layouts" "Layout 4, part 4"); [void](Until 3 { -not [F]::Shown("NOIR Layouts") }); Start-Sleep 1; $r = [F]::Rect($two.MainWindowHandle)
  Check "and puts the window in a quarter of the screen: $r" ([math]::Abs($r.Left - 512) -le 2 -and [math]::Abs($r.Right - 1024) -le 2 -and [math]::Abs($r.Bottom - 708) -le 2 -and [math]::Abs($r.Top - 368) -le 2)
  [void][F]::ShowWindow($two.MainWindowHandle, 3); Start-Sleep 1; [F]::Keys(0x5B, 0x5A); [void](Until 4 { [F]::Shown("NOIR Layouts") }); Start-Sleep 1; [void](Press "NOIR Layouts" "Layout 1, part 1"); Start-Sleep 2; $r = [F]::Rect($two.MainWindowHandle)
  Check "a maximised one too: $r" (-not [F]::IsZoomed($two.MainWindowHandle) -and [math]::Abs($r.Left) -le 2 -and [math]::Abs($r.Right - 512) -le 2 -and [math]::Abs($r.Top - 28) -le 2)
  [F]::Front($two.MainWindowHandle); [F]::Keys(0x5B, 0x11, 0x54); $seen = Until 3 { [F]::Shown("NOIR Volume") }; Check "Win+Ctrl+T keeps a window on top, and says so: $(Names 'NOIR Volume')" ($seen -and [F]::Topmost($two.MainWindowHandle) -and (Names "NOIR Volume") -like "*Always on top*"); Look "ontop"
  [F]::Keys(0x5B, 0x11, 0x54); Start-Sleep 1; Check "and again lets it go" (-not [F]::Topmost($two.MainWindowHandle))
}
if ($Part -eq "clip") {
  $pad = Notepad "paste here"; [F]::Front($pad.MainWindowHandle)
  [F]::Keys(0x5B, 0x56); Check "Win+V offers to turn the history on: $(if (Until 4 { [F]::Shown('NOIR Clipboard') }) { Start-Sleep 1; Names 'NOIR Clipboard' })" ((Names "NOIR Clipboard") -like "*Turn on*"); Look "clipoff"
  [void](Press "NOIR Clipboard" "Turn on"); Start-Sleep 2; [F]::Keys(0x1B); Start-Sleep 1
  foreach ($t in "alpha text", "beta text", "gamma text") { [Windows.Forms.Clipboard]::SetText($t); Start-Sleep 1 }
  $b = New-Object Drawing.Bitmap 200, 120; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Teal); [Windows.Forms.Clipboard]::SetImage($b); Start-Sleep 2
  [F]::Front($pad.MainWindowHandle); [F]::Keys(0x5B, 0x56); [void](Until 4 { [F]::Shown("NOIR Clipboard") }); $seen = Until 6 { (Names "NOIR Clipboard") -like "*gamma text*beta text*alpha text*" }; Check "it lists what was copied: $(Names 'NOIR Clipboard')" $seen; Start-Sleep 1; Look "clip"
  [void](Press "NOIR Clipboard" "alpha text"); Start-Sleep 2; $text = ($A::FromHandle($pad.MainWindowHandle).FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition($A::ClassNameProperty, "Edit"))))
  $got = if ($text) { $p = $null; if ($text.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { $p.Current.Value } }; Check "and pastes it into the window in use: '$got'" ($got -like "*alpha text*")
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
  $chrome = "C:\Program Files\Google\Chrome\Application\chrome.exe"
  Start-Process $chrome "--no-first-run --no-default-browser-check --user-data-dir=$env:TEMP\chrome --autoplay-policy=no-user-gesture-required file:///$($page -replace '\\', '/')"
  $seen = Until 25 { Thing "NOIR Bar" "Probe song*" }; Check "the bar says what is playing: $((Thing 'NOIR Bar' 'Probe song*').Name)" ((Thing "NOIR Bar" "Probe song*").Name -eq "Probe song  $([char]0x2022)  Probe artist"); Look "playing"
  function Title { (Get-Process chrome -ErrorAction Ignore | Where-Object MainWindowTitle | Select-Object -First 1).MainWindowTitle }
  [void](Press "NOIR Bar" "Pause"); Check "pause: $(if (Until 6 { (Title) -like 'paused*' }) { Title })" ((Title) -like "paused*"); Check "the button is for playing now" (Until 4 { Thing "NOIR Bar" "Play" })
  [void](Press "NOIR Bar" "Probe song*"); [void](Until 4 { [F]::Shown("NOIR Sound") }); Start-Sleep 2; Check "the sound panel has it too: $(Names 'NOIR Sound')" ((Names "NOIR Sound") -like "*Probe song*Probe artist*Play*"); Look "mediapanel"
  [void](Press "NOIR Sound" "Play"); Check "play: $(if (Until 6 { (Title) -like 'playing*' }) { Title })" ((Title) -like "playing*")
  Get-Process chrome | Stop-Process -Force; Check "gone with the browser" (Until 10 { -not (Thing "NOIR Bar" "Probe song*") })
}
if ($Part -eq "tray") {
  [F]::Tray(3); [F]::Pump(1500); $t = Thing "NOIR Bar" "Probe 1"; Check "tray icons have their names: $(Names 'NOIR Bar')" ($null -ne $t); Look "tray"
  Point $t; [F]::Pump(500); [F]::Click(2); [F]::Pump(900); [F]::Click(8); [F]::Pump(900); [F]::Click(2); [F]::Click(2); [F]::Pump(900)
  Check "the app hears of moves, clicks and double clicks: $([F]::Told -join ', ')" (([F]::Told -join ", ") -like "*move 1*click 1 Left*click 1 Right*double 1*")
  $r = [F]::IconRect(1); $x = "0 $([int]$t.Rect.X),$([int]$t.Rect.Y),$([int]($t.Rect.X + $t.Rect.Width)),$([int]($t.Rect.Y + $t.Rect.Height))"; Check "and can ask where its icon is: $r" ($r -eq $x)
  [F]::Tray(40); [F]::Pump(2500); $clock = Thing "NOIR Bar" "*$((Get-Date).Year)*"; $over = @(Things "NOIR Bar" | Where-Object { $_.Name -like "Probe*" -and $_.Rect.X -lt $clock.Rect.X + $clock.Rect.Width }).Count
  Check "many icons do not run into the clock: $over do" ($over -eq 0 -and (Thing "NOIR Bar" "More icons")); Look "manytray"
  [void](Press "NOIR Bar" "More icons"); [void](Until 4 { [F]::Shown("NOIR Tray") }); [F]::Pump(800); $n = @(Things "NOIR Tray").Count + @(Things "NOIR Bar" | Where-Object Name -like "Probe*").Count; Check "the rest is behind a button, $n in all" ($n -ge 43); Look "moretray"
}
if ($pad) { Stop-Process -Id $pad.Id -Force -ErrorAction Ignore }; Get-Process notepad -ErrorAction Ignore | Stop-Process -Force
Check "the desktop is still the same one" (@(Get-CimInstance Win32_Process -Filter "Name='noir-shell.exe'" | Where-Object { $_.CommandLine -notmatch " (guard|files)" -and ((Get-Date) - $_.CreationDate).TotalSeconds -gt 12 }).Count -eq $(if ($Part -eq "notes") { 0 } else { 1 }))
Start-Process $Exe exit; Start-Sleep 4
if ($failed) { exit 1 }
