# Temporary: is the drawer seen while the settings are open?
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Z {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int r, int n);
  public struct R { public int L, T, Ri, B; }
  public static void Keys(params byte[] ks) { foreach (var k in ks) { keybd_event(k, 0, k == 0x5B ? 1 : 0, IntPtr.Zero); Thread.Sleep(30); } Array.Reverse(ks); foreach (var k in ks) { keybd_event(k, 0, k == 0x5B ? 3 : 2, IntPtr.Zero); Thread.Sleep(30); } }
  public static string One(IntPtr h) { var t = new StringBuilder(80); var c = new StringBuilder(80); R r; int k; GetWindowText(h, t, 80); GetClassName(h, c, 80); GetWindowRect(h, out r); DwmGetWindowAttribute(h, 14, out k, 4); return h.ToString("X") + " '" + t + "' " + (c.Length > 34 ? c.ToString(0, 34) : c.ToString()) + " " + r.L + "," + r.T + "," + r.Ri + "," + r.B + (IsWindowVisible(h) ? " visible" : " HIDDEN") + ((GetWindowLong(h, -20) & 8) != 0 ? " topmost" : "") + " cloaked " + k; }
  public static string All(int n) { var s = new StringBuilder(); for (var h = GetTopWindow(IntPtr.Zero); h != IntPtr.Zero && n > 0; h = GetWindow(h, 2)) if (IsWindowVisible(h)) { s.AppendLine("  " + One(h)); n--; } return s.ToString(); }
}
"@
function State($name) { . tests\look.ps1 $name; $d = [Z]::FindWindow([NullString]::Value, "NOIR // LAUNCH"); Write-Output "--- $name; drawer $([Z]::One($d)); in front $([Z]::One([Z]::GetForegroundWindow()))"; Write-Output ([Z]::All(9)) }
Start-Process out\NOIR.exe; Start-Sleep 14
function TypeKeys($t) { foreach ($c in $t.ToUpper().ToCharArray()) { $k = if ($c -eq " ") { 0x20 } elseif ($c -eq "-") { 0xBD } else { [int]$c }; [Z]::Keys([byte]$k) } }
[Z]::Keys(0x5B, 0x49); Start-Sleep 4
[Z]::Keys(0x5B); Start-Sleep 2; TypeKeys "restart"; Start-Sleep 1; State "typed"; [Z]::Keys(0x0D); Start-Sleep 2; State "asks"; [Z]::Keys(0x1B); Start-Sleep 1; State "saidno"
[Z]::Keys(0x5B); Start-Sleep 2; State "next"; TypeKeys "ping localhost -n 5"; Start-Sleep 1; [Z]::Keys(0x0D); Start-Sleep 2; State "ping"
[Z]::Keys(0x5B); Start-Sleep 2; TypeKeys "note"; Start-Sleep 6; State "later"
[Z]::Keys(0x1B); Start-Sleep 1; State "closed"; [Z]::Keys(0x5B); Start-Sleep 2; State "last"
