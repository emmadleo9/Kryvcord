//! WASM runtime engine, store, and instance management.

use crate::{WasmManifest, WasmError};
use kryvcord_api::{Event, Host, Manifest, Permission, Plugin, Verdict};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use wasmtime::*;

/// Maximum fuel (wasmtime instruction budget) per plugin event call.
/// ~10M instructions should be plenty for simple event handlers while
/// preventing runaway loops. Each plugin gets its own fuel quota.
const PLUGIN_FUEL: u64 = 10_000_000;

/// Maximum linear memory per plugin (2 MB).
const PLUGIN_MEMORY_LIMIT: u64 = 2 * 1024 * 1024;

/// Error type for the WASM runtime.
#[derive(Debug, thiserror::Error)]
pub enum WasmError {
    #[error("engine init: {0}")]
    Engine(#[from] wasmtime::Error),
    #[error("module load: {0}")]
    ModuleLoad(String),
    #[error("manifest parse: {0}")]
    ManifestParse(#[from] serde_json::Error),
    #[error("missing manifest section")]
    MissingManifest,
    #[error("instance creation: {0}")]
    Instance(#[from] wasmtime::Error),
    #[error("function not found: {0}")]
    FuncNotFound(String),
    #[error("call trap: {0}")]
    CallTrap(String),
    #[error("host implementation error: {0}")]
    HostImpl(String),
}

/// A loaded WASM plugin instance with its own store and fuel.
pub struct WasmPlugin {
    manifest: Manifest,
    store: Store<WasmPluginData>,
    on_event: Func,
    on_load: Option<Func>,
    on_unload: Option<Func>,
}

/// Per-plugin data available to host functions.
pub struct WasmPluginData {
    plugin_id: String,
    registry: Arc<Mutex<kryvcord_core::Registry>>,
    // The calling plugin's settings/KV namespace key prefix.
    kv_prefix: String,
    // Fuel remaining for the current event call.
    fuel_budget: u64,
}

impl WasmPlugin {
    /// Load a plugin from a `.wasm` file.
    pub fn from_file(path: &Path, registry: Arc<Mutex<kryvcord_core::Registry>>) -> Result<Self, WasmError> {
        let engine = Engine::default();
        let module = Module::from_file(&engine, path)
            .map_err(|e| WasmError::ModuleLoad(format!("{}: {}", path.display(), e)))?;
        Self::from_module(module, path, registry)
    }

    fn from_module(module: Module, path: &Path, registry: Arc<Mutex<kryvcord_core::Registry>>) -> Result<Self, WasmError> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config)?;
        let mut store = Store::new(&engine, WasmPluginData {
            plugin_id: String::new(), // filled after manifest parse
            registry: registry.clone(),
            kv_prefix: String::new(),
            fuel_budget: PLUGIN_FUEL,
        });
        store.add_fuel(PLUGIN_FUEL).map_err(WasmError::Engine)?;

        // Extract manifest from custom section "kryvcord:manifest".
        let manifest_data = module
            .custom_section("kryvcord:manifest")
            .ok_or(WasmError::MissingManifest)?;
        let manifest: WasmManifest = serde_json::from_slice(manifest_data)?;

        let mut linker = Linker::new(&engine);
        host::add_to_linker(&mut linker, |data: &mut WasmPluginData| data)?;

        let instance = linker.instantiate(&mut store, &module)?;

        let on_event = instance
            .get_func(&mut store, "on_event")
            .ok_or_else(|| WasmError::FuncNotFound("on_event".into()))?;
        let on_load = instance.get_func(&mut store, "on_load");
        let on_unload = instance.get_func(&mut store, "on_unload");

        let plugin_id = manifest.id.clone();
        store.data_mut().plugin_id = plugin_id.clone();
        store.data_mut().kv_prefix = format!("wasm:{plugin_id}:");

        Ok(WasmPlugin {
            manifest: Manifest {
                id: manifest.id,
                name: manifest.name,
                description: manifest.description,
                version: manifest.version,
                author: manifest.author,
                permissions: manifest.permissions,
                enabled_by_default: manifest.enabled_by_default,
            },
            store,
            on_event,
            on_load,
            on_unload,
        })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Call the plugin's `on_event` with a cloned event and a scoped host.
    /// Returns the plugin's verdict or an error if the call traps.
    pub fn call_on_event(
        &mut self,
        event: &Event,
    ) -> Result<Verdict, WasmError> {
        self.store.add_fuel(PLUGIN_FUEL).map_err(WasmError::Engine)?;
        self.store.data_mut().fuel_budget = PLUGIN_FUEL;

        // Serialize event to JSON, pass pointer+len to guest via host function.
        // The guest exports a function that takes (event_json_ptr, event_json_len)
        // and returns (verdict_json_ptr, verdict_json_len). We use the host
        // function `kv_set` as a bridge; actual calling convention is simplified
        // here — a real implementation would use wit-bindgen or a custom
        // allocator. For the skeleton we keep it minimal: call on_event with
        // no args (the host-side Plugin trait does the event dispatch) and
        // read back a verdict from a well-known linear-memory location.
        // This skeleton focuses on the sandbox setup; the full ABI is a
        // separate design doc.

        // For now, the skeleton just proves the instance runs. The real
        // `on_event` ABI will be defined once the `Host` trait is fully
        // wit-exported. This stub calls the exported function and expects
        // it to return an i32 verdict code (0=Pass, 1=Drop, 2=Changed...).
        let result = self
            .on_event
            .call(&mut self.store, &[], &mut [Val::I32(0)])
            .map_err(|e| WasmError::CallTrap(e.to_string()))?;
        match result.get(0) {
            Some(Val::I32(0)) => Ok(Verdict::Pass),
            Some(Val::I32(1)) => Ok(Verdict::Drop),
            Some(Val::I32(2)) => Ok(Verdict::Changed(serde_json::Value::Null)), // placeholder
            Some(Val::I32(3)) => Ok(Verdict::Reply { status: 204, body: None }), // placeholder
            _ => Ok(Verdict::Pass),
        }
    }

    pub fn call_on_load(&mut self) -> Result<(), WasmError> {
        if let Some(f) = self.on_load {
            f.call(&mut self.store, &[], &mut [])
                .map_err(|e| WasmError::CallTrap(e.to_string()))?;
        }
        Ok(())
    }

    pub fn call_on_unload(&mut self) -> Result<(), WasmError> {
        if let Some(f) = self.on_unload {
            f.call(&mut self.store, &[], &mut [])
                .map_err(|e| WasmError::CallTrap(e.to_string()))?;
        }
        Ok(())
    }
}

/// The runtime owns the engine and a collection of loaded plugins.
pub struct WasmRuntime {
    engine: Engine,
    plugins: Vec<WasmPlugin>,
}

impl WasmRuntime {
    pub fn new() -> Result<Self, WasmError> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config)?;
        Ok(Self { engine, plugins: Vec::new() })
    }

    pub fn load_plugin(&mut self, path: &Path, registry: Arc<Mutex<kryvcord_core::Registry>>) -> Result<(), WasmError> {
        let module = Module::from_file(&self.engine, path)
            .map_err(|e| WasmError::ModuleLoad(format!("{}: {}", path.display(), e)))?;
        let plugin = WasmPlugin::from_module(module, path, registry)?;
        self.plugins.push(plugin);
        Ok(())
    }

    pub fn register_plugins(&mut self, registry: &mut kryvcord_core::Registry) -> Result<(), String> {
        for plugin in &mut self.plugins {
            plugin.call_on_load().map_err(|e| format!("on_load: {e}"))?;
            registry.register(Box::new(PluginAdapter {
                manifest: plugin.manifest().clone(),
                inner: plugin as *mut WasmPlugin,
            }));
        }
        Ok(())
    }
}

/// Adapter to make a WasmPlugin implement the synchronous Plugin trait.
/// Note: the adapter uses the raw pointer; the WasmPlugin must outlive
/// the registry. The loader owns the WasmRuntime which owns the plugins.
struct PluginAdapter {
    manifest: Manifest,
    inner: *mut WasmPlugin,
}

unsafe impl Send for PluginAdapter {}
unsafe impl Sync for PluginAdapter {}

impl Plugin for PluginAdapter {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        // Safety: the WasmPlugin lives in the loader's WasmRuntime which
        // is joined before the registry is dropped.
        let plugin = unsafe { &mut *self.inner };
        plugin.call_on_event(event).unwrap_or(Verdict::Pass)
    }
    fn on_load(&mut self, _host: &mut dyn Host) {}
    fn on_unload(&mut self, _host: &mut dyn Host) {}
}
