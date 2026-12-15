# Kryvcord architecture

> **⚠️ Layer 1 (MITM proxy) is DISABLED by default and NOT in v0.1.**
> It is behind the off-by-default `mitm-experimental` feature. Default
> builds generate no CA, trust no certificate, and inject no
> `--proxy-server`. Risks of enabling it (local CA key in the Windows
> user Root store can impersonate Discord domains; decrypted traffic
> flows through every plugin — credentials are stripped/redacted
> before plugins see any event, but decrypted bytes still transit the
> proxy process) are documented in
> `crates/kryvcord-proxy/src/lib.rs`. MITM stays off by default.

## Why Vencord's approach cannot work on Phoenix

| | Electron Discord (Vencord) | Discord Phoenix (Kryvcord) |
|---|---|---|
| UI runtime | Chromium renderer + React | Native GPUI (Zed's Rust UI framework), GPU-rendered |
| JS available | Yes — plugins are JS/TS | **None.** No JS engine, no DOM, no webpack |
| Mod entry point | Patch `app.asar`, inject renderer bundle | Nothing official; no stable plugin ABI |
| Binary | Packaged JS (signed updates) | Single native Rust executable, closed-source, builds change often |
| Update cadence | Slow, patchable | Weekly-ish; any hard-coded offset breaks |

Conclusion: a Phoenix mod platform must (a) depend as little as possible on
Phoenix internals, and (b) treat every in-process hook as per-build and
fail-soft. Prior art in this space (studied, not copied): **Sunbird**
(in-process loader + QuickJS/WASM plugins + GPUI hooks) and **PhoeCord**
(MITM proxy layer + in-process loader, structural locators instead of byte
patterns).

## Two-layer design

```
                    ┌──────────────────────────────┐
  Phoenix exe       │  kryvcord-launcher           │
  (official,        │  CreateProcess(SUSPENDED)    │
   unmodified) ───► │  QueueUserAPC(LoadLibraryW)  │
                    └──────────────┬───────────────┘
                                   │ kryvcord.dll already loaded before main()
                    ┌──────────────▼───────────────┐
                    │  kryvcord-loader (in-process)│  Layer 2: UI hooks (planned)
                    │  structural locators,        │  FAIL-SOFT per build:
                    │  GPUI builders, settings UI  │  unknown build ⇒ log + no-op
                    └──────────────────────────────┘

  Phoenix network ─► http(s)://127.0.0.1:18080  (--proxy-server flag)
                    ┌──────────────────────────────┐
                    │  kryvcord-proxy (MITM)       │  Layer 1: network (primary)
                    │  REST + Gateway zlib-stream  │  depends only on wire protocol
                    └──────────────┬───────────────┘
                                   │ Event / Verdict
                    ┌──────────────▼───────────────┐
                    │  kryvcord-core Registry      │
                    │  kryvcord-plugins (built-ins)│
                    └──────────────────────────────┘
```

### Layer 1 — network (experimental, disabled by default; not in v0.1)

- Phoenix is launched with `--proxy-server=127.0.0.1:<port>` (the flag Phoenix
  honours; it also honours the OS certificate store, which is how the local CA
  is trusted).
- Only Discord hosts are intercepted (`discord.com`, `discordapp.com`,
  `discord.gg` and subdomains). Everything else is a CONNECT tunnel.
- TLS is terminated with leaf certificates signed by a **per-install CA**
  (`%LOCALAPPDATA%\Kryvcord\ca\`). The CA certificate carries X.509 **name
  constraints** permitting only the three Discord domains above, so the key
  cannot be used to mint trusted certs for other sites even if leaked.
- REST: request/response bodies that parse as JSON become
  `Event::RestRequest` / `Event::RestResponse`. Non-JSON bodies always pass
  through byte-identical.
- Gateway (server→client): the `zlib-stream` connection is decoded with a
  **streaming** inflater owned by the proxy from the first frame, each
  complete JSON payload runs the plugin chain as `GatewayDispatch`, and the
  result is re-encoded with the proxy's own streaming compressor. Because the
  proxy owns both sides of the stream from frame one, a modified/dropped
  payload can never desync the client's inflater. Compression negotiated as
  `zstd-stream` (or plain `json`) is passed through with JSON-only handling
  for text frames — full zstd-stream support is a roadmap item.
- Gateway (client→server): plain JSON/text frames run as `GatewaySend`
  (e.g. Silent Typing drops the REST typing call; payload edits apply here).

### Layer 2 — in-process (skeleton in v0.1, hooks are roadmap)

Nothing in this layer may crash or noticeably slow Phoenix:

1. DLL entry does the minimum under the loader lock (disable thread
   notifications, spawn one thread).
2. The thread identifies the exact Phoenix build (exe size + SHA-256).
3. Hooks are located **structurally** (export-name/type-shape/known-caller
   chains), never by raw byte-pattern AOB scans of a single build.
4. A locator that finds nothing, or a build with no locator set, disables
   only that feature and logs why. The network layer is unaffected.

Planned hooks (per Phoenix build, discovered against a legitimate local
install): GPUI builder interception for a Kryvcord settings page, message
rendering decorations, and a settings storage bridge so the in-process
registry and the proxy registry share one config file.

Milestone status: one build is pinned by fingerprint
(`phoenix-2.0.101321`, exe size + SHA-256 in `kryvcord-core::builds`,
reported by `kryvcord doctor` and the loader) but **no locator has been
built for it yet** — the loader still fails soft for every build. The
local theme config loader (`kryvcord-core::theme`, JSON palettes in
`<config_dir>/themes/`, selected via `kryvcord themes set`) is the
config half of theming; applying it waits on a theme/GPUI-builder
locator for a pinned build. Locators for other UI features (message
rendering for hide-blocked, notification path for sounds/filters) are
blocked the same way — there is no `UiAction` emitter and no GPUI hook
API in Phoenix to build against today.

Locator spike, step 1 (done, `kryvcord probe`): Phoenix ships no PDB
(`discord-desktop.pdb` is referenced, not installed), but embedded Rust
`file!()` paths and type-name strings survive in `.rdata`, and
rip-relative `LEA` xrefs from `.text` pin them to code. For the pinned
build `phoenix-2.0.101321` the probe (read-only, external; ~66s in debug
against the 502 MB binary) finds all six theme anchors and 9 code xrefs,
including: mana theme-tokens `themes.rs` path ← code `0xc05290e`;
platform `app_theme.rs` ← `0x7c27212`; app-api `app_theme.rs` ←
`0x8321c43`; `NewBadgeHold` entity type ← `0x7eb042f`/`0x7effca1`;
Client Themes editor (i18n key + element-id prefix) ← `0x1d5fd6`,
`0x27a010`, `0x28dc02`, `0x30ad86`. Disassembly of those neighborhoods
shows i18n lookups, diagnostic/`Location` struct construction, and
entity-type registration — real theme-module code regions, but no clean
"apply theme" function pointer yet. Step 2 (not done) is function-level
reversing around the mana `themes.rs` region (`0xc05xxxx`) to find theme
struct construction/application, then a fail-soft patch/hook design.
Phoenix already ships a Nitro Client Themes editor reusing the same
`app_theme`/mana-tokens infrastructure, which is what these anchors hit.

Function-level step 2 findings (`.pdata` has 1,892,614 functions):
the editor id-prefix xref sits in one 18.6 KB render function
(`0x309510..0x30ddf2`, ~414 calls, references `client-themes-editor-*`
element ids); the mana `themes.rs` xref sits in a small parser function
(`0xc05289f..0xc052a32`) referencing theme-JSON keys `themes`, `name`,
`base`, `id`, `mode`, `light`, `colors`, `shadows`, `high_contrast` —
our JSON palette format should align with those keys when applying
themes. The app-api path xref proved to be blob proximity (the code
actually loads a scheduled-messages format string sharing the packed
`.rdata` run) — a reminder that anchors are candidates, not proof.

Caller-chain step 3 findings: the mana parser function
(`0xc05289f..0xc052a32`) is a serde-style visitor expecting a top-level
`themes` array of 72-byte (`0x48`) theme structs (error string
`no \`themes\` array`), and it has exactly one verified caller
(`0xc0542c7` in `0xc054280..0xc05436a`). That loader parses a
223,806-byte embedded JSON string at RVA `0x15cb6fd0` (verified by
extraction: `{"name":"Mana", … "themes":[…4 themes…]}`, per theme
`name/id/mode/colors` (752 entries)/`shadows` (16 hsla layers)/
`high_contrast` (205-entry override palette)), converts the result via
`0xc0526d9` into a 12,448-byte (`0x30a0`) registry struct, and panics
with `built-in theme file parses` on error. Its only caller is a tiny
thunk at `0xc0544d0` (the static/accessor entry point). `kryvcord
probe` now also reports direct-call callers per xref function (byte
scan; the mana chain above is disassembly-verified). Kryvcord's theme
format is aligned to this schema (`id/mode/base/colors/shadows/
high_contrast`, display `name`, wrapper files via `load_many`);
applying still needs the consumption point past the `0xc0544d0` thunk.

Consumption step 4 findings: the thunk (`0xc0544d0..0xc0544ea`) only
adapts the loader's out-pointer argument and has **no direct callers
and no LEA refs** — it is referenced once as a data pointer (VA64 in
`.rdata` at `0x15cb6378`, paired with the loader pointer at
`0x15cb6380`, beside `std::sync::once` descriptors from the pinned
rustc commit `739adecd…`). The registry is therefore a
`Once`/`OnceLock`-style static initialized once by the loader; there is
no single consumption function to hook. Ranked intervention points for
a future fail-soft loader hook: (1) the converter `0xc0526d9` output
(the 12,448-byte registry struct, before it is copied into the static)
— mutate palettes there; (2) the loader `0xc054280` itself; (3) the
embedded JSON input (worst: lifetime/allocation hazards). Next: map
the converter's output struct layout (field offsets for palettes).

Converter/registry step 5 findings: `0xc0526d9..0xc052703` (42 bytes) is
a shim — it stores a sentinel/`rcx`, calls `0xc056127`, then tail-jumps
to `0xd91771c` (no `.pdata` function; likely a thunk/mid-function, role
unresolved). `0xc056127..0xc056178` loops over elements at stride
`0xc28` (`ptr=[rcx+8]`, `len=[rcx+0x10]`, `lea rsi,[rcx+0xc28]`, decrement
len, call `0xc0527f3` per element) — drop glue for a temporary converted
collection. Registry arithmetic: `4 × 0xc28 = 0x30a0` = the loader's
12,448-byte copy. Loader sequence is disassembly-verified:
`edx=0x3020100; call 0xd907284` (builder over 4 entries at
`[rbp+0x3040]`, frame `0x4958+`), then `lea rcx,[rbp+0x3040];
call 0xc0526d9`, then `rep movsb` (12,448 bytes) from the parser-output
struct at `[rbp-0x60]` to `[rbp+0x3040]`. Interpretation: the parser
output struct is the full `0x30a0` registry; `0xd907284` likely
validates/builds it; `0xc0526d9` drops the temporary. Hook candidates
(now ranked): after `0xd907284` returns, or before the loader copy at
`0xc054312`, or at `0xd907284` entry/exit. Entry-internal layout
(id/mode + colors; the `752×4=3008 + 104` overhead theory) is **not
confirmed** — treat as speculation until field offsets are mapped.

Settings/message anchors step 5 (verified in the Rust probe, matching
Python): `settings::user::host::page_view::PageContent` — 17 LEA sites
(e.g. func `0x230dd7..0x231946`, 2,927 bytes); `views::timeline::
TimelineItem` — 78 sites (anchors `0x142db3c8`/`0x1168e610`, many small
137-byte accessors); `virtual_list::state::VirtualListState` — 10 sites;
`nav\settings\user\phoenix.rs` — 9 occurrences but **0 LEA xrefs**
(panic-location data only; presence-check anchor). Total probe xrefs:
114 (105 new + 9 theme-era). These give candidate functions for a
settings-page hook and message-row filtering, but no locators/hooks are
implemented — `hooks::status()` stays fail-soft `Unsupported`.

Registry layout step 6 findings (disassembly-verified, pinned build):
the loader (`0xc054280`) parses the embedded mana JSON via the visitor
(`0xc05289f`/`0xc05341a`, keys in order `name/base/id/mode/light/
colors/shadows/high_contrast`), calls the builder (`0xd907284`, flags
`0x3020100`, builds 4 entries of `0xc28` bytes through per-entry core
`0xd917515`→`0xd907b01`), drops the parser temp (`0xc0526d9`), then
copies the `0x30a0` registry stack→stack→static. Consumption is through
one accessor: `get(idx: u8) -> &Entry` at `0xc0555f3` — fast-path checks
the `Once` state dword, else calls the generic `Once` helper
(`0x1145827f`, state at `static+0x30a0`) which runs the thunk
(`0xc0544d0`)→loader; then returns `static + idx*0xc28`. The static is
at RVA `0x1c725e58` in `.data` (writable), length `0x30a0` = 4 × `0xc28`.
26 direct `get()` call sites in 19 functions; multi-caller `0x9623c50`
materializes `get(0..4)` as `Option<&Entry>` array; a generated cluster
(`0x9405ee0` ff.) reads the selected index from TLS app state
(`[rax+0x21f8]`, compared against count 4) and calls `get(idx)`.
Entry layout (verified): header `0x60` bytes (inferred 4×24-byte
strings name/base/id/mode), then **inline colors at `+0x60`: 752 packed
4-byte RGBA = `0xBC0` bytes, ending at `+0xC20`** — confirmed by
fixed-index reads from `entry+0x60` in consumer `0x97bd4e0` (color
indices 202/240/264/304 and an alpha byte of color 380, all < 752) and
by the arithmetic `0x60 + 752*4 = 0xC20 = 0xC28 − 8`. Tail: u32 at
`+0xC20` (unidentified) and the mode/flag **byte at `+0xC24`**, copied
by the per-entry builder and read by every consumer alongside the
colors pointer. The `752×4 + 104` overhead theory from step 5 is thus
resolved: overhead = `0x60` header + 8-byte tail. Layout constants are
encoded for the pinned build in `builds::PINNED_THEME_LAYOUT`
(test-guarded). Where `shadows`/`high_contrast` live in the entry is
not resolved (they may be resolved into colors at build time).

Hook spike design (next milestone, not implemented): read-only first —
hook `get()` entry fail-soft (pinned fingerprint + `.text` RVA checks),
log `idx` and snapshot the entry's color bytes, mutate nothing; verify
against the embedded mana JSON palettes from the same binary. Only then
a mutation spike: for the selected idx, overwrite colors at
`entry+0x60` (and the `+0xC24` flag if mapping mode) on `get()` return,
behind the same fingerprint gate. Selected-theme state comes from TLS
(`[rax+0x21f8]`), so hooking `get()` return is the single choke point
all consumers share. No patching ships until the read-only spike
matches the JSON byte-for-byte.

Read-only spike step 7 (implemented, not yet live-run by the author):
`crates/kryvcord-loader/src/registry_spike.rs` runs in the loader worker
thread after the hooks-status log. Gates, all fail-soft: pinned
fingerprint (exe name+size via `BuildInfo::pinned`) → mapped layout →
host PE headers (`SizeOfImage`) → `get()` prologue prefix match
(`53 48 83 EC 20 89 CB 8B 05`) → per-entry pointer must equal the
expected static address → header-string pointers must be in-image with
sane len/cap (both Rust `Vec` orderings tried) before any read. It then
calls Phoenix's own `get(0..4)` (no code patching, no memory writes),
parses each entry (4 header strings, 752 inline colors, tail u32,
mode-flag byte), and logs one line per entry: strings, flag, nonzero
color count, first 6 colors as `%08x`, and an FNV-style checksum.
Expected first colors from the embedded JSON (entry 0 "Dark"):
`activity-timebar-progress-background=#5865f2ff`,
`android-navigation-bar-background=#0c0c0eff`, … — runtime `%08x`
values will also reveal the packed channel order. Disable with
`KRYVCORD_DISABLE_REGISTRY_SPIKE=1`. Live-run steps (Windows, repo
root): `cargo build --release -p kryvcord-loader`, quit Discord fully,
`.\target\debug\kryvcord.exe launch` (auto-finds
`target\release\kryvcord.dll`), then inspect
`%LOCALAPPDATA%\kryvcord\loader.log` for `registry-spike:` lines.
Not live-run during development because Discord was already running
(single-instance: a second launch never reaches the injected process).

Mutation spike step 8 (implemented, env-gated, not yet live-run):
after the read-only snapshot, the spike **self-calibrates** — it reads
the embedded mana JSON from the host image (`embedded_json_rva/len` in
the pinned layout), takes entry 0's live colors, and tries both
candidate token orders (file order, recovered by a raw-text scan since
serde_json here has no `preserve_order`; alphabetical) × all 24 channel
permutations until the leading 8 packed colors match exactly. Only a
calibrated `(order, perm)` unlocks mutation. By default (step 13) a
config-selected **custom** theme
(`Config.theme` → `find_theme`, never a built-in mana id) is applied by
name→index through the calibrated order/packing, into entries whose
live mode string (header slot 3) matches the theme's `mode` (all
entries when the theme has no mode); every write re-verifies the entry
pointer against the expected static and is logged with the applied
count. The mode-flag byte (`+0xC24`) is deliberately not touched yet.
Mutation is default-on once calibration succeeds and a custom theme is
selected; opt out with `KRYVCORD_DISABLE_THEME_MUTATION=1` (legacy
`KRYVCORD_THEME_MUTATION=1` accepted, ignored).
Unit tests cover hex parsing, packing/calibration (incl. the
wrong-order negative), synthetic-entry application, and the JSON
order scanner. Live verification still pending (Discord must be fully
quit first): look for `calibrated order=… perm=…` in `loader.log`;
with mutation enabled and a custom theme selected
(`kryvcord themes set <name>` first), expect `entry N mutated: K
colors from theme …` lines and a visibly recolored client.

Settings-page step 9 findings (`PageContent` anchors, disassembly):
all 17 LEA sites are GPUI entity/unwrap instantiations, not ad-hoc
string uses — `call 0x9b8cef0` success paths pass the full type name
`discord_desktop_user_settings::nav::settings::user::host::
page_view::PageContent` with `r9=0x50`, and `call 0x113f4fa0`+`ud2`
are the matching panic paths. `PageContent` is a GPUI
`Entity<PageContent>` (type string at `0x11621480`); exactly three
consecutive accessor functions touch it (`0x1c3c8f`, `0x1c3e6b`,
`0x1c3f71`), reading entity slots at host-struct offsets `+0x290` /
`+0x340` via the entity map (`0x9bdd880`, length arg `0x6f`). The
settings page construction/render candidate is `0x230dd7..0x231946`
(583 insns): GPUI render-shaped (shuffles stack args into
`0x95b96f0`, builds the element tree through repeated `0x9c26b40`
conversions, references `HostState` ×4 and
`PageScroller(u32, u32)`), entered only through wrapper `0x3ae289`
which supplies element-id `"user-settings"` (ptr+len 13) — itself
called once from `0xf6f00` (nav/entry side). `PageScroller` appears
in 5 functions (9 sites) around the same host code. Injection design
(ranked): (1) hook/render-intercept at `0x230dd7` — append a Kryvcord
page into the settings host's page list; needs the host state struct
layout (page list Vec inside) and GPUI element construction through
Phoenix's own builders; (2) swap the `Entity<PageContent>`'s inner
view inside the accessor cluster — needs an `App` context (present as
`rcx` there) and the `PageContent` struct layout. Both are deeper
than the theme registry (GPUI entity/element construction from native
code) and any hook is code-patching, so per the safety ordering they
wait until the theme mutation spike (step 8) is live-verified; a
read-only first spike would inline-hook wrapper `0x3ae289` to log
settings opens. No settings hook is implemented; `hooks` stays
fail-soft `Unsupported` for UI features other than the theme spike.

Timeline/message step 10 findings (79 `TimelineItem` sites in 79
functions — one site each): the data flow is selector store
(`libdiscord::selector_router`) → `ListModel<Arc<TimelineItem>>`
(`discord_desktop_shared::binding`, type string at `0x1168e610`) →
GPUI virtual list (`VirtualListState` via `with_element_state`, 9
instantiations ~`0x780` bytes, element-id keyed) → per-kind row
renderers. 55 of the sites are tiny selector-read accessors
(130/137 bytes): keyed by a `(u32, u32)` pair through router lookup
`0x9b5a4a0`, then a vtable type-check against a constant at
`0x11654040`, panicking via `0x113ec8b0` with the `ListModel` type
string — they return the model handle, so filtering cannot happen
there. The big candidates are row renderers: chat timeline render
`0x6d4b9fa` (25 KB, entered via single-caller wrapper `0x6cac901`,
references `TypingIndicator`) and the voice-message player renderer
`0x69146d4` (20 KB, via `0x6a5c16d`; Play/Pause voice-message strings).
Filtering conclusion: rows must be filtered **before** the
`ListModel` is populated — render-side skipping would desync
virtual-list indices/heights. The choke point is therefore the
generic `ListModel` setter / selector-router update path, which has
no `TimelineItem`-specific string (next trace target: `ListModel`
method instantiations and `selector_router::Of<…Timeline…>` model
types in the packed `.rdata` runs). No message filtering is
implemented; timeline anchors remain locator candidates only.

Producer trace step 11 (negative results, documented honestly): only
4 distinct `TimelineItem` run-strings exist. The by-reference variant
`&discord_desktop_shared::binding::ListModel<Arc<TimelineItem>>`
(the would-be setter signature type) has **zero code LEA sites** — it
lives only in data tables, so the `ListModel::set_items` instantiation
carries no TimelineItem-specific code anchor to hook by string. The
bare `Arc<TimelineItem>` string has one site (`0xa12038c`, another
accessor-shaped function). `selector_router::Of<…>` types mentioning
timeline are chat-timeline-view sub-models (`TopicModalChannel`,
`HoverQuickReactions`, `DmWelcome`), not the items model. The router
lookup `0x9b5a4a0` is generic infra (2,468 calls / 2,132 functions;
77 overlap timeline funcs). The render wrapper `0x6cac901` (no
strings) is a `Render`-adapter into `0x6d4b9fa`, and its module region
(`0x6d2xxxx`/`0x6d5bxxx`) is a dense cluster of the generated
130/137-byte accessors. Remaining producer trace: identify the generic
`ListModel<T>` setter callee shared across item types (common-callee
analysis over the cluster), then hook that instantiation for
`Arc<TimelineItem>` — or intercept at the channel-view update that
feeds it. Message filtering stays blocked on that trace; no code
changes in this step.

Live verification step 12 (both spikes run end-to-end by the author,
2026-12-15, pinned build, DLL via `kryvcord launch`):
- **Read-only:** all gates passed; entry snapshots match the embedded
  JSON exactly — entry 0 first colors
  `[5865f2ff,0c0c0eff,0c0c0e80,000000ff,4591ecff,70717aff]`, checksum
  `0xf1f7f220f819d2c` (identical to offline computation);
  `calibrated order=file perm=[0,1,2,3] tokens=752`. New layout facts:
  header strings are **empty** in built-ins (id/mode must come from the
  embedded JSON, whose theme order matches entry order);
  `mode_flag` byte equals the entry index (0=Dark,1=Light,2=Midnight,
  3=Darker); tail u32 `0x3F800000` = 1.0f32. Mutation code was fixed
  accordingly (JSON ids/modes instead of parsed header strings).
- **Mutation:** with `KRYVCORD_THEME_MUTATION=1` and a 3-token custom
  theme selected, log shows `entry 0/2/3 mutated: 3 colors from theme
  "spiketest"` and `entry 1 mode Some("light") != theme mode dark;
  skipped` — dark entries recolored, light entry untouched, exactly as
  designed. Afterwards the test instance was quit, the theme cleared
  and removed, and a plain (no-loader) Discord relaunched.
Theme application to the Phoenix UI is therefore **working end-to-end
for the pinned build**. Step 13 makes it default-on via config
(dropping the env opt-in): calibration + a config-selected custom theme
are the only gates; `KRYVCORD_DISABLE_THEME_MUTATION=1` opts out.
Caveat: verification is via loader-log
evidence + in-process values, not a screenshot comparison.

ListModel setter trace step 13 (`probe25.py`, common-callee + VA64
analysis): there are 26 distinct `ListModel<T>` type run-strings in
`.rdata` (TimelineItem, SidebarRow, FriendItem, ThreadItem, ForumPostItem,
PinnedItem, MemberListState, SwitcherRow, …). LEA references to their
run-starts: 246 sites in 225 functions — and 78 of the 79 TimelineItem
accessor functions are in that same cluster (one shared accessor
pattern). **No** VA64 or RVA32 data references to any ListModel
run-start exist in `.rdata`/`.data` (no vtable/type-table pointers to
chase), and there are no `set_items`/`replace_all` strings anywhere.
Common-callee analysis over the cluster is dominated by the accessor
pair already known — selector-router lookup `0x9b5a4a0` and panic helper
`0x113ec8b0` (195/225 functions each) — plus small string-free helpers
(`0x90f1`, `0x134335`, `0x13436a`, …). Conclusion: the accessor cluster
is the *consumer* side; the generic setter is monomorphized per `T` on
the producer side and carries no `ListModel<Arc<TimelineItem>>` type
string of its own, so common-callee-over-accessors cannot isolate it.
Next trace must start from producers: functions that write the timeline
model (chat-timeline-view update path feeding the selector store), then
diff their callees against other ListModel producers (sidebar, friends).
Two new locator anchors (`timeline list model type`, `generic list
model type`) were added so `kryvcord probe` tracks this cluster per
build. No filtering code in this step.

Settings page hook spike step 14 (`probe26.py`, `settings_spike.rs`):
the settings page is entered via a sole wrapper at `0x3ae289` (size
0x33, caller `0xf6f00`) which stores its four register arguments,
places the `"user-settings"` element-id string (`len=0xd`) in `rdx`,
passes its length in `r8d`, and `call`s the renderer at `0x230dd7`
(size 0xb6f). The wrapper's first 16 bytes are a clean, RIP-free
prologue (`push rsi; sub rsp,0x30; mov rax,r8; mov rsi,rcx;
mov [rsp+0x28],rdx`). A log-only inline-hook spike
(`crates/kryvcord-loader/src/settings_spike.rs`, opt-in via
`KRYVCORD_SETTINGS_HOOK_SPIKE=1`) replaces those 16 bytes with an
absolute jump to a detour that logs the call (rcx/rdx/r8/r9) and
executes the stolen instructions from a trampoline before jumping back.
All gates are fail-soft (build fingerprint, wrapper fingerprint, opt-in
env). No page mutation; the spike only proves the entry point is
locatable and hookable per build. Constants
`SettingsHookLayout`/`PINNED_SETTINGS_HOOK_LAYOUT` and
`KnownBuild::settings_hook_layout()` added to `builds.rs` with tests.
Next: the hook must construct a GPUI `PageContent` element (requires
HostState layout + entity construction) — still blocked.

Live verification step 15 (2026-12-15, pinned build, `kryvcord launch`):
- Phoenix launched (PID 1364), loader injected, registry spike ran.
- **Read-only:** all gates passed; entry snapshots match embedded JSON
  exactly — entry 0 checksum `0xf1f7f220f819d2c` identical to offline
  computation; `calibrated order=file perm=[0,1,2,3] tokens=752`.
- **Theme mutation (default-on):** config-selected custom theme
  `spiketest` applied automatically (no env gate); log shows
  `entry 0 mutated: 3 colors from theme "spiketest"`,
  `entry 1 mode Some("light") != theme mode dark; skipped`,
  `entry 2 mutated: 3 colors from theme "spiketest"`,
  `entry 3 mutated: 3 colors from theme "spiketest"` — dark entries
  recolored, light entry untouched. Theme cleared via
  `kryvcord themes clear` afterwards.
- **Settings spike:** remains opt-in (`KRYVCORD_SETTINGS_HOOK_SPIKE=1`);
  correctly reported disabled.
- Afterwards Phoenix quit, classic Electron Discord restored
  (`app-1.0.9273\Discord.exe` PID 16820). No Kryvcord artifacts
  persisted in the restored client.
Theme mutation is **working end-to-end for the pinned build, default-on
via config** with only calibration + custom theme as gates.

## Vencord parity targets (phased, one milestone at a time)

Goal: cover what Vencord gives Electron Discord users, reimplemented
for native GPUI Phoenix. 1:1 ports are impossible where Vencord depends
on Chromium/JS/React/Webpack/Flux — Phoenix has none of those. Each row
lands only behind a proven per-build hook, fail-soft:

| Vencord gives | Kryvcord path | Status |
|---|---|---|
| Hundreds of JS plugins, loaded at runtime | Rust built-ins now; sandboxed WASM plugins against the capability `Host` API later. JS plugins would need an embedded QuickJS in the loader bridging a GPUI hook API that does not exist yet | API done; **no third-party runtime yet** |
| Plugin store / settings sync / cloud | Local-first config (done); store/sync only for Kryvcord's own artifacts, after the loader can run third-party code safely | Blocked on sandbox + hooks |
| CSS themes (BetterDiscord `.theme.css`) | Incompatible (no CSS/DOM). JSON palette loader done; custom themes apply live on the pinned build via the calibrated mana registry mutation (default-on, opt-out env) | Config done; **live apply verified (pinned build)** |
| In-client settings UI for plugins | GPUI settings-page hook per pinned build | Blocked |
| Built-in plugins (privacy/UI/message features) | Port concepts one at a time as Rust built-ins where local-only and rule-compliant (no self-bot, no token exposure) | 5 engine-only built-ins; rest blocked on hooks |
| Network features (e.g. FakeNitro-style) | Excluded while MITM is gated: needs traffic rewriting; credential stripping for plugins done (`Event::sanitized`, registry re-sanitizes), MITM itself stays gated | **Blocked / gated** |
| Updater, devtools, experiments | Ship later phases for Kryvcord artifacts only; never patch Phoenix files on disk | Not started |

### Plugin model

One event/verdict contract (`kryvcord-api`) for every transport:

- `Pass` — continue down the chain unchanged
- `Changed(payload)` — replace payload, continue
- `Drop` — swallow the event (REST: answered locally with 204)
- `Reply { status, body }` — answer locally, never hit the network

Plugins declare **permissions** per event kind; the registry refuses to call
a plugin for a kind it did not declare. Built-in native plugins ship in
`kryvcord-plugins`. Roadmap transports for third-party plugins, in order:
(1) QuickJS JavaScript plugins against a `Kryvcord` global mirroring this
API, (2) WebAssembly (WIT-typed) plugins for sandboxed native code.

### Safety rules (non-negotiable)

- Never patch Phoenix files on disk; never ship Discord binaries or assets.
- Never bypass Phoenix's access gate; a legitimate install is required.
- A plugin panic or error degrades to `Pass` (traffic flows), never to a
  broken client. (Native built-ins are panic-contained by the registry's
  `catch_unwind` in the proxy path — see roadmap.)
- The CA private key stays in the per-user config dir; the proxy binds
  127.0.0.1 only.

## Roadmap

- **M1 (v0.1, this tree):** core engine + built-ins + REST/Gateway proxy +
  Windows launcher/loader skeleton. `cargo test` green without Phoenix.
- **M2:** Validate against a real Phoenix install (legitimately obtained):
  proxy handshake, REST shapes, gateway encoding actually negotiated
  (ident-heavy `/users/@me` identify is the usual first break); zstd-stream
  decode/re-encode if Phoenix negotiates it.
- **M3:** Structural locators for the first Phoenix build → Kryvcord settings
  page injected into GPUI builders; loader/proxy share one registry.
- **M4:** QuickJS plugin runtime + `kryvcord.d.ts` authoring types; plugin
  folders with `plugin.toml` manifests (`id`, `name`, `description`,
  `permissions`, `entry`).
- **M5:** WASM plugin transport (capability-gated host functions mirroring
  the `Host` trait), plugin store UI, auto-update of locators per build.

## References (prior art, reimplemented concepts only)

- Sunbird — client modification & plugin platform for Phoenix (loader,
  QuickJS, WASM): https://github.com/sunbird-tools/sunbird
- PhoeCord — MITM-proxy-first mod for Phoenix, structural locators, the
  "fail small" rule, and its write-up "Modding the new Discord client":
  https://github.com/itsKPHO/PhoeCord
- Discord Phoenix coverage (Ars Technica, Dec 2026): frontend rewritten from
  Electron/React Native to Rust + GPUI.
