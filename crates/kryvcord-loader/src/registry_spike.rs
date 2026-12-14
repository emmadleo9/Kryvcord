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
//! Nothing is written to Phoenix memory. Disable with
//! `KRYVCORD_DISABLE_REGISTRY_SPIKE=1`.

use kryvcord_core::builds::ThemeRegistryLayout;

/// `get()` prologue prefix in the pinned build (9 bytes, disp32 excluded):
/// `push rbx; sub rsp,0x20; mov ebx,ecx; mov eax,[rip+disp]`.
pub const GET_PROLOGUE_PREFIX: [u8; 9] = [0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xcb, 0x8b, 0x05];

/// True when `bytes` starts with the known `get()` prologue.
pub fn prologue_matches(bytes: &[u8]) -> bool {
    bytes.starts_with(&GET_PROLOGUE_PREFIX)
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

    /// Run the spike. `log` receives one line per finding; every failure
    /// path logs and returns (fail-soft).
    pub fn run_spike(log: &dyn Fn(&str)) {
        if std::env::var_os("KRYVCORD_DISABLE_REGISTRY_SPIKE").is_some() {
            log("registry-spike: disabled via KRYVCORD_DISABLE_REGISTRY_SPIKE");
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
        for idx in 0..layout.entry_count {
            let expected = base + layout.registry_rva + idx * layout.entry_stride;
            let entry_ptr = unsafe { get_entry(idx as u8) } as u64;
            if entry_ptr == 0 {
                log(&format!("registry-spike: get({idx}) returned null"));
                continue;
            }
            if entry_ptr != expected {
                log(&format!(
                    "registry-spike: get({idx}) = {entry_ptr:#x}, expected static {expected:#x}; not parsing"
                ));
                continue;
            }
            let raw = copy_bytes(entry_ptr, layout.entry_stride as usize);
            match parse_entry(&raw, &layout, &resolve) {
                Some(parsed) => {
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
                }
                None => log(&format!("registry-spike: entry {idx} too short to parse")),
            }
        }
        log("registry-spike: done (read-only; no Phoenix memory written)");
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
}
