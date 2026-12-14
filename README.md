# Kryvcord

Kryvcord is a client-mod / plugin platform for **Discord Phoenix** — Discord's
official native Rust client (GPUI-based, replacing the old Electron app).

It is the Phoenix equivalent of what Vencord is for the Electron client, but
the technique is completely different: Phoenix has no JavaScript, no Chromium,
and no webpack bundle to patch. So Kryvcord works in two layers:

1. **Network layer (primary, update-proof)** — a local MITM proxy
   (`kryvcord-proxy`) that the Phoenix client is pointed at with
   `--proxy-server`. Plugins observe/rewrite REST and Gateway traffic.
   This survives Discord client updates because it only depends on Discord's
   public wire protocol, not on Phoenix internals.
2. **In-process layer (planned)** — a loader DLL (`kryvcord-loader`) injected
   at launch by `kryvcord-launcher`, which will host UI plugins (settings page,
   themes, message decorations) via hooks located structurally per Phoenix
   build. Until a build is supported it fails soft: it logs and does nothing,
   so Phoenix starts normally.

## Status (v0.1.0 scaffold)

Working today:

- Plugin engine with permissions, settings + KV persistence
  (`kryvcord-api`, `kryvcord-core`)
- Built-in plugins: No Telemetry, Clear URLs, Silent Typing, Word Count,
  Text Replace (`kryvcord-plugins`)
- MITM proxy transport: REST interception with a per-install CA constrained
  (X.509 name constraints) to Discord domains, Gateway `zlib-stream`
  decode → plugin chain → re-encode (`kryvcord-proxy`)
- Windows launcher (suspended process + `LoadLibraryW` APC, files on disk are
  never patched) and loader DLL skeleton (`kryvcord-launcher`, `kryvcord-loader`)
- CLI: `doctor`, `ca`, `plugins`, `proxy`, `launch`

Not yet implemented (see `docs/ARCHITECTURE.md` roadmap):

- In-process GPUI UI hooks per Phoenix build (structural locators)
- Third-party JS plugins (QuickJS) and WASM plugins

## Important notes / disclaimer

- Unofficial community project. Not affiliated with Discord Inc., Vencord,
  Sunbird, or PhoeCord. Discord, Phoenix, and GPUI are trademarks of their
  respective owners.
- Client modification violates Discord's Terms of Service and can result in
  account termination. Use at your own risk.
- Kryvcord does **not** bypass Discord's Phoenix access gate and contains no
  Discord code or assets. You need a legitimate Phoenix install (enable it in
  Discord Settings → Phoenix under Nitro Early Access, or wait for the free
  rollout) and launch that install.
- The local CA key never leaves your machine. The generated CA is constrained
  to `*.discord.com`, `*.discordapp.com`, and `*.discord.gg` — but still treat
  `%LOCALAPPDATA%\Kryvcord\ca\` like a password.

## Build

Requires Rust (MSVC toolchain on Windows recommended).

```powershell
cargo build --release
cargo test
```

On Windows, build the loader with a statically linked CRT so it does not
depend on a matching VC++ runtime inside the Discord process:

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release -p kryvcord-loader -p kryvcord-launcher -p kryvcord-cli
Remove-Item Env:RUSTFLAGS
```

Or run `scripts\build.ps1`.

## Usage (Windows)

```
kryvcord doctor                 # find Phoenix install, CA status, build paths
kryvcord ca                     # generate/show local CA + trust instructions
kryvcord plugins                # list built-in plugins and enabled state
kryvcord plugins enable clear-urls
kryvcord launch                 # proxy + loader + official Phoenix
kryvcord launch --exe "C:\path\to\Discord.exe" --no-loader
kryvcord proxy --port 18080     # proxy only (point Phoenix at it yourself)
```

Trust the local CA for your user account only (no admin needed):

```powershell
certutil -addstore -user Root "%LOCALAPPDATA%\Kryvcord\ca\kryvcord-ca.cer"
# remove it again with:
certutil -delstore -user Root "Kryvcord Local CA"
```

## Layout

| Crate | Contents |
|---|---|
| `kryvcord-api` | Plugin contract: manifest, permissions, events, verdicts, host trait |
| `kryvcord-core` | Registry/dispatch chain, config + settings/KV persistence |
| `kryvcord-plugins` | Built-in plugins (also serve as API examples) |
| `kryvcord-proxy` | Local MITM proxy (REST + Gateway zlib-stream) |
| `kryvcord-loader` | Injected DLL (`kryvcord.dll`) — UI layer entry point |
| `kryvcord-launcher` | Windows process launcher that loads the DLL at launch |
| `kryvcord-cli` | `kryvcord` binary: doctor / ca / plugins / proxy / launch |

See `docs/ARCHITECTURE.md` for the full design, Phoenix notes, and roadmap.

## License

To be decided before the first public release (expected GPL-3.0-or-later, like
Vencord, so forks stay open). Until a LICENSE file lands, treat this tree as
all rights reserved — do not redistribute.
