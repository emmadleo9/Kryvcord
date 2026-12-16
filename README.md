# Kryvcord

[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.80+-orange.svg)](https://www.rust-lang.org/)
[![CI](https://github.com/emmadleo9/Kryvcord/actions/workflows/ci.yml/badge.svg)](https://github.com/emmadleo9/Kryvcord/actions)

**Kryvcord** is a client-mod / plugin platform for **Discord Phoenix** — Discord's
official native Rust client (GPUI-based, replacing the old Electron app).

It is the Phoenix equivalent of what **Vencord** is for the Electron client,
but the technique is completely different: Phoenix has no JavaScript, no
Chromium, and no webpack bundle to patch. > **⚠️ MITM proxy is DISABLED by default and is NOT part of v0.1.**
> It now sits behind the off-by-default `mitm-experimental` Cargo feature
> (`cargo build --features mitm-experimental`). A default build generates
> no CA, installs/trusts no certificate, terminates no TLS, and never
> injects `--proxy-server` into a launch. Enabling it terminates TLS for
> Discord domains with a local CA installed in the Windows user Root
> store and sends decrypted traffic (credentials are stripped/redacted
> before plugins see any event) through every plugin. Do not enable it for v0.1. See the
> `kryvcord-proxy` crate docs for the full risk list.
>
> Kryvcord works in two layers:

1. **Network layer (EXPERIMENTAL, disabled by default — `mitm-experimental`)** — a local MITM proxy
   (`kryvcord-proxy`) that the Phoenix client is pointed at with
   `--proxy-server`. Plugins observe/rewrite REST and Gateway traffic.
   This survives Discord client updates because it only depends on Discord's
   public wire protocol, not on Phoenix internals.
2. **In-process layer (planned, fail-soft)** — a loader DLL (`kryvcord.dll`)
   injected at launch by `kryvcord-launcher`, which will host UI plugins
   (settings page, themes, message decorations) via hooks located
   structurally per Phoenix build. Until a build is supported it fails
   soft: it logs and does nothing, so Phoenix starts normally.

## Status (v0.1.0 scaffold)

**Working today:**

- Plugin engine with permissions, settings + KV persistence
  (`kryvcord-api`, `kryvcord-core`)
- 87 built-in plugins (all fail-soft pass-through at network layer until GPUI
  locators exist for a pinned Phoenix build):
  - 15 network-layer built-ins: **No Telemetry**, **Clear URLs**, **Silent Typing**,
    **Silent Message Toggle**, **Message Logger** (observe-only), **No Reply Mention**,
    **Reply Timestamp**, **Relationship Notifier**, **Game Activity Toggle**, **Unindent**,
    **Typing Tweaks**, **View Raw**, **Word Count**, **Text Replace**, **Translate**
    (`kryvcord-plugins`)
  - 10 impossible (network-layer UI stubs): **Quick Reply**, **Quick Mention**,
    **Fake Nitro**, **Permissions Viewer**, **Shiki Codeblocks**, **Ctrl+Enter Send**,
    **No Typing Animation**, **Add Attachments**, **Message Click Actions**, **Composer Select**
  - 12 UI-layer stubs: **Image Zoom**, **Pin DMs**, **Spotify Controls**, **Quest Master**,
    **Always Animate**, **Show Hidden Channels**, **Member Count**, **Typing Indicator**,
    **Read All Notifications Button**, **Friends Since**, **Platform Indicators**, **Decor**
  - 18 Sunbird network-layer plugins with real logic (tested, mutation-gated):
    **Message Latency**, **Send Timestamps**, **Spoiler Mode** (detect),
    **Unsuppress Embeds** (flag), **No Ads**, **No Blocked Messages** (observe),
    **No Profile Themes**, **No Pending Count**, **Valid User** (inject opt-in),
    **Keyword Notify**, **Block Keywords**, **Session Notifier** (observe),
    **Show Timeout Duration** (count), **Voice Indicator** (log),
    **Anonymise File Names**, **Fix Embeds**, **Global Badges** (inject opt-in),
    **Show Me Your Name** (force username opt-in)
  - 32 Sunbird UI-layer stubs: **Bigger Stream Preview**, **Dearrow**, **Always Expand Roles**,
    **Collapse Channels**, **Desktop Themes**, **Gif Paste**, **Hide Composer Buttons**,
    **Ignore Calls**, **No Accidental Calls**, **No Animations**, **No F1**, **No Haptics**,
    **Notification Volume**, **Scroll Speed Fix**, **Read All**, **Review DB**, **Taptap**,
    **Always Super**, **Blur NSFW**, **Call Timer**, **Emoji Spam**, **Favorite Anything**,
    **Font Changer**, **Gif Names**, **Gif Shuffle**, **Native Titlebar**, **New Guild Settings**,
    **Send and Forget**, **Spotify Tweaks**, **Stream Codec Selector**, **Shader Background**,
    **View Icons**
- MITM proxy transport (**disabled by default**, `--features mitm-experimental` only):
  REST interception with a per-install CA constrained
  (X.509 name constraints) to Discord domains, Gateway `zlib-stream`
  decode → plugin chain → re-encode (`kryvcord-proxy`)
- Windows launcher (suspended process + `LoadLibraryW` APC, files on disk
  are never patched) and loader DLL skeleton (`kryvcord-launcher`,
  `kryvcord-loader`)
- Local theme config loader (`kryvcord-core::theme`): JSON palettes in
  `%LOCALAPPDATA%\Kryvcord\themes\*.json`, validated and selectable via
  `kryvcord themes`. **Storing/selecting only — applying a theme to the
  Phoenix UI is blocked pending a per-build GPUI locator (none exists yet).**
- Pinned Phoenix build recognition (`kryvcord-core::builds`): `phoenix-2.0.101321`
  by exe size + SHA-256, reported by `kryvcord doctor` and the loader.
  Recognition only — still no locators for any build, loader fails soft.
- Locator spike step 1 (`kryvcord probe`): read-only external scan of a
  Phoenix binary for theme anchors + LEA code xrefs. On the pinned build
  it finds 6 anchors / 9 code sites (see `docs/ARCHITECTURE.md`). Hooking
  itself is still blocked pending function-level reversing.
- CLI: `doctor`, `ca`, `plugins`, `themes`, `proxy`, `launch`

**Not yet implemented** (see `docs/ARCHITECTURE.md` roadmap):

- In-process GPUI UI hooks per Phoenix build (structural locators)
- Third-party JS plugins (QuickJS) and WASM plugins

## Disclaimer

- **Unofficial community project.** Not affiliated with Discord Inc., Vencord,
  Sunbird, or PhoeCord. Discord, Phoenix, and GPUI are trademarks of their
  respective owners.
- **Client modification violates Discord's Terms of Service and can result
  in account termination.** Use at your own risk.
- Kryvcord does **not** bypass Discord's Phoenix access gate and contains no
  Discord code or assets. You need a legitimate Phoenix install (enable it in
  Discord Settings → Phoenix under Nitro Early Access, or wait for the free
  rollout) and launch that install.
- The local CA key never leaves your machine. The generated CA is constrained
  to `*.discord.com`, `*.discordapp.com`, and `*.discord.gg` — but still
  treat `%LOCALAPPDATA%\Kryvcord\ca\` like a password.

## Quick Start (Windows)

### Prerequisites

- Rust toolchain (MSVC recommended): `rustup default stable-msvc`
- A **legitimate Discord Phoenix install** (Settings → Phoenix in Discord)

### Build

```powershell
# Full workspace (release)
cargo build --release

# Or with static CRT for the loader/launcher (recommended on Windows):
.\scripts\build.ps1

# Or one-step build + install:
.\scripts\install.ps1
```

Artifacts in `target\release\`:
- `kryvcord.exe` — CLI
- `kryvcord.dll` — loader DLL (injected at launch)
- `kryvcord-launcher.exe` — standalone launcher

### Run

```powershell
# 1. (v0.1 default build: NO CA step — MITM is disabled. Only if you built
#    with --features mitm-experimental for local experimentation:)
# kryvcord ca
# → run the printed `certutil -addstore -user Root ...` command

# 2. Enable some plugins (optional)
kryvcord plugins enable clear-urls
kryvcord plugins enable silent-typing

# 3. Launch Phoenix with Kryvcord
kryvcord launch
# Or with explicit paths:
kryvcord launch --exe "C:\path\to\Discord.exe" --dll "C:\path\to\kryvcord.dll"
```

### Other Commands

```
kryvcord doctor                 # find Phoenix install, CA status, build paths
kryvcord plugins                # list built-in plugins and enabled state
kryvcord proxy --port 18080     # proxy only, mitm-experimental builds only (disabled by default)
```

## Repository Layout

| Crate | Description |
|---|---|
| `kryvcord-api` | Plugin contract: manifest, permissions, events, verdicts, host trait |
| `kryvcord-core` | Registry/dispatch chain, config + settings/KV persistence |
| `kryvcord-plugins` | Built-in plugins (also serve as API examples) |
| `kryvcord-proxy` | Local MITM proxy (REST + Gateway zlib-stream) |
| `kryvcord-loader` | Injected DLL (`kryvcord.dll`) — UI layer entry point |
| `kryvcord-launcher` | Windows process launcher that loads the DLL at launch |
| `kryvcord-cli` | `kryvcord` binary: doctor / ca / plugins / proxy / launch |

See `docs/ARCHITECTURE.md` for the full design, Phoenix notes, and roadmap.

## Platform Comparison

Focus: privacy, credential stripping, classic theme, Phoenix-native approach.

| Area | Kryvcord | Vencord | PhoeCord | Sunbird | Ashcord |
|---|---|---|---|---|---|
| Target client | Discord Phoenix (native Rust/GPUI) | Discord Electron | Discord Electron | Discord (native) | Discord |
| Client code modified on disk | Never | No (injects) | No (MITM proxy) | No | — |
| Ships Discord binaries/assets | No | No | No | No | — |
| Network layer (proxy) | 127.0.0.1 MITM, off by default | Electron patch | MITM proxy | WASM + QuickJS plugins | — |
| Credential stripping before plugins | Yes (default) | Partial | Yes | — | — |
| Mutation gate (per-plugin opt-in, default deny) | Yes | No | No | — | — |
| Local CA, Discord-domains only | Yes | N/A | Yes | — | — |
| Theme engine | mana JSON + `.theme.css` import | BetterDiscord/Vencord CSS | — | — | — |
| Classic theme default | Yes | No | N/A | — | — |
| UI layer fail-soft (disable one feature, never crash) | Yes | N/A | Yes | — | — |
| Unofficial / not affiliated | Yes | — | Yes | Yes | — |

Notes: "—" = not documented in the project's public materials at time of writing.
Plugin names and feature ideas are inspiration only; all Kryvcord code is written
from scratch. Kryvcord is not affiliated with Discord Inc., Vencord, PhoeCord,
Sunbird, or Ashcord.

## License

**GPL-3.0-or-later** — see [LICENSE](LICENSE) and [NOTICE](NOTICE).

## Prior Art

Concepts reimplemented from (not copied):
- [Sunbird](https://github.com/sunbird-tools/sunbird) — loader, QuickJS/WASM plugins, GPUI hooks
- [PhoeCord](https://github.com/itsKPHO/PhoeCord) — MITM-proxy-first mod, structural locators, "fail small" rule

Kryvcord is a clean-room implementation built from public knowledge of Phoenix's
wire protocol and the architecture patterns described by those projects.