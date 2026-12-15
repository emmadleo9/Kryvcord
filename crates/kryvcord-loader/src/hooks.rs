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

    /// Known/pinned Phoenix build matching this exe by name + size, if
    /// any. Cheap candidate check only — `kryvcord doctor` prints the
    /// authoritative SHA-256.
    pub fn pinned(&self) -> Option<&'static kryvcord_core::builds::KnownBuild> {
        kryvcord_core::builds::known_by_exe(&self.exe_name, self.exe_size)
    }
}

#[derive(Debug, Clone)]
pub enum HooksStatus {
    /// No locator set exists for this build yet.
    Unsupported { build: String, reason: &'static str },
    /// Locators matched; `features` lists what got hooked.
    Active {
        build: String,
        features: Vec<&'static str>,
    },
}

const UNKNOWN_REASON: &str = "no structural locators built for this Phoenix build yet; \
                  Kryvcord runs in network-only mode (UI hooks are a no-op)";

pub fn status() -> HooksStatus {
    status_for(&BuildInfo::current())
}

pub fn status_for(build: &BuildInfo) -> HooksStatus {
    let label = build.describe();
    if let Some(pinned) = build.pinned() {
        let mut features = Vec::new();
        if pinned.theme_layout().is_some() {
            features.push("theme-registry");
        }
        if pinned.settings_hook_layout().is_some() {
            features.push("settings-wrapper");
        }
        if features.is_empty() {
            HooksStatus::Unsupported {
                build: label,
                reason: "pinned build recognized but no structural locators mapped",
            }
        } else {
            HooksStatus::Active {
                build: label,
                features,
            }
        }
    } else {
        HooksStatus::Unsupported {
            build: label,
            reason: UNKNOWN_REASON,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_build_is_recognized_with_active_features() {
        let pinned = BuildInfo {
            exe_name: "Discord.exe".to_string(),
            exe_size: 502_441_400,
        };
        assert_eq!(
            pinned.pinned().map(|b| b.version),
            Some("phoenix-2.0.101321")
        );
        match status_for(&pinned) {
            HooksStatus::Active { features, .. } => {
                assert!(
                    features.contains(&"theme-registry"),
                    "features: {features:?}"
                );
                assert!(
                    features.contains(&"settings-wrapper"),
                    "features: {features:?}"
                );
            }
            other => panic!("expected Active with features, got {other:?}"),
        }

        let unknown = BuildInfo {
            exe_name: "Discord.exe".to_string(),
            exe_size: 123,
        };
        assert!(unknown.pinned().is_none());
        assert!(matches!(
            status_for(&unknown),
            HooksStatus::Unsupported { .. }
        ));
    }
}
