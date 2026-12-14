//! Local theme definitions for Kryvcord.
//!
//! A theme is a JSON file in `<config_dir>/themes/*.json`:
//!
//! ```json
//! {
//!   "name": "midnight",
//!   "colors": { "background": "#10131a", "accent": "#5865f2" }
//! }
//! ```
//!
//! Color keys are lowercase identifiers (`[a-z0-9_-]`, starting with a
//! letter); values are `#RRGGBB` or `#RRGGBBAA` hex. Validation is strict
//! so a malformed file fails loudly at load/list time instead of silently
//! doing nothing in a future UI layer.
//!
//! IMPORTANT (v0.1 honesty): this module only stores, validates and
//! selects themes locally. Applying a theme to the Phoenix UI needs a
//! per-build GPUI locator in `kryvcord-loader`, which does not exist yet
//! for any build (see `kryvcord_loader::hooks`). Phoenix is GPUI-native:
//! there is no CSS/DOM to inject, and this format deliberately is not CSS.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config_dir;

/// One local theme: a name plus a palette of named colors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
}

/// Directory user theme files live in: `<config_dir>/themes`.
pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

/// A theme name is a safe identifier: 1–64 chars, lowercase ASCII
/// letters/digits/`-`/`_`, starting with a letter. This keeps names
/// usable as file stems without path traversal (`../x` is rejected).
pub fn is_valid_theme_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn is_valid_color_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 48
        && key.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn is_valid_hex_color(value: &str) -> bool {
    let hex = value.strip_prefix('#').unwrap_or("");
    (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

impl Theme {
    /// Construct and validate a theme, refusing bad names/colors.
    pub fn new(name: impl Into<String>, colors: BTreeMap<String, String>) -> Result<Theme, String> {
        let theme = Theme {
            name: name.into(),
            colors,
        };
        theme.validate()?;
        Ok(theme)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !is_valid_theme_name(&self.name) {
            return Err(format!(
                "invalid theme name {:?}: use 1-64 chars, lowercase letters/digits/-/_ , starting with a letter",
                self.name
            ));
        }
        for (key, value) in &self.colors {
            if !is_valid_color_key(key) {
                return Err(format!(
                    "invalid color key {key:?} in theme {:?}",
                    self.name
                ));
            }
            if !is_valid_hex_color(value) {
                return Err(format!(
                    "invalid color value {value:?} for {key:?} in theme {:?}: expected #RRGGBB or #RRGGBBAA",
                    self.name
                ));
            }
        }
        Ok(())
    }

    /// Load and validate a theme from a JSON file.
    pub fn load(path: &Path) -> Result<Theme, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        let theme: Theme =
            serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))?;
        theme.validate()?;
        Ok(theme)
    }
}

/// Themes shipped with Kryvcord. `default` is intentionally empty
/// (meaning: no overrides). These are data only in v0.1 — see module docs.
pub fn builtin_themes() -> Vec<Theme> {
    let palette = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    vec![
        Theme {
            name: "default".to_string(),
            colors: BTreeMap::new(),
        },
        Theme {
            name: "midnight".to_string(),
            colors: palette(&[
                ("background", "#10131a"),
                ("surface", "#171c26"),
                ("foreground", "#e8ebf2"),
                ("accent", "#5865f2"),
            ]),
        },
        Theme {
            name: "contrast".to_string(),
            colors: palette(&[
                ("background", "#000000"),
                ("surface", "#0a0a0a"),
                ("foreground", "#ffffff"),
                ("accent", "#ffd23f"),
            ]),
        },
    ]
}

/// Look up a built-in theme by name.
pub fn builtin_theme(name: &str) -> Option<Theme> {
    builtin_themes().into_iter().find(|t| t.name == name)
}

/// List `*.json` theme files in `dir` (sorted by path). A missing
/// directory is an empty list, not an error.
pub fn theme_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    files
}

/// Resolve a theme by name: built-in first, then `<dir>/<name>.json`.
/// The file, if present, must load and validate.
pub fn find_theme(dir: &Path, name: &str) -> Result<Option<Theme>, String> {
    if !is_valid_theme_name(name) {
        return Err(format!("invalid theme name {name:?}"));
    }
    if let Some(theme) = builtin_theme(name) {
        return Ok(Some(theme));
    }
    let path = dir.join(format!("{name}.json"));
    if path.exists() {
        return Theme::load(&path).map(Some);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn palette(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn valid_theme_loads_from_json() {
        let dir = std::env::temp_dir().join(format!("kryvcord-theme-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mine.json");
        std::fs::write(
            &path,
            r##"{"name":"mine","colors":{"background":"#10131a","accent":"#5865f2cc"}}"##,
        )
        .unwrap();
        let theme = Theme::load(&path).unwrap();
        assert_eq!(theme.name, "mine");
        assert_eq!(
            theme.colors.get("background").map(String::as_str),
            Some("#10131a")
        );
        assert_eq!(theme_files(&dir), vec![path.clone()]);
        let found = find_theme(&dir, "mine").unwrap().unwrap();
        assert_eq!(found, theme);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_themes_are_rejected() {
        // Bad hex, bad key, bad names (incl. traversal) all fail.
        assert!(Theme::new("ok", palette(&[("accent", "blue")])).is_err());
        assert!(Theme::new("ok", palette(&[("accent", "#12345")])).is_err());
        assert!(Theme::new("ok", palette(&[("Accent", "#123456")])).is_err());
        assert!(Theme::new("", BTreeMap::new()).is_err());
        assert!(Theme::new("../evil", BTreeMap::new()).is_err());
        assert!(Theme::new("HasCaps", BTreeMap::new()).is_err());
        assert!(find_theme(Path::new("/nonexistent"), "../evil").is_err());
        assert!(Theme::new("ok-name_1", palette(&[("bg-1", "#AABBCC")])).is_ok());
    }

    #[test]
    fn builtins_validate_and_default_is_empty() {
        for theme in builtin_themes() {
            theme.validate().unwrap();
        }
        assert_eq!(builtin_theme("default").unwrap().colors.len(), 0);
        assert!(builtin_theme("nope").is_none());
    }

    #[test]
    fn config_theme_field_defaults_for_old_files() {
        // Old config.json without `theme` must still load.
        let old: crate::Config = serde_json::from_str("{}").unwrap();
        assert_eq!(old.theme, None);
        let cfg = crate::Config {
            theme: Some("midnight".to_string()),
            ..Default::default()
        };
        let text = serde_json::to_string(&cfg).unwrap();
        let back: crate::Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.theme.as_deref(), Some("midnight"));
        assert_eq!(json!({"theme": "midnight"})["theme"], "midnight");
    }
}
