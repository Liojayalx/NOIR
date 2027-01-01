# Gives Seelen UI the look of NOIR: the theme, six wallpapers, NOIR's bar and the sizes of its dock. With -Undo all of that goes
# again and your own values come back. It writes only to Seelen's folder in your profile and changes nothing in Windows.
# If Seelen UI is not there yet, it gets the setup from its makers and runs it first.
param([switch]$Undo)
$ErrorActionPreference = "Stop"
$data = "$env:APPDATA\com.seelen.seelen-ui"
$settings = "$data\settings.json"
$bar = "$data\data\seelen-fancy-toolbar\state.yml"
$old = "$data\before-noir" # Both files as they were.

# What to start: from its setup, or from the Store.
function Find-Seelen {
  $key = "Software\Microsoft\Windows\CurrentVersion\Uninstall\Seelen UI"
  $exe = Get-ItemProperty "HKLM:\$key", "HKCU:\$key" -ErrorAction Ignore | ForEach-Object { Join-Path $_.InstallLocation.Trim('"') "seelen-ui.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
  if ($exe) { $exe } elseif ($store = Get-AppxPackage Seelen.SeelenUI) { "shell:AppsFolder\$($store.PackageFamilyName)!App" }
}

if ($Undo) {
  if (-not (Test-Path $old)) { "NOIR's look is not installed, so there is nothing to undo."; exit }
} elseif (Get-Process NOIR, noir-shell -ErrorAction Ignore) {
  "NOIR itself is running. Both replace the taskbar, so choose 'Exit NOIR' in its gear first, and run this again."; exit 1
} elseif (-not (Find-Seelen)) {
  "Seelen UI is not on this PC yet. Getting it from its makers (45 MB). Windows then asks if its setup may run: choose Yes."
  $setup = "$env:TEMP\seelen-setup.exe"
  try {
    $ProgressPreference = "SilentlyContinue" # Drawing the progress makes the download many times slower.
    [Net.ServicePointManager]::SecurityProtocol = "Tls12"
    Invoke-WebRequest "https://github.com/eythaann/seelen-ui/releases/download/v2.9.0/Seelen.UI_2.9.0_x64-setup.exe" -OutFile $setup -UseBasicParsing
    if ((Get-FileHash $setup).Hash -ne "64A190D7BE44426A95B900C524A15D71044957160A245300C9EE98E2AD2BE906") { throw "The download is not the file it should be." }
    "Installing it. This takes a few seconds."
    (Start-Process $setup "/S /R" -PassThru).WaitForExit() # Not -Wait: that would also wait for Seelen, which it starts.
  } catch { "$_" } finally { Remove-Item $setup -ErrorAction Ignore }
  if (-not (Find-Seelen)) { "Seelen UI was not installed, and nothing was changed. You can also get it from https://seelen.io and then run this again."; exit 1 }
  # Its first start writes a bar of its own. That would replace NOIR's.
  for ($i = 0; $i -lt 60 -and -not (Test-Path $bar); $i++) { Start-Sleep 1 }
}

function Read-Json($file) {
  if (Test-Path $file) { [IO.File]::ReadAllText($file) | ConvertFrom-Json } else { [pscustomobject]@{} }
}

# Of every value that NOIR sets, puts the one of $from into $to. What $from does not have goes.
function Set-Values($noir, $from, $to) {
  foreach ($p in $noir.PSObject.Properties) {
    $name = $p.Name
    if ($p.Value -is [Management.Automation.PSCustomObject]) {
      # Seelen takes a part whose settings lack `enabled` for switched off. So new ones get it, and -Undo leaves it there.
      if (-not $to.$name) { $to | Add-Member $name $(if ($name -like "@*") { [pscustomobject]@{ enabled = $true } } else { [pscustomobject]@{} }) -Force }
      Set-Values $p.Value $from.$name $to.$name
    } elseif ($null -ne $from.$name) { $to | Add-Member $name $from.$name -Force }
    else { $to.PSObject.Properties.Remove($name) }
  }
}

$noir = Read-Json "$PSScriptRoot\settings.json"
$now = Read-Json $settings
Set-Values $noir $(if ($Undo) { Read-Json "$old\settings.json" } else { $noir }) $now
$id = $noir.byWidget."@seelen/wallpaper-manager".defaultCollection
$collections = @($now.wallpaperCollections | Where-Object { $_ -and $_.id -ne $id })
if (-not $Undo) { $collections += [pscustomobject]@{ id = $id; name = "NOIR"; wallpapers = @("@noir/halo"); hidden = $false } }
$now | Add-Member wallpaperCollections $collections -Force

if (-not $Undo -and -not (Test-Path $old)) { # A second time, the copy and your changes to the bar stay.
  [void](New-Item "$old.new", (Split-Path $bar) -ItemType Directory -Force)
  foreach ($file in $settings, $bar) { if (Test-Path $file) { Copy-Item $file "$old.new" } }
  Move-Item "$old.new" $old
  Copy-Item "$PSScriptRoot\bar.yml" $bar
}
foreach ($folder in Get-ChildItem "$PSScriptRoot\themes", "$PSScriptRoot\wallpapers") {
  $to = "$data\$($folder.Parent.Name)\$($folder.Name)"
  if (Test-Path $to) { Remove-Item $to -Recurse -Force }
  if (-not $Undo) { [void](New-Item (Split-Path $to) -ItemType Directory -Force); Copy-Item $folder.FullName $to -Recurse }
}
[IO.File]::WriteAllText("$settings.new", ($now | ConvertTo-Json -Depth 99))
Move-Item "$settings.new" $settings -Force
if ($Undo) {
  if (Test-Path "$old\state.yml") { Copy-Item "$old\state.yml" $bar } else { Remove-Item $bar -ErrorAction Ignore }
  Remove-Item $old -Recurse
}

# Seelen reads its settings only when it starts. Shortly after a start it does not listen yet.
try {
  $seelen = Find-Seelen
  if (Get-Process seelen-ui -ErrorAction Ignore) {
    $slu = if ($seelen -like "shell:*") { "slu.exe" } else { Join-Path (Split-Path $seelen) "slu.exe" }
    for ($i = 0; (Start-Process $slu restart -WindowStyle Hidden -PassThru -Wait).ExitCode; $i++) { if ($i -eq 20) { throw "no answer" }; Start-Sleep 1 }
  } elseif (-not $Undo) { Start-Process $seelen }
} catch { "Please restart Seelen UI now." }
if ($Undo) { "Done. Seelen UI looks the way it did before." } else { "Done. Seelen UI now looks like NOIR. To go back, run Undo.cmd." }
