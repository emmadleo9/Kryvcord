//! Local theme definitions for Kryvcord.
//!
//! A theme is a JSON file in `<config_dir>/themes/*.json`. The format is
//! aligned with Phoenix's own mana theme tokens (embedded
//! `mana-gpui-tokens` `themes.rs` file, located by `kryvcord probe`):
//! a file may be a single theme object (Kryvcord's original format) or a
//! mana-style wrapper `{ "themes": [ … ] }`.
//!
//! ```json
//! {
//!   "name": "Midnight",
//!   "id": "midnight",
//!   "mode": "dark",
//!   "colors": { "background": "#10131a", "accent": "#5865f2" },
//!   "shadows": { "elevation-low": [ { "x": 0.0, "y": 1.0, "blur": 0.0,
//!                                     "spread": 0.0, "hsla": [0.0, 0.0, 0.0, 0.2] } ] },
//!   "high_contrast": { "text-default": "#ffffff" }
//! }
//! ```
//!
//! `name` is a display name (any printable text, mana uses e.g. "Dark");
//! `id` is the lowercase identifier used for selection (`name` is the
//! fallback when `id` is absent, which keeps pre-mana files working).
//! `mode` is `"dark"` or `"light"`; `base` optionally names another
//! theme id to inherit from (accepted by mana's parser field list).
//! Color keys are lowercase identifiers (`[a-z0-9_-]`, starting with a
//! letter); values are `#RRGGBB` or `#RRGGBBAA` hex (mana uses 8-digit).
//! `shadows` values mirror mana: lists of `{x, y, blur, spread, hsla}`
//! with `hsla` normalized components in `0.0..=1.0`. Validation is strict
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

/// One shadow layer, mirroring mana's shadow entries.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Shadow {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub blur: f64,
    #[serde(default)]
    pub spread: f64,
    #[serde(default)]
    pub hsla: [f64; 4],
}

/// One local theme (mana-aligned; see module docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    /// Display name (mana: e.g. `"Dark"`). Old Kryvcord files use the
    /// selection identifier here; both still work via [`Theme::matches`].
    pub name: String,
    /// Mana selection id (e.g. `"dark"`). Absent in pre-mana files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Optional base theme id (mana parser accepts `base`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// `"dark"` or `"light"` when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shadows: BTreeMap<String, Vec<Shadow>>,
    /// High-contrast color overrides (mana: a palette, not a flag).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub high_contrast: BTreeMap<String, String>,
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

fn is_valid_display_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| !c.is_control() && c != '/' && c != '\\')
}

fn validate_palette(
    palette: &BTreeMap<String, String>,
    field: &str,
    theme_name: &str,
) -> Result<(), String> {
    for (key, value) in palette {
        if !is_valid_color_key(key) {
            return Err(format!(
                "invalid {field} key {key:?} in theme {theme_name:?}"
            ));
        }
        if !is_valid_hex_color(value) {
            return Err(format!(
                "invalid {field} value {value:?} for {key:?} in theme {theme_name:?}: expected #RRGGBB or #RRGGBBAA"
            ));
        }
    }
    Ok(())
}

impl Theme {
    /// Construct and validate a simple theme (pre-mana shape: name+colors).
    pub fn new(name: impl Into<String>, colors: BTreeMap<String, String>) -> Result<Theme, String> {
        let theme = Theme {
            name: name.into(),
            id: None,
            base: None,
            mode: None,
            colors,
            shadows: BTreeMap::new(),
            high_contrast: BTreeMap::new(),
        };
        theme.validate()?;
        Ok(theme)
    }

    /// Selection id: mana `id` if present, else the (old-style) name.
    pub fn effective_id(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }

    /// Does a user-supplied selection string refer to this theme?
    pub fn matches(&self, query: &str) -> bool {
        query == self.name || query == self.effective_id()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !is_valid_display_name(&self.name) {
            return Err(format!(
                "invalid theme name {:?}: use 1-64 printable chars, no path separators",
                self.name
            ));
        }
        if let Some(id) = &self.id {
            if !is_valid_theme_name(id) {
                return Err(format!(
                    "invalid theme id {id:?} in theme {:?}: use 1-64 chars, lowercase letters/digits/-/_ , starting with a letter",
                    self.name
                ));
            }
        }
        if let Some(base) = &self.base {
            if !is_valid_theme_name(base) {
                return Err(format!(
                    "invalid base theme id {base:?} in theme {:?}",
                    self.name
                ));
            }
        }
        if let Some(mode) = &self.mode {
            if mode != "dark" && mode != "light" {
                return Err(format!(
                    "invalid mode {mode:?} in theme {:?}: expected \"dark\" or \"light\"",
                    self.name
                ));
            }
        }
        validate_palette(&self.colors, "color", &self.name)?;
        validate_palette(&self.high_contrast, "high_contrast color", &self.name)?;
        for (key, layers) in &self.shadows {
            if !is_valid_color_key(key) {
                return Err(format!(
                    "invalid shadow key {key:?} in theme {:?}",
                    self.name
                ));
            }
            for layer in layers {
                let bad = ![layer.x, layer.y, layer.blur, layer.spread]
                    .iter()
                    .all(|v| v.is_finite())
                    || layer
                        .hsla
                        .iter()
                        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v));
                if bad {
                    return Err(format!(
                        "invalid shadow {key:?} in theme {:?}: geometry must be finite, hsla components in 0.0..=1.0",
                        self.name
                    ));
                }
            }
        }
        Ok(())
    }

    /// Load and validate a theme from a JSON file containing exactly one
    /// theme (single object, or a mana wrapper with one entry).
    pub fn load(path: &Path) -> Result<Theme, String> {
        let themes = Theme::load_many(path)?;
        if themes.len() == 1 {
            Ok(themes.into_iter().next().expect("len checked"))
        } else {
            Err(format!(
                "{} contains {} themes; expected exactly one (use load_many)",
                path.display(),
                themes.len()
            ))
        }
    }

    /// Load every theme in a JSON file: either a single theme object
    /// (Kryvcord original) or a mana-style `{ "themes": [ … ] }` wrapper.
    pub fn load_many(path: &Path) -> Result<Vec<Theme>, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))?;
        let themes: Vec<Theme> = if let Some(arr) = value.get("themes") {
            serde_json::from_value(arr.clone())
                .map_err(|e| format!("parsing themes in {}: {e}", path.display()))?
        } else {
            vec![serde_json::from_value(value)
                .map_err(|e| format!("parsing {}: {e}", path.display()))?]
        };
        for theme in &themes {
            theme.validate()?;
        }
        Ok(themes)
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
            id: Some("default".to_string()),
            base: None,
            mode: None,
            colors: BTreeMap::new(),
            shadows: BTreeMap::new(),
            high_contrast: BTreeMap::new(),
        },
        Theme {
            name: "midnight".to_string(),
            id: Some("midnight".to_string()),
            base: None,
            mode: Some("dark".to_string()),
            colors: palette(&[
                ("background", "#10131a"),
                ("surface", "#171c26"),
                ("foreground", "#e8ebf2"),
                ("accent", "#5865f2"),
            ]),
            shadows: BTreeMap::new(),
            high_contrast: BTreeMap::new(),
        },
        Theme {
            name: "contrast".to_string(),
            id: Some("contrast".to_string()),
            base: None,
            mode: Some("dark".to_string()),
            colors: palette(&[
                ("background", "#000000"),
                ("surface", "#0a0a0a"),
                ("foreground", "#ffffff"),
                ("accent", "#ffd23f"),
            ]),
            shadows: BTreeMap::new(),
            high_contrast: palette(&[("text-default", "#ffffff")]),
        },
    ]
}

/// Look up a built-in theme by name or id.
pub fn builtin_theme(name: &str) -> Option<Theme> {
    builtin_themes().into_iter().find(|t| t.matches(name))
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

/// Resolve a theme by name/id: built-in first, then
/// `<dir>/<name>.json` (only for identifier-safe names), then a scan of
/// every theme file in `dir` (finds mana wrapper files whose entries
/// have their own ids, e.g. `themes.json` containing id `"dark"`).
/// A matched file must load and validate.
pub fn find_theme(dir: &Path, name: &str) -> Result<Option<Theme>, String> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.chars().any(|c| c.is_control())
    {
        return Err(format!("invalid theme name {name:?}"));
    }
    if let Some(theme) = builtin_theme(name) {
        return Ok(Some(theme));
    }
    let mut stem_path = None;
    if is_valid_theme_name(name) {
        let path = dir.join(format!("{name}.json"));
        if path.exists() {
            stem_path = Some(path);
        }
    }
    if let Some(path) = &stem_path {
        let themes = Theme::load_many(path)?;
        if let Some(found) = themes.iter().find(|t| t.matches(name)) {
            return Ok(Some(found.clone()));
        }
        if themes.len() == 1 {
            // Old behaviour: <stem>.json is that theme's file, whatever
            // display name it declares.
            return Ok(Some(themes.into_iter().next().expect("len checked")));
        }
    }
    for path in theme_files(dir) {
        if Some(&path) == stem_path.as_ref() {
            continue;
        }
        if let Ok(themes) = Theme::load_many(&path) {
            if let Some(found) = themes.into_iter().find(|t| t.matches(name)) {
                return Ok(Some(found));
            }
        }
    }
    Ok(None)
}

/// Parse a BetterDiscord/Vencord `.theme.css` file into a Kryvcord theme.
///
/// v0.1 scope (deliberately narrow, fail-loud): only `--var: <color>`
/// declarations inside `:root` / `.theme-dark` blocks become colors
/// (`.theme-light` is used only when neither of those yields any).
/// Accepted values: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r,g,b)` and
/// `rgba(r,g,b,a)` with integer components. Everything else (urls,
/// `var()` references, gradients, non-color vars, all non-variable CSS
/// rules) is skipped — Phoenix has no CSS engine to apply it with.
///
/// The display name comes from the BetterDiscord meta comment
/// (`@name …`) when present, else `fallback_name` (usually the file
/// stem). The id is a slug of the display name. `mode` is `"dark"` when
/// a `.theme-dark` block exists, `"light"` for `.theme-light`-only
/// files, otherwise absent.
pub fn parse_css_theme(css: &str, fallback_name: &str) -> Result<Theme, String> {
    let display_name = css_meta_name(css).unwrap_or_else(|| fallback_name.trim().to_string());
    if display_name.is_empty() {
        return Err("theme has no name (@name meta tag or file name)".to_string());
    }
    let clean = strip_css_comments(css);
    let mut colors: BTreeMap<String, String> = BTreeMap::new();
    let mut light_colors: BTreeMap<String, String> = BTreeMap::new();
    let mut saw_dark = false;
    let mut saw_light = false;
    for (selector, body) in css_blocks(&clean) {
        let selector = selector.to_ascii_lowercase();
        let is_root = selector.contains(":root");
        let is_dark = selector.contains(".theme-dark");
        let is_light = selector.contains(".theme-light");
        saw_dark |= is_dark;
        saw_light |= is_light;
        if is_light && !is_dark && !is_root {
            collect_css_vars(body, &mut light_colors);
        } else if is_root || is_dark {
            collect_css_vars(body, &mut colors);
        }
    }
    if colors.is_empty() {
        colors = light_colors;
    }
    if colors.is_empty() {
        return Err(
            "no color variables found (expected `--name: #rrggbb` inside :root or .theme-dark)"
                .to_string(),
        );
    }
    let mode = if saw_dark {
        Some("dark".to_string())
    } else if saw_light {
        Some("light".to_string())
    } else {
        None
    };
    let theme = Theme {
        name: display_name.clone(),
        id: Some(slugify_theme_id(&display_name)),
        base: None,
        mode,
        colors,
        shadows: BTreeMap::new(),
        high_contrast: BTreeMap::new(),
    };
    theme.validate()?;
    Ok(theme)
}

fn css_meta_name(css: &str) -> Option<String> {
    for line in css.lines() {
        let line = line
            .trim()
            .trim_start_matches('/')
            .trim_start_matches('*')
            .trim();
        let mut parts = line.splitn(2, char::is_whitespace);
        if parts.next() == Some("@name") {
            if let Some(rest) = parts.next() {
                let name = rest.trim().trim_end_matches("*/").trim().to_string();
                if !name.is_empty() {
                    return Some(name);
                }
            }
        }
    }
    None
}

fn slugify_theme_id(display_name: &str) -> String {
    let mut slug: String = display_name
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    while slug.starts_with('-') {
        slug.remove(0);
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug.truncate(64);
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "theme".to_string()
    } else if !slug.as_bytes()[0].is_ascii_lowercase() {
        format!("theme-{slug}")
    } else {
        slug
    }
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut prev = '\0';
            for c2 in chars.by_ref() {
                if prev == '*' && c2 == '/' {
                    break;
                }
                prev = c2;
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// `(selector, body)` for each top-level `selector { body }` block.
/// Bodies are not expected to nest (true for variable blocks).
fn css_blocks(css: &str) -> Vec<(&str, &str)> {
    let mut blocks = Vec::new();
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selector = rest[..open].trim();
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        blocks.push((selector, &after[..close]));
        rest = &after[close + 1..];
    }
    blocks
}

fn collect_css_vars(body: &str, colors: &mut BTreeMap<String, String>) {
    for declaration in body.split(';') {
        let Some((key, value)) = declaration.split_once(':') else {
            continue;
        };
        let Some(key) = key.trim().strip_prefix("--") else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if !is_valid_color_key(&key) {
            continue;
        }
        if let Some(hex) = parse_css_color(value.trim()) {
            colors.insert(key, hex);
        }
    }
}

fn parse_css_color(value: &str) -> Option<String> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let hex = hex.trim();
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 => {
                let hex = hex.to_ascii_lowercase();
                Some(format!(
                    "#{}{}{}",
                    hex[0..1].repeat(2),
                    hex[1..2].repeat(2),
                    hex[2..3].repeat(2)
                ))
            }
            6 | 8 => Some(format!("#{hex}").to_ascii_lowercase()),
            _ => None,
        };
    }
    let lower = value.to_ascii_lowercase();
    let inner = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))?
        .trim_end_matches(')');
    let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (i, part) in parts[..3].iter().enumerate() {
        rgb[i] = part.parse::<u8>().ok()?;
    }
    let alpha = if parts.len() == 4 {
        let a: f32 = parts[3].parse().ok()?;
        if !(0.0..=1.0).contains(&a) {
            return None;
        }
        (a * 255.0).round() as u8
    } else {
        255
    };
    if parts.len() == 4 {
        Some(format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            rgb[0], rgb[1], rgb[2], alpha
        ))
    } else {
        Some(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
    }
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
        // Display names may contain capitals (mana uses e.g. "Dark")…
        assert!(Theme::new("HasCaps", BTreeMap::new()).is_ok());
        assert!(find_theme(Path::new("/nonexistent"), "../evil").is_err());
        assert!(Theme::new("ok-name_1", palette(&[("bg-1", "#AABBCC")])).is_ok());
    }

    #[test]
    fn mana_style_file_loads() {
        // Mirrors the embedded mana themes.json structure from the pinned
        // Phoenix build (top-level name/author/url/generated + themes[]).
        let dir = std::env::temp_dir().join(format!("kryvcord-mana-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("themes.json");
        std::fs::write(
            &path,
            r##"{
              "name": "Mana", "author": "Discord",
              "url": "discord_common/js/packages/tokens",
              "generated": "mana-gpui/tools/gen_tokens.py; do not edit",
              "themes": [{
                "name": "Dark", "id": "dark", "mode": "dark",
                "colors": {"ansi-black": "#000000ff", "text-default": "#f2f3f5ff"},
                "shadows": {"elevation-low": [{"x": 0.0, "y": 1.0, "blur": 0.0, "spread": 0.0, "hsla": [0.0, 0.0, 0.0, 0.2]}]},
                "high_contrast": {"ansi-blue": "#66a5f3ff"}
              }]
            }"##,
        )
        .unwrap();
        let themes = Theme::load_many(&path).unwrap();
        assert_eq!(themes.len(), 1);
        let dark = &themes[0];
        assert_eq!(dark.name, "Dark");
        assert_eq!(dark.effective_id(), "dark");
        assert_eq!(dark.mode.as_deref(), Some("dark"));
        assert_eq!(dark.colors.len(), 2);
        assert_eq!(dark.shadows["elevation-low"][0].hsla, [0.0, 0.0, 0.0, 0.2]);
        assert_eq!(
            dark.high_contrast.get("ansi-blue").map(String::as_str),
            Some("#66a5f3ff")
        );
        // Resolvable by id from a wrapper file whose stem differs.
        let found = find_theme(&dir, "dark").unwrap().expect("mana theme by id");
        assert_eq!(found.name, "Dark");
        // Bad mode / out-of-range hsla are rejected.
        let bad_mode: Theme =
            serde_json::from_str(r#"{"name":"X","id":"x","mode":"sepia"}"#).unwrap();
        assert!(bad_mode.validate().is_err());
        let bad_shadow: Theme = serde_json::from_str(
            r#"{"name":"X","shadows":{"s":[{"x":0.0,"y":0.0,"blur":0.0,"spread":0.0,"hsla":[0.0,0.0,0.0,1.5]}]}}"#,
        )
        .unwrap();
        assert!(bad_shadow.validate().is_err());
        // Old pre-mana single-theme files still load, id falls back to name.
        assert_eq!(
            Theme::new("mine", palette(&[])).unwrap().effective_id(),
            "mine"
        );
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn css_import_basic_root_and_meta_name() {
        let css = r##"/**
 * @name Midnight Custom
 * @author someone
 */
@import url("https://example.com/x.css");
:root {
  --background-primary: #10131A;
  --accent: #5865f2;
  --bg-image: url(https://example.com/bg.png);
  --text-normal: var(--accent);
  --1bad: #ffffff;
}
body { background: url(https://example.com/bg.png); }
"##;
        let theme = parse_css_theme(css, "file-stem").unwrap();
        assert_eq!(theme.name, "Midnight Custom");
        assert_eq!(theme.effective_id(), "midnight-custom");
        assert_eq!(theme.mode, None);
        assert_eq!(theme.colors.len(), 2);
        assert_eq!(
            theme.colors.get("background-primary").map(String::as_str),
            Some("#10131a")
        );
        assert_eq!(
            theme.colors.get("accent").map(String::as_str),
            Some("#5865f2")
        );
        theme.validate().unwrap();
    }

    #[test]
    fn css_import_expands_hex_and_converts_rgb() {
        let css = ".theme-dark { --short: #Ab3; --full: #AABBCCDD; --rgb: rgb(16, 19, 26); --rgba: rgba(88, 101, 242, 0.5); }";
        let theme = parse_css_theme(css, "x").unwrap();
        assert_eq!(theme.mode.as_deref(), Some("dark"));
        assert_eq!(
            theme.colors.get("short").map(String::as_str),
            Some("#aabb33")
        );
        assert_eq!(
            theme.colors.get("full").map(String::as_str),
            Some("#aabbccdd")
        );
        assert_eq!(theme.colors.get("rgb").map(String::as_str), Some("#10131a"));
        // 0.5 * 255 = 127.5 -> rounds to 128 (0x80).
        assert_eq!(
            theme.colors.get("rgba").map(String::as_str),
            Some("#5865f280")
        );
    }

    #[test]
    fn css_import_dark_wins_over_light_and_light_is_fallback() {
        let css = ":root { --a: #111111; } .theme-light { --a: #eeeeee; --b: #dddddd; } .theme-dark { --a: #222222; }";
        let theme = parse_css_theme(css, "x").unwrap();
        assert_eq!(theme.mode.as_deref(), Some("dark"));
        assert_eq!(theme.colors.get("a").map(String::as_str), Some("#222222"));
        assert!(!theme.colors.contains_key("b"));

        let light_only = ".theme-light { --a: #eeeeee; }";
        let theme = parse_css_theme(light_only, "x").unwrap();
        assert_eq!(theme.mode.as_deref(), Some("light"));
        assert_eq!(theme.colors.get("a").map(String::as_str), Some("#eeeeee"));
    }

    #[test]
    fn css_import_no_colors_is_error() {
        assert!(parse_css_theme("body { color: red; }", "x").is_err());
        assert!(parse_css_theme(":root { --a: var(--b); --c: url(x.png); }", "x").is_err());
        assert!(parse_css_theme("", "").is_err());
    }

    #[test]
    fn css_import_slugifies_id() {
        let css = "/** @name 9 Lives: Déjà Vu! */\n:root { --a: #000000; }";
        let theme = parse_css_theme(css, "fallback").unwrap();
        assert_eq!(theme.name, "9 Lives: Déjà Vu!");
        assert!(theme.effective_id().starts_with("theme-9-lives"));
        assert!(is_valid_theme_name(theme.effective_id()));
        // Fallback name used when no @name meta tag.
        let theme = parse_css_theme(":root { --a: #000000; }", "My Theme").unwrap();
        assert_eq!(theme.effective_id(), "my-theme");
    }
}
