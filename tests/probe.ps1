# Temporary: Install.cmd on a machine that does not have Seelen UI.
param([string]$Case)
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
$data = "$env:APPDATA\com.seelen.seelen-ui"; $bar = "$data\data\seelen-fancy-toolbar\state.yml"
function Shown($like) { [S]::Windows("seelen-ui") | Where-Object { $_ -like "shown *$like*" } | Select-Object -Last 1 }
function Run($cmd) { $t = [Diagnostics.Stopwatch]::StartNew(); cmd /c "seelen\$cmd < nul" 2>&1 | ForEach-Object { "  | $_" }; Say "$cmd took $([int]$t.Elapsed.TotalSeconds) s" }
function Look($name) {
  Say "bar: $(Until 40 { Shown "Toolbar" })"; [void](Until 9 { [S]::Close("Running as Administrator") }); if ([S]::Close("System Properties")) { [void](Until 4 { [S]::Close("Performance Options") }) }
  (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 3; [S]::Pic($name, 0, 0, 0, 0)
  $s = if (Test-Path "$data\settings.json") { [IO.File]::ReadAllText("$data\settings.json") | ConvertFrom-Json }
  Say "themes: $($s.activeThemes -join ' ') | NOIR's bar: $((Get-FileHash $bar).Hash -eq (Get-FileHash seelen\bar.yml).Hash) | dock $($s.byWidget."@seelen/weg".size) $($s.byWidget."@seelen/weg".position) | language $($s.language) | kept: $((Get-ChildItem "$data\before-noir" -Name -ErrorAction Ignore) -join ' ') | $(@(Get-Process seelen-ui -ErrorAction Ignore).Count) running | setup file left: $(Test-Path "$env:TEMP\seelen-setup.exe")"
}
$url = "https://github.com/eythaann/seelen-ui/releases/download/v2.9.0/Seelen.UI_2.9.0_x64-setup.exe"; $file = "$env:TEMP\x.exe"; Invoke-WebRequest $url -OutFile $file -UseBasicParsing; $hash = (Get-FileHash $file).Hash
"HASH $hash, $((Get-Item $file).Length) bytes, $((Get-AuthenticodeSignature $file).Status) $((Get-AuthenticodeSignature $file).SignerCertificate.Subject)"
[IO.File]::WriteAllText("$pwd\seelen\install.ps1", [IO.File]::ReadAllText("$pwd\seelen\install.ps1").Replace("@@HASH@@", $hash))
if ($Case -eq "leftover") { [void](New-Item (Split-Path $bar) -ItemType Directory -Force); [IO.File]::WriteAllText("$data\settings.json", '{"language":"de","byWidget":{"@seelen/weg":{"enabled":true,"position":"Left"}}}'); [IO.File]::WriteAllText($bar, "isReorderDisabled: false`nleft: []`ncenter: [`"@seelen/tb-calendar-popup`"]`nright: []`n") }
if ($Case -eq "stopped") { (Start-Process $file "/S" -PassThru).WaitForExit(); [void](Until 40 { Shown "Toolbar" }); Start-Sleep 3; Get-Process seelen-ui, slu-service -ErrorAction Ignore | Stop-Process -Force; Start-Sleep 2; Say "stopped, $(@(Get-Process seelen-ui -ErrorAction Ignore).Count) running, settings there: $(Test-Path $data)" }
Say "before: folder there $(Test-Path $data)"
Run "Install.cmd"; Look "after"
if ($Case -eq "fresh") { Run "Undo.cmd"; Start-Sleep 2; Look "undone"; Run "Install.cmd"; Look "again" }
Get-ChildItem "$env:LOCALAPPDATA\com.seelen.seelen-ui\logs" -ErrorAction Ignore | ForEach-Object { Get-Content $_.FullName -Tail 600 } | Select-String -Pattern "\[(ERROR|WARN)\]" | Select-Object -Last 6 | ForEach-Object { "LOG $_" }
Get-Process seelen-ui, slu-service, slu, msedgewebview2 -ErrorAction Ignore | Stop-Process -Force -ErrorAction Ignore; Say "end"
