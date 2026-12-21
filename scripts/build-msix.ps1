param(
    [ValidateSet('arm64', 'x64', 'all')]
    [string]$Arch = 'all',
    [string]$IdentityName = 'D3S.ONE.AutoDubTranslate',
    [string]$Publisher = 'CN=4E402172-CF8C-489F-8C71-B61DEB0653A4',
    [string]$PublisherDisplayName = 'D3S.ONE',
    [string]$ExePath = '',
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function Write-ResizedPng {
    param([string]$Src, [string]$Dst, [int]$Width, [int]$Height)
    $img = [System.Drawing.Image]::FromFile($Src)
    try {
        $bmp = New-Object System.Drawing.Bitmap($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            try {
                $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $g.Clear([System.Drawing.Color]::Transparent)
                $g.DrawImage($img, 0, 0, $Width, $Height)
            } finally {
                $g.Dispose()
            }
            $bmp.Save($Dst, [System.Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $bmp.Dispose()
        }
    } finally {
        $img.Dispose()
    }
}

$root = Split-Path $PSScriptRoot -Parent
$tauriConf = Get-Content -Raw -Encoding UTF8 (Join-Path $root 'apps\autodub-tauri\src-tauri\tauri.conf.json') | ConvertFrom-Json
$ver = $tauriConf.version
$msixVer = "$ver.0"
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
$destBase = if ($OutDir) { $OutDir } else { Join-Path $root 'dist' }
New-Item -ItemType Directory -Force -Path $destBase | Out-Null

$hostArch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
$makeappxCandidates = Get-ChildItem -Path "C:\Program Files (x86)\Windows Kits\10\bin" -Filter "makeappx.exe" -Recurse -ErrorAction SilentlyContinue
$makeappx = ($makeappxCandidates |
    Where-Object { $_.FullName -match "\\$hostArch\\makeappx\.exe$" } |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName)
if (-not $makeappx) {
    $makeappx = ($makeappxCandidates |
        Where-Object { $_.FullName -match '\\(x64|x86)\\makeappx\.exe$' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1 -ExpandProperty FullName)
}

$targets = if ($Arch -eq 'all') { @('x64', 'arm64') } else { @($Arch) }

foreach ($t in $targets) {
    $exeName = "AutoDubTranslate-v$ver-win-$t.exe"
    $legacyExeName = "AutoDubTranslate-win-$t.exe"
    $srcExe = if ($ExePath -and $targets.Count -eq 1) {
        $ExePath
    } elseif (Test-Path (Join-Path $root "dist\$exeName")) {
        Join-Path $root "dist\$exeName"
    } else {
        Join-Path $root "dist\$legacyExeName"
    }
    if (-not (Test-Path $srcExe)) {
        $dlUrl = "https://github.com/vozinpro/autodub/releases/download/v$ver/$exeName"
        Write-Host "Downloading $exeName from v$ver release..."
        Invoke-WebRequest -Uri $dlUrl -OutFile $srcExe
    }

    $stage = Join-Path $destBase "msix-$t"
    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    $assetsDir = Join-Path $stage 'Assets'
    New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null

    Copy-Item $srcExe (Join-Path $stage 'AutoDubTranslate.exe') -Force
    $logo300 = Join-Path $root 'store-assets\logo-300.png'
    $iconSrc = if (Test-Path $logo300) { $logo300 } else { Join-Path $root 'apps\autodub-tauri\src-tauri\icons\128x128.png' }
    Write-ResizedPng -Src $iconSrc -Dst (Join-Path $assetsDir 'Square44x44Logo.png') -Width 44 -Height 44
    Write-ResizedPng -Src $iconSrc -Dst (Join-Path $assetsDir 'Square150x150Logo.png') -Width 150 -Height 150
    Write-ResizedPng -Src $iconSrc -Dst (Join-Path $assetsDir 'StoreLogo.png') -Width 50 -Height 50

    $manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap">
  <Identity
    Name="$IdentityName"
    Publisher="$Publisher"
    Version="$msixVer"
    ProcessorArchitecture="$t" />
  <Properties>
    <DisplayName>Auto Dub Translate</DisplayName>
    <PublisherDisplayName>$PublisherDisplayName</PublisherDisplayName>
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
      </uap:VisualElements>
    </Application>
  </Applications>
  <Capabilities>
    <Capability Name="internetClient" />
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@

    [IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest, $utf8NoBom)

    if ($makeappx) {
        $outMsix = Join-Path $destBase "AutoDubTranslate-v$ver-win-$t.msix"
        & $makeappx pack /d $stage /p $outMsix /o
        Write-Host "MSIX created: $outMsix"
    } else {
        Write-Host "MSIX staging ready at: $stage (install Windows SDK MakeAppx to pack .msix)."
    }
}
