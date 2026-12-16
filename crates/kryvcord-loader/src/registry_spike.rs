//! Read-only runtime spike for the mana theme registry (pinned build).
//!
//! Goal: verify the statically mapped layout (`builds::ThemeRegistryLayout`,
//! locator steps 5–6 in `docs/ARCHITECTURE.md`) against the live process
//! *without patching any code*. The spike calls Phoenix's own accessor
//! `get(idx) -> &Entry` (which is exactly what every consumer calls,
//! `Once` init included) and snapshots the returned entries.
//!
//! Safety gates, all fail-soft (log + no-op):
//! 1. host exe must fingerprint-match the pinned build (name + size)
//!    and that build must have a mapped layout;
//! 2. the bytes at `get_entry_rva` must match the known prologue
//!    (`push rbx; sub rsp,0x20; mov ebx,ecx; mov eax,[rip+…]`);
//! 3. each returned pointer must equal the expected static address;
//! 4. header string pointers must land inside the host image and pass
//!    length/capacity sanity before any byte is read.
//!
//! Theme mutation (step 8) additionally requires self-calibration
//! against the embedded mana JSON in the same image (token order +
//! channel packing learned from entry 0) and a config-selected custom
//! theme; every write re-verifies the entry pointer. Mutation is on by
//! default once calibration + a custom theme are present; opt out with
//! `KRYVCORD_DISABLE_THEME_MUTATION=1` (the legacy
//! `KRYVCORD_THEME_MUTATION=1` is accepted and ignored). Disable the
//! whole spike with `KRYVCORD_DISABLE_REGISTRY_SPIKE=1`.

use kryvcord_core::builds::ThemeRegistryLayout;

/// `get()` prologue prefix in the pinned build (9 bytes, disp32 excluded):
/// `push rbx; sub rsp,0x20; mov ebx,ecx; mov eax,[rip+disp]`.
pub const GET_PROLOGUE_PREFIX: [u8; 9] = [0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xcb, 0x8b, 0x05];

/// True when `bytes` starts with the known `get()` prologue.
pub fn prologue_matches(bytes: &[u8]) -> bool {
    bytes.starts_with(&GET_PROLOGUE_PREFIX)
}

/// Theme mutation is default-on; only `KRYVCORD_DISABLE_THEME_MUTATION`
/// (or disabling the whole spike) turns it off.
pub fn theme_mutation_enabled(mutation_disabled: bool) -> bool {
    !mutation_disabled
}

/// One registry entry parsed per the pinned layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedEntry {
    /// Header slots 0..4 (inferred name/base/id/mode).
    pub strings: [Option<String>; 4],
    /// Inline packed RGBA colors at `colors_offset`.
    pub colors: Vec<u32>,
    /// u32 at `entry_stride - 8` (unidentified).
    pub tail_u32: u32,
    /// Mode/flag byte at `mode_flag_offset`.
    pub mode_flag: u8,
}

fn u64_at(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(b[off..off + 8].try_into().expect("checked by caller"))
}

fn u32_at(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(b[off..off + 4].try_into().expect("checked by caller"))
}

/// Parse one entry from its raw `entry_stride` bytes. `resolve` reads
/// `len` bytes at an absolute VA (header strings live elsewhere in the
/// image); it must return `None` for out-of-image/unreadable ranges.
pub fn parse_entry(
    entry: &[u8],
    layout: &ThemeRegistryLayout,
    resolve: &dyn Fn(u64, usize) -> Option<Vec<u8>>,
) -> Option<ParsedEntry> {
    let stride = layout.entry_stride as usize;
    if entry.len() < stride {
        return None;
    }
    let mut strings: [Option<String>; 4] = Default::default();
    for (slot, out) in strings.iter_mut().enumerate() {
        let off = slot * 24;
        if off + 24 > stride {
            break;
        }
        let ptr = u64_at(entry, off);
        let a = u64_at(entry, off + 8);
        let b = u64_at(entry, off + 16);
        // Rust Vec/String layout is (ptr, cap, len); accept the swapped
        // (ptr, len, cap) reading as fallback if the first is insane.
        for &(len, cap) in &[(b, a), (a, b)] {
            if len > 256 || cap < len || cap > (1 << 20) {
                continue;
            }
            if len == 0 {
                *out = Some(String::new());
                break;
            }
            if ptr == 0 {
                continue;
            }
            if let Some(raw) = resolve(ptr, len as usize) {
                if let Ok(s) = String::from_utf8(raw) {
                    *out = Some(s);
                    break;
                }
            }
        }
    }
    let mut colors = Vec::with_capacity(layout.color_count as usize);
    for i in 0..layout.color_count {
        let off = layout.colors_offset as usize + i as usize * 4;
        if off + 4 > stride {
            break;
        }
        colors.push(u32_at(entry, off));
    }
    Some(ParsedEntry {
        strings,
        colors,
        tail_u32: u32_at(entry, stride - 8),
        mode_flag: entry[layout.mode_flag_offset as usize],
    })
}

/// Simple checksum over the color array (offline comparison aid).
pub fn colors_checksum(colors: &[u32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &c in colors {
        h ^= c as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Parse `#RRGGBB` / `#RRGGBBAA` into `[r, g, b, a]` (alpha defaults FF).
pub fn parse_hex_rgba(s: &str) -> Option<[u8; 4]> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let (r, g, bl) = (b(0)?, b(2)?, b(4)?);
    let a = if hex.len() == 8 { b(6)? } else { 0xff };
    Some([r, g, bl, a])
}

/// Pack `[r,g,b,a]` (channel indices 0=R,1=G,2=B,3=A) into a u32 whose
/// most-significant byte is channel `perm[0]`, then `perm[1]`, etc.
pub fn pack_color(perm: [usize; 4], rgba: [u8; 4]) -> u32 {
    (rgba[perm[0]] as u32) << 24
        | (rgba[perm[1]] as u32) << 16
        | (rgba[perm[2]] as u32) << 8
        | rgba[perm[3]] as u32
}

fn all_perms() -> Vec<[usize; 4]> {
    let mut out = Vec::with_capacity(24);
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let p = [a, b, c, d];
                    if (0..4).all(|i| p.contains(&i)) && {
                        let mut q = p;
                        q.sort_unstable();
                        q == [0, 1, 2, 3]
                    } {
                        out.push(p);
                    }
                }
            }
        }
    }
    out
}

/// Find the channel permutation under which `ordered_names` (with values
/// from `value_of`) packs to the first entries of `runtime_colors`.
/// Needs at least 4 leading matches to return `Some`.
pub fn calibrate_perm(
    runtime_colors: &[u32],
    ordered_names: &[String],
    value_of: &dyn Fn(&str) -> Option<[u8; 4]>,
) -> Option<[usize; 4]> {
    let check = runtime_colors.len().min(ordered_names.len()).min(8);
    if check < 4 {
        return None;
    }
    let expected: Vec<[u8; 4]> = (0..check)
        .map(|i| value_of(&ordered_names[i]))
        .collect::<Option<Vec<_>>>()?;
    all_perms()
        .into_iter()
        .find(|&perm| (0..check).all(|i| pack_color(perm, expected[i]) == runtime_colors[i]))
}

/// Write theme overrides into a raw entry's inline color array.
/// `order[i]` is the token name at color index `i`; returns how many
/// colors were applied.
pub fn apply_theme(
    entry: &mut [u8],
    layout: &ThemeRegistryLayout,
    order: &[String],
    perm: [usize; 4],
    override_of: &dyn Fn(&str) -> Option<[u8; 4]>,
) -> usize {
    let stride = layout.entry_stride as usize;
    if entry.len() < stride {
        return 0;
    }
    let mut applied = 0;
    for (i, name) in order.iter().enumerate() {
        let off = layout.colors_offset as usize + i * 4;
        if off + 4 > stride {
            break;
        }
        if let Some(rgba) = override_of(name) {
            let packed = pack_color(perm, rgba).to_le_bytes();
            entry[off..off + 4].copy_from_slice(&packed);
            applied += 1;
        }
    }
    applied
}

/// Scan the JSON text for every `"colors":{...}` object and return each
/// object's `(key, value)` pairs in file order. serde_json without the
/// `preserve_order` feature sorts keys, so file order (one of the two
/// candidate token orders) must come from the raw text. The embedded
/// mana blob is flat string→string here; a full JSON parser is overkill
/// and a scan failure just disables calibration (fail-soft).
pub fn scan_colors_objects(text: &str) -> Vec<Vec<(String, String)>> {
    fn parse_string(chars: &[u8], mut i: usize) -> Option<(String, usize)> {
        if chars.get(i) != Some(&b'"') {
            return None;
        }
        i += 1;
        let mut s = String::new();
        while i < chars.len() {
            match chars[i] {
                b'"' => return Some((s, i + 1)),
                b'\\' => {
                    let nxt = *chars.get(i + 1)?;
                    s.push(nxt as char);
                    i += 2;
                }
                c => {
                    s.push(c as char);
                    i += 1;
                }
            }
        }
        None
    }
    let bytes = text.as_bytes();
    let mut objects = Vec::new();
    let mut search = 0usize;
    while let Some(rel) = text[search..].find("\"colors\"") {
        let mut i = search + rel + "\"colors\"".len();
        let next = |i: &mut usize| {
            while *i < bytes.len() && matches!(bytes[*i], b' ' | b'\t' | b'\n' | b'\r') {
                *i += 1;
            }
        };
        next(&mut i);
        search = i;
        if bytes.get(i) != Some(&b':') {
            continue;
        }
        i += 1;
        next(&mut i);
        if bytes.get(i) != Some(&b'{') {
            continue;
        }
        i += 1;
        let mut pairs = Vec::new();
        let mut ok = true;
        loop {
            next(&mut i);
            if bytes.get(i) == Some(&b'}') {
                i += 1;
                break;
            }
            if bytes.get(i) == Some(&b',') {
                i += 1;
                continue;
            }
            let Some((key, ni)) = parse_string(bytes, i) else {
                ok = false;
                break;
            };
            i = ni;
            next(&mut i);
            if bytes.get(i) != Some(&b':') {
                ok = false;
                break;
            }
            i += 1;
            next(&mut i);
            let Some((val, ni)) = parse_string(bytes, i) else {
                ok = false;
                break;
            };
            i = ni;
            pairs.push((key, val));
        }
        if ok {
            objects.push(pairs);
        }
        search = i;
    }
    objects
}

#[cfg(windows)]
mod runtime {
    use super::*;
    use std::ffi::c_void;

    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    type GetEntryFn = unsafe extern "system" fn(u8) -> *const u8;

    fn rd_u16(base: u64, off: u64) -> u16 {
        unsafe { std::ptr::read_unaligned((base + off) as *const u16) }
    }
    fn rd_u32(base: u64, off: u64) -> u32 {
        unsafe { std::ptr::read_unaligned((base + off) as *const u32) }
    }

    /// `(base, base + SizeOfImage)` for the host exe, if PE headers check out.
    fn module_range(base: u64) -> Option<(u64, u64)> {
        if base == 0 || rd_u16(base, 0) != 0x5a4d {
            return None;
        }
        let pe = rd_u32(base, 0x3c) as u64;
        if rd_u32(base, pe) != 0x4550 {
            return None;
        }
        // PE32+ optional header: SizeOfImage at opt+56.
        let size = rd_u32(base, pe + 24 + 56) as u64;
        if size == 0 {
            return None;
        }
        Some((base, base + size))
    }

    fn copy_bytes(va: u64, len: usize) -> Vec<u8> {
        let mut v = vec![0u8; len];
        unsafe {
            std::ptr::copy_nonoverlapping(va as *const u8, v.as_mut_ptr(), len);
        }
        v
    }

    /// Run the spike. `log` receives one line per finding; `config`
    /// controls spike enablement. Every failure path logs and returns
    /// (fail-soft).
    pub fn run_spike(log: &dyn Fn(&str), config: &Config) {
        if !config.theme_mutation && !config.settings_hook_spike {
            log("registry-spike: disabled (enable theme_mutation or settings_hook_spike in config.json)");
            return;
        }
        if !config.theme_mutation {
            log("registry-spike: theme mutation disabled (set theme_mutation=true in config.json to enable)");
            return;
        }
        let build = super::super::hooks::BuildInfo::current();
        let Some(pinned) = build.pinned() else {
            log("registry-spike: build not pinned/fingerprinted, skipping");
            return;
        };
        let Some(layout) = pinned.theme_layout() else {
            log("registry-spike: pinned build has no mapped layout, skipping");
            return;
        };
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
        let Some((lo, hi)) = module_range(base) else {
            log("registry-spike: host PE headers unreadable, skipping");
            return;
        };
        let get_addr = base + layout.get_entry_rva;
        let prologue = copy_bytes(get_addr, GET_PROLOGUE_PREFIX.len());
        if !prologue_matches(&prologue) {
            log(&format!(
                "registry-spike: get() prologue mismatch at {get_addr:#x} \
                 (got {}), skipping — layout does not apply to this binary",
                prologue
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            ));
            return;
        }
        log(&format!(
            "registry-spike: gates passed for {} (exe {} bytes); calling get() read-only",
            pinned.version, pinned.exe_size
        ));
        let get_entry: GetEntryFn = unsafe { std::mem::transmute(get_addr as *const ()) };
        let resolve = |ptr: u64, len: usize| -> Option<Vec<u8>> {
            if len > 4096 || ptr < lo || ptr.checked_add(len as u64)? > hi {
                return None;
            }
            Some(copy_bytes(ptr, len))
        };
        let mut entries: Vec<Option<ParsedEntry>> = Vec::new();
        let mut ptrs: Vec<u64> = Vec::new();
        for idx in 0..layout.entry_count {
            let expected = base + layout.registry_rva + idx * layout.entry_stride;
            let entry_ptr = unsafe { get_entry(idx as u8) } as u64;
            ptrs.push(entry_ptr);
            if entry_ptr == 0 {
                log(&format!("registry-spike: get({idx}) returned null"));
                entries.push(None);
                continue;
            }
            if entry_ptr != expected {
                log(&format!(
                    "registry-spike: get({idx}) = {entry_ptr:#x}, expected static {expected:#x}; not parsing"
                ));
                entries.push(None);
                continue;
            }
            let raw = copy_bytes(entry_ptr, layout.entry_stride as usize);
            entries.push(parse_entry(&raw, &layout, &resolve));
            if let Some(parsed) = entries.last_mut().expect("pushed").as_ref() {
                let first: Vec<String> = parsed
                    .colors
                    .iter()
                    .take(6)
                    .map(|c| format!("{c:08x}"))
                    .collect();
                let nonzero = parsed.colors.iter().filter(|&&c| c != 0).count();
                log(&format!(
                    "registry-spike: entry {idx} strings={:?} mode_flag={} \
                     tail_u32={} colors={} nonzero={} first=[{}] checksum={:#x}",
                    parsed.strings,
                    parsed.mode_flag,
                    parsed.tail_u32,
                    parsed.colors.len(),
                    nonzero,
                    first.join(","),
                    colors_checksum(&parsed.colors),
                ));
            } else {
                log(&format!("registry-spike: entry {idx} too short to parse"));
            }
        }

        // Calibration: learn (token order, channel packing) by matching
        // entry 0 against the embedded mana JSON in this same image.
        // Self-verifying: only an exact leading-colors match calibrates.
        let calibration = calibrate_from_embedded(base, &layout, &entries, log);
        match &calibration {
            Some(c) => log(&format!(
                "registry-spike: calibrated order={} perm={:?} tokens={}",
                c.order_name, c.perm, c.tokens
            )),
            None => log("registry-spike: calibration failed; mutation unavailable"),
        }

        // Mutation is default-on (live-verified step 12): calibration +
        // config-selected custom theme gate it; opt out with
        // KRYVCORD_DISABLE_THEME_MUTATION=1.
        let mut mutated = false;
        if theme_mutation_enabled(std::env::var_os("KRYVCORD_DISABLE_THEME_MUTATION").is_some()) {
            mutated = apply_selected_theme(base, &layout, &entries, &ptrs, &calibration, log);
        } else {
            log("registry-spike: theme mutation disabled via KRYVCORD_DISABLE_THEME_MUTATION");
        }
        if mutated {
            log("registry-spike: done (theme mutation applied; see lines above)");
        } else {
            log("registry-spike: done (read-only; no Phoenix memory written)");
        }
    }

    /// Result of matching entry 0 against the embedded mana JSON,
    /// plus the JSON themes' ids/modes by entry index (live-verified:
    /// entry header strings are empty, so id/mode come from the JSON,
    /// whose theme order matches entry order).
    struct Calibration {
        order_name: String,
        perm: [usize; 4],
        tokens: usize,
        theme_ids: Vec<String>,
        theme_modes: Vec<Option<String>>,
    }

    /// Match entry 0's runtime colors against the embedded JSON under
    /// both candidate token orders (file order via raw-text scan,
    /// alphabetical via the same keys sorted).
    fn calibrate_from_embedded(
        base: u64,
        layout: &ThemeRegistryLayout,
        entries: &[Option<ParsedEntry>],
        log: &dyn Fn(&str),
    ) -> Option<Calibration> {
        let entry0 = entries.first().and_then(|e| e.as_ref())?;
        let json = copy_bytes(
            base + layout.embedded_json_rva,
            layout.embedded_json_len as usize,
        );
        let text = std::str::from_utf8(&json).ok()?;
        let doc: serde_json::Value = serde_json::from_slice(&json).ok()?;
        let themes = doc.get("themes")?.as_array()?;
        let theme_ids: Vec<String> = themes
            .iter()
            .filter_map(|t| t.get("id").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        let theme_modes: Vec<Option<String>> = themes
            .iter()
            .map(|t| t.get("mode").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        // Entry 0's theme: match by parsed id slot (strings[2]) when
        // available, else assume themes[0].
        let entry_id = entry0.strings[2].as_deref();
        let theme_idx = themes
            .iter()
            .position(|t| entry_id == t.get("id").and_then(|v| v.as_str()))
            .unwrap_or(0);
        let objects = scan_colors_objects(text);
        let pairs = objects.get(theme_idx)?;
        if pairs.len() != layout.color_count as usize {
            log(&format!(
                "registry-spike: embedded theme {theme_idx} has {} colors, layout expects {}; no calibration",
                pairs.len(),
                layout.color_count
            ));
            return None;
        }
        let values: std::collections::HashMap<&str, [u8; 4]> = pairs
            .iter()
            .filter_map(|(k, v)| parse_hex_rgba(v).map(|rgba| (k.as_str(), rgba)))
            .collect();
        if values.len() != pairs.len() {
            log("registry-spike: unparseable color value in embedded JSON; no calibration");
            return None;
        }
        let value_of = |name: &str| values.get(name).copied();
        let file_order: Vec<String> = pairs.iter().map(|(k, _)| k.clone()).collect();
        let mut alpha_order = file_order.clone();
        alpha_order.sort();
        for (order_name, order) in [("file", &file_order), ("alpha", &alpha_order)] {
            if let Some(perm) = calibrate_perm(&entry0.colors, order, &value_of) {
                return Some(Calibration {
                    order_name: order_name.to_string(),
                    perm,
                    tokens: pairs.len(),
                    theme_ids,
                    theme_modes,
                });
            }
        }
        None
    }

    /// Apply the config-selected custom theme over matching entries.
    /// Returns true if any entry was written. Every write re-verifies
    /// the entry pointer against the expected static address.
    fn apply_selected_theme(
        base: u64,
        layout: &ThemeRegistryLayout,
        entries: &[Option<ParsedEntry>],
        ptrs: &[u64],
        calibration: &Option<Calibration>,
        log: &dyn Fn(&str),
    ) -> bool {
        let Some(calib) = calibration else {
            log("registry-spike: calibration unavailable; theme mutation skipped");
            return false;
        };
        let order_name = calib.order_name.as_str();
        let perm = calib.perm;
        let dir = kryvcord_core::config_dir();
        let cfg = kryvcord_core::Config::load(&dir.join("config.json"));
        let Some(selected) = cfg.theme.as_deref() else {
            log("registry-spike: no custom theme selected in config; skipping mutation");
            return false;
        };
        // Selecting a built-in mana theme needs no mutation: Phoenix
        // already applies it. (Ids come from the embedded JSON themes,
        // whose order matches entry order; live header strings are empty.)
        if calib.theme_ids.iter().any(|id| id == selected) {
            log(&format!(
                "registry-spike: selected theme {selected:?} is a built-in; nothing to mutate"
            ));
            return false;
        }
        let theme =
            match kryvcord_core::theme::find_theme(&kryvcord_core::theme::themes_dir(), selected) {
                Ok(Some(t)) => t,
                Ok(None) => {
                    log(&format!(
                        "registry-spike: selected theme {selected:?} not found; refusing"
                    ));
                    return false;
                }
                Err(e) => {
                    log(&format!(
                        "registry-spike: theme load failed ({e}); refusing"
                    ));
                    return false;
                }
            };
        // Token order for this entry set: recompute from embedded JSON
        // (calibration already proved this order matches entry 0).
        let json = copy_bytes(
            base + layout.embedded_json_rva,
            layout.embedded_json_len as usize,
        );
        let Ok(text) = std::str::from_utf8(&json) else {
            return false;
        };
        let Some(pairs) = scan_colors_objects(text).into_iter().next() else {
            log("registry-spike: no colors object in embedded JSON; refusing");
            return false;
        };
        let mut order: Vec<String> = pairs.into_iter().map(|(k, _)| k).collect();
        if order_name == "alpha" {
            order.sort();
        }
        let overrides: std::collections::HashMap<&str, [u8; 4]> = theme
            .colors
            .iter()
            .filter_map(|(k, v)| parse_hex_rgba(v).map(|rgba| (k.as_str(), rgba)))
            .collect();
        let override_of = |name: &str| overrides.get(name).copied();
        let mut any = false;
        for (idx, entry) in entries.iter().enumerate() {
            let Some(_parsed) = entry else { continue };
            // Only recolor entries whose JSON mode matches the theme's
            // mode; no mode on theme => all entries.
            if let Some(mode) = theme.mode.as_deref() {
                let entry_mode = calib.theme_modes.get(idx).and_then(|m| m.as_deref());
                if entry_mode != Some(mode) {
                    log(&format!(
                        "registry-spike: entry {idx} mode {entry_mode:?} != theme mode {mode}; skipped"
                    ));
                    continue;
                }
            }
            let expected = base + layout.registry_rva + idx as u64 * layout.entry_stride;
            if ptrs[idx] != expected || ptrs[idx] == 0 {
                log(&format!(
                    "registry-spike: entry {idx} pointer changed ({:#x}); skipped",
                    ptrs[idx]
                ));
                continue;
            }
            let mut raw = copy_bytes(ptrs[idx], layout.entry_stride as usize);
            let applied = apply_theme(&mut raw, layout, &order, perm, &override_of);
            if applied == 0 {
                log(&format!(
                    "registry-spike: entry {idx}: no override tokens matched; skipped"
                ));
                continue;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(raw.as_ptr(), ptrs[idx] as *mut u8, raw.len());
            }
            any = true;
            log(&format!(
                "registry-spike: entry {idx} mutated: {applied} colors from theme {selected:?}"
            ));
        }
        any
    }
}

#[cfg(windows)]
pub use runtime::run_spike;

#[cfg(not(windows))]
pub fn run_spike(log: &dyn Fn(&str)) {
    log("registry-spike: windows-only, skipping");
}

#[cfg(test)]
mod tests {
    use super::*;
    use kryvcord_core::builds::PINNED_THEME_LAYOUT;

    #[test]
    fn prologue_matcher() {
        let mut good = GET_PROLOGUE_PREFIX.to_vec();
        good.extend_from_slice(&[0xf8, 0x38, 0x6d, 0x10, 0x85, 0xc0]);
        assert!(prologue_matches(&good));
        assert!(!prologue_matches(&good[1..]));
        assert!(!prologue_matches(&[]));
        assert!(!prologue_matches(&[0x53, 0x48, 0x83]));
        // Default-on: only the explicit disable flag turns mutation off.
        assert!(theme_mutation_enabled(false));
        assert!(!theme_mutation_enabled(true));
    }

    fn put_u64(b: &mut [u8], off: usize, v: u64) {
        b[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }
    fn put_u32(b: &mut [u8], off: usize, v: u32) {
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// Synthetic entry: Vec layout (ptr, cap, len); resolver serves the
    /// fake string VAs out of a side buffer.
    fn synthetic_entry() -> Vec<u8> {
        let mut e = vec![0u8; 0xc28];
        // slot0 "Dark" at VA 0x1000, cap=4 len=4
        put_u64(&mut e, 0, 0x1000);
        put_u64(&mut e, 8, 4);
        put_u64(&mut e, 16, 4);
        // slot1 empty
        // slot2 "dark" at VA 0x2000, stored swapped (ptr, len, cap)
        put_u64(&mut e, 48, 0x2000);
        put_u64(&mut e, 56, 4);
        put_u64(&mut e, 64, 999);
        // slot3 "dark" at VA 0x2000, normal order
        put_u64(&mut e, 72, 0x2000);
        put_u64(&mut e, 80, 4);
        put_u64(&mut e, 88, 4);
        // colors
        put_u32(&mut e, 0x60, 0xfff2_6558);
        put_u32(&mut e, 0x60 + 4, 0xff0c_0c0e);
        put_u32(&mut e, 0x60 + 751 * 4, 0xdead_beef);
        // tail
        put_u32(&mut e, 0xc20, 752);
        e[0xc24] = 1;
        e
    }

    fn fake_resolve(ptr: u64, len: usize) -> Option<Vec<u8>> {
        match (ptr, len) {
            (0x1000, 4) => Some(b"Dark".to_vec()),
            (0x2000, 4) => Some(b"dark".to_vec()),
            _ => None,
        }
    }

    #[test]
    fn parse_entry_layout() {
        let e = synthetic_entry();
        let parsed =
            parse_entry(&e, &PINNED_THEME_LAYOUT, &fake_resolve).expect("synthetic entry parses");
        assert_eq!(parsed.strings[0].as_deref(), Some("Dark"));
        assert_eq!(parsed.strings[1].as_deref(), Some(""));
        assert_eq!(parsed.strings[2].as_deref(), Some("dark"));
        assert_eq!(parsed.strings[3].as_deref(), Some("dark"));
        assert_eq!(parsed.colors.len(), 752);
        assert_eq!(parsed.colors[0], 0xfff2_6558);
        assert_eq!(parsed.colors[1], 0xff0c_0c0e);
        assert_eq!(parsed.colors[751], 0xdead_beef);
        assert_eq!(parsed.tail_u32, 752);
        assert_eq!(parsed.mode_flag, 1);
    }

    #[test]
    fn parse_entry_rejects_short_and_unresolvable() {
        assert!(parse_entry(&[0u8; 16], &PINNED_THEME_LAYOUT, &fake_resolve).is_none());
        let mut e = synthetic_entry();
        // Poison slot0 len beyond sanity (both readings invalid) -> None string, entry still parses.
        put_u64(&mut e, 8, u64::MAX);
        put_u64(&mut e, 16, u64::MAX);
        let parsed = parse_entry(&e, &PINNED_THEME_LAYOUT, &fake_resolve).unwrap();
        assert_eq!(parsed.strings[0], None);
        assert_eq!(parsed.colors.len(), 752);
    }

    #[test]
    fn hex_and_pack_roundtrip() {
        assert_eq!(parse_hex_rgba("#5865f2ff"), Some([0x58, 0x65, 0xf2, 0xff]));
        assert_eq!(parse_hex_rgba("#5865f2"), Some([0x58, 0x65, 0xf2, 0xff]));
        assert_eq!(parse_hex_rgba("5865f2ff"), None);
        assert_eq!(parse_hex_rgba("#5865f"), None);
        assert_eq!(parse_hex_rgba("#zzzzzz"), None);
        // perm [3,0,1,2] packs A into the top byte (ARGB).
        assert_eq!(
            pack_color([3, 0, 1, 2], [0x58, 0x65, 0xf2, 0xff]),
            0xff58_65f2
        );
        assert_eq!(
            pack_color([0, 1, 2, 3], [0x58, 0x65, 0xf2, 0xff]),
            0x5865_f2ff
        );
        assert_eq!(all_perms().len(), 24);
    }

    #[test]
    fn calibrate_finds_perm_and_order() {
        // Runtime colors packed ARGB in file order over names b,a,c,...
        let vals: Vec<(&str, [u8; 4])> = vec![
            ("beta", [0x11, 0x22, 0x33, 0xff]),
            ("alpha", [0x44, 0x55, 0x66, 0x80]),
            ("gamma", [0x77, 0x88, 0x99, 0xff]),
            ("delta", [0xaa, 0xbb, 0xcc, 0xff]),
            ("eps", [0x01, 0x02, 0x03, 0xff]),
        ];
        let file_order: Vec<String> = vals.iter().map(|(n, _)| n.to_string()).collect();
        let runtime: Vec<u32> = vals
            .iter()
            .map(|(_, v)| pack_color([3, 0, 1, 2], *v))
            .collect();
        let value_of = |name: &str| vals.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        assert_eq!(
            calibrate_perm(&runtime, &file_order, &value_of),
            Some([3, 0, 1, 2])
        );
        // Alphabetical order must not calibrate against file-order runtime.
        let mut alpha = file_order.clone();
        alpha.sort();
        assert_eq!(calibrate_perm(&runtime, &alpha, &value_of), None);
        // Too few runtime colors => no calibration.
        assert_eq!(calibrate_perm(&runtime[..3], &file_order, &value_of), None);
    }

    #[test]
    fn apply_theme_writes_only_overrides() {
        let mut entry = synthetic_entry();
        let order: Vec<String> = ["t0", "t1", "t2"].iter().map(|s| s.to_string()).collect();
        let before = entry.clone();
        let n = apply_theme(
            &mut entry,
            &PINNED_THEME_LAYOUT,
            &order,
            [0, 1, 2, 3],
            &|name| match name {
                "t0" => parse_hex_rgba("#5865f2ff"),
                "t2" => parse_hex_rgba("#000000"),
                _ => None,
            },
        );
        assert_eq!(n, 2);
        // t0 at colors[0] offset 0x60, packed RGBA as-is.
        assert_eq!(u32_at(&entry, 0x60), 0x5865_f2ff);
        // t1 untouched (still 0xff0c0c0e from synthetic_entry).
        assert_eq!(u32_at(&entry, 0x64), 0xff0c_0c0e);
        // t2 at colors[2].
        assert_eq!(u32_at(&entry, 0x68), 0x0000_00ff);
        // Header/tail untouched.
        assert_eq!(&entry[..0x60], &before[..0x60]);
        assert_eq!(entry[0xc24], 1);
    }

    #[test]
    fn scan_colors_objects_file_order() {
        let text = r##"{"name":"Mana","themes":[{"name":"Dark","colors":{"zeta":"#111111ff","alpha":"#22222280"},"shadows":{}},{"name":"Light","colors":{"alpha":"#333333ff"}}]}"##;
        let objects = scan_colors_objects(text);
        assert_eq!(objects.len(), 2);
        assert_eq!(
            objects[0],
            vec![
                ("zeta".to_string(), "#111111ff".to_string()),
                ("alpha".to_string(), "#22222280".to_string()),
            ]
        );
        assert_eq!(
            objects[1],
            vec![("alpha".to_string(), "#333333ff".to_string())]
        );
        // The word colors inside a string value must not fake an object.
        let tricky = r##"{"note":"colors are nice","themes":[{"colors":{"a":"#000000ff"}}]}"##;
        let objs = scan_colors_objects(tricky);
        assert_eq!(objs.len(), 1);
        assert_eq!(objs[0][0].0, "a");
    }
}
