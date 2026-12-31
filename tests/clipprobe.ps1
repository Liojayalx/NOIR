# Temporary: what turns Windows' clipboard history on.
$k = "HKCU:\Software\Microsoft\Clipboard"; Add-Type -AssemblyName System.Windows.Forms, System.Runtime.WindowsRuntime
[void][Windows.ApplicationModel.DataTransfer.Clipboard, Windows.ApplicationModel.DataTransfer, ContentType = WindowsRuntime]
$C = [Windows.ApplicationModel.DataTransfer.Clipboard]
function Say($when) { Write-Output "::notice::$when : enabled=$($C::IsHistoryEnabled()) registry=$((Get-ItemProperty $k -ErrorAction Ignore).EnableClipboardHistory) service=$((Get-Service cbdhsvc_*).Status)" }
Say "before"
foreach ($p in "HKLM:\SOFTWARE\Policies\Microsoft\Windows\System", "HKLM:\SOFTWARE\Microsoft\PolicyManager\default\Experience\AllowClipboardHistory", "HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\Experience", "HKLM:\SOFTWARE\Microsoft\Clipboard") {
  Write-Output "::notice::$p = $((Get-ItemProperty $p -ErrorAction Ignore | Select-Object * -ExcludeProperty PS* | Out-String).Trim() -replace '\s+', ' ')"
}
[void](New-Item $k -Force); Set-ItemProperty $k EnableClipboardHistory 1 -Type DWord; Start-Sleep 2; Say "after the registry value"
Get-Service cbdhsvc_* | Restart-Service -Force; Start-Sleep 3; Say "after a restart of the service"
Set-Clipboard "one"; Start-Sleep 1; Set-Clipboard "two"; Start-Sleep 1
$as = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq "IAsyncOperation``1" } | Select-Object -First 1
$t = $as.MakeGenericMethod([Windows.ApplicationModel.DataTransfer.ClipboardHistoryItemsResult]).Invoke($null, @($C::GetHistoryItemsAsync())); [void]$t.Wait(5000)
Write-Output "::notice::items: $($t.Result.Status) $($t.Result.Items.Count)"
# Windows' own way: Win+V and the button in its panel.
Remove-ItemProperty $k EnableClipboardHistory; Get-Service cbdhsvc_* | Restart-Service -Force; Start-Sleep 3; Say "off again"
Add-Type -Name K -Namespace P -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);'
foreach ($x in @(0x5B, 1), @(0x56, 0), @(0x56, 2), @(0x5B, 3)) { [P.K]::keybd_event($x[0], 0, $x[1], [IntPtr]::Zero); Start-Sleep -Milliseconds 60 }
Start-Sleep 4; . tests\look.ps1 "winv"
foreach ($x in 9, 13) { [P.K]::keybd_event($x, 0, 0, [IntPtr]::Zero); [P.K]::keybd_event($x, 0, 2, [IntPtr]::Zero); Start-Sleep 1 }
Start-Sleep 2; . tests\look.ps1 "winvon"; Say "after the button in Windows' own panel"
