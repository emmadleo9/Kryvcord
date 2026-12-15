//! Fingerprints of specific Discord Phoenix builds we have identified.
//!
//! A fingerprint only means "we have seen this exact binary". It does NOT
//! mean any GPUI locator exists for it: as of v0.1 the loader has no
//! locators for any build and always fails soft (see `kryvcord-loader`).
//! Matching by exe size/file name is a cheap candidate check; the SHA-256
//! (printed by `kryvcord doctor`) is the authoritative identifier.
//!
//! Entry below was recorded from a legitimate local Phoenix install via
//! `kryvcord doctor` (exe size + SHA-256). Re-verify against your own
//! install before trusting it.

/// One identified Phoenix build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownBuild {
    /// Phoenix version label, e.g. `phoenix-2.0.101321`.
    pub version: &'static str,
    /// Host executable file name.
    pub exe_name: &'static str,
    /// Host executable size in bytes.
    pub exe_size: u64,
    /// SHA-256 of the host executable, uppercase colon-separated hex
    /// (the format `kryvcord doctor` prints).
    pub exe_sha256: &'static str,
}

/// Builds identified so far. Empty-minimal by design: add an entry only
/// with a verified size + SHA-256 from a legitimate install.
pub const KNOWN_BUILDS: &[KnownBuild] = &[KnownBuild {
    version: "phoenix-2.0.101321",
    exe_name: "Discord.exe",
    exe_size: 502_441_400,
    exe_sha256: "FA:C6:BD:3E:56:32:A0:A7:F4:CD:81:0A:9B:1D:B2:35:90:ED:A8:11:23:A7:8B:DD:04:46:C4:79:47:46:D1:BC",
}];

/// Candidate match by file name + size (cheap; confirm with SHA-256).
pub fn known_by_exe(exe_name: &str, exe_size: u64) -> Option<&'static KnownBuild> {
    KNOWN_BUILDS
        .iter()
        .find(|b| b.exe_name == exe_name && b.exe_size == exe_size)
}

/// Authoritative match by SHA-256 (`AA:BB:…`, case-insensitive).
pub fn known_by_sha256(sha256: &str) -> Option<&'static KnownBuild> {
    KNOWN_BUILDS
        .iter()
        .find(|b| b.exe_sha256.eq_ignore_ascii_case(sha256.trim()))
}

/// Binary layout of the mana theme registry in the pinned build, mapped
/// by disassembly (see `docs/ARCHITECTURE.md`, locator steps 5–6).
/// This is *data for a future fail-soft hook*, not a hook: nothing in
/// the loader consumes it yet, and it must only ever be used after an
/// exact fingerprint match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeRegistryLayout {
    /// RVA of the registry static (`Once` value; state dword follows at
    /// `registry_rva + registry_len`). Lives in `.data`.
    pub registry_rva: u64,
    /// Total registry size in bytes (`entry_stride * entry_count`).
    pub registry_len: u64,
    /// Per-theme entry stride.
    pub entry_stride: u64,
    /// Number of built-in theme entries.
    pub entry_count: u64,
    /// `get(idx: u8) -> &Entry` accessor: lazy-inits via the `Once`
    /// helper, returns `registry_rva + idx * entry_stride`.
    pub get_entry_rva: u64,
    /// One-time loader: parses the embedded mana JSON, builds the
    /// registry, copies it into the static.
    pub loader_rva: u64,
    /// Static accessor thunk forwarding to the loader.
    pub thunk_rva: u64,
    /// Registry builder called by the loader (4 entries).
    pub builder_rva: u64,
    /// Header size before the inline color array. Inferred as four
    /// 24-byte strings (name/base/id/mode, the visitor key order).
    pub header_len: u64,
    /// Offset of the inline color array inside an entry; each color is
    /// a packed 4-byte RGBA value, `color_count` of them.
    pub colors_offset: u64,
    /// Number of inline colors per entry (matches the 752-entry mana
    /// palettes in the embedded JSON).
    pub color_count: u64,
    /// Byte offset of the mode/flag byte at the entry tail
    /// (read by every consumer next to the colors pointer).
    pub mode_flag_offset: u64,
    /// RVA of the embedded mana JSON blob in `.rdata` (parsed by the
    /// loader at init; the runtime source for token names/order).
    pub embedded_json_rva: u64,
    /// Length of the embedded mana JSON blob in bytes.
    pub embedded_json_len: u64,
}

impl ThemeRegistryLayout {
    /// Byte offset of entry `idx` inside the registry, if in range.
    pub fn entry_offset(&self, idx: u64) -> Option<u64> {
        if idx < self.entry_count {
            Some(idx * self.entry_stride)
        } else {
            None
        }
    }

    /// Byte offset of color `i` inside an entry, if in range.
    pub fn color_offset(&self, i: u64) -> Option<u64> {
        if i < self.color_count {
            Some(self.colors_offset + i * 4)
        } else {
            None
        }
    }
}

/// Verified theme-registry layout for `phoenix-2.0.101321`.
pub const PINNED_THEME_LAYOUT: ThemeRegistryLayout = ThemeRegistryLayout {
    registry_rva: 0x1c725e58,
    registry_len: 0x30a0,
    entry_stride: 0xc28,
    entry_count: 4,
    get_entry_rva: 0xc0555f3,
    loader_rva: 0xc054280,
    thunk_rva: 0xc0544d0,
    builder_rva: 0xd907284,
    header_len: 0x60,
    colors_offset: 0x60,
    color_count: 752,
    mode_flag_offset: 0xc24,
    embedded_json_rva: 0x15cb6fd0,
    embedded_json_len: 0x3693e,
};

impl KnownBuild {
    /// Theme-registry layout for this build, if one has been mapped.
    /// Only the pinned build has verified offsets.
    pub fn theme_layout(&self) -> Option<ThemeRegistryLayout> {
        if self.version == "phoenix-2.0.101321" {
            Some(PINNED_THEME_LAYOUT)
        } else {
            None
        }
    }
}

/// Binary layout for the user-settings page entry in the pinned build,
/// mapped in step 9 / re-verified in step 14 (see `docs/ARCHITECTURE.md`).
/// The wrapper is the sole entry point to the settings page renderer:
/// it supplies the `"user-settings"` element id and calls the render
/// function. Data only — consumed solely by the loader's opt-in,
/// log-only inline-hook spike after an exact fingerprint match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsHookLayout {
    /// RVA of the settings wrapper (`"user-settings"` element id, then
    /// calls `render_rva`). Size 0x33 in the pinned build.
    pub wrapper_rva: u64,
    /// RVA of the settings page render function.
    pub render_rva: u64,
    /// Offset of the wrapper's direct `call render_rva` instruction
    /// from the wrapper start.
    pub call_render_offset: u64,
}

/// Verified settings-hook layout for `phoenix-2.0.101321`.
pub const PINNED_SETTINGS_HOOK_LAYOUT: SettingsHookLayout = SettingsHookLayout {
    wrapper_rva: 0x3ae289,
    render_rva: 0x230dd7,
    call_render_offset: 0x25,
};

impl KnownBuild {
    /// Settings-hook layout for this build, if one has been mapped.
    pub fn settings_hook_layout(&self) -> Option<SettingsHookLayout> {
        if self.version == "phoenix-2.0.101321" {
            Some(PINNED_SETTINGS_HOOK_LAYOUT)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_build_matches_by_size_and_hash() {
        let by_exe = known_by_exe("Discord.exe", 502_441_400).expect("pinned build");
        assert_eq!(by_exe.version, "phoenix-2.0.101321");
        let by_hash = known_by_sha256(by_exe.exe_sha256).expect("hash matches");
        assert_eq!(by_hash, by_exe);
        assert!(known_by_sha256(&by_exe.exe_sha256.to_lowercase()).is_some());
        assert!(known_by_exe("Discord.exe", 1).is_none());
        assert!(known_by_exe("other.exe", 502_441_400).is_none());
        assert!(known_by_sha256("00:00").is_none());
    }

    #[test]
    fn pinned_theme_layout_is_self_consistent() {
        let build = known_by_exe("Discord.exe", 502_441_400).expect("pinned build");
        let layout = build.theme_layout().expect("pinned layout");
        // Registry arithmetic verified against the loader's copies.
        assert_eq!(
            layout.registry_len,
            layout.entry_stride * layout.entry_count
        );
        assert_eq!(layout.registry_len, 0x30a0);
        // Colors: header + 752 packed RGBA end at 0xc20; flag byte at
        // 0xc24 sits in the 8-byte tail before the next entry.
        assert_eq!(
            layout.colors_offset + layout.color_count * 4,
            layout.entry_stride - 8
        );
        assert!(layout.mode_flag_offset < layout.entry_stride);
        assert_eq!(layout.header_len, layout.colors_offset);
        // Bounds behavior.
        assert_eq!(layout.entry_offset(0), Some(0));
        assert_eq!(layout.entry_offset(3), Some(3 * 0xc28));
        assert_eq!(layout.entry_offset(4), None);
        assert_eq!(layout.color_offset(0), Some(0x60));
        assert_eq!(layout.color_offset(751), Some(0x60 + 751 * 4));
        assert_eq!(layout.color_offset(752), None);
        // Code RVAs must land in .text (RVA 0x1000, ~0x115f6000 bytes).
        for rva in [
            layout.get_entry_rva,
            layout.loader_rva,
            layout.thunk_rva,
            layout.builder_rva,
        ] {
            assert!(
                (0x1000..0x115f7000).contains(&rva),
                "code RVA {rva:#x} outside .text"
            );
        }
        // Registry static must land in .data (RVA 0x1c6c3000, writable).
        assert!((0x1c6c3000..0x1c78e000).contains(&layout.registry_rva));
        // Embedded JSON blob must fit inside .rdata
        // (RVA 0x115f7000 + 0xb0cbc84 bytes).
        assert!(layout.embedded_json_rva >= 0x115f7000);
        assert!(layout.embedded_json_rva + layout.embedded_json_len <= 0x115f7000 + 0xb0cbc84);
        assert_eq!(layout.embedded_json_len, 0x3693e);
    }

    #[test]
    fn pinned_settings_hook_layout_is_self_consistent() {
        let layout = PINNED_SETTINGS_HOOK_LAYOUT;
        let known = KNOWN_BUILDS[0].clone();
        assert_eq!(known.settings_hook_layout(), Some(layout));
        // Both RVAs inside .text (RVA 0x1000, raw size 0x115f6000).
        assert!((0x1000..0x115f7000).contains(&layout.wrapper_rva));
        assert!((0x1000..0x115f7000).contains(&layout.render_rva));
        assert!(layout.call_render_offset < 0x33);
        // Every other build gets no layout.
        let mut other = known;
        other.version = "phoenix-9.9.9".into();
        assert_eq!(other.settings_hook_layout(), None);
        assert_eq!(other.theme_layout(), None);
    }
}
