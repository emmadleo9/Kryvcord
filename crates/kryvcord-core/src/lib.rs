//! Kryvcord core: the plugin registry, dispatch chain and persistence.
//!
//! The registry owns every loaded plugin plus the on-disk config
//! (enabled set, per-plugin settings, per-plugin KV store). Transports
//! (proxy, loader) feed it [`Event`]s and act on the returned [`Outcome`].
//!
//! Dispatch semantics, in registration order:
//! `Pass` → next plugin · `Changed(v)` → replace payload, next plugin ·
//! `Drop` → stop, event swallowed · `Reply` → stop, answered locally.
//! A plugin is only called for event kinds it both `wants` and declared
//! as a [`Permission`] in its manifest.

pub mod builds;
pub mod locator;
pub mod theme;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use kryvcord_api::{Event, Host, Manifest, Plugin, Verdict};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// On-disk configuration (`config.json` in the Kryvcord data dir).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    /// Plugin ids the user has explicitly enabled/disabled. A plugin with
    /// no entry here falls back to its manifest default.
    #[serde(default)]
    pub enabled: HashMap<String, bool>,
    /// Per-plugin user settings: `settings[plugin_id][key]`.
    #[serde(default)]
    pub settings: HashMap<String, HashMap<String, Value>>,
    /// Per-plugin persistent KV store: `kv[plugin_id][key]`.
    #[serde(default)]
    pub kv: HashMap<String, HashMap<String, Value>>,
    /// Selected local theme name (see [`theme`]). Stored locally only in
    /// v0.1: applying it to the Phoenix UI needs a GPUI locator that does
    /// not exist yet, so this currently has no visible effect.
    #[serde(default)]
    pub theme: Option<String>,
}

impl Config {
    pub fn load(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        // Write-then-rename so a crash mid-save never corrupts the config.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn is_enabled(&self, manifest: &Manifest) -> bool {
        self.enabled
            .get(&manifest.id)
            .copied()
            .unwrap_or(manifest.enabled_by_default)
    }
}

/// Result of running an event through the whole chain.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub verdict: Verdict,
    /// Notifications raised by plugins during dispatch (title, body).
    pub notifications: Vec<(String, String)>,
}

impl Outcome {
    pub fn changed(&self) -> Option<&Value> {
        match &self.verdict {
            Verdict::Changed(v) => Some(v),
            _ => None,
        }
    }
    pub fn is_drop(&self) -> bool {
        matches!(self.verdict, Verdict::Drop)
    }
    pub fn reply(&self) -> Option<(u16, Option<&Value>)> {
        match &self.verdict {
            Verdict::Reply { status, body } => Some((*status, body.as_ref())),
            _ => None,
        }
    }
}

/// Host implementation handed to one plugin call at a time.
struct ScopedHost<'a> {
    config: &'a mut Config,
    plugin_id: String,
    notifications: &'a mut Vec<(String, String)>,
}

impl Host for ScopedHost<'_> {
    fn setting(&self, key: &str) -> Option<Value> {
        self.config
            .settings
            .get(&self.plugin_id)?
            .get(key)
            .cloned()
    }
    fn kv_get(&self, key: &str) -> Option<Value> {
        self.config.kv.get(&self.plugin_id)?.get(key).cloned()
    }
    fn kv_set(&mut self, key: &str, value: Value) {
        self.config
            .kv
            .entry(self.plugin_id.clone())
            .or_default()
            .insert(key.to_string(), value);
    }
    fn notify(&mut self, title: &str, body: &str) {
        self.notifications.push((title.to_string(), body.to_string()));
    }
    fn log(&mut self, message: &str) {
        eprintln!("[kryvcord:{}] {}", self.plugin_id, message);
    }
}

/// The plugin registry. Not `Sync`-friendly by design: transports wrap it
/// in a `Mutex` and dispatch serially (event order must be preserved).
pub struct Registry {
    config: Config,
    plugins: Vec<Box<dyn Plugin>>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::new(Config::default())
    }
}

impl Registry {
    pub fn new(config: Config) -> Registry {
        Registry {
            config,
            plugins: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> Registry {
        Registry::new(Config::load(path))
    }

    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }

    pub fn register(&mut self, plugin: Box<dyn Plugin>) {
        self.plugins.push(plugin);
    }

    pub fn manifests(&self) -> Vec<&Manifest> {
        self.plugins.iter().map(|p| p.manifest()).collect()
    }

    pub fn is_enabled(&self, plugin_id: &str) -> Option<bool> {
        self.plugins
            .iter()
            .find(|p| p.manifest().id == plugin_id)
            .map(|p| self.config.is_enabled(p.manifest()))
    }

    pub fn set_enabled(&mut self, plugin_id: &str, enabled: bool) -> bool {
        if self
            .plugins
            .iter()
            .any(|p| p.manifest().id == plugin_id)
        {
            self.config.enabled.insert(plugin_id.to_string(), enabled);
            true
        } else {
            false
        }
    }

    /// Run `event` through every enabled, subscribed plugin.
    pub fn dispatch(&mut self, event: &Event) -> Outcome {
        // Take the config out so plugins (self.plugins) and the per-call
        // ScopedHost (which needs &mut Config) can coexist.
        let mut config = std::mem::take(&mut self.config);
        let mut notifications: Vec<(String, String)> = Vec::new();
        // Defense in depth: no transport may hand a plugin a credential.
        // Plugins only ever see the sanitized clone; Pass verdicts let
        // transports forward the original bytes upstream.
        let mut current = event.clone().sanitized();
        let mut final_verdict = Verdict::Pass;
        let mut modified = false;

        'outer: for plugin in self.plugins.iter_mut() {
            let manifest = plugin.manifest();
            if !config.is_enabled(manifest) {
                continue;
            }
            let kind = current.kind();
            if !plugin.wants(kind) || !manifest.allows(kind) {
                continue;
            }
            let plugin_id = manifest.id.clone();
            let verdict = {
                let mut host = ScopedHost {
                    config: &mut config,
                    plugin_id: plugin_id.clone(),
                    notifications: &mut notifications,
                };
                // A panicking plugin must never break traffic flow:
                // degrade it to Pass.
                let mut plugin_ref =
                    std::panic::AssertUnwindSafe(&mut **plugin);
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    plugin_ref.on_event(&mut host, &current)
                })) {
                    Ok(v) => v,
                    Err(_) => {
                        eprintln!(
                            "[kryvcord] plugin {} panicked; treating as Pass",
                            plugin_id
                        );
                        Verdict::Pass
                    }
                }
            };
            match verdict {
                Verdict::Pass => {}
                Verdict::Changed(value) => {
                    current = current.with_payload(value);
                    modified = true;
                }
                Verdict::Drop => {
                    final_verdict = Verdict::Drop;
                    break 'outer;
                }
                reply @ Verdict::Reply { .. } => {
                    final_verdict = reply;
                    break 'outer;
                }
            }
        }

        self.config = config;
        if modified && final_verdict == Verdict::Pass {
            if let Some(payload) = current.payload().cloned() {
                final_verdict = Verdict::Changed(payload);
            }
        }
        Outcome {
            verdict: final_verdict,
            notifications,
        }
    }
}

/// Kryvcord data directory:
/// `$KRYVCORD_HOME` → `%LOCALAPPDATA%\Kryvcord` (Windows) →
/// `$XDG_CONFIG_HOME/kryvcord` or `~/.config/kryvcord` (other).
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("KRYVCORD_HOME") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if cfg!(windows) && !local.is_empty() {
            return PathBuf::from(local).join("Kryvcord");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("kryvcord");
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".config/kryvcord")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kryvcord_api::{Manifest, Permission};
    use serde_json::json;

    struct Bump;
    impl Plugin for Bump {
        fn manifest(&self) -> &Manifest {
            // Leaked once for the test; fine in tests.
            Box::leak(Box::new(
                Manifest::new(
                    "bump",
                    "Bump",
                    "test",
                    "0",
                    "test",
                    vec![Permission::GatewayDispatch],
                )
                .enabled(),
            ))
        }
        fn on_event(&mut self, _h: &mut dyn Host, e: &Event) -> Verdict {
            let mut p = e.payload().unwrap().clone();
            p["n"] = json!(p["n"].as_i64().unwrap_or(0) + 1);
            Verdict::Changed(p)
        }
    }

    struct Dropper;
    impl Plugin for Dropper {
        fn manifest(&self) -> &Manifest {
            Box::leak(Box::new(
                Manifest::new(
                    "dropper",
                    "Dropper",
                    "test",
                    "0",
                    "test",
                    vec![Permission::GatewayDispatch],
                )
                .enabled(),
            ))
        }
        fn on_event(&mut self, _h: &mut dyn Host, _e: &Event) -> Verdict {
            Verdict::Drop
        }
    }

    struct Panicker;
    impl Plugin for Panicker {
        fn manifest(&self) -> &Manifest {
            Box::leak(Box::new(
                Manifest::new(
                    "panicker",
                    "Panicker",
                    "test",
                    "0",
                    "test",
                    vec![Permission::GatewayDispatch],
                )
                .enabled(),
            ))
        }
        fn on_event(&mut self, _h: &mut dyn Host, _e: &Event) -> Verdict {
            panic!("boom");
        }
    }

    fn dispatch_event() -> Event {
        Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"n": 1}),
        }
    }

    #[test]
    fn changed_payload_flows_through_chain() {
        let mut r = Registry::default();
        r.register(Box::new(Bump));
        r.register(Box::new(Bump2));
        struct Bump2;
        impl Plugin for Bump2 {
            fn manifest(&self) -> &Manifest {
                Box::leak(Box::new(
                    Manifest::new(
                        "bump2",
                        "Bump2",
                        "test",
                        "0",
                        "test",
                        vec![Permission::GatewayDispatch],
                    )
                    .enabled(),
                ))
            }
            fn on_event(&mut self, _h: &mut dyn Host, e: &Event) -> Verdict {
                let mut p = e.payload().unwrap().clone();
                p["n"] = json!(p["n"].as_i64().unwrap_or(0) * 10);
                Verdict::Changed(p)
            }
        }
        let out = r.dispatch(&dispatch_event());
        // (1 + 1) * 10 = 20 proves order + Changed propagation.
        assert_eq!(out.changed(), Some(&json!({"n": 20})));
    }

    #[test]
    fn drop_stops_chain() {
        let mut r = Registry::default();
        r.register(Box::new(Dropper));
        r.register(Box::new(Bump));
        let out = r.dispatch(&dispatch_event());
        assert!(out.is_drop());
    }

    #[test]
    fn disabled_plugin_is_skipped() {
        let mut r = Registry::default();
        r.register(Box::new(Bump));
        assert!(r.set_enabled("bump", false));
        let out = r.dispatch(&dispatch_event());
        assert_eq!(out.verdict, Verdict::Pass);
    }

    #[test]
    fn plugin_without_permission_is_not_called() {
        struct NoPerm;
        impl Plugin for NoPerm {
            fn manifest(&self) -> &Manifest {
                Box::leak(Box::new(
                    Manifest::new("noperm", "NoPerm", "t", "0", "t", vec![]).enabled(),
                ))
            }
            fn on_event(&mut self, _h: &mut dyn Host, _e: &Event) -> Verdict {
                Verdict::Drop
            }
        }
        let mut r = Registry::default();
        r.register(Box::new(NoPerm));
        let out = r.dispatch(&dispatch_event());
        assert_eq!(out.verdict, Verdict::Pass);
    }

    #[test]
    fn panicking_plugin_degrades_to_pass() {
        let mut r = Registry::default();
        r.register(Box::new(Panicker));
        r.register(Box::new(Bump));
        let out = r.dispatch(&dispatch_event());
        assert_eq!(out.changed(), Some(&json!({"n": 2})));
    }

    #[test]
    fn plugins_never_see_credentials() {
        struct Spy;
        impl Plugin for Spy {
            fn manifest(&self) -> &Manifest {
                Box::leak(Box::new(
                    Manifest::new(
                        "spy",
                        "Spy",
                        "test",
                        "0",
                        "test",
                        vec![Permission::RestRequest, Permission::GatewaySend],
                    )
                    .enabled(),
                ))
            }
            fn on_event(&mut self, _h: &mut dyn Host, e: &Event) -> Verdict {
                // Echo what the plugin can see into the changed payload.
                let mut p = e.payload().cloned().unwrap_or(Value::Null);
                if let Event::RestRequest { headers, .. } = e {
                    p["auth_seen"] = json!(headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("authorization")).map(|(_, v)| v.clone()));
                }
                Verdict::Changed(p)
            }
        }
        let mut r = Registry::default();
        r.register(Box::new(Spy));
        let ev = Event::RestRequest {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            headers: vec![("Authorization".into(), "REAL-TOKEN".into())],
            body: Some(json!({"token": "REAL-TOKEN", "content": "hi"})),
        };
        let out = r.dispatch(&ev);
        let changed = out.changed().expect("spy echoes payload");
        assert_eq!(changed["token"], json!("[redacted]"));
        assert_eq!(changed["auth_seen"], json!("[redacted]"));
        assert_eq!(changed["content"], json!("hi"));
        // Caller's original event is untouched.
        if let Event::RestRequest { body, .. } = &ev {
            assert_eq!(body.as_ref().unwrap()["token"], json!("REAL-TOKEN"));
        }
    }

    #[test]
    fn config_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "kryvcord-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut cfg = Config::default();
        cfg.enabled.insert("clear-urls".into(), false);
        cfg.settings
            .entry("word-count".into())
            .or_default()
            .insert("minWords".into(), json!(42));
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded.enabled.get("clear-urls"), Some(&false));
        assert_eq!(
            loaded
                .settings
                .get("word-count")
                .and_then(|s| s.get("minWords")),
            Some(&json!(42))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
