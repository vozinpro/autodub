param(
    [switch]$Elevated
)

$ErrorActionPreference = 'Stop'

if (-not $Elevated) {
    $btExe = Join-Path $env:TEMP 'vs_BuildTools.exe'
    if (-not (Test-Path $btExe)) {
        Write-Host 'Downloading vs_BuildTools.exe...'
        Invoke-WebRequest -Uri 'https://aka.ms/vs/17/release/vs_BuildTools.exe' -OutFile $btExe
    }
    Write-Host 'Requesting Administrator elevation for msiserver reset + VS Build Tools install...'
    $proc = Start-Process -FilePath 'powershell.exe' -ArgumentList @(
        '-NoProfile',
        '-ExecutionPolicy', 'Bypass',
        '-File', "`"$PSCommandPath`"",
        '-Elevated'
    ) -Verb RunAs -PassThru -Wait
    exit $proc.ExitCode
}

Write-Host 'Clearing any orphaned Windows Installer locks...'
Get-Process -Name msiexec -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Restart-Service -Name msiserver -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2

$btExe = Join-Path $env:TEMP 'vs_BuildTools.exe'
$argsList = @(
    '--passive',
    '--wait',
    '--norestart',
    '--add', 'Microsoft.VisualStudio.Workload.VCTools',
    '--includeRecommended',
    '--add', 'Microsoft.VisualStudio.Component.VC.Tools.ARM64',
    '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
)

Write-Host 'Running Visual Studio Build Tools installer (C++ ARM64 + x64 + Windows 11 SDK)...'
$proc = Start-Process -FilePath $btExe -ArgumentList $argsList -PassThru -Wait
Write-Host "VS Build Tools installer exited with code $($proc.ExitCode)"
exit $proc.ExitCode
