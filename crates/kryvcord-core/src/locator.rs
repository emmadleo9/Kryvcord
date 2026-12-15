//! Structural locator anchors for Phoenix theme code — spike step 1.
//!
//! Phoenix ships no PDB (`discord-desktop.pdb` is referenced but not
//! installed), but Rust embeds source-file paths (`file!()`, panic
//! locations) and type-name strings in `.rdata`. Those surviving strings
//! are structural anchors: for a given build they pin down where theme
//! code lives, and rip-relative `LEA` instructions in `.text` that
//! reference the anchor strings (or the start of the printable run
//! containing them) give concrete code RVAs in the owning modules.
//!
//! This module is a *read-only external probe* used by `kryvcord probe`
//! on a Phoenix binary file. It never runs inside the Phoenix process
//! (the loader must stay fail-soft and never slow startup), never writes
//! to the binary, and verifies/pins nothing by itself — pair it with the
//! size + SHA-256 fingerprint in [`crate::builds`].
//!
//! Spike findings for the pinned build `phoenix-2.0.101321` (see
//! `docs/ARCHITECTURE.md`): all anchors below are present, with runtime
//! `LEA` code sites in the mana theme-tokens, platform `app_theme`, and
//! Client Themes editor code. Turning an anchor code site into an actual
//! GPUI hook still needs disassembly of the surrounding function — that
//! step is deliberately not claimed here.

use std::collections::HashMap;

/// One structural anchor: a byte string expected in `.rdata`.
#[derive(Debug, Clone, Copy)]
pub struct Anchor {
    pub name: &'static str,
    pub needle: &'static str,
}

/// Anchors verified present in `phoenix-2.0.101321`. Needles are kept to
/// the distinctive core of each embedded string so minor path-prefix
/// changes (`external/+…`) don't break them.
pub const ANCHORS: &[Anchor] = &[
    Anchor {
        name: "mana theme tokens (themes.rs)",
        needle: "mana-gpui-tokens/src\\tokens\\themes.rs",
    },
    Anchor {
        name: "platform app_theme.rs",
        needle: "discord-desktop-platform/src\\app_theme.rs",
    },
    Anchor {
        name: "app-api app_theme.rs",
        needle: "discord-desktop-app-api/src\\platform\\app_theme.rs",
    },
    Anchor {
        name: "app_theme entity type",
        needle: "discord_desktop_platform::app_theme::NewBadgeHold",
    },
    Anchor {
        name: "client themes editor i18n key",
        needle: "ClientThemes.CUSTOM_THEME_APPLY_DISABLED_TOOLTIP",
    },
    Anchor {
        name: "client themes editor element-id prefix",
        needle: "client-themes-editor-theme-",
    },
    Anchor {
        name: "settings phoenix page (phoenix.rs)",
        needle: "nav\\settings\\user\\phoenix.rs",
    },
    Anchor {
        name: "settings page content type",
        needle: "settings::user::host::page_view::PageContent",
    },
    Anchor {
        name: "timeline item type",
        needle: "views::timeline::TimelineItem",
    },
    Anchor {
        name: "virtual list state type",
        needle: "virtual_list::state::VirtualListState",
    },
    Anchor {
        name: "timeline list model type",
        needle: "binding::ListModel<alloc::rcs::arc::Arc<libdiscord_api::views::timeline::TimelineItem>>",
    },
    Anchor {
        name: "generic list model type",
        needle: "discord_desktop_shared::binding::ListModel<",
    },
];

/// Cap on recorded occurrences per anchor (counts are tiny in practice;
/// the cap only bounds pathological inputs).
const MAX_OCCURRENCES: usize = 64;

/// One PE section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub virtual_address: u64,
    pub virtual_size: u64,
    pub raw_ptr: u64,
    pub raw_size: u64,
}

/// Parse PE section headers from a full image. Errors are plain strings
/// (probe is diagnostics-only; fail soft with a message).
pub fn parse_pe_sections(data: &[u8]) -> Result<Vec<Section>, String> {
    let need = |off: usize, len: usize| -> Result<(), String> {
        if off.checked_add(len).is_some_and(|end| end <= data.len()) {
            Ok(())
        } else {
            Err("truncated PE image".to_string())
        }
    };
    need(0x40, 0)?;
    if &data[0..2] != b"MZ" {
        return Err("missing MZ header".to_string());
    }
    let u16_at = |off: usize| u16::from_le_bytes([data[off], data[off + 1]]);
    let u32_at =
        |off: usize| u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
    let pe_off = u32_at(0x3c) as usize;
    need(pe_off, 24)?;
    if &data[pe_off..pe_off + 4] != b"PE\0\0" {
        return Err("missing PE signature".to_string());
    }
    let coff = pe_off + 4;
    let nsec = u16_at(coff + 2) as usize;
    let opt_size = u16_at(coff + 16) as usize;
    let mut ptr = coff + 20 + opt_size;
    let mut sections = Vec::with_capacity(nsec);
    for _ in 0..nsec {
        need(ptr, 40)?;
        let raw_name = &data[ptr..ptr + 8];
        let name = String::from_utf8_lossy(raw_name)
            .trim_end_matches('\0')
            .to_string();
        sections.push(Section {
            name,
            virtual_size: u32_at(ptr + 8) as u64,
            virtual_address: u32_at(ptr + 12) as u64,
            raw_size: u32_at(ptr + 16) as u64,
            raw_ptr: u32_at(ptr + 20) as u64,
        });
        ptr += 40;
    }
    Ok(sections)
}

/// Map a file offset to `(section index, RVA)`, if it lands in raw data.
pub fn offset_to_rva(sections: &[Section], offset: u64) -> Option<(usize, u64)> {
    sections.iter().enumerate().find_map(|(i, s)| {
        if offset >= s.raw_ptr && offset < s.raw_ptr + s.raw_size {
            Some((i, s.virtual_address + (offset - s.raw_ptr)))
        } else {
            None
        }
    })
}

/// Start of the printable-ASCII run containing `offset`. Embedded Rust
/// string literals are packed without terminators, so code references
/// the start of the literal, which is the run start for `file!()` paths.
pub fn run_start(data: &[u8], offset: usize) -> usize {
    let mut i = offset;
    while i > 0 && (0x20..=0x7e).contains(&data[i - 1]) {
        i -= 1;
    }
    i
}

/// All offsets of `needle` in `data`, capped at [`MAX_OCCURRENCES`].
pub fn find_all(data: &[u8], needle: &[u8]) -> Vec<u64> {
    if needle.is_empty() || needle.len() > data.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let first = needle[0];
    let mut i = 0usize;
    while i + needle.len() <= data.len() {
        if data[i] == first && &data[i..i + needle.len()] == needle {
            out.push(i as u64);
            if out.len() >= MAX_OCCURRENCES {
                break;
            }
        }
        i += 1;
    }
    out
}

/// Rip-relative `LEA` xrefs in `text` to any RVA in `targets`.
/// Returns `(code_rva, target_rva)` pairs in file order. Matches
/// `REX.W(.R/.B) 8D /r` with mod=00, rm=101 (the form compilers emit for
/// `lea reg, [rip+disp]`); overlapping false positives inside other
/// instructions are possible, exactly as in any byte-pattern scan.
pub fn find_lea_xrefs(
    text: &[u8],
    text_rva: u64,
    targets: &std::collections::HashSet<u64>,
) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    if text.len() < 7 {
        return out;
    }
    for i in 0..=text.len() - 7 {
        if !matches!(text[i], 0x48 | 0x49 | 0x4c | 0x4d) || text[i + 1] != 0x8d {
            continue;
        }
        if text[i + 2] & 0xc7 != 0x05 {
            continue; // mod != 00 or rm != 101
        }
        let disp = i32::from_le_bytes([text[i + 3], text[i + 4], text[i + 5], text[i + 6]]);
        let target = (text_rva as i64 + i as i64 + 7 + disp as i64) as u64;
        if targets.contains(&target) {
            out.push((text_rva + i as u64, target));
        }
    }
    out
}

/// Per-anchor probe result.
#[derive(Debug, Clone)]
pub struct AnchorReport {
    pub name: &'static str,
    /// `(file_offset, rva, run_start_rva)` per occurrence.
    pub hits: Vec<(u64, u64, u64)>,
}

/// One `.pdata` `RUNTIME_FUNCTION` entry (function begin/end/unwind RVAs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeFunction {
    pub begin: u64,
    pub end: u64,
    pub unwind: u64,
}

/// Parse the `.pdata` section into sorted runtime functions. Phoenix has
/// ~1.9M entries; this is the authoritative function-boundary table for
/// mapping an xref RVA to the function that contains it.
pub fn runtime_functions(
    data: &[u8],
    sections: &[Section],
) -> Result<Vec<RuntimeFunction>, String> {
    let Some(pdata) = sections.iter().find(|s| s.name == ".pdata") else {
        return Err("no .pdata section".to_string());
    };
    let start = pdata.raw_ptr as usize;
    let end = start
        .saturating_add(pdata.raw_size as usize)
        .min(data.len());
    if start >= end {
        return Err(".pdata section empty/out of range".to_string());
    }
    let u32_at =
        |off: usize| u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
    let mut funcs = Vec::with_capacity((end - start) / 12);
    let mut off = start;
    while off + 12 <= end {
        let (begin, finish, unwind) = (u32_at(off), u32_at(off + 4), u32_at(off + 8));
        if begin != 0 && finish > begin {
            funcs.push(RuntimeFunction {
                begin: begin as u64,
                end: finish as u64,
                unwind: unwind as u64,
            });
        }
        off += 12;
    }
    funcs.sort_by_key(|f| f.begin);
    Ok(funcs)
}

/// Containing function for `rva` (binary search over sorted begins).
pub fn function_at(funcs: &[RuntimeFunction], rva: u64) -> Option<&RuntimeFunction> {
    let idx = funcs.partition_point(|f| f.begin <= rva);
    if idx == 0 {
        return None;
    }
    let f = &funcs[idx - 1];
    if rva < f.end {
        Some(f)
    } else {
        None
    }
}

/// Direct `call rel32` (`E8 disp32`) sites in `text` whose target is in
/// `targets`. Returns `(code_rva, target_rva)` pairs in file order.
/// Byte-pattern scan: overlapping false positives inside other
/// instructions are possible (verify by disassembly when it matters);
/// `E8` is a single byte, so false positives are rare in practice.
pub fn find_direct_calls(
    text: &[u8],
    text_rva: u64,
    targets: &std::collections::HashSet<u64>,
) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    if text.len() < 5 {
        return out;
    }
    for i in 0..=text.len() - 5 {
        if text[i] != 0xe8 {
            continue;
        }
        let disp = i32::from_le_bytes([text[i + 1], text[i + 2], text[i + 3], text[i + 4]]);
        let target = (text_rva as i64 + i as i64 + 5 + disp as i64) as u64;
        if targets.contains(&target) {
            out.push((text_rva + i as u64, target));
        }
    }
    out
}

/// One data pointer referencing a function: `(ref_rva, section, kind)`
/// where kind is `"VA64"` (absolute pointer `image_base + target_rva`)
/// or `"RVA32"` (bare RVA). Data refs are candidates (fn-pointer tables,
/// Once descriptors, profiler tables…); `.pdata` itself is excluded.
#[derive(Debug, Clone)]
pub struct DataRef {
    pub ref_rva: u64,
    pub section: String,
    pub kind: &'static str,
    pub target_rva: u64,
}

/// PE image base from the optional header (PE32+ / PE32).
pub fn image_base(data: &[u8]) -> Option<u64> {
    if data.len() < 0x40 || &data[0..2] != b"MZ" {
        return None;
    }
    let pe_off = u32::from_le_bytes([data[0x3c], data[0x3d], data[0x3e], data[0x3f]]) as usize;
    if data.get(pe_off..pe_off + 4)? != b"PE\0\0" {
        return None;
    }
    let opt = pe_off + 24;
    let magic = u16::from_le_bytes([*data.get(opt)?, *data.get(opt + 1)?]);
    match magic {
        0x20b => {
            // PE32+: ImageBase u64 at opt+24
            let b = data.get(opt + 24..opt + 32)?;
            Some(u64::from_le_bytes(b.try_into().ok()?))
        }
        0x10b => {
            // PE32: ImageBase u32 at opt+28
            let b = data.get(opt + 28..opt + 32)?;
            Some(u32::from_le_bytes(b.try_into().ok()?) as u64)
        }
        _ => None,
    }
}

/// Find VA64/RVA32 data pointers to any of `targets` (function RVAs)
/// inside `.rdata`/`.data` raw ranges. Single pass over those sections
/// (a per-target `find_all` scan is O(targets × file) and far too slow
/// once anchors multiply targets). A cheap min/max range check gates
/// the hash lookup at each offset. Capped per (target, kind) like
/// [`find_all`].
pub fn find_pointer_refs(
    data: &[u8],
    sections: &[Section],
    image_base: u64,
    targets: &std::collections::HashSet<u64>,
) -> Vec<DataRef> {
    let mut out = Vec::new();
    if targets.is_empty() {
        return out;
    }
    let (min_t, max_t) = (
        targets.iter().min().copied().unwrap_or(0),
        targets.iter().max().copied().unwrap_or(0),
    );
    let rva_set: std::collections::HashSet<u32> = targets.iter().map(|&t| t as u32).collect();
    let mut counts: HashMap<(u64, &'static str), usize> = HashMap::new();
    let mut record =
        |out: &mut Vec<DataRef>, ref_rva: u64, section: &str, kind, target_rva: u64| {
            let n = counts.entry((target_rva, kind)).or_insert(0);
            if *n < MAX_OCCURRENCES {
                *n += 1;
                out.push(DataRef {
                    ref_rva,
                    section: section.to_string(),
                    kind,
                    target_rva,
                });
            }
        };
    for s in sections
        .iter()
        .filter(|s| s.name == ".rdata" || s.name == ".data")
    {
        let start = s.raw_ptr as usize;
        let end = start.saturating_add(s.raw_size as usize).min(data.len());
        if start >= end {
            continue;
        }
        let slice = &data[start..end];
        for i in 0..slice.len() {
            if i + 4 <= slice.len() {
                let v = u32::from_le_bytes([slice[i], slice[i + 1], slice[i + 2], slice[i + 3]]);
                if (v as u64) >= min_t && (v as u64) <= max_t && rva_set.contains(&v) {
                    record(
                        &mut out,
                        s.virtual_address + i as u64,
                        &s.name,
                        "RVA32",
                        v as u64,
                    );
                }
            }
            if i + 8 <= slice.len() {
                let v = u64::from_le_bytes([
                    slice[i],
                    slice[i + 1],
                    slice[i + 2],
                    slice[i + 3],
                    slice[i + 4],
                    slice[i + 5],
                    slice[i + 6],
                    slice[i + 7],
                ]);
                if let Some(rva) = v.checked_sub(image_base) {
                    if rva >= min_t && rva <= max_t && targets.contains(&rva) {
                        record(&mut out, s.virtual_address + i as u64, &s.name, "VA64", rva);
                    }
                }
            }
        }
    }
    out.sort_by_key(|r| (r.target_rva, r.ref_rva));
    out
}

/// One LEA code xref to an anchor.
#[derive(Debug, Clone)]
pub struct Xref {
    pub code_rva: u64,
    pub target_rva: u64,
    pub anchor: &'static str,
    /// Containing function `(begin, end)` from `.pdata`, if known.
    pub function: Option<(u64, u64)>,
    /// Direct-call sites calling this xref's containing function
    /// (empty when the function is unknown or uncalled directly).
    pub callers: Vec<u64>,
}

/// Full probe result for one image.
#[derive(Debug, Clone)]
pub struct ProbeReport {
    pub sections: Vec<Section>,
    pub anchors: Vec<AnchorReport>,
    pub xrefs: Vec<Xref>,
    /// Total `.pdata` runtime functions seen (0 if unavailable).
    pub function_count: usize,
    /// Data-pointer refs (`.rdata`/`.data`) to xref functions and to
    /// functions containing their direct callers (fn-pointer tables,
    /// Once descriptors). Sorted by target then ref RVA.
    pub function_refs: Vec<DataRef>,
}

/// Run the anchor + xref probe over a full PE image held in memory.
pub fn probe(data: &[u8]) -> Result<ProbeReport, String> {
    let sections = parse_pe_sections(data)?;
    let mut anchors = Vec::new();
    // target RVA -> anchor name (pattern RVA and run-start RVA both count)
    let mut target_names: HashMap<u64, &'static str> = HashMap::new();
    for anchor in ANCHORS {
        let mut hits = Vec::new();
        for off in find_all(data, anchor.needle.as_bytes()) {
            let Some((_, rva)) = offset_to_rva(&sections, off) else {
                continue;
            };
            let (_, run_rva) = offset_to_rva(&sections, run_start(data, off as usize) as u64)
                .unwrap_or((usize::MAX, rva));
            hits.push((off, rva, run_rva));
            target_names.insert(rva, anchor.name);
            target_names.insert(run_rva, anchor.name);
        }
        anchors.push(AnchorReport {
            name: anchor.name,
            hits,
        });
    }

    // Function boundaries are best-effort enrichment (fail-soft).
    let funcs = runtime_functions(data, &sections).unwrap_or_default();
    let function_count = funcs.len();

    let mut xrefs = Vec::new();
    if let Some(text) = sections.iter().find(|s| s.name == ".text") {
        let start = text.raw_ptr as usize;
        let end = start.saturating_add(text.raw_size as usize).min(data.len());
        if start < end {
            let targets: std::collections::HashSet<u64> = target_names.keys().copied().collect();
            for (code_rva, target_rva) in
                find_lea_xrefs(&data[start..end], text.virtual_address, &targets)
            {
                if let Some(name) = target_names.get(&target_rva) {
                    xrefs.push(Xref {
                        code_rva,
                        target_rva,
                        anchor: name,
                        function: function_at(&funcs, code_rva).map(|f| (f.begin, f.end)),
                        callers: Vec::new(),
                    });
                }
            }
        }
    }
    // Attach direct callers of each xref's containing function (one pass).
    if let Some(text) = sections.iter().find(|s| s.name == ".text") {
        let begins: std::collections::HashSet<u64> = xrefs
            .iter()
            .filter_map(|x| x.function.map(|(b, _)| b))
            .collect();
        if !begins.is_empty() {
            let start = text.raw_ptr as usize;
            let end = start.saturating_add(text.raw_size as usize).min(data.len());
            if start < end {
                let mut by_begin: HashMap<u64, Vec<u64>> = HashMap::new();
                for (code_rva, target_rva) in
                    find_direct_calls(&data[start..end], text.virtual_address, &begins)
                {
                    let sites = by_begin.entry(target_rva).or_default();
                    if sites.len() < 64 {
                        sites.push(code_rva);
                    }
                }
                for xref in &mut xrefs {
                    if let Some((begin, _)) = xref.function {
                        if let Some(sites) = by_begin.get(&begin) {
                            xref.callers = sites.clone();
                        }
                    }
                }
            }
        }
    }
    xrefs.sort_by_key(|x| x.code_rva);

    // Data refs to xref functions and to caller-containing functions.
    let mut function_refs = Vec::new();
    if let Some(base) = image_base(data) {
        let mut begins: std::collections::HashSet<u64> = std::collections::HashSet::new();
        for xref in &xrefs {
            if let Some((begin, _)) = xref.function {
                begins.insert(begin);
            }
            for caller in &xref.callers {
                if let Some(f) = function_at(&funcs, *caller) {
                    begins.insert(f.begin);
                }
            }
        }
        if !begins.is_empty() {
            function_refs = find_pointer_refs(data, &sections, base, &begins);
        }
    }

    Ok(ProbeReport {
        sections,
        anchors,
        xrefs,
        function_count,
        function_refs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn find_all_and_run_start() {
        let data = b"\0\0external/path\\app_theme.rs\0storage::app_theme::X\0";
        let hits = find_all(data, b"app_theme.rs");
        assert_eq!(hits, vec![16]);
        assert_eq!(run_start(data, hits[0] as usize), 2);
        assert!(find_all(data, b"absent").is_empty());
        assert!(find_all(data, b"").is_empty());
    }

    #[test]
    fn lea_xref_detection() {
        // lea rcx, [rip+0x10] at RVA 0x1000 -> target 0x1000+7+0x10 = 0x1017
        let mut text = vec![0x90u8; 32];
        text[0] = 0x48;
        text[1] = 0x8d;
        text[2] = 0x0d; // mod=00 reg=1 rm=101
        text[3..7].copy_from_slice(&0x10i32.to_le_bytes());
        let targets: HashSet<u64> = [0x1017].into_iter().collect();
        assert_eq!(
            find_lea_xrefs(&text, 0x1000, &targets),
            vec![(0x1000, 0x1017)]
        );
        // Wrong mod bits (mod=01) must not match.
        text[2] = 0x4d;
        assert!(find_lea_xrefs(&text, 0x1000, &targets).is_empty());
    }

    #[test]
    fn direct_call_detection() {
        // call rel32 at 0x1000 -> 0x2000: disp = 0x2000-0x1000-5 = 0xffb
        let mut text = vec![0x90u8; 32];
        text[0] = 0xe8;
        text[1..5].copy_from_slice(&0xffbi32.to_le_bytes());
        let targets: HashSet<u64> = [0x2000].into_iter().collect();
        assert_eq!(
            find_direct_calls(&text, 0x1000, &targets),
            vec![(0x1000, 0x2000)]
        );
        assert!(find_direct_calls(&text, 0x1000, &HashSet::new()).is_empty());
    }

    #[test]
    fn pointer_refs_and_image_base() {
        // Synthetic PE32+ header: MZ, e_lfanew=0x80, PE sig, magic, base.
        let mut data = vec![0u8; 0x2000];
        data[0..2].copy_from_slice(b"MZ");
        data[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        data[0x80..0x84].copy_from_slice(b"PE\0\0");
        let opt = 0x80 + 24;
        data[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        data[opt + 24..opt + 32].copy_from_slice(&0x140_000_000u64.to_le_bytes());
        assert_eq!(image_base(&data), Some(0x140_000_000));
        assert_eq!(image_base(&[0u8; 16]), None);

        // .rdata raw 0x400..0x1400 -> RVA 0x10000..
        let sections = vec![Section {
            name: ".rdata".to_string(),
            virtual_address: 0x10000,
            virtual_size: 0x1000,
            raw_ptr: 0x400,
            raw_size: 0x1000,
        }];
        let target: u64 = 0x12000;
        data[0x400..0x408].copy_from_slice(&(0x140_000_000u64 + target).to_le_bytes());
        data[0x408..0x40c].copy_from_slice(&(target as u32).to_le_bytes());
        // A decoy VA64 in .text must be ignored (wrong section).
        let sections2 = {
            let mut s = sections.clone();
            s.push(Section {
                name: ".text".to_string(),
                virtual_address: 0x1000,
                virtual_size: 0x1000,
                raw_ptr: 0x1800,
                raw_size: 0x100,
            });
            s
        };
        data[0x1800..0x1808].copy_from_slice(&(0x140_000_000u64 + target).to_le_bytes());
        let targets: HashSet<u64> = [target].into_iter().collect();
        let refs = find_pointer_refs(&data, &sections2, 0x140_000_000, &targets);
        assert_eq!(refs.len(), 2, "refs: {refs:?}");
        assert!(refs
            .iter()
            .any(|r| r.kind == "VA64" && r.ref_rva == 0x10000 && r.section == ".rdata"));
        assert!(refs
            .iter()
            .any(|r| r.kind == "RVA32" && r.ref_rva == 0x10008));
    }

    #[test]
    fn function_at_binary_search() {
        let funcs = vec![
            RuntimeFunction {
                begin: 0x1000,
                end: 0x1100,
                unwind: 0,
            },
            RuntimeFunction {
                begin: 0x2000,
                end: 0x2100,
                unwind: 0,
            },
            RuntimeFunction {
                begin: 0x3000,
                end: 0x3001,
                unwind: 0,
            },
        ];
        assert_eq!(function_at(&funcs, 0x1000).map(|f| f.end), Some(0x1100));
        assert!(function_at(&funcs, 0x10ff).is_some());
        assert!(function_at(&funcs, 0x1100).is_none()); // gap
        assert!(function_at(&funcs, 0x0fff).is_none()); // before first
        assert_eq!(function_at(&funcs, 0x3000).map(|f| f.begin), Some(0x3000));
        assert!(function_at(&funcs, 0x3001).is_none()); // after last
        assert!(function_at(&[], 0x1000).is_none());
    }

    #[test]
    fn anchors_are_well_formed() {
        assert!(!ANCHORS.is_empty());
        let mut names = Vec::new();
        for anchor in ANCHORS {
            assert!(!anchor.name.is_empty() && !anchor.needle.is_empty());
            assert!(!names.contains(&anchor.name), "duplicate anchor name");
            names.push(anchor.name);
        }
    }
}
