$ErrorActionPreference = 'Stop'

$outDir = Join-Path $PSScriptRoot '..\dist\keystore'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$ksPath = Join-Path $outDir 'autodub-upload.jks'

if (Test-Path $ksPath) {
    Write-Host "Keystore already exists: $ksPath"
    exit 0
}

$keytool = Get-Command keytool -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $keytool) {
    $candidates = Get-ChildItem -Path "C:\Program Files", "C:\Program Files (x86)", "$env:LOCALAPPDATA" -Filter "keytool.exe" -Recurse -ErrorAction SilentlyContinue -Depth 5
    $keytool = $candidates | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $keytool) {
    Write-Error "JDK keytool.exe not found. Install JDK 17 (e.g. winget install EclipseAdoptium.Temurin.17.JDK) and re-run."
    exit 1
}

$storePass = -join ((48..57) + (65..90) + (97..122) | Get-Random -Count 24 | ForEach-Object { [char]$_ })
$alias = "autodub-upload"

& $keytool -genkeypair `
    -v `
    -keystore $ksPath `
    -keyalg RSA `
    -keysize 2048 `
    -validity 10000 `
    -alias $alias `
    -storepass $storePass `
    -keypass $storePass `
    -dname "CN=Auto Dub Translate, O=D3S, C=VN"

$b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($ksPath))
$credsPath = Join-Path $outDir 'SECRETS_DO_NOT_COMMIT.txt'
@"
Add these 4 repository secrets to GitHub (Settings -> Secrets and variables -> Actions):
1. ANDROID_KEYSTORE_BASE64:
$b64
2. ANDROID_KEYSTORE_PASSWORD:
$storePass
3. ANDROID_KEY_ALIAS:
$alias
4. ANDROID_KEY_PASSWORD:
$storePass

IMPORTANT: Back up $ksPath safely! Google Play requires the exact same upload key for all updates.
"@ | Out-File -FilePath $credsPath -Encoding utf8

Write-Host "Created upload keystore at: $ksPath"
Write-Host "Credentials written to: $credsPath (gitignored under dist/)"
