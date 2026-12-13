[CmdletBinding()]
param(
    [string]$Version = $(if ($env:KRYPT_VERSION) { $env:KRYPT_VERSION } else { "latest" }),
    [string]$InstallDir = $(if ($env:KRYPT_INSTALL_DIR) { $env:KRYPT_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "kryptc" })
)

$ErrorActionPreference = "Stop"

$Repo = "syedaakibhossain-prog/KRYPT"
$Asset = "kryptc-windows-x86_64.zip"

$arch = $env:PROCESSOR_ARCHITECTURE
if ($arch -ne "AMD64" -and -not [Environment]::Is64BitOperatingSystem) {
    Write-Error "Prebuilt Windows binaries target x86_64. Build from source with: cargo install --git https://github.com/$Repo.git"
}

if ($Version -eq "latest") {
    $Url = "https://github.com/$Repo/releases/latest/download/$Asset"
} else {
    $Tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
    $Url = "https://github.com/$Repo/releases/download/$Tag/$Asset"
}

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("kryptc-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

try {
    $ArchivePath = Join-Path $TempDir $Asset
    Write-Host "Downloading $Asset ($Version)..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $Url -OutFile $ArchivePath -UseBasicParsing

    $ExtractDir = Join-Path $TempDir "extract"
    Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force

    $BinarySource = Join-Path $ExtractDir "kryptc.exe"
    if (-not (Test-Path $BinarySource)) {
        throw "Expected 'kryptc.exe' inside downloaded archive."
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item -Path $BinarySource -Destination (Join-Path $InstallDir "kryptc.exe") -Force
    foreach ($doc in @("README.md", "docs.md")) {
        $docSrc = Join-Path $ExtractDir $doc
        if (Test-Path $docSrc) {
            Copy-Item -Path $docSrc -Destination (Join-Path $InstallDir $doc) -Force
        }
    }

    Write-Host "Installed kryptc.exe to $InstallDir" -ForegroundColor Green

    # Add InstallDir to User PATH if not already present
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $PathEntries = @()
    if ($UserPath) {
        $PathEntries = $UserPath.Split(";", [System.StringSplitOptions]::RemoveEmptyEntries)
    }

    $NormalizedInstallDir = $InstallDir.TrimEnd("\")
    $AlreadyInUserPath = $PathEntries | Where-Object { $_.TrimEnd("\") -ieq $NormalizedInstallDir }

    if (-not $AlreadyInUserPath) {
        $NewUserPath = if ($UserPath) { "$($UserPath.TrimEnd(';'));$InstallDir" } else { $InstallDir }
        [Environment]::SetEnvironmentVariable("Path", $NewUserPath, "User")
        Write-Host "Added '$InstallDir' to your User PATH." -ForegroundColor Cyan
    }

    # Update current PowerShell session PATH so kryptc works immediately
    $SessionEntries = $env:PATH.Split(";", [System.StringSplitOptions]::RemoveEmptyEntries)
    if (-not ($SessionEntries | Where-Object { $_.TrimEnd("\") -ieq $NormalizedInstallDir })) {
        $env:PATH = "$InstallDir;$env:PATH"
    }

    # Check for gcc (required by kryptc C99 backend)
    $GccCmd = Get-Command gcc -ErrorAction SilentlyContinue
    if (-not $GccCmd) {
        Write-Host ""
        Write-Warning "'gcc' was not found on your PATH. kryptc requires MinGW gcc as its C99 backend."
        Write-Host "Install gcc on Windows using one of:"
        Write-Host "  winget install -e --id BrechtSanders.WinLibs.POSIX.UCRT"
        Write-Host "  scoop install gcc"
        Write-Host "  Or use WSL (Ubuntu): sudo apt update && sudo apt install -y gcc"
    }

    Write-Host ""
    Write-Host "Verification (kryptc --help):"
    & (Join-Path $InstallDir "kryptc.exe") --help
    Write-Host ""
    Write-Host "Done! Note: other already-open terminals may need a restart to pick up the updated PATH."
}
finally {
    if (Test-Path $TempDir) {
        Remove-Item -Path $TempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
