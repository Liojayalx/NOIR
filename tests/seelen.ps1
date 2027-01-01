# seelen\install.ps1 on a made-up profile: it has to change only NOIR's own values, and give every one of them back.
$ErrorActionPreference = "Stop"
$env:APPDATA = "$env:TEMP\seelen-test"; $data = "$env:APPDATA\com.seelen.seelen-ui"; $settings = "$data\settings.json"; $bar = "$data\data\seelen-fancy-toolbar\state.yml"
function Check($what, $ok) { if (-not $ok) { throw "Wrong: $what" }; "ok: $what" }
function Get-Settings { [IO.File]::ReadAllText($settings) | ConvertFrom-Json }
function Flat($s) { ConvertTo-Json -InputObject $s -Depth 99 -Compress }

# One file that is missing, and Seelen does not load the theme at all.
$named = Get-ChildItem seelen -Recurse -Filter metadata.yml | ForEach-Object { $at = $_.DirectoryName; Select-String "!include (\S+)" $_.FullName | ForEach-Object { Join-Path $at $_.Matches[0].Groups[1].Value } }
Check "all $($named.Count) files that the theme and the wallpapers name are there" ($named.Count -ge 20 -and -not ($named | Where-Object { -not (Test-Path $_) }))

Copy-Item seelen\Install.cmd $env:TEMP
Check "started inside a ZIP file it says what to do" ("$(cmd /c "$env:TEMP\Install.cmd < nul")" -match "extract the whole ZIP")

# No setup is run here and nothing is started: these stand in for the real ones.
$global:started = @(); function Start-Process { $global:started += "$args" }
function Get-AppxPackage {}
function Invoke-WebRequest { throw "no internet" }
Check "without Seelen and without internet nothing is changed" ("$(seelen\install.ps1)" -match "no internet.*nothing was changed" -and -not (Test-Path $env:APPDATA))
function Invoke-WebRequest { Set-Content "$env:TEMP\seelen-setup.exe" "something else" }
Check "another file than Seelen's setup is not run" ("$(seelen\install.ps1)" -match "not the file it should be" -and -not $started -and -not (Test-Path "$env:TEMP\seelen-setup.exe"))
function Invoke-WebRequest { throw "Seelen is there, so nothing has to be downloaded" }
function Get-AppxPackage { [pscustomobject]@{ PackageFamilyName = "Seelen" } }

[void](New-Item (Split-Path $bar), "$data\themes\mine" -ItemType Directory -Force)
$mine = '{"language":"de","activeThemes":["@default/theme","@mine/theme"],"byWidget":{"@seelen/weg":{"size":50,"position":"Left","pinned":[]},"@mine/clock":{"enabled":true},"@seelen/wallpaper-manager":{"enabled":false}},"wallpaperCollections":[{"id":"1","name":"Ümläut","wallpapers":["@mine/a"],"hidden":false}],"shortcuts":{"enabled":true,"appCommands":[]},"ratio":1.5,"empty":null}'
[IO.File]::WriteAllText($settings, $mine); [IO.File]::WriteAllText($bar, "left: [mine]")
foreach ($time in "first", "second") {
  Check "installed, $time time" ("$(seelen\install.ps1)" -match "now looks like NOIR")
  Check "Seelen is started" ($started[-1] -eq "shell:AppsFolder\Seelen!App"); $global:started = @()
  $s = Get-Settings
  Check "NOIR is on" ((Flat $s.activeThemes) -eq '["@default/theme","@noir/theme"]' -and $s.byWidget."@seelen/fancy-toolbar".padding -eq 6 -and $s.byWidget."@seelen/weg".size -eq 36)
  Check "its wallpaper is there once" ($s.wallpaperCollections.Count -eq 2 -and $s.wallpaperCollections[1].id -eq $s.byWidget."@seelen/wallpaper-manager".defaultCollection -and (Flat $s.wallpaperCollections[1].wallpapers) -eq '["@noir/halo"]')
  Check "the rest stays" ($s.language -eq "de" -and $s.byWidget."@seelen/weg".position -eq "Left" -and $s.byWidget."@mine/clock".enabled -and $s.wallpaperCollections[0].name -eq "Ümläut" -and $s.ratio -eq 1.5)
  Check "the start menu shows all apps and is on" ($s.byWidget."@seelen/apps-menu".enabled -eq $true -and $s.byWidget."@seelen/apps-menu".defaultView -eq "all")
  Check "what is switched off stays off" ($s.byWidget."@seelen/wallpaper-manager".enabled -eq $false)
  Check "theme and wallpapers are copied" ((Test-Path "$data\themes\noir-desktop\metadata.yml") -and @(Get-ChildItem "$data\wallpapers\noir-*\picture.html").Count -eq 6)
  if ($time -eq "first") { Check "NOIR's bar is there" ((Get-FileHash $bar).Hash -eq (Get-FileHash seelen\bar.yml).Hash); [IO.File]::WriteAllText($bar, "left: [changed]") }
  else { Check "a bar that was changed stays" ([IO.File]::ReadAllText($bar) -eq "left: [changed]") }
}

# What is changed in the meantime has to outlive the way back.
$s.language = "fr"; [IO.File]::WriteAllText($settings, (Flat $s))
Check "undone" ("$(seelen\install.ps1 -Undo)" -match "the way it did before" -and -not $started)
$want = $mine.Replace('"de"', '"fr"') | ConvertFrom-Json; $s = Get-Settings
foreach ($name in $want.PSObject.Properties.Name | Where-Object { $_ -ne "byWidget" }) { Check "$name is back" ((Flat $s.$name) -eq (Flat $want.$name)) }
Check "the dock is back" ($s.byWidget."@seelen/weg".size -eq 50 -and $s.byWidget."@seelen/weg".position -eq "Left" -and $null -eq $s.byWidget."@seelen/weg".margin -and $null -eq $s.suspendOnGameMode)
Check "the start menu is back, and on" ((Flat $s.byWidget."@seelen/apps-menu") -eq '{"enabled":true}')
Check "the bar is back" ([IO.File]::ReadAllText($bar) -eq "left: [mine]")
Check "only what was there before is left" ((Get-ChildItem $data, "$data\themes", "$data\wallpapers" -Name) -join " " -eq "data themes wallpapers settings.json mine")
Check "a second way back does nothing" ("$(seelen\install.ps1 -Undo)" -match "nothing to undo")
Remove-Item $env:APPDATA -Recurse
