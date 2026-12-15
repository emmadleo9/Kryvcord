//! Host function implementations for WASM plugins (minimal skeleton).

use crate::runtime::WasmPluginData;
use wasmtime::*;

/// Add all Kryvcord host functions to the wasmtime `Linker` (skeleton).
pub fn add_to_linker(
    _linker: &mut Linker<WasmPluginData>,
) -> Result<(), crate::runtime::WasmError> {
    // All host functions will be implemented when wasmtime integration is complete.
    // For now this is a no-op that compiles.
    Ok(())
}
