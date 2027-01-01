# Temporary: the official Seelen UI on a test machine, and pictures of its parts.
param([string]$Look = "default")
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
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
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
$data = "$env:APPDATA\com.seelen.seelen-ui"; $slu = Get-ChildItem $exe.Directory -Filter "slu*.exe" | Select-Object -First 1
if (-not (Get-Process seelen-ui -ErrorAction Ignore)) { Start-Process $exe.FullName }
$up = Until 45 { @([S]::Windows("seelen-ui") | Where-Object { $_ -like "shown*toolbar*" }).Count -gt 0 }; "the bar is there: $up"; Start-Sleep 8
[S]::Windows("seelen-ui"); Get-ChildItem $data -Recurse -File -ErrorAction Ignore | Where-Object FullName -notlike "*EBWebView*" | Select-Object -First 40 | ForEach-Object { "file $($_.FullName.Substring($data.Length)) $($_.Length)" }
[S]::Pic("start", 0, 0, 0, 0)
