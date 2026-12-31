param([string]$What)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, System.Runtime.WindowsRuntime
Add-Type -IgnoreWarnings -ReferencedAssemblies System.Drawing, System.Windows.Forms @"
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms;
public static class P {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool SetProp(IntPtr h, string n, IntPtr v);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h, string n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int RegisterWindowMessage(string n);
  [DllImport("user32.dll")] public static extern bool RegisterShellHookWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool FlashWindow(IntPtr h, bool b);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int s);
  [DllImport("dwmapi.dll")] static extern int DwmRegisterThumbnail(IntPtr d, IntPtr s, out IntPtr t);
  [DllImport("dwmapi.dll")] static extern int DwmUpdateThumbnailProperties(IntPtr t, ref PROPS p);
  [DllImport("dwmapi.dll")] static extern int DwmQueryThumbnailSourceSize(IntPtr t, out Size s);
  public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential, Pack=1)] struct PROPS { public int Flags; public RECT To, From; public byte Opacity; public int Visible, Client; }
  [DllImport("user32.dll")] static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref Point p, ref Size s, IntPtr src, ref Point sp, int key, ref BLEND b, int flags);
  [StructLayout(LayoutKind.Sequential, Pack=1)] struct BLEND { public byte Op, Flags, Alpha, Format; }
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr d, IntPtr o);
  public static List<string> Log = new List<string>();
  static void Say(string s) { lock (Log) Log.Add(s); }
  public static string Windows() {
    var v = new StringBuilder();
    EnumWindows((h, l) => { if (IsWindowVisible(h)) { var c = new StringBuilder(99); var t = new StringBuilder(99); GetClassName(h, c, 99); GetWindowText(h, t, 99); int pid; GetWindowThreadProcessId(h, out pid); string n = "?"; try { n = System.Diagnostics.Process.GetProcessById(pid).ProcessName; } catch { } if (c.ToString().Contains("CoreWindow")) v.AppendLine("WINDOW " + c + " / " + t + " / " + n); } return true; }, IntPtr.Zero);
    return v.ToString();
  }
  // A window that notes what it is sent.
  public class Spy {
    public static int Hook; public IntPtr Handle; readonly Proc run;
    public Spy(string cls, bool top) {
      run = On; var w = new WNDCLASS { Run = run, Name = cls, Instance = GetModuleHandle(null) }; RegisterClass(ref w);
      Handle = CreateWindowEx(0x80 | (top ? 8 : 0), cls, "", unchecked((int)0x80000000), 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, w.Instance, IntPtr.Zero);
      Say("made " + cls + " " + Handle.ToString("X"));
    }
    IntPtr On(IntPtr h, int m, IntPtr w, IntPtr l) {
      if (m >= 0x400 && m < 0xC000) Say("message WM_USER+" + (m - 0x400) + " (0x" + m.ToString("X") + ") w=" + w.ToString("X") + " l=" + l.ToString("X"));
      if (m == Hook && Hook != 0) Say("shell hook code 0x" + w.ToString("X") + " window " + l.ToString("X"));
      if (m == 0x4A) { var d = (Data)Marshal.PtrToStructure(l, typeof(Data)); var b = new byte[Math.Min(d.Size, 64)]; if (d.P != IntPtr.Zero) Marshal.Copy(d.P, b, 0, b.Length); Say("copydata kind " + d.Kind + " size " + d.Size + " " + BitConverter.ToString(b)); }
      return DefWindowProc(h, m, w, l);
    }
  }
  [DllImport("kernel32.dll")] static extern IntPtr GetModuleHandle(string n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(int ex, string c, string t, int style, int x, int y, int w, int h, IntPtr p, IntPtr menu, IntPtr i, IntPtr l);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  // EnumWindows leaves the shell's own surfaces out.
  public static string Cores() {
    var v = new StringBuilder(); var h = IntPtr.Zero;
    while ((h = FindWindowEx(IntPtr.Zero, h, "Windows.UI.Core.CoreWindow", null)) != IntPtr.Zero) { var t = new StringBuilder(99); GetWindowText(h, t, 99); int pid, c; GetWindowThreadProcessId(h, out pid); DwmGetWindowAttribute(h, 14, out c, 4); RECT r; GetWindowRect(h, out r); string n = "?"; try { n = System.Diagnostics.Process.GetProcessById(pid).ProcessName; } catch { }
      v.AppendLine("CORE " + h.ToString("X") + " '" + t + "' " + n + " visible " + IsWindowVisible(h) + " cloaked " + c + " " + r.Left + "," + r.Top + "," + r.Right + "," + r.Bottom); }
    return v.ToString();
  }
  public static IntPtr Toast() { var h = IntPtr.Zero; while ((h = FindWindowEx(IntPtr.Zero, h, "Windows.UI.Core.CoreWindow", null)) != IntPtr.Zero) { var t = new StringBuilder(99); GetWindowText(h, t, 99); if (t.ToString().ToLower().Contains("notification")) return h; } return IntPtr.Zero; }
  struct Data { public IntPtr Kind; public int Size; public IntPtr P; }
  delegate IntPtr Proc(IntPtr h, int m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct WNDCLASS { public int Style; public Proc Run; public int A, B; public IntPtr Instance, Icon, Cursor, Brush; public string Menu, Name; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern ushort RegisterClass(ref WNDCLASS c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr DefWindowProc(IntPtr h, int m, IntPtr w, IntPtr l);
  static readonly Proc Def = DefWindowProc;
  public static void Pump(int ms) { var t = System.Diagnostics.Stopwatch.StartNew(); while (t.ElapsedMilliseconds < ms) { Application.DoEvents(); Thread.Sleep(5); } }

  [ComImport, Guid("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  public interface ITaskbarList3 {
    [PreserveSig] int HrInit(); [PreserveSig] int AddTab(IntPtr h); [PreserveSig] int DeleteTab(IntPtr h); [PreserveSig] int ActivateTab(IntPtr h); [PreserveSig] int SetActiveAlt(IntPtr h);
    [PreserveSig] int MarkFullscreen(IntPtr h, bool f); [PreserveSig] int SetProgressValue(IntPtr h, ulong a, ulong b); [PreserveSig] int SetProgressState(IntPtr h, int s);
    [PreserveSig] int RegisterTab(IntPtr a, IntPtr b); [PreserveSig] int UnregisterTab(IntPtr a); [PreserveSig] int SetTabOrder(IntPtr a, IntPtr b); [PreserveSig] int SetTabActive(IntPtr a, IntPtr b, int c);
    [PreserveSig] int ThumbBarAddButtons(IntPtr h, int n, IntPtr b); [PreserveSig] int ThumbBarUpdateButtons(IntPtr h, int n, IntPtr b); [PreserveSig] int ThumbBarSetImageList(IntPtr h, IntPtr l);
    [PreserveSig] int SetOverlayIcon(IntPtr h, IntPtr icon, [MarshalAs(UnmanagedType.LPWStr)] string t);
  }
  [ComImport, Guid("56fdf344-fd6d-11d0-958a-006097c9a090")] public class TaskbarList { }
  // The other program: a window that shows progress and a badge.
  public static string App(bool flash) {
    var f = new Form { Text = "Probe app", Width = 300, Height = 200 }; f.Show(); Pump(1500);
    var t = (ITaskbarList3)new TaskbarList(); var s = "window " + f.Handle.ToString("X");
    s += " HrInit 0x" + t.HrInit().ToString("X"); s += " value 0x" + t.SetProgressValue(f.Handle, 50, 100).ToString("X"); Pump(200);
    s += " paused 0x" + t.SetProgressState(f.Handle, 8).ToString("X"); Pump(200); s += " none 0x" + t.SetProgressState(f.Handle, 0).ToString("X"); Pump(200);
    s += " badge 0x" + t.SetOverlayIcon(f.Handle, SystemIcons.Error.Handle, "bad").ToString("X"); Pump(200);
    s += " delete 0x" + t.DeleteTab(f.Handle).ToString("X"); Pump(200); s += " add 0x" + t.AddTab(f.Handle).ToString("X"); Pump(200);
    if (flash) { f.WindowState = FormWindowState.Minimized; Pump(500); FlashWindow(f.Handle, true); Pump(1500); }
    f.Close(); return s;
  }
  public static void Shot(string name, int x, int y, int w, int h, double k) {
    using (var b = new Bitmap(w, h)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, b.Size);
      using (var c = new Bitmap(b, (int)(w * k), (int)(h * k))) { var m = new System.IO.MemoryStream(); var p = new EncoderParameters(1); p.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, 70L); c.Save(m, Array.Find(ImageCodecInfo.GetImageEncoders(), e => e.MimeType == "image/jpeg"), p);
        var t = Convert.ToBase64String(m.ToArray()); for (int i = 0; i < t.Length; i += 8000) Say("PIC " + name + ": " + t.Substring(i, Math.Min(8000, t.Length - i))); } }
  }
  // A see-through window like NOIR's, with a live picture of another window in it.
  public static string Thumb(IntPtr source, bool layered, int left) {
    var f = new Form { FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual, Left = left, Top = 60, Width = 320, Height = 260, TopMost = true, BackColor = Color.DarkSlateBlue };
    var h = f.Handle; IntPtr t; Size size = new Size(320, 260);
    if (layered) SetWindowLong(h, -20, GetWindowLong(h, -20) | 0x80000);
    f.Show(); SetWindowPos(h, (IntPtr)(-1), left, 60, 320, 260, 0x40);
    if (layered) {
      using (var b = new Bitmap(320, 260, PixelFormat.Format32bppPArgb)) { using (var g = Graphics.FromImage(b)) { g.Clear(Color.FromArgb(160, 20, 20, 60)); g.DrawString("layered", new Font("Segoe UI", 12), Brushes.White, 10, 5); }
        var dc = CreateCompatibleDC(IntPtr.Zero); SelectObject(dc, b.GetHbitmap(Color.FromArgb(0))); var p = new Point(left, 60); var o = new Point(0, 0); var bl = new BLEND { Alpha = 255, Format = 1 };
        Say("ulw " + UpdateLayeredWindow(h, IntPtr.Zero, ref p, ref size, dc, ref o, 0, ref bl, 2)); }
    }
    int r = DwmRegisterThumbnail(h, source, out t); Size q; DwmQueryThumbnailSourceSize(t, out q);
    var props = new PROPS { Flags = 1 | 8 | 4, To = new RECT { Left = 20, Top = 40, Right = 300, Bottom = 240 }, Opacity = 255, Visible = 1 };
    int u = DwmUpdateThumbnailProperties(t, ref props); Pump(800); keep.Add(f);
    return "layered " + layered + ": register 0x" + r.ToString("X") + " size " + q + " update 0x" + u.ToString("X");
  }
  static List<Form> keep = new List<Form>();
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int hh, int f);
}
"@
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Await($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); if (-not $t.Wait(20000)) { throw "no answer" }; $t.Result }
function Flush { [P]::Log | ForEach-Object { $_ }; [P]::Log.Clear() }

if ($What -eq "taskband") {
  $n = 0; [void][P]::SHQueryUserNotificationState([ref]$n); "notification state with Explorer only: $n"
  $real = [P]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, "Shell_TrayWnd", [NullString]::Value); "Explorer's task band: $([P]::GetProp($real, 'TaskbandHWND'))"
  $spy = New-Object P+Spy "Shell_TrayWnd", $true
  $job = { param($f, $flash) powershell -NoProfile -ExecutionPolicy Bypass -File $f -What app }
  "--- without the property"
  $p = Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -File tests\probe.ps1 -What app" -PassThru -NoNewWindow; while (-not $p.HasExited) { [P]::Pump(50) }; Flush
  "--- with it"
  [void][P]::SetProp($spy.Handle, "TaskbandHWND", $spy.Handle)
  $p = Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -File tests\probe.ps1 -What app" -PassThru -NoNewWindow; while (-not $p.HasExited) { [P]::Pump(50) }; Flush
}
if ($What -eq "app") { [P]::App($true) }
if ($What -eq "state") { $n = 0; $r = [P]::SHQueryUserNotificationState([ref]$n); "notification state from another program: $n (0x$($r.ToString('X')))" }
if ($What -eq "flash") {
  $spy = New-Object P+Spy "NoirSpy", $false; [P+Spy]::Hook = [P]::RegisterWindowMessage("SHELLHOOK"); "registered $([P]::RegisterShellHookWindow($spy.Handle))"
  $p = Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -File tests\probe.ps1 -What app" -PassThru -NoNewWindow; while (-not $p.HasExited) { [P]::Pump(50) }; Flush
  "--- a Shell_TrayWnd in front, notification state and icon place"
  $tray = New-Object P+Spy "Shell_TrayWnd", $true
  $p = Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -File tests\probe.ps1 -What state" -PassThru -NoNewWindow; while (-not $p.HasExited) { [P]::Pump(50) }; Flush
  $icon = New-Object Windows.Forms.NotifyIcon; $icon.Icon = [Drawing.SystemIcons]::Shield; $icon.Text = "probe"; $icon.Visible = $true; [P]::Pump(500); Flush
}
if ($What -eq "thumb") {
  $n = Start-Process notepad "C:\Windows\win.ini" -PassThru; Start-Sleep 3; $n.Refresh()
  [P]::Thumb($n.MainWindowHandle, $true, 60); [P]::Thumb($n.MainWindowHandle, $false, 420); [P]::Pump(500)
  [P]::Shot("t", 0, 0, 1024, 768, 0.7); Flush
}
if ($What -eq "toast") {
  foreach ($k in "HKCU:", "HKLM:") { $p = "$k\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener"; "$p was '$((Get-ItemProperty $p -ErrorAction Ignore).Value)'"; [void](New-Item $p -Force); Set-ItemProperty $p Value Allow }
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
  [void][Windows.UI.Notifications.Management.UserNotificationListener, Windows.UI.Notifications.Management, ContentType = WindowsRuntime]
  $l = [Windows.UI.Notifications.Management.UserNotificationListener]::Current
  "access before: $($l.GetAccessStatus())"
  try { "access asked: $(Await ($l.RequestAccessAsync()) ([Windows.UI.Notifications.Management.UserNotificationListenerAccessStatus]))" } catch { "asking failed: $_" }
  $id = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
  function Toast($t) { $x = New-Object Windows.Data.Xml.Dom.XmlDocument; $x.LoadXml("<toast launch='probe=1'><visual><binding template='ToastGeneric'><text>$t</text><text>Probe body text</text></binding></visual></toast>"); [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show((New-Object Windows.UI.Notifications.ToastNotification $x)) }
  "--- before"; [P]::Cores()
  Toast "First"; foreach ($i in 1..3) { Start-Sleep -Milliseconds 700; "after $($i * 700) ms:"; [P]::Cores() }
  $h = [P]::Toast(); "hiding $($h.ToString('X')): $([P]::ShowWindow($h, 0))"; Start-Sleep 1; [P]::Shot("1", 512, 384, 512, 384, 0.7)
  Toast "Second"; Start-Sleep 2; "after the second:"; [P]::Cores(); [P]::Shot("2", 512, 384, 512, 384, 0.7)
  "showing again: $([P]::ShowWindow($h, 8))"; Start-Sleep 1; [P]::Shot("3", 512, 384, 512, 384, 0.7)
  Toast "Third"; Start-Sleep 2; [P]::Shot("4", 512, 384, 512, 384, 0.7); "after the third:"; [P]::Cores(); Flush
  $kind = [Windows.UI.Notifications.NotificationKinds, Windows.UI.Notifications, ContentType = WindowsRuntime]::Toast
  $t = [System.Collections.Generic.IReadOnlyList[Windows.UI.Notifications.UserNotification]]
  try { $all = Await ($l.GetNotificationsAsync($kind)) $t; "listed: $($all.Count)"; foreach ($n in $all) { "id $($n.Id) app '$($n.AppInfo.DisplayInfo.DisplayName)' $($n.AppInfo.AppUserModelId): " + (($n.Notification.Visual.Bindings[0].GetTextElements() | ForEach-Object { $_.Text }) -join " | ") }; $l.RemoveNotification($all[0].Id) } catch { "listing failed: $($_.Exception.InnerException.InnerException)" }
  try { "after removing: $((Await ($l.GetNotificationsAsync($kind)) $t).Count)" } catch { "$_" }
}
if ($What -eq "media") {
  [void][Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
  $page = "$env:TEMP\song.html"
  Set-Content $page '<body><script>
    var c = new AudioContext(), o = c.createOscillator(), d = c.createMediaStreamDestination(); o.connect(d); o.start();
    var r = 44100, n = r * 20, b = new ArrayBuffer(44 + n * 2), v = new DataView(b), s = (p, t) => [...t].forEach((x, i) => v.setUint8(p + i, x.charCodeAt(0)));
    s(0, "RIFF"); v.setUint32(4, 36 + n * 2, true); s(8, "WAVEfmt "); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, r, true); v.setUint32(28, r * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); s(36, "data"); v.setUint32(40, n * 2, true);
    for (var i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.sin(i / 20) * 8000, true);
    var a = new Audio(URL.createObjectURL(new Blob([b], { type: "audio/wav" }))); a.loop = true; document.body.appendChild(a); a.controls = true;
    navigator.mediaSession.metadata = new MediaMetadata({ title: "Probe song", artist: "Probe artist", album: "Album" });
    a.play().then(() => document.title = "playing", e => document.title = "failed " + e);
  </script></body>'
  $c = Start-Process "C:\Program Files\Google\Chrome\Application\chrome.exe" "--no-first-run --no-default-browser-check --user-data-dir=$env:TEMP\chrome --autoplay-policy=no-user-gesture-required file:///$($page -replace '\\', '/')" -PassThru
  foreach ($i in 1..5) {
    Start-Sleep 3
    Get-Process chrome -ErrorAction Ignore | Where-Object MainWindowTitle | ForEach-Object { "chrome: $($_.MainWindowTitle)" }
    $mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
    $s = $mgr.GetSessions(); "sessions: $($s.Count)"
    foreach ($x in $s) { $q = Await ($x.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties]); "$($x.SourceAppUserModelId): $($q.Title) by $($q.Artist), $($x.GetPlaybackInfo().PlaybackStatus)" }
  }
  Get-CimInstance Win32_SoundDevice | ForEach-Object { "sound: $($_.Name) $($_.Status)" }; Get-Service Audiosrv | ForEach-Object { "audio service $($_.Status)" }
}
if ($What -eq "dock") {
  # What Windows itself does to a maximised window when the work area changes, and who comes to the front.
  Get-CimInstance Win32_OperatingSystem | ForEach-Object { "$($_.Caption) $($_.Version)" }
  Get-WinUserLanguageList | ForEach-Object { "language $($_.LanguageTag) $($_.InputMethodTips)" }
  Get-ItemProperty "HKCU:\Software\Microsoft\Clipboard" -ErrorAction Ignore | Out-String
  Get-ChildItem "$env:APPDATA\Microsoft\Windows\Recent\AutomaticDestinations", "$env:APPDATA\Microsoft\Windows\Recent\CustomDestinations" -ErrorAction Ignore | ForEach-Object { "$($_.Name) $($_.Length)" }
  Get-AppxPackage | Where-Object { -not $_.IsFramework } | ForEach-Object { $_.PackageFamilyName } | Select-Object -First 60
}
