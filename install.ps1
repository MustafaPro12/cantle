# Cantle installer for Windows PowerShell 5.1+ and PowerShell 7+.
#
# One-line install (downloads the prebuilt cantle.exe for this machine and adds
# it to your user PATH; no administrator rights are needed):
#
#   irm https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.ps1 | iex
#
# Options:
#   -Version <v>        Install release v<v> (default: the latest release)
#   -From <dir>         Build from a local Cantle checkout instead of downloading
#   -NoModifyPath       Do not add the install directory to the user PATH
#   -Help               Show this help
#
# Environment:
#   CANTLE_HOME         Where to install (default: $HOME\.cantle); the binary
#                       lands in $CANTLE_HOME\bin\cantle.exe
#
# Supported target: x86_64-pc-windows-gnu (64-bit Windows; on Windows on Arm
# the x64 build runs under the system's x64 emulation). `cargo` is needed only
# when no prebuilt release is available or -From is given.
param(
    [string]$Version = "",
    [string]$From = "",
    [switch]$NoModifyPath,
    [switch]$Help
)
$ErrorActionPreference = "Stop"
$Repo = "UltraStudios-Company/cantle"
$Branch = "main"
if ($Help) {
    Write-Host @"
Install the Cantle language toolchain on Windows.

Usage:
  install.ps1 [-Version <v>] [-From <dir>] [-NoModifyPath] [-Help]

Options:
  -Version <v>     Install release v<v> instead of the latest release.
  -From <dir>      Build from a local Cantle checkout instead of downloading.
  -NoModifyPath    Do not add the install directory to the user PATH.
  -Help            Show this help.

Environment:
  CANTLE_HOME      Install root (default: `$HOME\.cantle).
                   The cantle.exe binary is placed in `$CANTLE_HOME\bin.
"@
    return
}
function Say([string]$m) { Write-Host $m }
function Warn([string]$m) { Write-Warning $m }
function Die([string]$m) { Write-Error $m; exit 1 }

# --- platform detection -----------------------------------------------------
$arch = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
switch ($arch.ToUpperInvariant()) {
    "AMD64" { $Target = "x86_64-pc-windows-gnu" }
    "ARM64" {
        Say "Windows on Arm detected: installing the x64 build (it runs under Windows' x64 emulation)."
        $Target = "x86_64-pc-windows-gnu"
    }
    "X86" {
        Die "32-bit Windows is not supported; Cantle needs 64-bit Windows 10 or later (x64 or Arm64)"
    }
    default { Die "unsupported processor '$arch'; build from source with -From <dir>" }
}
Say "Cantle installer: Windows $arch -> $Target"

$CantleHome = if ($env:CANTLE_HOME) { $env:CANTLE_HOME } else { Join-Path $HOME ".cantle" }
$BinDir = Join-Path $CantleHome "bin"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("cantle-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

function Get-File([string]$Url, [string]$OutFile) {
    # Older PowerShell defaults to TLS 1.0; GitHub needs 1.2+.
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    } catch { }
    if (Get-Command curl.exe -ErrorAction SilentlyContinue) {
        & curl.exe -fsSL $Url -o $OutFile
        if ($LASTEXITCODE -ne 0) { return $false }
        return (Test-Path $OutFile) -and ((Get-Item $OutFile).Length -gt 0)
    }
    try {
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $OutFile
        return $true
    } catch { return $false }
}

function Download-Release {
    $asset = "cantle-$Target.zip"
    if ($Version) { $url = "https://github.com/$Repo/releases/download/v$Version/$asset" }
    else { $url = "https://github.com/$Repo/releases/latest/download/$asset" }
    Write-Host "Looking for a prebuilt binary: $url"
    $zip = Join-Path $TmpDir $asset
    if (-not (Get-File $url $zip)) { return $null }
    $unpack = Join-Path $TmpDir "unpack"
    Expand-Archive -Path $zip -DestinationPath $unpack -Force
    $exe = Get-ChildItem -Path $unpack -Recurse -Filter "cantle.exe" | Select-Object -First 1
    if (-not $exe) { return $null }
    return $exe.FullName
}

function Ensure-Cargo {
    $c = Get-Command cargo -ErrorAction SilentlyContinue
    if ($c) { return $c.Source }
    $cargoExe = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
    if (Test-Path $cargoExe) { return $cargoExe }
    Write-Host "Cargo was not found; installing the Rust toolchain with rustup (minimal profile)..."
    $rustup = Join-Path $TmpDir "rustup-init.exe"
    $ok = Get-File "https://win.rustup.rs/x86_64" $rustup
    if (-not $ok) { Die "could not download rustup-init.exe; install Rust from https://rustup.rs and run this script again" }
    & $rustup -y --profile minimal --default-host x86_64-pc-windows-gnu --no-modify-path | Out-Null
    if (-not (Test-Path $cargoExe)) { Die "rustup finished but $cargoExe is missing" }
    return $cargoExe
}

function Build-FromSource {
    if ($From) {
        $src = $From
        if (-not (Test-Path (Join-Path $src "compiler\Cargo.toml"))) {
            Die "'$From' does not look like a Cantle checkout (no compiler\Cargo.toml)"
        }
    } else {
        $git = Get-Command git -ErrorAction SilentlyContinue
        if (-not $git) { Die "git is required to fetch the source; install Git or use -From <dir>" }
        $src = Join-Path $TmpDir "src"
        Write-Host "Fetching the source from https://github.com/$Repo ($Branch)..."
        & git clone --depth 1 --branch $Branch "https://github.com/$Repo.git" $src | Out-Null
        if ($LASTEXITCODE -ne 0) { Die "could not clone https://github.com/$Repo.git" }
    }
    $cargo = Ensure-Cargo
    Write-Host "Building the compiler in release mode (this takes a few minutes)..."
    Push-Location (Join-Path $src "compiler")
    try { & $cargo build --release --quiet } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { Die "cargo build failed" }
    $exe = Join-Path $src "compiler\target\release\cantle.exe"
    if (-not (Test-Path $exe)) { Die "the build finished but $exe is missing" }
    return $exe
}

# --- install ----------------------------------------------------------------
try {
    $bin = $null
    if ($From) {
        Say "Installing from the local checkout $From"
        $bin = Build-FromSource
    } else {
        $bin = Download-Release
        if ($bin) { Say "Downloaded the prebuilt binary." }
        else {
            Say "No prebuilt binary is available for $Target; building from source instead."
            $bin = Build-FromSource
        }
    }
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    $dest = Join-Path $BinDir "cantle.exe"
    $tmp = Join-Path $BinDir ("cantle.new." + $PID + ".exe")
    Copy-Item -Force $bin $tmp
    Move-Item -Force $tmp $dest
    Say "Installed $dest"

    # --- PATH (user scope, persisted in the registry) -----------------------
    if (-not $NoModifyPath) {
        $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
        if (-not $userPath) { $userPath = "" }
        $parts = $userPath -split ";" | Where-Object { $_ -and $_.TrimEnd("\") -ne $BinDir.TrimEnd("\") }
        if ($parts.Count -ne ($userPath -split ";" | Where-Object { $_ }).Count) {
            Say "$BinDir is already on the user PATH."
        } else {
            $newPath = (@($parts) + $BinDir) -join ";"
            [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
            Say "Added $BinDir to the user PATH."
        }
        $env:Path = "$BinDir;$env:Path"
    }

    # --- verify -------------------------------------------------------------
    & $dest --version
    if ($LASTEXITCODE -ne 0) { Die "the installed binary did not start; please report this" }
    Say ""
    Say "Cantle is installed. Open a new PowerShell or CMD window (so PATH is reloaded), or run:"
    Say "    `$env:Path = `"$BinDir;`$env:Path`""
    Say "Then try:"
    Say "    cantle new hello; cd hello; cantle run"
    Say "    cantle repl"
}
finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
