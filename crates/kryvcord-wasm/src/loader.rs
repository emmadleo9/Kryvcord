//! Load WASM plugins from a directory into the runtime (minimal skeleton).

use crate::{WasmError, WasmRuntime};
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;

/// Scan `dir` for `*.wasm` files and load each into `runtime`.
/// Returns the number of successfully loaded plugins.
pub fn load_wasm_plugins(
    dir: &Path,
    runtime: &mut WasmRuntime,
    registry: Arc<Mutex<kryvcord_core::Registry>>,
) -> Result<usize, String> {
    let mut count = 0;
    if !dir.exists() {
        return Ok(0);
    }
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("wasm") {
            match runtime.load_plugin(&path, registry.clone()) {
                Ok(_) => {
                    eprintln!("[kryvcord-wasm] loaded {}", path.display());
                    count += 1;
                }
                Err(e) => {
                    eprintln!("[kryvcord-wasm] failed to load {}: {}", path.display(), e);
                }
            }
        }
    }
    Ok(count)
}

/// Convenience: create runtime, load plugins from `<config_dir>/plugins`,
/// register them into `registry`. Feature-gated no-op when disabled.
#[cfg(feature = "wasm-runtime")]
pub fn load_and_register(
    config_dir: &Path,
    registry: &mut kryvcord_core::Registry,
) -> Result<(), String> {
    let mut runtime = WasmRuntime::new().map_err(|e| e.to_string())?;
    let plugins_dir = config_dir.join("plugins");
    let reg_clone = Arc::new(Mutex::new(std::mem::take(registry)));
    load_wasm_plugins(&plugins_dir, &mut runtime, reg_clone)?;
    runtime.register_plugins(registry)
}

#[cfg(not(feature = "wasm-runtime"))]
pub fn load_and_register(
    _config_dir: &Path,
    _registry: &mut kryvcord_core::Registry,
) -> Result<(), String> {
    Err("WASM runtime disabled: rebuild with --features wasm-runtime".into())
}
