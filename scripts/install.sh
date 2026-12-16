#!/usr/bin/env bash
# Kryvcord one-click installer (Linux / macOS).
# Builds release artifacts and prints the launch command.
#   bash scripts/install.sh

set -euo pipefail

echo "=== Kryvcord Installer ==="

if ! command -v cargo >/dev/null 2>&1; then
    echo "Rust/cargo not found. Install: https://rustup.rs/" >&2
    exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

echo "Building release artifacts..."
cargo build --release

CLI="$ROOT/target/release/kryvcord"
DLL="$ROOT/target/release/kryvcord.so"
LAUNCHER="$ROOT/target/release/kryvcord-launcher"

for a in "$CLI" "$DLL" "$LAUNCHER"; do
    if [[ ! -f "$a" ]]; then
        echo "Expected artifact missing: $a" >&2
        exit 1
    fi
done

echo "Seeding Kryvcord config dir..."
"$CLI" doctor >/dev/null

echo "Enabling default built-in plugins (observe-only)..."
"$CLI" plugins enable clear-urls
"$CLI" plugins enable silent-typing
"$CLI" plugins enable word-count

echo
echo "=== Install complete ==="
echo "Artifacts:"
echo "  CLI      : $CLI"
echo "  DLL      : $DLL"
echo "  Launcher : $LAUNCHER"
echo
echo "Launch Phoenix with Kryvcord (MITM disabled by default — no CA step):"
echo "  $LAUNCHER"
echo
echo "Manage plugins:"
echo "  $CLI plugins list"
echo "  $CLI plugins search silent"
echo
echo "NOTE: Phoenix network-layer interception (proxy) is behind the off-by-default"
echo "mitm-experimental feature and is disabled for v0.1. Do not enable it."
echo "Client modification violates Discord's Terms of Service — use at your own risk."
