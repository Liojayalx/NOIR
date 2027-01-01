# Temporary: the official Seelen UI on a test machine, and pictures of its parts.
param([string]$Look = "default", [string]$Parts = "desk")
$clock = [Diagnostics.Stopwatch]::StartNew(); function Say($what) { "$([int]$clock.Elapsed.TotalSeconds) s: $what" }
$ErrorActionPreference = "Stop"; $ProgressPreference = "SilentlyContinue"
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing @"
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.IO; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class S {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettings(byte[] mode, int flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int n, byte[] mode);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, int f, IntPtr e);
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool SystemParametersInfo(int a, int b, string c, int d);
  public static string Modes() { var s = new SortedSet<string>(); for (int n = 0; ; n++) { var m = new byte[220]; m[68] = 220; if (!EnumDisplaySettings(null, n, m)) break; s.Add(BitConverter.ToInt32(m, 172) + "x" + BitConverter.ToInt32(m, 176)); } return string.Join(" ", s); }
  public static int Resolution(int w, int h) { for (int n = 0; ; n++) { var m = new byte[220]; m[68] = 220; if (!EnumDisplaySettings(null, n, m)) return 99; if (BitConverter.ToInt32(m, 172) == w && BitConverter.ToInt32(m, 176) == h) return ChangeDisplaySettings(m, 0); } }
  public static string Size() { return GetSystemMetrics(0) + "x" + GetSystemMetrics(1); }
  public static void Pic(string name, int x, int y, int w, int h) {
    if (w <= 0) { w = GetSystemMetrics(0); h = GetSystemMetrics(1); }
    using (var b = new Bitmap(w, h)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, b.Size);
      ImageCodecInfo c = null; foreach (var e in ImageCodecInfo.GetImageEncoders()) if (e.MimeType == "image/jpeg") c = e;
      var q = new EncoderParameters(1); q.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, 84L);
      using (var m = new MemoryStream()) { b.Save(m, c, q); var t = Convert.ToBase64String(m.ToArray()); for (int i = 0; i < t.Length; i += 8000) Console.WriteLine("PIC " + name + ": " + t.Substring(i, Math.Min(8000, t.Length - i))); } }
  }
  public static void Move(int x, int y) { SetCursorPos(x, y); mouse_event(1, 1, 0, 0, IntPtr.Zero); Thread.Sleep(60); mouse_event(1, -1, 0, 0, IntPtr.Zero); Thread.Sleep(60); }
  public static void Click(int x, int y, bool right) { Move(x, y); int d = right ? 8 : 2; mouse_event(d, 0, 0, 0, IntPtr.Zero); Thread.Sleep(50); mouse_event(d * 2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(50); }
  public static void Keys(params byte[] ks) { foreach (var k in ks) { keybd_event(k, 0, 0, IntPtr.Zero); Thread.Sleep(20); } Array.Reverse(ks); foreach (var k in ks) { keybd_event(k, 0, 2, IntPtr.Zero); Thread.Sleep(20); } }
  public static void Hold(byte k, bool down) { keybd_event(k, 0, down ? 0 : 2, IntPtr.Zero); Thread.Sleep(30); }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
  public static bool Close(string title) { var h = FindWindow("#32770", title); if (h == IntPtr.Zero) return false; PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); return true; }
  public static string[] Windows(string process) {
    var l = new List<string>(); EnumWindows((h, x) => { int p; GetWindowThreadProcessId(h, out p); string n = ""; try { n = System.Diagnostics.Process.GetProcessById(p).ProcessName; } catch { } if (n != process) return true; var s = new StringBuilder(200); GetWindowText(h, s, 200); RECT r; GetWindowRect(h, out r); if (s.Length > 0) l.Add((IsWindowVisible(h) ? "shown " : "hidden ") + s + " " + r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T)); return true; }, IntPtr.Zero); return l.ToArray();
  }
}
"@
function Until($seconds, $test) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $test) { return $true }; Start-Sleep -Milliseconds 300 }; $false }
"Windows $([Environment]::OSVersion.Version), screen $([S]::Size()), modes $([S]::Modes())"
foreach ($m in @(1920, 1080), @(1600, 900), @(1280, 720)) { $r = [S]::Resolution($m[0], $m[1]); if ($r -eq 0) { break } }; Start-Sleep 2; "screen now $([S]::Size())"
# It reports that it runs to its makers every ten minutes. These machines are not people, so it does not have to.
Add-Content "$env:windir\System32\drivers\etc\hosts" "`n0.0.0.0 telemetry.seelen.io"
$tag = (Invoke-WebRequest "https://github.com/eythaann/seelen-ui/releases/latest" -UseBasicParsing -MaximumRedirection 5).BaseResponse.ResponseUri.Segments[-1]; "newest release: $tag"; $v = $tag.TrimStart("v")
$setup = "$env:TEMP\seelen-setup.exe"; Invoke-WebRequest "https://github.com/eythaann/seelen-ui/releases/download/$tag/Seelen.UI_${v}_x64-setup.exe" -OutFile $setup -UseBasicParsing
"setup: $([int]((Get-Item $setup).Length / 1MB)) MB, signed by $((Get-AuthenticodeSignature $setup).SignerCertificate.Subject), $((Get-AuthenticodeSignature $setup).Status)"
$t = [Diagnostics.Stopwatch]::StartNew(); $p = Start-Process $setup "/S" -PassThru; [void]$p.WaitForExit(90000); "setup took $([int]$t.Elapsed.TotalSeconds) s, ended $($p.HasExited) $($p.ExitCode)"
$where = Get-ItemProperty "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*", "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*", "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" -ErrorAction Ignore | Where-Object DisplayName -like "Seelen*" | Select-Object -First 1
"uninstall entry: $($where.DisplayName) $($where.DisplayVersion) at $($where.InstallLocation)"
$exe = Get-Item (Join-Path ($where.InstallLocation.Trim('"')) "seelen-ui.exe")
"files: $((Get-ChildItem $exe.Directory | ForEach-Object Name) -join ', ')"
$data = "$env:APPDATA\com.seelen.seelen-ui"; $slu = Join-Path $exe.Directory "slu.exe"; Get-Process seelen-ui -ErrorAction Ignore | Stop-Process -Force
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Runtime.WindowsRuntime
function Shown($like) { [S]::Windows("seelen-ui") | Where-Object { $_ -like "shown *$like*" } | Select-Object -Last 1 }
function Slu([string]$say) { $p = Start-Process $slu $say -PassThru -WindowStyle Hidden; if (-not $p.WaitForExit(5000)) { Say "slu $say does not answer"; $p.Kill() } elseif ($p.ExitCode) { Say "slu $say ended with $($p.ExitCode)" } }
# After a start: the bar, and the box that says it runs as administrator, which only test machines see.
function Ready($what) { $up = Until 40 { Shown "Toolbar" }; $box = Until 9 { [S]::Close("Running as Administrator") }; if ([S]::Close("System Properties")) { [void](Until 4 { [S]::Close("Performance Options") }) }; [void][S]::Close("Performance Options"); Say "$what`: bar $up, box $box"; Start-Sleep 2 }
# The window of a part, or the whole screen, with something around it.
function Shot($name, $title) {
  $w = if ($title) { [void](Until 5 { Shown $title }); Start-Sleep -Milliseconds 900; Shown $title }
  if ($w -and $w -match " (-?\d+),(-?\d+) (\d+)x(\d+)$") { $x, $y, $wi, $h = [int]$Matches[1], [int]$Matches[2], [int]$Matches[3], [int]$Matches[4]; Say "$name`: $w"; $x = [math]::Max(0, $x - 12); $y = [math]::Max(0, $y - 12); [S]::Pic($name, $x, $y, [math]::Min(1920 - $x, $wi + 24), [math]::Min(1080 - $y, $h + 24)) }
  else { if ($title) { Say "$name`: NO WINDOW like $title" }; [S]::Pic($name, 0, 0, 0, 0) }
}
function Press($window, $name) {
  $A = [Windows.Automation.AutomationElement]; $e = $null
  [void](Until 8 { $w = $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition $A::NameProperty, $window)); if ($w) { $script:e = $w.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition $A::NameProperty, $name)) | Where-Object { -not $_.Current.BoundingRectangle.IsEmpty } | Select-Object -First 1 }; $script:e })
  if ($script:e) { $r = $script:e.Current.BoundingRectangle; [S]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2), $false); Say "pressed $name at $($r.X),$($r.Y)" } else { Say "NOT FOUND: $name" }; $script:e = $null; Start-Sleep -Milliseconds 900
}
function Json { [IO.File]::ReadAllText("$data\settings.json") | ConvertFrom-Json }

$start = if ($Look -eq "left") { '{"byWidget":{"@seelen/weg":{"enabled":true,"position":"Left"},"@seelen/fancy-toolbar":{"enabled":true,"position":"Bottom"}}}' }; if ($start) { [void](New-Item $data -ItemType Directory -Force); [IO.File]::WriteAllText("$data\settings.json", $start); $Look = "noir" }
if ($Look -notin "default", "noir") { [void](New-Item $data -ItemType Directory -Force); [IO.File]::WriteAllText("$data\settings.json", "{`"byTheme`":{`"@noir/theme`":{`"--noir-theme`":`"$Look`"}}}") }
# What a PC has and these machines do not: a night light, and the permission to read notifications.
$k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default`$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"
[void](New-Item $k -Force); Set-ItemProperty $k Data ([byte[]](0x43, 0x42, 0x01, 0, 0x0A, 0x02, 0x01, 0, 0x2A, 0x06, 0xB1, 0xC1, 0xE2, 0xA7, 0x06, 0x2A, 0x2B, 0x0E, 0x13, 0x43, 0x42, 0x01, 0, 0xD0, 0x0A, 0x02, 0xC6, 0x14, 0xAC, 0xE7, 0x82, 0xAF, 0xE1, 0xB5, 0xE9, 0xEC, 0x01, 0, 0, 0, 0)) -Type Binary
$k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener"; [void](New-Item $k -Force); Set-ItemProperty $k Value Allow
Start-Process $exe.FullName; Ready "first start"
if ($Look -ne "default") {
  Copy-Item $data "$env:TEMP\first" -Recurse -ErrorAction Ignore; $id = (Get-Process seelen-ui).Id -join ","
  cmd /c "seelen\Install.cmd < nul" 2>&1 | ForEach-Object { "  $_" }
  Say "restarted: $(Until 20 { ((Get-Process seelen-ui -ErrorAction Ignore).Id -join ",") -notin '', $id })"; Ready "second start"
  if ($Look -ne "noir") { $s = Json; $wall = ((Get-Content themes.txt | Where-Object { $_ -like "$Look`t*" }) -split "`t")[3].ToLower(); $s.wallpaperCollections[-1].wallpapers = @("@noir/$wall"); [IO.File]::WriteAllText("$data\settings.json", ($s | ConvertTo-Json -Depth 99)); Slu "restart"; Start-Sleep 3; Ready "with $Look, $wall" }
}
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1; [S]::Move(960, 620)
$names = @{ "apps-menu" = "Apps Menu"; "quick-settings" = "Quick Settings"; "calendar-popup" = "Calendar"; "notifications" = "Notifications"; "media-popup" = "Media"; "network-popup" = "Network"; "bluetooth-popup" = "Bluetooth"; "keyboard-selector" = "Keyboard"; "user-menu" = "User"; "system-tray" = "System Tray" }
foreach ($id in $Parts.Split(",")) {
  $n = $id.Replace("-", "")
  switch ($id) {
    "desk" { Shot $n; [S]::Pic("barleft", 0, 0, 640, 44); [S]::Pic("barmiddle", 640, 0, 640, 44); [S]::Pic("barright", 1280, 0, 640, 44); [S]::Pic("dockclose", 560, 980, 800, 100) }
    "windows" { Set-Content "$env:TEMP\one.txt" "one"; [void](Start-Process notepad "$env:TEMP\one.txt" -PassThru); [void](Start-Process mspaint -PassThru); Start-Sleep 3 }
    "dock" { [S]::Move(960, 1040); Start-Sleep 2; Shot "dockhover"; foreach ($x in 860, 900, 940, 980, 1020, 1060) { [S]::Move($x, 1045); Start-Sleep -Milliseconds 1300; if (Shown "review") { break } }; Shot "dockpreview"; [S]::Click(960, 1045, $true); Start-Sleep 2; Shot "dockmenu"; [S]::Keys(0x1B) }
    "switcher" { Slu "task-switcher select-next-task"; Start-Sleep 2; Shot $n; [S]::Keys(0x1B) }
    { $_ -in "power-menu", "workspaces-viewer" } { Slu "widget trigger @seelen/$id"; Start-Sleep 3; Shot $n; [S]::Keys(0x1B); Start-Sleep 1 }
    "dialog" { Start-Process "seelen-ui.uri:auth/callback?code=x&state=y"; Start-Sleep 4; Shot $n }
    "full" { Slu "widget trigger @seelen/apps-menu"; [void](Until 5 { Shown "Apps Menu" }); Start-Sleep 2; [S]::Click(1451, 804, $false); Start-Sleep 3; Shot $n; [S]::Keys(0x1B) }
    "glass" { Slu "settings"; [void](Until 9 { Shown "Settings" }); Start-Sleep 2; Press "Seelen UI Settings" "Let's start!"; Press "Seelen UI Settings" "Resources"; Press "Seelen UI Settings" "Themes"; [S]::Click(1276, 488, $false); Start-Sleep 2
      $A = [Windows.Automation.AutomationElement]; $w = $A::RootElement.FindFirst("Children", (New-Object Windows.Automation.PropertyCondition $A::NameProperty, "Seelen UI Settings")); $e = $w.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition $A::ControlTypeProperty, ([Windows.Automation.ControlType]::Slider)))
      if ($e) { $r = $e.Current.BoundingRectangle; Say "slider at $r"; [S]::Click([int]($r.X - 70), [int]($r.Y + $r.Height / 2), $false); Press "Seelen UI Settings" "Save"; Start-Sleep 2 } else { Say "NO SLIDER" }
      Shot "glass"; [S]::Pic("glassbar", 1280, 0, 640, 44); Say "saved: $((Json).byTheme | ConvertTo-Json -Compress -Depth 9)" }
    "search" { Slu "widget trigger @seelen/apps-menu"; [void](Until 5 { Shown "Apps Menu" }); Start-Sleep 1; [S]::Keys(0x4E); [S]::Keys(0x4F); [S]::Keys(0x54); Start-Sleep 1; Shot $n "Apps Menu"; [S]::Keys(0x1B) }
    "clicks" { [S]::Click(960, 14, $false); Start-Sleep 2; [S]::Pic("clickclock", 620, 0, 680, 400); [S]::Keys(0x1B); Start-Sleep 1; [S]::Click(1905, 14, $false); Start-Sleep 3; [S]::Pic("clickquick", 1300, 0, 620, 420); [S]::Keys(0x1B); Start-Sleep 1; [S]::Move(1905, 14); Start-Sleep 2; [S]::Pic("tip", 1300, 0, 620, 100); [S]::Click(700, 14, $true); Start-Sleep 2; [S]::Pic("barmenu", 560, 0, 520, 420); [S]::Keys(0x1B) }
    "load" { foreach ($x in 1680, 1640, 1700) { [S]::Click($x, 14, $false); if (Until 3 { Get-Process Taskmgr -ErrorAction Ignore }) { break }; [S]::Keys(0x1B) }; Say "Task Manager opens from $x`: $([bool](Get-Process Taskmgr -ErrorAction Ignore))"; Get-Process Taskmgr -ErrorAction Ignore | Stop-Process -Force }
    "desktops" { Slu "virtual-desk create-new-workspace"; Start-Sleep 1; [S]::Pic("twodesktops", 0, 0, 640, 44); [S]::Click(50, 14, $false); Start-Sleep -Milliseconds 700; Shot "flyout"; [S]::Pic("seconddesktop", 0, 0, 640, 44) }
    "playing" {
      $p = [Windows.Media.Playback.MediaPlayer, Windows.Media.Playback, ContentType = WindowsRuntime]::new(); $p.CommandManager.IsEnabled = $false; $c = $p.SystemMediaTransportControls; $c.IsEnabled = $true; $c.IsPlayEnabled = $true; $c.IsPauseEnabled = $true; $c.IsNextEnabled = $true; $c.IsPreviousEnabled = $true
      $c.DisplayUpdater.Type = [Windows.Media.MediaPlaybackType, Windows.Media, ContentType = WindowsRuntime]::Music; $c.DisplayUpdater.MusicProperties.Title = "Night Drive"; $c.DisplayUpdater.MusicProperties.Artist = "The Halos"; $c.DisplayUpdater.Update(); $c.PlaybackStatus = [Windows.Media.MediaPlaybackStatus, Windows.Media, ContentType = WindowsRuntime]::Playing
      Start-Sleep 3; [S]::Pic("playingbar", 0, 0, 640, 44); [S]::Pic("playingdock", 560, 980, 800, 100); Shot "playingflyout"; [S]::Click(200, 14, $false); Start-Sleep 3; [S]::Pic("playingpopup", 0, 0, 680, 420); [S]::Keys(0x1B) }
    "toast" {
      [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
      foreach ($t in "One", "Two") { $x = New-Object Windows.Data.Xml.Dom.XmlDocument; $x.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$t</text><text>A line that is long enough to need more than one line in the pop-up, so that it wraps</text></binding></visual><actions><action content='Open' arguments='a'/><action content='Later' arguments='b'/></actions></toast>"); [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show((New-Object Windows.UI.Notifications.ToastNotification $x)) }
      Start-Sleep 3; Shot "toast" }
    "settings" { Slu "settings"; [void](Until 9 { Shown "Settings" }); Start-Sleep 2; Press "Seelen UI Settings" "Let's start!"; Press "Seelen UI Settings" "Resources"; Shot "settingsresources"; Press "Seelen UI Settings" "Themes"; Shot "settingsthemes"; [S]::Click(1276, 488, $false); Start-Sleep 2; Shot "settingsnoir"; Press "Seelen UI Settings" "Dark Angel Noir"; Shot "settingslist"; Press "Seelen UI Settings" "Emerald"; Press "Seelen UI Settings" "Save"; Start-Sleep 2; Shot "settingschosen"; Say "saved: $((Json).byTheme | ConvertTo-Json -Compress -Depth 9)"; [S]::Click(1185, 712, $false); Press "Seelen UI Settings" "Save"; Start-Sleep 2; Shot "settingsglass"; Say "saved: $((Json).byTheme | ConvertTo-Json -Compress -Depth 9)"
      Slu "settings"; Start-Sleep 3; [S]::Windows("seelen-ui") | Where-Object { $_ -like "*Settings*" }; Press "Seelen UI Settings" "Wallpaper Manager"; [S]::Click(1225, 611, $false); Start-Sleep 1; Shot "settingswalls"; Press "Seelen UI Settings" "NOIR Aurora"; Press "Seelen UI Settings" "Save"; Start-Sleep 2; Shot "settingsaurora"; Say "walls: $(Json | ForEach-Object { $_.wallpaperCollections | ConvertTo-Json -Compress -Depth 9 }) $((Json).byWidget."@seelen/wallpaper-manager".defaultCollection)" }
    "undo" {
      $was = { param($f) if (Test-Path $f) { (Get-FileHash $f).Hash } else { "none" } }; $b = "data\seelen-fancy-toolbar\state.yml"; Say "before NOIR: settings $(& $was "$env:TEMP\first\settings.json"), bar $(& $was "$env:TEMP\first\$b"). With NOIR: bar $(& $was "$data\$b")"
      $id = (Get-Process seelen-ui).Id -join ","; cmd /c "seelen\Undo.cmd < nul" 2>&1 | ForEach-Object { "  $_" }; Say "restarted: $(Until 20 { ((Get-Process seelen-ui -ErrorAction Ignore).Id -join ",") -notin '', $id })"; Ready "after undo"
      Say "after: settings $(& $was "$data\settings.json"), bar $(& $was "$data\$b"), themes: $((Get-ChildItem "$data\themes", "$data\wallpapers" -Name) -join ' ')"; (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1; Shot "undone"; Slu "widget trigger @seelen/apps-menu"; Shot "undonestart" "Apps Menu"; [S]::Keys(0x1B); (Json | ConvertTo-Json -Depth 99 -Compress) -replace '(.{1,400})', "  SET `$1`n" }
    default { Slu "widget trigger @seelen/$id"; Shot $n $names[$id]; [S]::Keys(0x1B); Start-Sleep -Milliseconds 600 }
  }
  Say "$id done"
}
[S]::Windows("seelen-ui") | Where-Object { $_ -notlike "*IME*" -and $_ -notlike "*MSCT*" }
Get-Process seelen-ui, slu-service, msedgewebview2 -ErrorAction Ignore | Group-Object ProcessName | ForEach-Object { "memory $($_.Name): $($_.Count) processes, $([int](($_.Group | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)) MB private, $([int](($_.Group | Measure-Object WorkingSet64 -Sum).Sum / 1MB)) MB in use" }
Get-ChildItem "$env:LOCALAPPDATA\com.seelen.seelen-ui\logs" -ErrorAction Ignore | ForEach-Object { Get-Content $_.FullName -Tail 600 } | Select-String -Pattern "\[(ERROR|WARN)\]|noir" | Select-Object -Last 14 | ForEach-Object { "LOG $_" }
Get-Process seelen-ui, slu-service, slu, notepad, mspaint, msedgewebview2 -ErrorAction Ignore | Stop-Process -Force -ErrorAction Ignore; Say "end"
