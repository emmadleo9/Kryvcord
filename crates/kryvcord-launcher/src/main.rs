//! Standalone launcher binary: `kryvcord-launcher <Discord.exe> [kryvcord.dll|-] [args...]`

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: kryvcord-launcher <path-to-Discord.exe> <path-to-kryvcord.dll|- > [discord args...]");
        return ExitCode::from(2);
    }
    let exe = PathBuf::from(&args[0]);
    let dll = if args[1] == "-" {
        None
    } else {
        Some(PathBuf::from(&args[1]))
    };
    let rest: Vec<String> = args[2..].to_vec();
    match kryvcord_launcher::launch(&exe, dll.as_deref(), &rest) {
        Ok(pid) => {
            println!("launched {} (pid {})", exe.display(), pid);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("launch failed: {e}");
            ExitCode::FAILURE
        }
    }
}
