# Bangun Gitok.exe untuk Windows, lalu kemas ke dist/ untuk dirilis.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if ($env:OS -ne 'Windows_NT') {
    throw 'scripts/package-windows.ps1 hanya untuk Windows.'
}

Set-Location (Join-Path $PSScriptRoot '..')
$env:PATH = "$(Join-Path $env:USERPROFILE '.cargo\bin');$env:PATH"
# Jangan sampai membungkus binary lama bila Cargo punya target-dir lain.
$env:CARGO_TARGET_DIR = (Join-Path (Get-Location) 'target')

function Get-GitokVersionOutput([string]$Program) {
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $Program
    $start.Arguments = '--version'
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($start)
    $stdout = $process.StandardOutput.ReadToEnd()
    $stderr = $process.StandardError.ReadToEnd()
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) {
        throw "Gitok.exe --version gagal: $stderr"
    }
    return $stdout.Trim()
}

function Assert-GitokPe([string]$Program, [string]$Architecture) {
    $bytes = [System.IO.File]::ReadAllBytes($Program)
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    $machine = [BitConverter]::ToUInt16($bytes, $pe + 4)
    $expectedMachine = switch ($Architecture) {
        'x64' { 0x8664 }
        'arm64' { 0xAA64 }
        default { throw "Unsupported architecture $Architecture" }
    }
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or $machine -ne $expectedMachine) {
        throw "Expected a Windows $Architecture executable in $Program"
    }
    if ([BitConverter]::ToUInt16($bytes, $pe + 24 + 68) -ne 2) {
        throw 'Paket Windows harus berupa aplikasi GUI, tanpa jendela konsol.'
    }
}

function Find-InnoSetup {
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path $candidate)) {
            return $candidate
        }
    }
    throw 'ISCC.exe tidak ditemukan. Pasang Inno Setup 6 untuk membuat installer Windows.'
}

function Assert-GitokPackage([string]$Program, [string]$Version) {
    $folder = Split-Path -Parent $Program
    foreach ($name in @('LICENSE', 'THIRD-PARTY-NOTICES.txt')) {
        $source = Join-Path $notices $name
        $packed = Join-Path $folder $name
        if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $packed).Hash) {
            throw "Berkas lisensi berubah di paket Windows $packed"
        }
    }
    $info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Program)
    if ($info.ProductName -ne 'Gitok') {
        throw "ProductName di paket: $($info.ProductName)"
    }
    if ($info.ProductVersion -ne $Version) {
        throw "ProductVersion di paket: $($info.ProductVersion)"
    }
    Assert-GitokPe $Program $arch
    if ((Get-FileHash -LiteralPath $Program).Hash -ne (Get-FileHash -LiteralPath $built).Hash) {
        throw "Unexpected Gitok binary in $Program"
    }
    $expected = "Gitok $Version (local.gitok)"
    $actual = Get-GitokVersionOutput $Program
    if ($actual -ne $expected) {
        throw "Versi di paket: $actual"
    }
}

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    cargo build --release --locked -p gitok-app --features production
    if ($LASTEXITCODE -ne 0) {
        throw 'cargo build gagal.'
    }

    $built = Join-Path $env:CARGO_TARGET_DIR 'release\gitok.exe'
    $exe = Join-Path $stage 'Gitok.exe'
    Copy-Item $built $exe
    $notices = Join-Path $stage 'licenses'
    python scripts/license-inventory.py --package-notices $notices --binary $exe
    if ($LASTEXITCODE -ne 0) {
        throw 'Gagal membuat pemberitahuan lisensi Windows.'
    }
    $license = Join-Path $notices 'LICENSE'
    $thirdParty = Join-Path $notices 'THIRD-PARTY-NOTICES.txt'

    $versionLine = Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1
    $version = $versionLine.Matches[0].Groups[1].Value
    $arch = switch ($env:PROCESSOR_ARCHITECTURE) {
        'AMD64' { 'x64' }
        'ARM64' { 'arm64' }
        default { $env:PROCESSOR_ARCHITECTURE.ToLowerInvariant() }
    }

    $dist = Join-Path (Get-Location) 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $zip = Join-Path $dist "Gitok-$version-windows-$arch.zip"
    $portableZip = Join-Path $dist "Gitok-$version-windows-$arch-portable.zip"
    $setup = Join-Path $dist "Gitok-$version-windows-$arch-setup.exe"
    foreach ($artifact in @($zip, $portableZip, $setup)) {
        if (Test-Path $artifact) {
            Remove-Item $artifact
        }
    }
    Compress-Archive -LiteralPath @($exe, $license, $thirdParty) -DestinationPath $zip

    $portable = Join-Path $stage 'portable'
    New-Item -ItemType Directory -Path $portable | Out-Null
    Copy-Item $exe (Join-Path $portable 'Gitok.exe')
    Copy-Item -LiteralPath @($license, $thirdParty) -Destination $portable
    New-Item -ItemType File -Path (Join-Path $portable 'portable') | Out-Null
    Compress-Archive -Path (Join-Path $portable '*') -DestinationPath $portableZip

    $iss = Join-Path $stage 'gitok.iss'
    @"
#define MyAppVersion "$version"
[Setup]
AppName=Gitok
AppVersion={#MyAppVersion}
AppPublisher=Gitok
DefaultDirName={autopf}\Gitok
DefaultGroupName=Gitok
OutputDir=$dist
OutputBaseFilename=Gitok-$version-windows-$arch-setup
Compression=lzma
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UninstallDisplayIcon={app}\Gitok.exe
SetupIconFile=$((Resolve-Path 'assets\icon.ico').Path)
[Files]
Source: "$exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "$license"; DestDir: "{app}"; Flags: ignoreversion
Source: "$thirdParty"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{autoprograms}\Gitok"; Filename: "{app}\Gitok.exe"
Name: "{autodesktop}\Gitok"; Filename: "{app}\Gitok.exe"; Tasks: desktopicon
[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
"@ | Set-Content -Path $iss -Encoding ASCII
    $iscc = Find-InnoSetup
    & $iscc $iss
    if ($LASTEXITCODE -ne 0) {
        throw 'Inno Setup gagal membuat installer.'
    }
    if (-not (Test-Path $setup)) {
        throw "Installer tidak ditemukan: $setup"
    }

    # Yang diunduh orang harus tetap bisa jalan, berkanal production, dan bernomor versi yang sama.
    $check = Join-Path $stage 'check'
    Expand-Archive -Path $zip -DestinationPath $check
    Assert-GitokPackage (Join-Path $check 'Gitok.exe') $version

    $portableCheck = Join-Path $stage 'portable-check'
    Expand-Archive -Path $portableZip -DestinationPath $portableCheck
    if (-not (Test-Path (Join-Path $portableCheck 'portable'))) {
        throw 'Paket portable harus berisi penanda portable.'
    }
    Assert-GitokPackage (Join-Path $portableCheck 'Gitok.exe') $version

    $install = Join-Path $stage 'install'
    $setupProcess = Start-Process -FilePath $setup -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/DIR=`"$install`""
    ) -Wait -PassThru
    if ($setupProcess.ExitCode -ne 0) {
        throw "Installer keluar dengan kode $($setupProcess.ExitCode)"
    }
    try {
        Assert-GitokPackage (Join-Path $install 'Gitok.exe') $version
        if ($env:GITOK_CHECK_PACKAGE_WINDOWS -eq 'true') {
            $previousBin = $env:GITOK_TEST_INSTALLED_BIN
            $env:GITOK_TEST_INSTALLED_BIN = Join-Path $install 'Gitok.exe'
            try {
                cargo test --locked -p gitok-core --lib update::install::tests::installed_window_does_not_require_gh -- --ignored --exact
                if ($LASTEXITCODE -ne 0) {
                    throw 'Pemeriksaan jendela dari installer Gitok gagal.'
                }
            }
            finally {
                $env:GITOK_TEST_INSTALLED_BIN = $previousBin
            }
        }
    }
    finally {
        $uninstaller = Get-ChildItem $install -Filter 'unins*.exe' | Select-Object -First 1
        if (-not $uninstaller) {
            throw 'Installer tidak memasang uninstaller.'
        }
        $uninstall = Start-Process -FilePath $uninstaller.FullName -ArgumentList @(
            '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
        ) -Wait -PassThru
        if ($uninstall.ExitCode -ne 0) {
            throw "Uninstaller keluar dengan kode $($uninstall.ExitCode)"
        }
    }

    Write-Output "Packed: $zip"
    Write-Output "Packed: $portableZip"
    Write-Output "Packed: $setup"
}
finally {
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
}
