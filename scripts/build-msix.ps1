param(
    [ValidateSet('arm64', 'x64')]
    [string]$Arch = 'arm64'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$tauriConf = Get-Content -Raw -Encoding UTF8 (Join-Path $root 'apps\autodub-tauri\src-tauri\tauri.conf.json') | ConvertFrom-Json
$ver = $tauriConf.version
$msixVer = "$ver.0"

$exeName = if ($Arch -eq 'arm64') { 'AutoDubTranslate-win-arm64.exe' } else { 'AutoDubTranslate-win-x64.exe' }
$exePath = Join-Path $root "dist\$exeName"
if (-not (Test-Path $exePath)) {
    Write-Error "Missing binary at $exePath. Download from GitHub Releases or build release first."
    exit 1
}

$stage = Join-Path $root "dist\msix-$Arch"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
$assetsDir = Join-Path $stage 'Assets'
New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null

Copy-Item $exePath (Join-Path $stage 'AutoDubTranslate.exe') -Force
$iconSrc = Join-Path $root 'apps\autodub-tauri\src-tauri\icons\128x128.png'
$logo300 = Join-Path $root 'store-assets\logo-300.png'
Copy-Item $iconSrc (Join-Path $assetsDir 'Square44x44Logo.png') -Force
Copy-Item $iconSrc (Join-Path $assetsDir 'Square150x150Logo.png') -Force
if (Test-Path $logo300) {
    Copy-Item $logo300 (Join-Path $assetsDir 'StoreLogo.png') -Force
} else {
    Copy-Item $iconSrc (Join-Path $assetsDir 'StoreLogo.png') -Force
}

$archAttr = if ($Arch -eq 'arm64') { 'arm64' } else { 'x64' }
$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap">
  <Identity
    Name="D3S.AutoDubTranslate"
    Publisher="CN=REPLACE_WITH_PARTNER_CENTER_PUBLISHER_ID"
    Version="$msixVer"
    ProcessorArchitecture="$archAttr" />
  <Properties>
    <DisplayName>Auto Dub Translate</DisplayName>
    <PublisherDisplayName>D3S</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-US" />
    <Resource Language="vi-VN" />
  </Resources>
  <Applications>
    <Application Id="App" Executable="AutoDubTranslate.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements
        DisplayName="Auto Dub Translate"
        Description="Real-time YouTube dubbing and translated subtitle overlay."
        BackgroundColor="transparent"
        Square150x150Logo="Assets\Square150x150Logo.png"
        Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Square150x150Logo.png" />
      </uap:VisualElements>
    </Application>
  </Applications>
  <Capabilities>
    <Capability Name="internetClient" />
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@

$utf8NoBom = New-Object System.Text.UTF8Encoding $false
[IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest, $utf8NoBom)

$makeappx = Get-ChildItem -Path "C:\Program Files (x86)\Windows Kits\10\bin" -Filter "makeappx.exe" -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match '\\(x64|arm64)\\makeappx\.exe$' } |
    Select-Object -First 1 -ExpandProperty FullName

if ($makeappx) {
    $outMsix = Join-Path $root "dist\AutoDubTranslate-win-$Arch.msix"
    & $makeappx pack /d $stage /p $outMsix /o
    Write-Host "MSIX created: $outMsix"
} else {
    Write-Host "MSIX staging ready at: $stage (install Windows SDK or submit Win32 EXE directly in Partner Center)."
}
