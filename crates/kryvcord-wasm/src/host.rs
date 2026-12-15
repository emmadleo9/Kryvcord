//! Host function implementations for WASM plugins (capability API).

use crate::{WasmPluginData, WasmError};
use kryvcord_api::{Host, Permission};
use serde_json::Value;
use std::sync::MutexGuard;
use wasmtime::*;

/// Add all Kryvcord host functions to the wasmtime `Linker`.
pub fn add_to_linker(linker: &mut Linker<WasmPluginData>) -> Result<(), WasmError> {
    // Host functions are defined with the wasmtime `Func::wrap` pattern.
    // Each function receives `&mut WasmPluginData` as the first parameter
    // (via the `Caller` closure), then guest args.

    // Memory allocation: alloc(bytes) -> ptr (i32)
    linker.func_wrap("env", "kryvcord_alloc", |mut caller: Caller<'_, WasmPluginData>, size: i32| -> i32 {
        let mem = match caller.get_export("memory") {
            Some(Extern::Memory(m)) => m,
            _ => return 0,
        };
        let data = caller.data_mut();
        let base = data.alloc_ptr;
        let new_ptr = base + size as usize;
        if new_ptr > PLUGIN_MEMORY_LIMIT as usize {
            return 0; // OOM
        }
        data.alloc_ptr = new_ptr;
        base as i32
    })?;

    // Memory deallocation: dealloc(ptr, size) -> ()
    linker.func_wrap("env", "kryvcord_dealloc", |mut caller: Caller<'_, WasmPluginData>, ptr: i32, size: i32| {
        // For the skeleton we don't implement a full allocator; a real
        // implementation would use a bump allocator or wasm's own.
        let _ = (ptr, size);
    })?;

    // Settings: setting(key_ptr, key_len) -> value_json_ptr (or 0)
    linker.func_wrap("env", "kryvcord_setting", |mut caller: Caller<'_, WasmPluginData>, key_ptr: i32, key_len: i32| -> i32 {
        let mem = match caller.get_export("memory") {
            Some(Extern::Memory(m)) => m,
            _ => return 0,
        };
        let mut buf = vec![0u8; key_len as usize];
        if mem.read(&caller, key_ptr as usize, &mut buf).is_err() {
            return 0;
        }
        let key = String::from_utf8_lossy(&buf);
        let data = caller.data_mut();
        let mut reg = match data.registry.lock() {
            Ok(r) => r,
            _ => return 0,
        };
        let value = reg.config().settings
            .get(&data.plugin_id)
            .and_then(|m| m.get(&key))
            .cloned();
        if let Some(v) = value {
            write_json_to_guest(&mut caller, &mem, &v)
        } else {
            0
        }
    })?;

    // KV get: kv_get(key_ptr, key_len) -> value_json_ptr (or 0)
    linker.func_wrap("env", "kryvcord_kv_get", |mut caller: Caller<'_, WasmPluginData>, key_ptr: i32, key_len: i32| -> i32 {
        let mem = match caller.get_export("memory") {
            Some(Extern::Memory(m)) => m,
            _ => return 0,
        };
        let mut buf = vec![0u8; key_len as usize];
        if mem.read(&caller, key_ptr as usize, &mut buf).is_err() {
            return 0;
        }
        let key = String::from_utf8_lossy(&buf);
        let data = caller.data_mut();
        let mut reg = match data.registry.lock() {
            Ok(r) => r,
            _ => return 0,
        };
        let value = reg.config().kv
            .get(&data.plugin_id)
            .and_then(|m| m.get(&key))
            .cloned();
        if let Some(v) = value {
            write_json_to_guest(&mut caller, &mem, &v)
        } else {
            0
        }
    })?;

    // KV set: kv_set(key_ptr, key_len, value_ptr, value_len) -> ()
    linker.func_wrap("env", "kryvcord_kv_set", |mut caller: Caller<'_, WasmPluginData>, key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32| {
        let mem = match caller.get_export("memory") {
            Some(Extern::Memory(m)) => m,
            _ => return,
        };
        let mut key_buf = vec![0u8; key_len as usize];
        let mut val_buf = vec![0u8; val_len as usize];
        if mem.read(&caller, key_ptr as usize, &mut key_buf).is_err() { return; }
        if mem.read(&caller, val_ptr as usize, &mut val_buf).is_err() { return; }
        let key = String::from_utf8_lossy(&key_buf);
        let val = match serde_json::from_slice(&val_buf) {
            Ok(v) => v,
            _ => return,
        };
        let data = caller.data_mut();
        let mut reg = match data.registry.lock() {
            Ok(r) => r,
            _ => return,
        };
        reg.config_mut().kv
            .entry(data.plugin_id.clone())
            .or_default()
            .insert(key.to_string(), val);
    })?;

    // Notify: notify(title_ptr, title_len, body_ptr, body_len) -> ()
    linker.func_wrap("env", "kryvcord_notify", |mut caller: Caller<'_, WasmPluginData>, t_ptr: i32, t_len: i32, b_ptr: i32, b_len: i32| {
        let mem = match caller.get_export("memory") {
            Some(Extern::Memory(m)) => m,
            _ => return,
        };
        let mut t = vec![0u8; t_len as usize];
        let mut b = vec![0u8; b_len as usize];
        if mem.read(&caller, t_ptr as usize, &mut t).is_err() { return; }
        if mem.read(&caller, b_ptr as usize, &mut b).is_err() { return; }
        let data = caller.data_mut();
        let mut reg = match data.registry.lock() {
            Ok(r) => r,
            _ => return,
        };
        reg.config_mut().notifications
            .push((String::from_utf8_lossy(&t).into_owned(), String::from_utf8_lossy(&b).into_owned()));
    })?;

    // Log: log(msg_ptr, msg_len) -> ()
    linker.func_wrap("env", "kryvcord_log", |mut caller: Caller<'_, WasmPluginData>, ptr: i32, len: i32| {
        let mem = match caller.get_export("memory") {
            Some(Extern::Memory(m)) => m,
            _ => return,
        };
        let mut buf = vec![0u8; len as usize];
        if mem.read(&caller, ptr as usize, &mut buf).is_err() { return; }
        let msg = String::from_utf8_lossy(&buf);
        let data = caller.data_mut();
        eprintln!("[kryvcord:wasm:{}] {}", data.plugin_id, msg);
    })?;

    // Event payload access for the guest: get_event_json() -> ptr+len
    // The host side writes the sanitized event JSON into a fixed linear
    // memory buffer before calling on_event; the guest reads it via this.
    // This skeleton leaves the buffer management as a stub.
    linker.func_wrap("env", "kryvcord_event_json", |mut caller: Caller<'_, WasmPluginData>| -> i64 {
        // Packed (ptr << 32) | len as i64 for simplicity.
        0
    })?;

    // Verdict return: set_verdict(verdict_code, payload_ptr, payload_len) -> ()
    // Guest calls this before returning from on_event.
    linker.func_wrap("env", "kryvcord_set_verdict", |mut caller: Caller<'_, WasmPluginData>, code: i32, ptr: i32, len: i32| {
        let data = caller.data_mut();
        data.last_verdict_code = code;
        if len > 0 {
            let mem = match caller.get_export("memory") {
                Some(Extern::Memory(m)) => m,
                _ => return,
            };
            let mut buf = vec![0u8; len as usize];
            if mem.read(&caller, ptr as usize, &mut buf).is_ok() {
                data.last_verdict_payload = serde_json::from_slice(&buf).ok();
            }
        }
    })?;

    Ok(())
}

// Helper: serialize JSON and write into guest linear memory at a fresh
// allocation, returning the pointer. Returns 0 on failure.
fn write_json_to_guest(
    caller: &mut Caller<'_, WasmPluginData>,
    mem: &Memory,
    value: &Value,
) -> i32 {
    let bytes = match serde_json::to_vec(value) {
        Ok(b) => b,
        _ => return 0,
    };
    let data = caller.data_mut();
    let ptr = data.alloc_ptr;
    let new_ptr = ptr + bytes.len();
    if new_ptr > PLUGIN_MEMORY_LIMIT as usize {
        return 0;
    }
    if mem.write(caller, ptr, &bytes).is_err() {
        return 0;
    }
    data.alloc_ptr = new_ptr;
    ptr as i32
}

const PLUGIN_MEMORY_LIMIT: usize = 2 * 1024 * 1024;

/// Extended plugin data for host functions.
impl WasmPluginData {
    pub fn new(plugin_id: String, registry: std::sync::Arc<std::sync::Mutex<kryvcord_core::Registry>>) -> Self {
        Self {
            plugin_id,
            registry,
            kv_prefix: String::new(),
            fuel_budget: super::PLUGIN_FUEL,
            alloc_ptr: 0,
            last_verdict_code: 0,
            last_verdict_payload: None,
        }
    }
}

// Additional fields needed by host functions.
impl WasmPluginData {
    pub fn alloc_ptr(&mut self) -> &mut usize { &mut self.alloc_ptr }
}
