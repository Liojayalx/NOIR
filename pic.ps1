param($page)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
(New-Object -ComObject Shell.Application).MinimizeAll()
$app = Start-Process out\NoirSettings.exe $page -PassThru; Start-Sleep 9
$b = New-Object Drawing.Bitmap 1024, 768; [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size)
$p = New-Object Drawing.Imaging.EncoderParameters 1; $p.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 45L
$m = New-Object IO.MemoryStream; $b.Save($m, ([Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | ? { $_.MimeType -eq "image/jpeg" }), $p)
$t = [Convert]::ToBase64String($m.ToArray()); $n = 0
for ($i = 0; $i -lt $t.Length; $i += 4000) { $k = @("notice","warning","error")[[math]::Floor($n / 10)]; "::$k title=pic-$page-$('{0:d2}' -f $n)::" + $t.Substring($i, [math]::Min(4000, $t.Length - $i)); $n++ }
Stop-Process -Id $app.Id
