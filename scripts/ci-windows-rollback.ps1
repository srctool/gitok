# Installer membuat entri uninstaller. Jalankan hanya di runner GitHub sementara.
param(
    [Parameter(Mandatory)][string]$OldVersion,
    [Parameter(Mandatory)][string]$NewVersion
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
    $env:GITHUB_EVENT_NAME -ne 'workflow_dispatch' -or $env:GITHUB_REF -ne 'refs/heads/main') {
    throw 'Installer rollback requires a disposable GitHub-hosted Windows runner on main.'
}

$stage = Join-Path $env:RUNNER_TEMP ("rollback-" + [guid]::NewGuid())
$programDir = Join-Path $stage 'Gitok'
$settingsDir = Join-Path $stage 'AppData\Gitok'
$settings = Join-Path $settingsDir 'settings.json'
New-Item -ItemType Directory -Path $settingsDir -Force | Out-Null
$env:APPDATA = Split-Path -Parent $settingsDir
Set-Content -LiteralPath $settings -Value '{"split_diff":true}' -Encoding utf8
$originalHash = (Get-FileHash -LiteralPath $settings).Hash
$flags = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-')

function Install-GitokTestVersion([string]$Version, [string]$Destination) {
    $installer = Join-Path $PSScriptRoot "..\dist\Gitok-$Version-windows-x64-setup.exe"
    $arguments = $flags + @("/DIR=`"$Destination`"")
    $process = Start-Process -FilePath $installer -ArgumentList $arguments -Wait -PassThru
    return $process.ExitCode
}

function Assert-GitokTestVersion([string]$Version) {
    $exe = Join-Path $programDir 'Gitok.exe'
    $info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
    if ($info.ProductName -ne 'Gitok' -or $info.ProductVersion -ne $Version) {
        throw "Expected Gitok $Version after installation"
    }
    if ((Get-FileHash -LiteralPath $settings).Hash -ne $originalHash) {
        throw "Installer changed settings for Gitok $Version"
    }
}

if ((Install-GitokTestVersion $OldVersion $programDir) -ne 0) {
    throw 'Initial installation failed'
}
Assert-GitokTestVersion $OldVersion

# Folder tujuan di bawah berkas biasa tidak bisa dibuat.
$blocked = Join-Path $stage 'blocked'
New-Item -ItemType File -Path $blocked | Out-Null
if ((Install-GitokTestVersion $NewVersion (Join-Path $blocked 'Gitok')) -eq 0) {
    throw 'Installer accepted an invalid destination'
}
Assert-GitokTestVersion $OldVersion
foreach ($version in @($NewVersion, $OldVersion)) {
    if ((Install-GitokTestVersion $version $programDir) -ne 0) {
        throw "Installation of Gitok $version failed"
    }
    Assert-GitokTestVersion $version
}
$uninstaller = Get-ChildItem $programDir -Filter 'unins*.exe' | Select-Object -First 1
$uninstall = Start-Process -FilePath $uninstaller.FullName -ArgumentList $flags -Wait -PassThru
if ($uninstall.ExitCode -ne 0 -or (Get-FileHash -LiteralPath $settings).Hash -ne $originalHash) {
    throw 'Uninstaller failed or changed settings'
}
Write-Output "Verified installer failure and rollback $OldVersion -> $NewVersion -> $OldVersion"
