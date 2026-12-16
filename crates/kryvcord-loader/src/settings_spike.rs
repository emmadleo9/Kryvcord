//! Opt-in, log-only inline-hook spike for the user-settings page entry
//! (pinned build, steps 9/14 in `docs/ARCHITECTURE.md`).
//!
//! The settings wrapper (`SettingsHookLayout::wrapper_rva`) is the sole
//! caller-visible entry to the settings page: it stores its arguments,
//! supplies the `"user-settings"` element id, and calls the render
//! function. This spike patches the wrapper's first 16 bytes with an
//! absolute jump (`mov rax, imm64; jmp rax` + NOPs) to a detour that
//! logs the call and then runs the stolen instructions from a
//! trampoline, which jumps back into the wrapper. Nothing about the
//! rendered page is changed; the detour is payload-transparent.
//!
//! Safety gates, all fail-soft (log + no-op):
//! 1. opt-in only: `KRYVCORD_SETTINGS_HOOK_SPIKE=1`;
//! 2. host exe must fingerprint-match the pinned build and that build
//!    must have a mapped settings layout;
//! 3. the wrapper's first 16 bytes must equal the known prologue
//!    (`push rsi; sub rsp,0x30; mov rax,r8; mov rsi,rcx;
//!    mov [rsp+0x28],rdx` — none of them RIP-relative, so they can be
//!    relocated verbatim into the trampoline), and the direct call at
//!    `call_render_offset` must target the known render RVA.
//!
//! Installation runs on the loader worker thread immediately after
//! `LoadLibraryW` APC delivery — before Phoenix's entry point and UI
//! threads start — so no other thread can be executing the wrapper
//! while the 16 patch bytes are written. The hook is process-lifetime;
//! quitting Discord removes it.

use kryvcord_core::builds::SettingsHookLayout;

/// Stolen wrapper prologue (16 bytes, verified in the pinned build):
/// `push rsi; sub rsp,0x30; mov rax,r8; mov rsi,rcx;
///  mov qword ptr [rsp+0x28], rdx`.
pub const WRAPPER_PROLOGUE: [u8; 16] = [
    0x56, 0x48, 0x83, 0xec, 0x30, 0x4c, 0x89, 0xc0, 0x48, 0x89, 0xce, 0x48, 0x89, 0x54, 0x24, 0x28,
];

/// Patch written at the wrapper entry: `mov rax, imm64; jmp rax` (12
/// bytes) followed by NOP padding to the stolen length.
pub fn build_patch(detour: u64) -> [u8; 16] {
    let mut patch = [0x90u8; 16];
    patch[0] = 0x48;
    patch[1] = 0xb8;
    patch[2..10].copy_from_slice(&detour.to_le_bytes());
    patch[10] = 0xff;
    patch[11] = 0xe0;
    patch
}

/// Trampoline: relocated stolen prologue, then `mov rax, imm64; jmp rax`
/// back to `back` (wrapper entry + stolen length).
pub fn build_trampoline(stolen: &[u8; 16], back: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(28);
    out.extend_from_slice(stolen);
    out.push(0x48);
    out.push(0xb8);
    out.extend_from_slice(&back.to_le_bytes());
    out.push(0xff);
    out.push(0xe0);
    out
}

/// Verify the bytes at the wrapper entry (at least up to and including
/// the `call render` instruction) against the pinned layout.
pub fn verify_wrapper(bytes: &[u8], layout: &SettingsHookLayout) -> bool {
    let call_off = layout.call_render_offset as usize;
    if bytes.len() < call_off + 5 {
        return false;
    }
    if !bytes.starts_with(&WRAPPER_PROLOGUE) {
        return false;
    }
    if bytes[call_off] != 0xe8 {
        return false;
    }
    let disp = i32::from_le_bytes(bytes[call_off + 1..call_off + 5].try_into().unwrap());
    // call_off is relative to the wrapper; the render RVA is absolute.
    layout.wrapper_rva as i64 + call_off as i64 + 5 + disp as i64 == layout.render_rva as i64
}

#[cfg(windows)]
mod runtime {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn VirtualAlloc(
            addr: *mut c_void,
            size: usize,
            allocation_type: u32,
            protect: u32,
        ) -> *mut c_void;
        fn VirtualFree(addr: *mut c_void, size: usize, free_type: u32) -> i32;
        fn VirtualProtect(
            addr: *const c_void,
            size: usize,
            new_protect: u32,
            old_protect: *mut u32,
        ) -> i32;
        fn FlushInstructionCache(process: *mut c_void, addr: *const c_void, size: usize) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const MEM_RELEASE: u32 = 0x8000;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    const PAGE_EXECUTE_READ: u32 = 0x20;

    /// Trampoline address (stolen prologue + jump back). 0 = not installed.
    static TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
    /// Number of wrapper calls observed by the detour.
    static CALLS: AtomicU64 = AtomicU64::new(0);

    type WrapperFn = unsafe extern "system" fn(
        *const c_void,
        *const c_void,
        *const c_void,
        *const c_void,
    ) -> *const c_void;

    /// Log-only detour. Registered as the patch target; forwards to the
    /// trampoline with arguments and return value untouched.
    unsafe extern "system" fn detour(
        a1: *const c_void,
        a2: *const c_void,
        a3: *const c_void,
        a4: *const c_void,
    ) -> *const c_void {
        let n = CALLS.fetch_add(1, Ordering::SeqCst) + 1;
        if n <= 20 || n.is_multiple_of(100) {
            let _ = std::panic::catch_unwind(|| {
                crate::log_line(&format!(
                    "settings-spike: wrapper called #{n} rcx={a1:p} rdx={a2:p} \
                     r8={a3:p} r9={a4:p}"
                ));
            });
        }
        let tramp = TRAMPOLINE.load(Ordering::SeqCst);
        if tramp == 0 {
            // Should be unreachable (patch is written after the
            // trampoline address is stored); return null rather than
            // crash the settings page.
            return std::ptr::null();
        }
        let original: WrapperFn = std::mem::transmute(tramp as *const ());
        original(a1, a2, a3, a4)
    }

    /// Run the log-only hook spike. Gated by `config.settings_hook_spike`
    /// (default off) plus the pinned-build fingerprint check. Every failure
    /// path logs and returns (fail-soft).
    pub fn run_spike(log: &dyn Fn(&str), config: &kryvcord_core::Config) {
        if !config.settings_hook_spike {
            log("settings-spike: disabled (set settings_hook_spike=true in config.json to enable)");
            return;
        }
        let build = super::super::hooks::BuildInfo::current();
        let Some(pinned) = build.pinned() else {
            log("settings-spike: build not pinned/fingerprinted, skipping");
            return;
        };
        let Some(layout) = pinned.settings_hook_layout() else {
            log("settings-spike: pinned build has no mapped settings layout, skipping");
            return;
        };
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
        if base == 0 {
            log("settings-spike: host module base unavailable, skipping");
            return;
        }
        let wrapper = base + layout.wrapper_rva;
        let head_len = layout.call_render_offset as usize + 5;
        let head = unsafe { std::slice::from_raw_parts(wrapper as *const u8, head_len) };
        if !verify_wrapper(head, &layout) {
            log(&format!(
                "settings-spike: wrapper fingerprint mismatch at {wrapper:#x} \
                 (got {}), skipping — layout does not apply to this binary",
                head.iter()
                    .take(16)
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            ));
            return;
        }

        let tramp_mem = unsafe {
            VirtualAlloc(
                std::ptr::null_mut(),
                4096,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        };
        if tramp_mem.is_null() {
            log("settings-spike: VirtualAlloc for trampoline failed, skipping");
            return;
        }
        let tramp_addr = tramp_mem as u64;
        let trampoline =
            build_trampoline(&WRAPPER_PROLOGUE, wrapper + WRAPPER_PROLOGUE.len() as u64);
        unsafe {
            std::ptr::copy_nonoverlapping(
                trampoline.as_ptr(),
                tramp_mem as *mut u8,
                trampoline.len(),
            );
        }
        // Publish before patching so the detour can never observe 0.
        TRAMPOLINE.store(tramp_addr as usize, Ordering::SeqCst);

        let patch = build_patch(detour as *const () as usize as u64);
        let mut old_protect: u32 = 0;
        let patched = unsafe {
            VirtualProtect(
                wrapper as *const c_void,
                WRAPPER_PROLOGUE.len(),
                PAGE_EXECUTE_READWRITE,
                &mut old_protect,
            )
        };
        if patched == 0 {
            TRAMPOLINE.store(0, Ordering::SeqCst);
            unsafe { VirtualFree(tramp_mem, 0, MEM_RELEASE) };
            log("settings-spike: VirtualProtect(wrapper) failed, skipping");
            return;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(
                patch.as_ptr(),
                wrapper as *mut u8,
                WRAPPER_PROLOGUE.len(),
            );
            FlushInstructionCache(
                GetCurrentProcess(),
                wrapper as *const c_void,
                WRAPPER_PROLOGUE.len(),
            );
            // Restore the page protection the wrapper page had (RX in
            // practice); fall back to RX if the query reported 0.
            let restore = if old_protect != 0 {
                old_protect
            } else {
                PAGE_EXECUTE_READ
            };
            let mut ignored: u32 = 0;
            VirtualProtect(
                wrapper as *const c_void,
                WRAPPER_PROLOGUE.len(),
                restore,
                &mut ignored,
            );
        }
        log(&format!(
            "settings-spike: log-only hook installed at wrapper {wrapper:#x} \
             (render {:#x}); open Discord Settings to trigger it",
            base + layout.render_rva
        ));
    }
}

#[cfg(windows)]
pub use runtime::run_spike;

#[cfg(not(windows))]
pub fn run_spike(log: &dyn Fn(&str), _config: &kryvcord_core::Config) {
    log("settings-spike: windows-only, skipping");
}

#[cfg(test)]
mod tests {
    use super::*;
    use kryvcord_core::builds::PINNED_SETTINGS_HOOK_LAYOUT;

    fn synthetic_wrapper() -> Vec<u8> {
        let mut b = vec![0u8; 0x30];
        b[..16].copy_from_slice(&WRAPPER_PROLOGUE);
        // call render at +0x25: e8 <disp> where disp targets render_rva.
        let call_off = PINNED_SETTINGS_HOOK_LAYOUT.call_render_offset as usize;
        let disp = (PINNED_SETTINGS_HOOK_LAYOUT.render_rva as i64
            - (PINNED_SETTINGS_HOOK_LAYOUT.wrapper_rva as i64 + call_off as i64 + 5))
            as i32;
        b[call_off] = 0xe8;
        b[call_off + 1..call_off + 5].copy_from_slice(&disp.to_le_bytes());
        b
    }

    #[test]
    fn verify_wrapper_accepts_pinned_bytes() {
        let b = synthetic_wrapper();
        assert!(verify_wrapper(&b, &PINNED_SETTINGS_HOOK_LAYOUT));
        // Corrupted prologue rejected.
        let mut bad = b.clone();
        bad[0] = 0x90;
        assert!(!verify_wrapper(&bad, &PINNED_SETTINGS_HOOK_LAYOUT));
        // Call to somewhere else rejected.
        let mut bad2 = b;
        bad2[PINNED_SETTINGS_HOOK_LAYOUT.call_render_offset as usize + 1] ^= 0xff;
        assert!(!verify_wrapper(&bad2, &PINNED_SETTINGS_HOOK_LAYOUT));
        // Short buffer rejected.
        assert!(!verify_wrapper(&[0x56], &PINNED_SETTINGS_HOOK_LAYOUT));
    }

    #[test]
    fn patch_and_trampoline_layout() {
        let patch = build_patch(0x4141_4242_4343_4444);
        assert_eq!(&patch[..2], &[0x48, 0xb8]);
        assert_eq!(&patch[2..10], &0x4141_4242_4343_4444u64.to_le_bytes());
        assert_eq!(&patch[10..12], &[0xff, 0xe0]);
        assert!(patch[12..].iter().all(|&x| x == 0x90));

        let tramp = build_trampoline(&WRAPPER_PROLOGUE, 0x1403ae299);
        assert_eq!(tramp.len(), 28);
        assert_eq!(&tramp[..16], &WRAPPER_PROLOGUE);
        assert_eq!(&tramp[16..18], &[0x48, 0xb8]);
        assert_eq!(&tramp[18..26], &0x1403ae299u64.to_le_bytes());
        assert_eq!(&tramp[26..28], &[0xff, 0xe0]);
    }
}
