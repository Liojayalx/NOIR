# Temporary: a picture of the screen, printed as text into the log.
param([string]$Name)
$w = [Windows.Forms.SystemInformation]::PrimaryMonitorSize; $b = New-Object Drawing.Bitmap $w.Width, $w.Height; [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size)
$p = New-Object Drawing.Imaging.EncoderParameters 1; $p.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 80L
$m = New-Object IO.MemoryStream; $b.Save($m, ([Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"), $p)
$t = [Convert]::ToBase64String($m.ToArray()); for ($i = 0; $i -lt $t.Length; $i += 8000) { Write-Host ("PIC ${Name}: " + $t.Substring($i, [math]::Min(8000, $t.Length - $i))) }
