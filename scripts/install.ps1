$ErrorActionPreference = 'Stop'

# Kryvcord installer (Windows PowerShell)
#
# Builds Kryvcord with a statically-linked CRT and installs the CLI binary
# into a user-local bin directory. Does NOT modify Discord, does NOT ship
# any Discord binaries/assets, and does NOT enable the MITM proxy (which is
# off by default and requires --features mitm-experimental).

$installDir = Join-Path $env:LOCALAPPDATA "Kryvcord"
$binDir = Join-Path $installDir "bin"
$configDir = Join-Path $installDir "config"
$themesDir = Join-Path $installDir "themes"
$caDir = Join-Path $installDir "ca"
$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")

Write-Host "=== Kryvcord Installer ==="
Write-Host "Install target: $installDir"
Write-Host ""

# --- Build ---
Write-Host "[1/4] Building Kryvcord (release, static CRT)..."
$env:RUSTFLAGS = "-C target-feature=+crt-static"
try {
    Push-Location $repoRoot
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
} finally {
    Pop-Location
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
}

# --- Install directories ---
Write-Host "[2/4] Creating install directories..."
New-Item -ItemType Directory -Path $binDir -Force | Out-Null
New-Item -ItemType Directory -Path $configDir -Force | Out-Null
New-Item -ItemType Directory -Path $themesDir -Force | Out-Null
New-Item -ItemType Directory -Path $caDir -Force | Out-Null

# --- Copy artifacts ---
Write-Host "[3/4] Installing artifacts..."
$artifacts = @(
    "kryvcord.exe",
    "kryvcord.dll",
    "kryvcord-launcher.exe",
)
foreach ($artifact in $artifacts) {
    $src = Join-Path (Join-Path $repoRoot "target\release") $artifact
    $dst = Join-Path $binDir $artifact
    if (-not (Test-Path $src)) {
        Write-Warning "Missing artifact: $src (skipping)"
        continue
    }
    Copy-Item -Path $src -Destination $dst -Force
    Write-Host "  $dst"
}

# --- Config file ---
Write-Host "[4/4] Writing default config..."
$configPath = Join-Path $configDir "config.json"
if (-not (Test-Path $configPath)) {
    $config = @{
        version = 1
        plugins = @{}
        theme = $null
        proxy = @{
            enabled = $false
            port = 18080
        }
        mitm_experimental = $false
    } | ConvertTo-Json -Depth 5
    Set-Content -Path $configPath -Value $config -Encoding UTF8
    Write-Host "  $configPath"
} else {
    Write-Host "  $configPath already exists (left unchanged)"
}

# --- PATH hint ---
$existingPath = [Environment]::GetEnvironmentVariable("PATH", [EnvironmentVariableTarget]::User)
if (-not $existingPath.Split(";").Contains($binDir)) {
    Write-Host ""
    Write-Host "To run `kryvcord` from anywhere, add this to your user PATH:"
    Write-Host "  $binDir"
    Write-Host ""
    Write-Host "Then restart your shell and run: kryvcord doctor"
} else {
    Write-Host ""
    Write-Host "$binDir is already on your PATH."
}

Write-Host ""
Write-Host "=== Install complete ==="
Write-Host "CLI:         $binDir\kryvcord.exe"
Write-Host "Loader DLL:  $binDir\kryvcord.dll"
Write-Host "Launcher:    $binDir\kryvcord-launcher.exe"
Write-Host "Config:      $configPath"
Write-Host ""
Write-Host "Next: kryvcord doctor   (finds your Phoenix install)"
Write-Host "Next: kryvcord launch   (launches Phoenix with Kryvcord injected)"
