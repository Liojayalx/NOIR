# Runs all of NOIR's tests in Windows Sandbox: a clean copy of Windows that is gone once its window is closed.
# Start it with sandbox.cmd. The results are shown here and kept in %LocalAppData%\Temp\noir-sandbox\results.
param([string]$Exe, [switch]$Inside)
$ErrorActionPreference = "Stop"

if ($Inside) {
  Copy-Item C:\noir C:\run -Recurse; Set-Location C:\run
  foreach ($test in Get-Content list.txt) {
    $name = $test -replace '[\\. ]+', '-'; $log = "C:\run\$name.txt"
    $file, $rest = $test -split ' ', 2
    $p = Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -File tests\$file $rest" -PassThru -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError "$log.err"
    $null = $p.Handle # Without it the exit code is lost.
    if (-not $p.WaitForExit(360000)) { $p.Kill(); Add-Content $log "FAILED: took longer than 6 minutes" }
    Get-Content "$log.err" | Add-Content $log
    Get-Process NOIR, noir-shell -ErrorAction Ignore | Stop-Process -Force
    Copy-Item $log C:\noir\results
    Add-Content C:\noir\results\all.txt "$(if ($p.ExitCode -eq 0) { 'ok    ' } else { 'FAILED' }) $test"
  }
  Set-Content C:\noir\results\done.txt ""
  Start-Process out\NOIR.exe # To try by hand.
  return
}

$repo = Split-Path $PSScriptRoot
if (-not $Exe) { $Exe = "$repo\NOIR.exe", "$repo\out\NOIR.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1 }
if (-not $Exe) { throw "Put NOIR.exe next to the folder 'tests' first." }
$box = "$env:LOCALAPPDATA\Temp\noir-sandbox" # $env:TEMP can hold a shortened path.
if (Test-Path $box) { Remove-Item $box -Recurse -Force }
[void](New-Item "$box\out", "$box\results" -ItemType Directory)
Copy-Item $Exe "$box\out\NOIR.exe"
# Some tests read the source, for the list of pages.
foreach ($part in "tests", "app", "src") { [void](robocopy "$repo\$part" "$box\$part" /E /XD bin obj) }
# The same tests as on GitHub.
Select-String "^\s+- tests\\(.+?)\s*$" "$repo\.github\workflows\build.yml" | ForEach-Object { $_.Matches[0].Groups[1].Value } | Select-Object -Unique | Set-Content "$box\list.txt"
$count = @(Get-Content "$box\list.txt").Count
Set-Content "$box\noir.wsb" @"
<Configuration>
  <Networking>Disable</Networking>
  <MemoryInMB>4096</MemoryInMB>
  <MappedFolders><MappedFolder><HostFolder>$([Security.SecurityElement]::Escape($box))</HostFolder><SandboxFolder>C:\noir</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder></MappedFolders>
  <LogonCommand><Command>powershell -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\noir\tests\sandbox.ps1 -Inside</Command></LogonCommand>
</Configuration>
"@
$sandbox = "$env:windir\System32\WindowsSandbox.exe"
if (-not (Test-Path $sandbox)) {
  Write-Host "Windows Sandbox is not switched on. It needs Windows 10 or 11 Pro, Enterprise or Education."
  Write-Host "Open PowerShell as administrator, run this, and restart the PC:"
  Write-Host "Enable-WindowsOptionalFeature -Online -All -FeatureName Containers-DisposableClientVM"
  exit 1
}
Start-Process $sandbox "`"$box\noir.wsb`""
Write-Host "$count tests run in the sandbox. This takes about $([int]($count * 1.2)) minutes. Leave its window open and do not click in it."
$shown = 0
while (-not (Test-Path "$box\results\done.txt")) {
  Start-Sleep 2
  $all = @(Get-Content "$box\results\all.txt" -ErrorAction Ignore)
  $all | Select-Object -Skip $shown | ForEach-Object { Write-Host $_ }
  $shown = $all.Count
  if (-not (Get-Process WindowsSandbox* -ErrorAction Ignore)) { Write-Host "The sandbox was closed before the tests were done."; break }
}
Get-Content "$box\results\all.txt" -ErrorAction Ignore | Select-Object -Skip $shown | ForEach-Object { Write-Host $_ }
Get-ChildItem "$box\results\*.txt" -Exclude all.txt, done.txt | Select-String "FAILED" | ForEach-Object { Write-Host "$($_.Filename): $($_.Line -replace '^::error title=.*?::')" }
Write-Host "Everything in detail: $box\results"
