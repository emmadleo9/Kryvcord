//! Kryvcord WASM plugin runtime (capability sandbox, `wasm-runtime` feature).
//!
//! DISABLED BY DEFAULT. This crate provides a sandboxed WASM engine
//! (wasmtime) that loads third-party `.wasm` plugins and exposes only
//! the capability-based `kryvcord_api::Host` trait — no raw syscalls,
//! no filesystem, no network, no DLL loading. Each plugin module gets
//! its own store/instance, fuel-limited execution, and a per-plugin KV
//! namespace backed by the registry.
//!
//! The runtime is strictly opt-in: the loader's plugin registry
//! (`kryvcord_core::Registry`) only registers WASM plugins when the
//! `wasm-runtime` feature is enabled on *both* `kryvcord-wasm` and the
//! crate that constructs the registry (today the CLI). Without the
//! feature this crate is an inert stub.

#[cfg(feature = "wasm-runtime")]
mod host;
#[cfg(feature = "wasm-runtime")]
mod loader;
#[cfg(feature = "wasm-runtime")]
mod runtime;

#[cfg(feature = "wasm-runtime")]
pub use loader::load_wasm_plugins;
#[cfg(feature = "wasm-runtime")]
pub use runtime::{WasmError, WasmPlugin, WasmRuntime};

use std::path::Path;

/// Stub functions when the feature is disabled — callers can unconditionally
/// invoke them and get clear errors.
#[cfg(not(feature = "wasm-runtime"))]
#[derive(Debug)]
pub struct WasmRuntime;

#[cfg(not(feature = "wasm-runtime"))]
impl WasmRuntime {
    pub fn new() -> Result<Self, String> {
        Err("WASM runtime disabled: rebuild with --features wasm-runtime (not in v0.1)".into())
    }
    pub fn register_plugins(&self, _registry: &mut kryvcord_core::Registry) -> Result<(), String> {
        Err("WASM runtime disabled: rebuild with --features wasm-runtime".into())
    }
}

#[cfg(not(feature = "wasm-runtime"))]
pub fn load_wasm_plugins(
    _dir: &Path,
    _registry: &mut kryvcord_core::Registry,
) -> Result<(), String> {
    Err("WASM runtime disabled: rebuild with --features wasm-runtime".into())
}

/// Manifest embedded in the WASM module (custom section `kryvcord:manifest`).
#[cfg(feature = "wasm-runtime")]
#[derive(serde::Deserialize, Debug, Clone)]
pub struct WasmManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub permissions: Vec<kryvcord_api::Permission>,
    pub enabled_by_default: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(feature = "wasm-runtime"))]
    fn stub_errors_when_disabled() {
        let rt = WasmRuntime::new();
        assert!(rt.is_err());
        let e = rt.unwrap_err();
        assert!(e.contains("wasm-runtime"));
    }
}
