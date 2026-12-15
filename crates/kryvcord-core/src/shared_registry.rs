//! Shared registry with file watching for multi-process synchronization.
//!
//! Both the in-process loader and the proxy process need to share the same
//! registry state. Since they run in separate processes, we use file watching
//! on the config.json to detect changes made by either process.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::Registry;
use notify::{RecommendedWatcher, Watcher};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

/// A registry that watches its config file for external changes and
/// broadcasts updates to all interested parties.
pub struct SharedRegistry {
    registry: Arc<Mutex<Registry>>,
    config_path: PathBuf,
    _watcher: RecommendedWatcher,
    _reload_handle: Option<JoinHandle<()>>,
    change_tx: broadcast::Sender<()>,
}

impl SharedRegistry {
    /// Create a new shared registry watching `config_path`.
    pub fn new(config_path: PathBuf) -> std::io::Result<Self> {
        // The watcher needs an existing file; create defaults on first run.
        if !config_path.exists() {
            let initial = Registry::load(&config_path);
            initial.config().save(&config_path)?;
        }
        let registry = Registry::load(&config_path);
        let registry = Arc::new(Mutex::new(registry));

        let (change_tx, _change_rx) = broadcast::channel(16);

        // Watch the config file for changes
        let config_path_clone = config_path.clone();
        let registry_clone = registry.clone();
        let change_tx_clone = change_tx.clone();

        let watcher =
            notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
                if let Ok(event) = res {
                    if matches!(
                        event.kind,
                        notify::EventKind::Modify(_) | notify::EventKind::Create(_)
                    ) {
                        // Check if our config file was modified
                        if event.paths.iter().any(|p| p == &config_path_clone) {
                            // Reload registry (config only; registered plugins stay)
                            if let Ok(mut reg) = registry_clone.lock() {
                                *reg.config_mut() =
                                    Registry::load(&config_path_clone).config().clone();
                                let _ = change_tx_clone.send(());
                            }
                        }
                    }
                }
            })
            .map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("watcher create: {e}"))
            })?;

        let mut watcher = watcher;
        watcher
            .watch(&config_path, notify::RecursiveMode::NonRecursive)
            .map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("watcher watch: {e}"))
            })?;

        // Also spawn a periodic reload as fallback (every 5 seconds)
        let registry_clone = registry.clone();
        let config_path_clone = config_path.clone();
        let change_tx_clone = change_tx.clone();

        // `tokio::spawn` panics outside a runtime (e.g. the loader's init
        // thread); the file watcher above still covers reloads there.
        let reload_handle = tokio::runtime::Handle::try_current().ok().map(|handle| {
            handle.spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(5));
                loop {
                    interval.tick().await;
                    if let Ok(mut reg) = registry_clone.lock() {
                        let new_reg = Registry::load(&config_path_clone);
                        // Only reload if config actually changed (compare enabled plugins)
                        if reg.config().enabled != new_reg.config().enabled
                            || reg.config().settings != new_reg.config().settings
                            || reg.config().theme != new_reg.config().theme
                        {
                            *reg.config_mut() = new_reg.config().clone();
                            let _ = change_tx_clone.send(());
                        }
                    }
                }
            })
        });

        Ok(SharedRegistry {
            registry,
            config_path,
            _watcher: watcher,
            _reload_handle: reload_handle,
            change_tx,
        })
    }

    /// Get the inner registry for dispatch.
    pub fn registry(&self) -> Arc<Mutex<Registry>> {
        self.registry.clone()
    }

    /// Subscribe to config changes.
    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.change_tx.subscribe()
    }

    /// Save the current registry to disk (triggers reload in other processes).
    pub fn save(&self) -> std::io::Result<()> {
        if let Ok(reg) = self.registry.lock() {
            reg.config().save(&self.config_path)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "registry lock poisoned",
            ))
        }
    }
}

/// Global shared registry instance for in-process use (loader).
static SHARED_REGISTRY: OnceLock<SharedRegistry> = OnceLock::new();

/// Get or create the global shared registry.
pub fn shared_registry() -> &'static SharedRegistry {
    let config_dir = crate::config_dir();
    SHARED_REGISTRY.get_or_init(|| {
        SharedRegistry::new(config_dir.join("config.json"))
            .expect("failed to create shared registry")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    use std::fs;

    #[tokio::test]
    async fn shared_registry_watches_config_changes() {
        let dir = std::env::temp_dir().join(format!(
            "kryvcord-shared-registry-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let config_path = dir.join("config.json");

        // Create initial config
        let mut cfg = Config::default();
        cfg.enabled.insert("test-plugin".into(), true);
        cfg.save(&config_path).unwrap();

        let shared = SharedRegistry::new(config_path.clone()).unwrap();

        // Verify initial state
        {
            let arc = shared.registry();
            let reg = arc.lock().unwrap();
            assert_eq!(reg.config().enabled.get("test-plugin"), Some(&true));
        }

        // Modify config file externally
        let mut cfg2 = Config::default();
        cfg2.enabled.insert("test-plugin".into(), false);
        cfg2.enabled.insert("other-plugin".into(), true);
        fs::write(&config_path, serde_json::to_string_pretty(&cfg2).unwrap()).unwrap();

        // Wait for watcher to pick up change
        let mut rx = shared.subscribe();
        let _ = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await;

        // Verify updated state
        {
            let arc = shared.registry();
            let reg = arc.lock().unwrap();
            assert_eq!(reg.config().enabled.get("test-plugin"), Some(&false));
            assert_eq!(reg.config().enabled.get("other-plugin"), Some(&true));
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
