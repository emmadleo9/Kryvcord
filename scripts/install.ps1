$ErrorActionPreference = 'Stop'

# Kryvcord one-click installer (Windows).
# Builds release artifacts with a statically-linked CRT, seeds config, and
# prints the launch command. Run with PowerShell:
#   .\scripts\install.ps1

Write-Host "=== Kryvcord Installer (Windows) ===" -ForegroundColor Cyan

# 1. Prerequisites
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust/cargo not found. Install: https://rustup.rs/ then `rustup default stable-msvc`."
}

# 2. Build release (static CRT so kryvcord.dll has no VC++ redist dep).
Write-Host "`nBuilding release artifacts (this may take a few minutes)..." -ForegroundColor Cyan
$env:RUSTFLAGS = "-C target-feature=+crt-static"
try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
} finally {
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
}

$root = Resolve-Path (Join-Path $PSScriptRoot "..") -ErrorAction SilentlyContinue
$cli   = Join-Path $root "target\release\kryvcord.exe"
$dll   = Join-Path $root "target\release\kryvcord.dll"
$launcher = Join-Path $root "target\release\kryvcord-launcher.exe"

foreach ($a in @($cli, $dll, $launcher)) {
    if (-not (Test-Path $a)) { throw "Expected artifact missing: $a" }
}

# 3. Seed config dir (so `kryvcord doctor` works immediately).
Write-Host "`nSeeding Kryvcord config dir..." -ForegroundColor Cyan
& $cli doctor | Out-Null

# 4. Enable privacy-safe defaults (observe-only, no mutation opt-in).
Write-Host "`nEnabling default built-in plugins (observe-only)..." -ForegroundColor Cyan
& $cli plugins enable clear-urls
& $cli plugins enable silent-typing
& $cli plugins enable word-count

# 5. Done
Write-Host "`n=== Install complete ===" -ForegroundColor Green
Write-Host "Artifacts:"
Write-Host "  CLI       : $cli"
Write-Host "  DLL       : $dll"
Write-Host "  Launcher  : $launcher"
Write-Host ""
Write-Host "Launch Phoenix with Kryvcord (MITM disabled by default — no CA step):"
Write-Host "  & `"$launcher`""
Write-Host ""
Write-Host "Or point at a specific Phoenix install:"
Write-Host "  & `"$cli`" launch --exe `"C:\path\to\Discord.exe`" --dll `"$dll`""
Write-Host ""
Write-Host "Manage plugins:"
Write-Host "  & `"$cli`" plugins list"
Write-Host "  & `"$cli`" plugins search silent"
Write-Host ""
Write-Host "NOTE: Phoenix network-layer interception (proxy) is behind the off-by-default"
Write-Host "mitm-experimental feature and is disabled for v0.1. Do not enable it."
Write-Host "Client modification violates Discord's Terms of Service — use at your own risk."
