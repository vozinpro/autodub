$ErrorActionPreference = 'Stop'
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
$root = Split-Path $PSScriptRoot -Parent
$srcDir = Join-Path $root 'yt-vi-dub-edge'
$distDir = Join-Path $root 'dist'
$tmpRoot = Join-Path $root '.build-tmp'

$manifest = Get-Content -Raw -Encoding UTF8 (Join-Path $srcDir 'manifest.json') | ConvertFrom-Json
$ver = $manifest.version

New-Item -ItemType Directory -Force -Path $distDir | Out-Null

# Remove older release zips
Get-ChildItem $distDir -Filter '*.zip' -ErrorAction SilentlyContinue | Remove-Item -Force

# 1. Edge & Chrome MV3 packages (identical standard Manifest V3, optional GA4 env injection)
if (Test-Path $tmpRoot) { Remove-Item $tmpRoot -Recurse -Force }
$mv3Dir = Join-Path $tmpRoot 'mv3'
Copy-Item $srcDir $mv3Dir -Recurse -Force
$mv3BgPath = Join-Path $mv3Dir 'background.js'
if ($env:AUTODUB_GA_MEASUREMENT_ID -and $env:AUTODUB_GA_API_SECRET) {
  $mv3Bg = Get-Content -Raw -Encoding UTF8 $mv3BgPath
  $mv3Bg = $mv3Bg.Replace('__AUTODUB_GA_MEASUREMENT_ID__', $env:AUTODUB_GA_MEASUREMENT_ID.Trim())
  $mv3Bg = $mv3Bg.Replace('__AUTODUB_GA_API_SECRET__', $env:AUTODUB_GA_API_SECRET.Trim())
  [System.IO.File]::WriteAllText($mv3BgPath, $mv3Bg, $utf8NoBom)
}
$edgeZip = Join-Path $distDir "auto-dub-translate-edge-v$ver.zip"
$chromeZip = Join-Path $distDir "auto-dub-translate-chrome-v$ver.zip"
Compress-Archive -Path "$mv3Dir\*" -DestinationPath $edgeZip -CompressionLevel Optimal
Copy-Item $edgeZip $chromeZip -Force

# 2. Firefox Desktop + Firefox Android package (uses background.scripts + gecko id)
$ffDir = Join-Path $tmpRoot 'firefox'
Copy-Item $mv3Dir $ffDir -Recurse -Force

$ffManifest = Get-Content -Raw -Encoding UTF8 (Join-Path $ffDir 'manifest.json') | ConvertFrom-Json
$ffManifest.background = [ordered]@{
  scripts = @('shared/languages.js', 'background.js')
}
$ffManifest | Add-Member -NotePropertyName 'browser_specific_settings' -NotePropertyValue ([ordered]@{
  gecko = [ordered]@{
    id = 'autodub-translate@d3s.one'
    strict_min_version = '128.0'
  }
}) -Force

# Firefox already loads shared/languages.js in background.scripts; avoid duplicate importScripts if present
$bgPath = Join-Path $ffDir 'background.js'
$bgCode = Get-Content -Raw -Encoding UTF8 $bgPath
$bgCode = $bgCode -replace "importScripts\('shared/languages\.js'\);\r?\n?", ""
[System.IO.File]::WriteAllText($bgPath, $bgCode, $utf8NoBom)

[System.IO.File]::WriteAllText((Join-Path $ffDir 'manifest.json'), ($ffManifest | ConvertTo-Json -Depth 10), $utf8NoBom)

$ffZip = Join-Path $distDir "auto-dub-translate-firefox-v$ver.zip"
Compress-Archive -Path "$ffDir\*" -DestinationPath $ffZip -CompressionLevel Optimal
Remove-Item $tmpRoot -Recurse -Force

Get-ChildItem $distDir -Filter '*.zip' | Select-Object Name, Length
