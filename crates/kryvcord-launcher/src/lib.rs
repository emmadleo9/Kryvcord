//! Process launcher for the official Phoenix executable.
//!
//! Windows mechanics (the standard, well-understood mod-loader approach):
//! create the process suspended, write the loader DLL path into its
//! address space, queue `LoadLibraryW` as an APC on the suspended main
//! thread, then resume. By the time Phoenix's entry point runs, the
//! loader is already loaded. Nothing on disk is patched, and closing
//! Kryvcord simply means launching Discord normally again.
//!
//! This code is Windows-only; other platforms get a clear error (their
//! loaders — LD_PRELOAD / DYLD_INSERT — are roadmap items).

use std::path::{Path, PathBuf};

/// Candidate install locations for the official Phoenix executable,
/// in preference order. First existing file wins.
///
/// Preference matters: `%LOCALAPPDATA%\Discord\Discord.exe` is the small
/// Squirrel stub launcher, NOT the app — injecting/launching that would
/// lose the loader. Real installs live in versioned subdirectories
/// (`phoenix-2.0.x\Discord.exe` for Phoenix, `app-1.0.x\Discord.exe` for
/// the legacy Electron client), so Phoenix-versioned dirs come first.
pub fn default_discord_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.is_empty() {
            let base = PathBuf::from(&local);
            candidates.push(base.join("DiscordPhoenix").join("Discord.exe"));
            let discord_dir = base.join("Discord");
            if let Ok(entries) = std::fs::read_dir(&discord_dir) {
                let mut phoenix: Vec<PathBuf> = Vec::new();
                let mut others: Vec<PathBuf> = Vec::new();
                for entry in entries.flatten() {
                    let path = entry.path();
                    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    let exe = path.join("Discord.exe");
                    if !exe.exists() {
                        continue;
                    }
                    if name.starts_with("phoenix-") {
                        phoenix.push(exe);
                    } else if name.starts_with("app-") {
                        others.push(exe);
                    }
                }
                // Newest Phoenix first (by directory mtime, then name).
                phoenix.sort_by(|a, b| {
                    let ma = std::fs::metadata(a).and_then(|m| m.modified()).ok();
                    let mb = std::fs::metadata(b).and_then(|m| m.modified()).ok();
                    mb.cmp(&ma).then_with(|| b.cmp(a))
                });
                others.sort_by(|a, b| {
                    let ma = std::fs::metadata(a).and_then(|m| m.modified()).ok();
                    let mb = std::fs::metadata(b).and_then(|m| m.modified()).ok();
                    mb.cmp(&ma).then_with(|| b.cmp(a))
                });
                candidates.extend(phoenix);
                candidates.extend(others);
            }
            candidates.push(discord_dir.join("Discord.exe"));
        }
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        if !program_files.is_empty() {
            candidates.push(
                PathBuf::from(program_files)
                    .join("Discord")
                    .join("Discord.exe"),
            );
        }
    }
    candidates
}

/// Search the usual places for a built `kryvcord.dll`.
pub fn default_dll_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let cwd = std::env::current_dir().unwrap_or_default();
    candidates.push(cwd.join("target").join("release").join("kryvcord.dll"));
    candidates.push(
        cwd.join("target")
            .join("release")
            .join("kryvcord_loader.dll"),
    );
    candidates.push(cwd.join("target").join("debug").join("kryvcord.dll"));
    candidates.push(cwd.join("target").join("debug").join("kryvcord_loader.dll"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("kryvcord.dll"));
            candidates.push(dir.join("..").join("kryvcord.dll"));
        }
    }
    candidates
}

/// True when `path`'s file name looks like Kryvcord's own loader DLL.
/// Anything else passed via `--dll` is arbitrary native code loaded
/// into the Discord process — the CLI warns loudly for it.
pub fn is_kryvcord_dll_name(path: &Path) -> bool {
    match path.file_name().and_then(|n| n.to_str()) {
        Some(name) => {
            let lower = name.to_ascii_lowercase();
            lower == "kryvcord.dll" || lower == "kryvcord_loader.dll"
        }
        None => false,
    }
}

/// Launch `exe` (optionally loading `dll` into it first) with `args`.
/// Returns the child process id on Windows.
pub fn launch(exe: &Path, dll: Option<&Path>, args: &[String]) -> Result<u32, String> {
    #[cfg(windows)]
    {
        launch_windows(exe, dll, args)
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, dll, args);
        Err(
            "process launching with DLL loading is only implemented on Windows \
             (LD_PRELOAD / DYLD_INSERT loaders are roadmap items)"
                .to_string(),
        )
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn quoted(arg: &str) -> String {
    if arg.contains(' ') || arg.contains('"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

#[cfg(windows)]
fn launch_windows(exe: &Path, dll: Option<&Path>, args: &[String]) -> Result<u32, String> {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Memory::{
        VirtualAllocEx, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, QueueUserAPC, ResumeThread, CREATE_SUSPENDED, PROCESS_INFORMATION,
        STARTUPINFOW,
    };

    let exe_str = exe.to_string_lossy().into_owned();
    let mut command_line = quoted(&exe_str);
    for arg in args {
        command_line.push(' ');
        command_line.push_str(&quoted(arg));
    }
    let mut command_wide = wide(&command_line);
    let exe_wide = wide(&exe_str);

    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut proc: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

    let created = unsafe {
        CreateProcessW(
            exe_wide.as_ptr(),
            command_wide.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_SUSPENDED,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut proc,
        )
    };
    if created == 0 {
        return Err(format!(
            "CreateProcessW({}) failed: {}",
            exe_str,
            std::io::Error::last_os_error()
        ));
    }

    let fail = |proc: &PROCESS_INFORMATION, msg: String| -> String {
        unsafe {
            windows_sys::Win32::System::Threading::TerminateProcess(proc.hProcess, 1);
            CloseHandle(proc.hThread);
            CloseHandle(proc.hProcess);
        }
        msg
    };

    if let Some(dll_path) = dll {
        let dll_abs = std::fs::canonicalize(dll_path).unwrap_or_else(|_| dll_path.to_path_buf());
        let dll_str = dll_abs.to_string_lossy().into_owned();
        let dll_wide = wide(&dll_str);
        let size = dll_wide.len() * std::mem::size_of::<u16>();

        let remote = unsafe {
            VirtualAllocEx(
                proc.hProcess,
                ptr::null_mut(),
                size,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };
        if remote.is_null() {
            return Err(fail(
                &proc,
                format!(
                    "VirtualAllocEx for {} failed: {}",
                    dll_str,
                    std::io::Error::last_os_error()
                ),
            ));
        }
        let written = unsafe {
            WriteProcessMemory(
                proc.hProcess,
                remote,
                dll_wide.as_ptr() as *const c_void,
                size,
                ptr::null_mut(),
            )
        };
        if written == 0 {
            return Err(fail(
                &proc,
                format!(
                    "WriteProcessMemory failed: {}",
                    std::io::Error::last_os_error()
                ),
            ));
        }

        let kernel32 = wide("kernel32.dll");
        let load_library_addr = unsafe {
            let module: HANDLE = GetModuleHandleW(kernel32.as_ptr());
            if module.is_null() {
                return Err(fail(
                    &proc,
                    format!(
                        "GetModuleHandleW(kernel32) failed: {}",
                        std::io::Error::last_os_error()
                    ),
                ));
            }
            let name = b"LoadLibraryW\0";
            match GetProcAddress(module, name.as_ptr()) {
                Some(farproc) => farproc as usize,
                None => {
                    return Err(fail(
                        &proc,
                        format!(
                            "GetProcAddress(LoadLibraryW) failed: {}",
                            std::io::Error::last_os_error()
                        ),
                    ))
                }
            }
        };

        // SAFETY: `load_library_addr` is kernel32!LoadLibraryW in this
        // process; kernel32 is mapped at the same address in the child
        // (same boot session, ASLR per-boot for system DLLs). The APC
        // only runs once the thread is resumed, after the write above.
        let apc_fn: usize = load_library_addr;
        let queued = unsafe {
            QueueUserAPC(
                Some(std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(apc_fn)),
                proc.hThread,
                remote as usize,
            )
        };
        if queued == 0 {
            return Err(fail(
                &proc,
                format!(
                    "QueueUserAPC(LoadLibraryW) failed: {}",
                    std::io::Error::last_os_error()
                ),
            ));
        }
        eprintln!(
            "[kryvcord] queued {} into pid {}",
            dll_str, proc.dwProcessId
        );
    }

    unsafe {
        ResumeThread(proc.hThread);
        CloseHandle(proc.hThread);
        CloseHandle(proc.hProcess);
    }
    Ok(proc.dwProcessId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kryvcord_dll_names_recognized() {
        assert!(is_kryvcord_dll_name(Path::new(
            r"C:\build\target\release\kryvcord.dll"
        )));
        assert!(is_kryvcord_dll_name(Path::new("KRYVCORD_LOADER.DLL")));
        assert!(!is_kryvcord_dll_name(Path::new(r"C:\evil\other.dll")));
        assert!(!is_kryvcord_dll_name(Path::new(
            r"C:\evil\kryvcord.dll.bak"
        )));
        assert!(!is_kryvcord_dll_name(Path::new("")));
    }
}
