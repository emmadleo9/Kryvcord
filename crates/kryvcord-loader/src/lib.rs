//! Kryvcord loader — the DLL loaded into the official Phoenix process at
//! launch by `kryvcord-launcher` (files on disk are never patched).
//!
//! Entry discipline (injected code must be boring):
//! `DllMain` does the absolute minimum under the loader lock, then hands
//! off to a worker thread. Everything else — config load, plugin
//! registration, hook location — happens there, panic-contained, and any
//! failure degrades to "log and do nothing" so Phoenix starts normally.

pub mod hooks;
pub mod registry_spike;
pub mod settings_spike;

use std::io::Write;
use std::sync::{Mutex, OnceLock};

use kryvcord_core::{config_dir, Registry};

static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

fn log_line(message: &str) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[kryvcord-loader {}] {}\n", secs, message);
    eprint!("{}", line);
    if let Ok(_guard) = LOG_LOCK.try_lock() {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("loader.log"))
        {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

fn build_registry() -> Registry {
    let dir = config_dir();
    let mut registry = Registry::load(&dir.join("config.json"));
    kryvcord_plugins::register_builtins(&mut registry);
    registry
}

/// Process-lifetime registry for the in-process layer. Currently only
/// used for status/startup logging; UI plugins arrive with M3 locators.
pub fn registry() -> &'static Mutex<Registry> {
    REGISTRY.get_or_init(|| Mutex::new(build_registry()))
}

fn init_inner() {
    log_line(&format!(
        "loaded into process (kryvcord loader v{})",
        env!("CARGO_PKG_VERSION")
    ));
    match hooks::status() {
        hooks::HooksStatus::Unsupported { build, reason } => {
            log_line(&format!("hooks unsupported for build {build}: {reason}"));
        }
        hooks::HooksStatus::Active { build, feature } => {
            log_line(&format!("hooks active for build {build}: {feature}"));
        }
    }
    registry_spike::run_spike(&log_line);
    settings_spike::run_spike(&log_line);
    let reg = registry().lock().unwrap_or_else(|p| p.into_inner());
    let enabled: Vec<String> = reg
        .manifests()
        .iter()
        .filter(|m| reg.is_enabled(&m.id) == Some(true))
        .map(|m| m.id.clone())
        .collect();
    log_line(&format!(
        "registry ready with {} plugin(s); enabled: {}",
        reg.manifests().len(),
        if enabled.is_empty() {
            "<none>".to_string()
        } else {
            enabled.join(", ")
        }
    ));
}

/// Full initialization. Panic-contained when called from the DLL thread.
pub fn init() {
    if std::panic::catch_unwind(init_inner).is_err() {
        eprintln!("[kryvcord-loader] init panicked; loader disabled, client unaffected");
    }
}

#[no_mangle]
pub extern "system" fn kryvcord_loader_version() -> *const std::ffi::c_char {
    static VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
    VERSION.as_ptr() as *const std::ffi::c_char
}

#[cfg(windows)]
mod entry {
    use std::ffi::c_void;

    extern "system" {
        fn DisableThreadLibraryCalls(module: *mut c_void) -> i32;
    }

    #[no_mangle]
    pub extern "system" fn DllMain(
        module: *mut c_void,
        reason: u32,
        _reserved: *mut c_void,
    ) -> i32 {
        // DLL_PROCESS_ATTACH == 1. Keep this tiny: no allocation-heavy or
        // locking work under the loader lock.
        if reason == 1 {
            unsafe {
                DisableThreadLibraryCalls(module);
            }
            std::thread::spawn(super::init);
        }
        1
    }
}

#[cfg(not(windows))]
mod entry {
    // No DllMain off Windows; `init()` is called directly by tests/tools.
    #[allow(dead_code)]
    fn _unused() {}
}
