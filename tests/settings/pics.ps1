# Temporary: contact sheets of the pages, printed as text into the log.
param([string]$Ids, [string]$Name)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class M {
  struct Data { public IntPtr Kind; public int Size; public IntPtr Text; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, int m, IntPtr w, ref Data l);
  public static void Ask(string s) {
    var d = new Data { Size = s.Length * 2, Text = Marshal.StringToHGlobalUni(s) };
    SendMessageW(FindWindowExW((IntPtr)(-3), IntPtr.Zero, null, "NOIR.App"), 0x4A, IntPtr.Zero, ref d);
  }
}
"@
Start-Process out\NOIR.exe; Start-Sleep 8
$all = ($Ids -split "[, ]"); $rows = [math]::Ceiling($all.Count / 3)
$sheet = New-Object Drawing.Bitmap (3 * 700), ($rows * 525); $g = [Drawing.Graphics]::FromImage($sheet); $g.InterpolationMode = "HighQualityBicubic"
$b = New-Object Drawing.Bitmap 1024, 768; $s = [Drawing.Graphics]::FromImage($b)
for ($i = 0; $i -lt $all.Count; $i++) {
  [M]::Ask($(if ($all[$i] -in "launcher", "none") { $all[$i] } else { "settings " + $all[$i] })); Start-Sleep 7
  $s.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.DrawImage($b, ($i % 3) * 700, [math]::Floor($i / 3) * 525, 696, 521)
}
$p = New-Object Drawing.Imaging.EncoderParameters 1; $p.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 72L
$m = New-Object IO.MemoryStream; $sheet.Save($m, ([Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"), $p)
$t = [Convert]::ToBase64String($m.ToArray())
for ($i = 0; $i -lt $t.Length; $i += 8000) { "PIC ${Name}: " + $t.Substring($i, [math]::Min(8000, $t.Length - $i)) }
