//! Located-hook status for the current Phoenix build.
//!
//! UI hooks are the fragile, per-build layer (see docs/ARCHITECTURE.md):
//! they must be located structurally for each Phoenix build SHA, and any
//! build without a locator set simply runs without UI features. That is
//! the "fail small" rule: an unknown build disables one feature and logs
//! why — it must never crash or slow the client.

use std::path::PathBuf;

/// Fingerprint of the host executable we were loaded into.
#[derive(Debug, Clone)]
pub struct BuildInfo {
    pub exe_name: String,
    pub exe_size: u64,
}

impl BuildInfo {
    pub fn current() -> BuildInfo {
        let exe: PathBuf = std::env::current_exe().unwrap_or_default();
        let exe_name = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<unknown>".to_string());
        let exe_size = std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
        BuildInfo { exe_name, exe_size }
    }

    pub fn describe(&self) -> String {
        format!("{} ({} bytes)", self.exe_name, self.exe_size)
    }
}

#[derive(Debug, Clone)]
pub enum HooksStatus {
    /// No locator set exists for this build yet (the v0.1 state).
    Unsupported { build: String, reason: &'static str },
    /// Locators matched; `feature` names what got hooked (future builds).
    Active { build: String, feature: &'static str },
}

pub fn status() -> HooksStatus {
    let build = BuildInfo::current().describe();
    HooksStatus::Unsupported {
        build,
        reason: "no structural locators built for this Phoenix build yet; \
                 Kryvcord runs in network-only mode (UI hooks are a no-op)",
    }
}
