$ErrorActionPreference = 'Stop'
# Build Kryvcord with a statically-linked CRT so kryvcord.dll does not
# depend on a matching VC++ redistributable inside the Discord process.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
    Write-Host ""
    Write-Host "Built. Artifacts:"
    Write-Host "  target\release\kryvcord.exe       (CLI)"
    Write-Host "  target\release\kryvcord.dll       (loader, injected at launch)"
    Write-Host "  target\release\kryvcord-launcher.exe"
} finally {
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
}
