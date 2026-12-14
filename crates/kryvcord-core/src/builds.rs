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
}
