//! WASM runtime engine, store, and instance management (minimal skeleton).
//!
//! This is a DESIGN SKELETON for the future WASM plugin runtime.
//! The actual wasmtime integration will be completed when the API is
//! stabilized. The feature gate ensures this code is only compiled when
//! explicitly requested.

use crate::WasmManifest;
use kryvcord_api::{Event, Manifest, Permission, Plugin, Verdict};
use serde_json::Value;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Maximum fuel (wasmtime instruction budget) per plugin event call.
const PLUGIN_FUEL: u64 = 10_000_000;

/// Maximum linear memory per plugin (2 MB).
pub const PLUGIN_MEMORY_LIMIT: usize = 2 * 1024 * 1024;

/// Error type for the WASM runtime.
#[derive(Debug)]
pub enum WasmError {
    Engine(String),
    ModuleLoad(String),
    ManifestParse(serde_json::Error),
    MissingManifest,
    Instance(String),
    FuncNotFound(String),
    CallTrap(String),
    HostImpl(String),
}

impl std::fmt::Display for WasmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WasmError::Engine(msg) => write!(f, "engine init: {msg}"),
            WasmError::ModuleLoad(msg) => write!(f, "module load: {msg}"),
            WasmError::ManifestParse(e) => write!(f, "manifest parse: {e}"),
            WasmError::MissingManifest => write!(f, "missing manifest section"),
            WasmError::Instance(msg) => write!(f, "instance creation: {msg}"),
            WasmError::FuncNotFound(msg) => write!(f, "function not found: {msg}"),
            WasmError::CallTrap(msg) => write!(f, "call trap: {msg}"),
            WasmError::HostImpl(msg) => write!(f, "host implementation error: {msg}"),
        }
    }
}

impl std::error::Error for WasmError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WasmError::ManifestParse(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for WasmError {
    fn from(e: serde_json::Error) -> Self {
        WasmError::ManifestParse(e)
    }
}

/// A loaded WASM plugin instance (skeleton).
pub struct WasmPlugin {
    manifest: Manifest,
    /// Source file the plugin was loaded from (for hot-reload tracking).
    source_path: Option<std::path::PathBuf>,
    /// Last modification time of the source file (for hot-reload detection).
    last_modified: Option<std::time::SystemTime>,
    // store, funcs, etc. will be filled in when wasmtime integration is complete
}

/// Per-plugin data available to host functions.
pub struct WasmPluginData {
    pub plugin_id: String,
    pub registry: Arc<Mutex<kryvcord_core::Registry>>,
    pub kv_prefix: String,
    pub fuel_budget: u64,
    pub alloc_ptr: usize,
    pub last_verdict_code: i32,
}

impl WasmPluginData {
    pub fn new(plugin_id: String, registry: Arc<Mutex<kryvcord_core::Registry>>) -> Self {
        Self {
            plugin_id,
            registry,
            kv_prefix: String::new(),
            fuel_budget: PLUGIN_FUEL,
            alloc_ptr: 0,
            last_verdict_code: 0,
        }
    }
}

impl WasmPlugin {
    /// Load a plugin from a `.wasm` file (skeleton).
    pub fn from_file(
        path: &Path,
        _registry: Arc<Mutex<kryvcord_core::Registry>>,
    ) -> Result<Self, WasmError> {
        let metadata = path.metadata().map_err(|e| {
            WasmError::ModuleLoad(format!("reading {path:?}: {e}"))
        })?;
        let last_modified = metadata.modified().ok();
        Err(WasmError::ModuleLoad(
            "WASM runtime not yet fully implemented; enable wasm-runtime feature when wasmtime integration is complete".into()
        ))
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn source_path(&self) -> Option<&Path> {
        self.source_path.as_deref()
    }

    pub fn last_modified(&self) -> Option<std::time::SystemTime> {
        self.last_modified
    }

    pub fn call_on_event(&mut self, _event: &Event) -> Result<Verdict, WasmError> {
        Err(WasmError::CallTrap(
            "WASM runtime not yet fully implemented".into(),
        ))
    }

    pub fn call_on_load(&mut self) -> Result<(), WasmError> {
        Ok(())
    }

    pub fn call_on_unload(&mut self) -> Result<(), WasmError> {
        Ok(())
    }
}

/// The runtime owns the engine and a collection of loaded plugins.
pub struct WasmRuntime {
    plugins: Vec<WasmPlugin>,
}

impl WasmRuntime {
    pub fn new() -> Result<Self, WasmError> {
        Ok(Self {
            plugins: Vec::new(),
        })
    }

    pub fn load_plugin(
        &mut self,
        path: &Path,
        _registry: Arc<Mutex<kryvcord_core::Registry>>,
    ) -> Result<(), WasmError> {
        let _plugin = WasmPlugin::from_file(
            path,
            Arc::new(std::sync::Mutex::new(kryvcord_core::Registry::default())),
        )?;
        Err(WasmError::ModuleLoad(
            "WASM runtime not yet fully implemented".into(),
        ))
    }

    /// Check all loaded plugins for file changes and reload any that have
    /// been modified on disk. Returns the number of plugins reloaded.
    ///
    /// This is the hot-reload entry point: call it periodically (or on a
    /// file-watch event) from the host process. Since wasmtime integration
    /// is not yet complete, this currently only tracks file metadata and
    /// reports what *would* be reloaded.
    pub fn check_hot_reload(
        &mut self,
        _registry: Arc<Mutex<kryvcord_core::Registry>>,
    ) -> Result<usize, WasmError> {
        let mut reloaded = 0;
        for plugin in &self.plugins {
            if let Some(path) = &plugin.source_path {
                if let Ok(metadata) = path.metadata() {
                    if let Ok(modified) = metadata.modified() {
                        if plugin.last_modified != Some(modified) {
                            reloaded += 1;
                        }
                    }
                }
            }
        }
        Ok(reloaded)
    }

    pub fn register_plugins(
        &mut self,
        _registry: &mut kryvcord_core::Registry,
    ) -> Result<(), String> {
        // Skeleton: no-op
        Ok(())
    }

    pub fn plugin_count(&self) -> usize {
        self.plugins.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn wasm_plugin_from_file_returns_module_load_error() {
        // from_file returns Err (not implemented), but we can still check
        // that the error path doesn't panic and the type is right.
        let result = WasmPlugin::from_file(
            Path::new("/nonexistent/plugin.wasm"),
            Arc::new(std::sync::Mutex::new(kryvcord_core::Registry::default())),
        );
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            WasmError::ModuleLoad(_)
        ));
    }

    #[test]
    fn wasm_runtime_check_hot_reload_returns_zero_on_empty() {
        let mut rt = WasmRuntime::new().unwrap();
        let count = rt
            .check_hot_reload(Arc::new(std::sync::Mutex::new(
                kryvcord_core::Registry::default(),
            )))
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(rt.plugin_count(), 0);
    }

    #[test]
    fn wasm_runtime_new_succeeds() {
        let rt = WasmRuntime::new();
        assert!(rt.is_ok());
    }
}
