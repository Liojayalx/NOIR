# Gives Seelen UI the look of NOIR: the theme, six wallpapers, NOIR's bar and the sizes of its dock. With -Undo all of that goes
# again and your own values come back. It writes only to Seelen's folder in your profile and changes nothing in Windows.
param([switch]$Undo)
$ErrorActionPreference = "Stop"
$data = "$env:APPDATA\com.seelen.seelen-ui"
$settings = "$data\settings.json"
$bar = "$data\data\seelen-fancy-toolbar\state.yml"
$old = "$data\before-noir" # Both files as they were.

if ($Undo) {
  if (-not (Test-Path $old)) { "NOIR's look is not installed, so there is nothing to undo."; exit }
} elseif (-not (Test-Path $data)) {
  "Seelen UI is not here yet. Install it from https://seelen.io or the Microsoft Store, start it once, and run this again."; exit 1
} elseif (Get-Process NOIR, noir-shell -ErrorAction Ignore) {
  "NOIR itself is running. Both replace the taskbar, so choose 'Exit NOIR' in its gear first, and run this again."; exit 1
}

function Read-Json($file) {
  if (Test-Path $file) { [IO.File]::ReadAllText($file) | ConvertFrom-Json } else { [pscustomobject]@{} }
}

# Of every value that NOIR sets, puts the one of $from into $to. What $from does not have goes.
function Set-Values($noir, $from, $to) {
  foreach ($p in $noir.PSObject.Properties) {
    $name = $p.Name
    if ($p.Value -is [Management.Automation.PSCustomObject]) {
      # A part of Seelen that has settings but not this one counts as switched off, so it also stays on the way back.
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

# Seelen reads its settings only when it starts. The Store version has its own way to slu.exe.
if ($app = Get-Process seelen-ui -ErrorAction Ignore | Select-Object -First 1) {
  $slu = (Get-Command slu.exe -ErrorAction Ignore).Source
  if (-not $slu -and $app.Path) { $slu = Join-Path (Split-Path $app.Path) "slu.exe" }
  if ($slu) { & $slu restart } else { "Please restart Seelen UI." }
}
if ($Undo) { "Done. Seelen UI looks the way it did before." } else { "Done. Seelen UI now looks like NOIR. To go back, run Undo.cmd." }
