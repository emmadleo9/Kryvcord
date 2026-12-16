//! `kryvcord` CLI: doctor / ca / plugins / proxy / launch.

#[cfg(feature = "mitm-experimental")]
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
#[cfg(feature = "mitm-experimental")]
use std::sync::Arc;

use kryvcord_core::{config_dir, Registry};
use sha2::{Digest, Sha256};
#[cfg(feature = "mitm-experimental")]
use tokio::sync::Mutex;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "kryvcord {VERSION} — client mod platform for Discord Phoenix (official Rust client)\n\
\n\
USAGE:\n\
  kryvcord doctor\n\
    Check Phoenix install, CA status, and build artifacts.\n\
  kryvcord ca\n\
    [mitm-experimental only, OFF by default] Generate/load the per-install local CA.\n\
  kryvcord plugins [list|enable <id>|disable <id>|allow-mutation <id>|deny-mutation <id>|search <query>]\n\
    List built-in plugins or toggle them (persisted in config.json).\n\
    Enabling lets a plugin observe only: mutation (Changed/Drop/Reply)\n\
    requires the explicit per-plugin opt-in `allow-mutation` (default deny).\n\
    `search <query>` filters plugins by id, name, or description (case-insensitive).\n\
  kryvcord themes [list|show <name>|set <name>|clear|import <.theme.css>]\n\
    List/show/select local themes (JSON files in <config dir>/themes).\n\
    v0.1 stores the selection locally only: applying a theme to the\n\
    Phoenix UI is blocked pending a per-build GPUI locator.\n\
    `import` parses a Vencord .theme.css into Kryvcord JSON (mana format).\n\
  kryvcord probe [--exe <path>]\n\
    Read-only locator spike: scan a Phoenix binary for structural\n\
    theme anchors (.rdata strings) and rip-relative LEA code xrefs.\n\
    External analysis only; never runs inside Phoenix.\n\
  kryvcord proxy [--port 18080]\n\
    [mitm-experimental only, OFF by default] Run the MITM proxy only.\n\
  kryvcord launch [--exe <path>] [--dll <path>] [--port 18080] [--no-proxy] [--no-loader] [-- <discord args>]\n\
    Launch official Phoenix. Proxy/--proxy-server injection only in builds\n\
    made with --features mitm-experimental (off by default, not in v0.1).\n\
  kryvcord update\
    Check for a new release on GitHub (informational only, never breaks the client).\
  kryvcord import-vencord [--path <settings.json>]\n\
    Import Vencord/Vesktop/Equicord settings.json: map plugin enables\n\
    1:1 to Kryvcord built-ins and persist to config.json.\n\
\n\
Registry commands (doctor/plugins/themes/import-vencord/proxy/launch) accept\n\
--config <dir> to use a custom config directory instead of the default.\n\
\n\
Requires a legitimate Phoenix install (Discord Settings → Phoenix, Nitro\n\
Early Access or free rollout). Kryvcord never patches Discord files."
    );
}

fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

fn config_path_for(args: &[String]) -> PathBuf {
    if let Some(custom) = flag_value(args, "--config") {
        let candidate = PathBuf::from(custom).join("config.json");
        let default = config_path();
        if candidate != default {
            eprintln!(
                "[kryvcord] warning: using custom config path: {} (default: {})",
                candidate.display(),
                default.display()
            );
        }
        candidate
    } else {
        config_path()
    }
}

fn load_registry(args: &[String]) -> Registry {
    let mut registry = Registry::load(&config_path_for(args));
    kryvcord_plugins::register_builtins(&mut registry);
    registry
}

fn save_registry(registry: &Registry, args: &[String]) -> Result<(), String> {
    registry
        .config()
        .save(&config_path_for(args))
        .map_err(|e| format!("saving {}: {e}", config_path_for(args).display()))
}

fn sha256_hex_of_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        use std::io::Read;
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

fn sha256_hex_of_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn cmd_probe(args: &[String]) -> Result<(), String> {
    use kryvcord_core::locator;

    let exe = match flag_value(args, "--exe") {
        Some(path) => PathBuf::from(path),
        None => kryvcord_launcher::default_discord_candidates()
            .into_iter()
            .find(|p| p.exists())
            .ok_or("no Phoenix binary found (pass --exe <path>)")?,
    };
    println!("probe: scanning {} (read-only, external)...", exe.display());
    let data = std::fs::read(&exe).map_err(|e| format!("reading {}: {e}", exe.display()))?;
    let hash = sha256_hex_of_bytes(&data);
    println!("size: {} bytes", data.len());
    println!("sha256: {hash}");
    let exe_name = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let report =
        locator::probe(&data).map_err(|e| format!("probe failed (not a PE image?): {e}"))?;
    match kryvcord_core::builds::known_by_sha256(&hash)
        .or_else(|| kryvcord_core::builds::known_by_exe(&exe_name, data.len() as u64))
    {
        Some(build) => println!("known build: {} (pinned fingerprint)", build.version),
        None => println!("known build: no (anchors below are best-effort for unknown builds)"),
    }

    println!("\nsections:");
    for s in &report.sections {
        println!(
            "  {:<10} RVA {:#010x} raw {:#x}+{:#x}",
            s.name, s.virtual_address, s.raw_ptr, s.raw_size
        );
    }

    println!("\nanchors:");
    for anchor in &report.anchors {
        println!("  {}: {} occurrence(s)", anchor.name, anchor.hits.len());
        for (off, rva, run_rva) in anchor.hits.iter().take(6) {
            println!("    off {off:#x} RVA {rva:#x} (string run-start RVA {run_rva:#x})");
        }
    }

    println!(
        "\nLEA code xrefs to anchors ({} total, {} .pdata functions):",
        report.xrefs.len(),
        report.function_count
    );
    for xref in &report.xrefs {
        match xref.function {
            Some((begin, end)) => println!(
                "  code RVA {:#x} in func {:#x}..{:#x} ({} bytes) -> anchor RVA {:#x} [{}]",
                xref.code_rva,
                begin,
                end,
                end - begin,
                xref.target_rva,
                xref.anchor
            ),
            None => println!(
                "  code RVA {:#x} (no .pdata function) -> anchor RVA {:#x} [{}]",
                xref.code_rva, xref.target_rva, xref.anchor
            ),
        }
        if !xref.callers.is_empty() {
            let shown: Vec<String> = xref
                .callers
                .iter()
                .take(6)
                .map(|c| format!("{c:#x}"))
                .collect();
            println!(
                "    direct callers of func: {} ({})",
                xref.callers.len(),
                shown.join(", ")
            );
        }
    }
    if !report.function_refs.is_empty() {
        println!(
            "\ndata refs to xref/caller functions ({} total):",
            report.function_refs.len()
        );
        for r in &report.function_refs {
            println!(
                "  func {:#x} referenced by {} {:#x} ({})",
                r.target_rva, r.section, r.ref_rva, r.kind
            );
        }
    }
    println!("\nnote: anchors + xrefs locate theme code regions; an actual GPUI hook still needs disassembly of the surrounding functions (not done by this probe).");
    Ok(())
}

fn cmd_doctor(args: &[String]) -> Result<(), String> {
    println!("kryvcord {VERSION}");
    let dir = config_dir();
    println!("config dir : {}", dir.display());
    println!(
        "config file: {} {}",
        config_path_for(args).display(),
        if config_path_for(args).exists() {
            "(exists)"
        } else {
            "(defaults)"
        }
    );

    println!("\nPhoenix candidates:");
    let mut found = None;
    for candidate in kryvcord_launcher::default_discord_candidates() {
        let exists = candidate.exists();
        println!(
            "  [{}] {}",
            if exists { "ok" } else { "  " },
            candidate.display()
        );
        if exists && found.is_none() {
            found = Some(candidate);
        }
    }
    match &found {
        Some(exe) => {
            let size = std::fs::metadata(exe).map(|m| m.len()).unwrap_or(0);
            println!("using first found: {} ({} bytes)", exe.display(), size);
            let hash = sha256_hex_of_file(exe);
            if let Some(hash) = &hash {
                println!("exe sha256: {hash}");
            }
            let exe_name = exe
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let known = hash
                .as_deref()
                .and_then(kryvcord_core::builds::known_by_sha256)
                .or_else(|| kryvcord_core::builds::known_by_exe(&exe_name, size));
            match known {
                Some(build) => println!(
                    "known build: {} (pinned fingerprint; no GPUI locators yet — UI features inactive, fail-soft)",
                    build.version
                ),
                None => println!("known build: no (unknown/unpinned Phoenix build; UI features inactive)"),
            }
        }
        None => println!(
            "  -> no Phoenix found. Enable Phoenix in Discord (Settings → Phoenix), \
             or pass --exe <path> to launch."
        ),
    }

    println!("\nLocal CA:");
    #[cfg(feature = "mitm-experimental")]
    {
        let ca_dir = dir.join("ca");
        let cert = ca_dir.join(kryvcord_proxy::ca::CA_CERT_FILE);
        let key = ca_dir.join(kryvcord_proxy::ca::CA_KEY_FILE);
        if cert.exists() && key.exists() {
            match kryvcord_proxy::ca::Ca::load_or_generate(&ca_dir) {
                Ok(ca) => println!("  fingerprint: {}", ca.fingerprint()),
                Err(e) => println!("  error loading CA: {e}"),
            }
        } else {
            println!("  not created yet — run `kryvcord ca`");
        }
    }
    #[cfg(not(feature = "mitm-experimental"))]
    println!("  disabled (built without mitm-experimental; no CA generated or trusted)");

    println!("\nLoader DLL candidates:");
    for candidate in kryvcord_launcher::default_dll_candidates() {
        println!(
            "  [{}] {}",
            if candidate.exists() { "ok" } else { "  " },
            candidate.display()
        );
    }

    println!("\nPlugins:");
    let registry = load_registry(args);
    for manifest in registry.manifests() {
        let enabled = registry.is_enabled(&manifest.id).unwrap_or(false);
        println!(
            "  [{}] {:<16} {}",
            if enabled { "x" } else { " " },
            manifest.id,
            manifest.name
        );
    }
    Ok(())
}

fn cmd_ca() -> Result<(), String> {
    #[cfg(not(feature = "mitm-experimental"))]
    {
        Err(
            "disabled: MITM/CA support requires --features mitm-experimental \
             (off by default, not in v0.1). No CA was generated."
                .to_string(),
        )
    }
    #[cfg(feature = "mitm-experimental")]
    {
        let dir = config_dir();
        let ca = kryvcord_proxy::ensure_ca(&dir).map_err(|e| e.to_string())?;
        let cert = ca.dir.join(kryvcord_proxy::ca::CA_CERT_FILE);
        println!("CA certificate : {}", cert.display());
        println!(
            "CA private key : {} (keep private!)",
            ca.dir.join(kryvcord_proxy::ca::CA_KEY_FILE).display()
        );
        println!("SHA-256 fingerprint: {}", ca.fingerprint());
        println!("\nTrust this CA for your Windows user account only:");
        println!("  certutil -addstore -user Root \"{}\"", cert.display());
        println!("Remove it again with:");
        println!("  certutil -delstore -user Root \"Kryvcord Local CA\"");
        println!(
            "\nThe certificate is name-constrained to discord.com, discordapp.com and discord.gg."
        );
        Ok(())
    }
}

async fn cmd_update() -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("kryvcord/{VERSION}"))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("building HTTP client: {e}"))?;

    let url = "https://api.github.com/repos/emmadleo9/Kryvcord/releases/latest";
    let response: reqwest::Response = client.get(url).send().await.map_err(|e| {
        format!(
            "update check failed (network): {e}\n  This is informational only — Kryvcord continues to work."
        )
    })?;
    let release: serde_json::Value = response.json().await.map_err(|e| {
        format!(
            "update check failed (parsing GitHub response): {e}\n  This is informational only — Kryvcord continues to work."
        )
    })?;

    let latest = release
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let html_url = release
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/emmadleo9/Kryvcord/releases");

    if latest == VERSION || latest == "unknown" {
        println!("kryvcord {VERSION} is up to date.");
    } else {
        println!("Update available: {VERSION} -> {latest}");
        println!("Download: {html_url}");
        println!("\nThis check is informational only — Kryvcord continues to work.");
    }
    Ok(())
}

fn cmd_plugins(args: &[String]) -> Result<(), String> {
    let mut registry = load_registry(args);
    match args.first().map(|s| s.as_str()) {
        None | Some("list") => {
            for manifest in registry.manifests() {
                let enabled = registry.is_enabled(&manifest.id).unwrap_or(false);
                let mutate = registry.is_mutation_allowed(&manifest.id).unwrap_or(false);
                let perms: Vec<String> = manifest
                    .permissions
                    .iter()
                    .map(|p| format!("{:?}", p))
                    .collect();
                println!(
                    "[{}] {:<16} {:<18} default={} mutate={}  {}\n     {}",
                    if enabled { "x" } else { " " },
                    manifest.id,
                    manifest.name,
                    manifest.enabled_by_default,
                    if mutate { "allow" } else { "deny" },
                    perms.join(", "),
                    manifest.description
                );
            }
            Ok(())
        }
        Some("enable") | Some("disable") => {
            let id = args
                .get(1)
                .ok_or_else(|| "usage: kryvcord plugins enable|disable <id>".to_string())?;
            let enable = args[0] == "enable";
            if registry.set_enabled(id, enable) {
                save_registry(&registry, args)?;
                println!(
                    "plugin {id} {}",
                    if enable { "enabled" } else { "disabled" }
                );
                if enable && !registry.is_mutation_allowed(id).unwrap_or(false) {
                    println!(
                        "note: mutation is still denied for {id} — run `kryvcord plugins allow-mutation {id}` to let it change/drop traffic"
                    );
                }
                Ok(())
            } else {
                Err(format!("unknown plugin id: {id}"))
            }
        }
        Some("allow-mutation") | Some("deny-mutation") => {
            let id = args.get(1).ok_or_else(|| {
                "usage: kryvcord plugins allow-mutation|deny-mutation <id>".to_string()
            })?;
            let allow = args[0] == "allow-mutation";
            if registry.set_mutation_allowed(id, allow) {
                save_registry(&registry, args)?;
                println!(
                    "plugin {id} mutation {}",
                    if allow { "allowed" } else { "denied" }
                );
                Ok(())
            } else {
                Err(format!("unknown plugin id: {id}"))
            }
        }
        Some("search") => {
            let query = args.get(1).ok_or_else(|| {
                "usage: kryvcord plugins search <query>".to_string()
            })?;
            let q = query.to_ascii_lowercase();
            let mut found = false;
            for manifest in registry.manifests() {
                let haystack = format!("{} {} {}", manifest.id, manifest.name, manifest.description)
                    .to_ascii_lowercase();
                if haystack.contains(&q) {
                    found = true;
                    let enabled = registry.is_enabled(&manifest.id).unwrap_or(false);
                    let mutate = registry.is_mutation_allowed(&manifest.id).unwrap_or(false);
                    println!(
                        "[{}] {:<16} {:<18} default={} mutate={}  {}\n     {}",
                        if enabled { "x" } else { " " },
                        manifest.id,
                        manifest.name,
                        manifest.enabled_by_default,
                        if mutate { "allow" } else { "deny" },
                        manifest
                            .permissions
                            .iter()
                            .map(|p| format!("{:?}", p))
                            .collect::<Vec<_>>()
                            .join(", "),
                        manifest.description
                    );
                }
            }
            if !found {
                println!("no plugins matched '{query}'");
            }
            Ok(())
        }
        Some(other) => Err(format!(
            "unknown plugins subcommand: {other} (try list|enable <id>|disable <id>|allow-mutation <id>|deny-mutation <id>|search <query>)"
        )),
    }
}

fn find_vencord_settings() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(appdata);
        candidates.push(base.join("vencord").join("settings.json"));
        candidates.push(base.join("Vesktop").join("settings.json"));
        candidates.push(base.join("Equicord").join("settings.json"));
    }
    candidates.into_iter().filter(|p| p.exists()).collect()
}

fn cmd_import_vencord(args: &[String]) -> Result<(), String> {
    let explicit_path = flag_value(args, "--path");
    let mut settings_paths = Vec::new();
    if let Some(p) = explicit_path {
        let path = PathBuf::from(p);
        if !path.exists() {
            return Err(format!("settings file not found: {}", path.display()));
        }
        settings_paths.push(path);
    } else {
        settings_paths = find_vencord_settings();
        if settings_paths.is_empty() {
            return Err(
                "no Vencord/Vesktop/Equicord settings.json found. Pass --path <file> or ensure one is installed."
                    .to_string(),
            );
        }
        println!("found settings files:");
        for p in &settings_paths {
            println!("  {}", p.display());
        }
    }

    let mut registry = load_registry(args);
    let mut imported = 0;
    let mut skipped = 0;

    for path in &settings_paths {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))?;

        // Vencord settings format: { "plugins": { "plugin-id": true/false, ... }, "settings": { ... } }
        // Vesktop/Equicord may have slightly different structures.
        let plugins_obj = value.get("plugins").and_then(|v| v.as_object());
        let settings_obj = value.get("settings").and_then(|v| v.as_object());

        if let Some(plugins) = plugins_obj {
            for (vencord_id, enabled_val) in plugins {
                let enabled = enabled_val.as_bool().unwrap_or(false);
                if let Some(kryvcord_id) = map_vencord_plugin(vencord_id) {
                    if registry.set_enabled(&kryvcord_id, enabled) {
                        println!(
                            "  {} -> {} ({})",
                            vencord_id,
                            kryvcord_id,
                            if enabled { "enabled" } else { "disabled" }
                        );
                        imported += 1;
                    } else {
                        println!(
                            "  {} -> {} (unknown Kryvcord plugin, skipped)",
                            vencord_id, kryvcord_id
                        );
                        skipped += 1;
                    }
                } else {
                    println!("  {} (no Kryvcord equivalent, skipped)", vencord_id);
                    skipped += 1;
                }
            }
        }

        if let Some(settings) = settings_obj {
            for (plugin_id, plugin_settings) in settings {
                if let Some(kryvcord_id) = map_vencord_plugin(plugin_id) {
                    if let Some(obj) = plugin_settings.as_object() {
                        for (key, val) in obj {
                            registry
                                .config_mut()
                                .settings
                                .entry(kryvcord_id.clone())
                                .or_default()
                                .insert(key.clone(), val.clone());
                        }
                        println!(
                            "  imported settings for {} ({} keys)",
                            kryvcord_id,
                            obj.len()
                        );
                    }
                }
            }
        }
    }

    save_registry(&registry, args)?;
    println!(
        "\nimport complete: {} plugins mapped, {} skipped",
        imported, skipped
    );
    println!(
        "note: mutation opt-in is NOT granted by import (default deny) — run `kryvcord plugins allow-mutation <id>` per plugin"
    );
    Ok(())
}

fn map_vencord_plugin(vencord_id: &str) -> Option<String> {
    // Map Vencord plugin IDs to Kryvcord built-in IDs.
    // Vencord uses kebab-case; our built-ins use kebab-case too.
    match vencord_id {
        "notrack" | "no-track" | "no_telemetry" => Some("no-telemetry".to_string()),
        "clearurls" | "clear-urls" => Some("clear-urls".to_string()),
        "silenttyping" | "silent-typing" => Some("silent-typing".to_string()),
        "wordcount" | "word-count" => Some("word-count".to_string()),
        "textreplace" | "text-replace" => Some("text-replace".to_string()),
        "fake-nitro" | "fakenitro" => None, // Not implemented in v0.1
        "message-logger" | "messagelogger" => None, // Not implemented in v0.1
        _ => None,
    }
}

fn cmd_themes(args: &[String]) -> Result<(), String> {
    use kryvcord_core::theme;

    let dir = theme::themes_dir();
    let mut registry = load_registry(args);
    let active = registry.config().theme.clone();
    match args.first().map(|s| s.as_str()) {
        None | Some("list") => {
            println!("themes dir: {}", dir.display());
            for t in theme::builtin_themes() {
                let mark = if active.as_deref() == Some(t.name.as_str()) {
                    "*"
                } else {
                    " "
                };
                println!(
                    "[{mark}] {:<16} (built-in, {} colors)",
                    t.name,
                    t.colors.len()
                );
            }
            for path in theme::theme_files(&dir) {
                match theme::Theme::load_many(&path) {
                    Ok(themes) => {
                        for t in &themes {
                            let mark = if active.as_ref().is_some_and(|a| t.matches(a)) {
                                "*"
                            } else {
                                " "
                            };
                            println!(
                                "[{mark}] {:<16} (id {}, {} colors)  {}",
                                t.name,
                                t.effective_id(),
                                t.colors.len(),
                                path.display()
                            );
                        }
                    }
                    Err(e) => println!("[!] invalid theme file {}: {e}", path.display()),
                }
            }
            if active.is_some() {
                println!("* = selected (stored locally in config.json)");
            }
            println!("note: applying themes to the Phoenix UI is blocked pending a per-build GPUI locator (v0.1)");
            Ok(())
        }
        Some("show") => {
            let name = args
                .get(1)
                .ok_or_else(|| "usage: kryvcord themes show <name>".to_string())?;
            match theme::find_theme(&dir, name)? {
                Some(t) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&t).map_err(|e| e.to_string())?
                    );
                    Ok(())
                }
                None => Err(format!("unknown theme: {name}")),
            }
        }
        Some("set") => {
            let name = args
                .get(1)
                .ok_or_else(|| "usage: kryvcord themes set <name>".to_string())?;
            match theme::find_theme(&dir, name)? {
                Some(_) => {
                    registry.config_mut().theme = Some(name.clone());
                    save_registry(&registry, args)?;
                    println!(
                        "theme {name} selected (saved to {})",
                        config_path_for(args).display()
                    );
                    println!("note: not applied to Phoenix yet — needs a GPUI locator for your build (blocked in v0.1)");
                    Ok(())
                }
                None => Err(format!("unknown theme: {name}")),
            }
        }
        Some("clear") => {
            registry.config_mut().theme = None;
            save_registry(&registry, args)?;
            println!("theme selection cleared");
            Ok(())
        }
        Some("import") => {
            let css_path = args
                .get(1)
                .ok_or_else(|| "usage: kryvcord themes import <.theme.css>".to_string())?;
            cmd_theme_import(css_path)
        }
        Some(other) => Err(format!(
            "unknown themes subcommand: {other} (try list|show|set|clear|import)"
        )),
    }
}

fn cmd_theme_import(css_path: &str) -> Result<(), String> {
    use kryvcord_core::theme;

    let path = PathBuf::from(css_path);
    if !path.is_file() {
        return Err(format!("theme file not found: {}", path.display()));
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("css"))
    {
        return Err(format!(
            "theme import expects a .theme.css file, got: {}",
            path.display()
        ));
    }

    let css =
        std::fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;

    // Fallback display name from the file stem ("foo.theme.css" -> "foo");
    // an `@name` meta tag inside the file takes precedence (see core).
    let mut fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported")
        .to_string();
    if let Some(stem) = fallback
        .to_ascii_lowercase()
        .ends_with(".theme")
        .then(|| fallback[..fallback.len() - ".theme".len()].to_string())
    {
        fallback = stem;
    }

    let theme = theme::parse_css_theme(&css, &fallback)?;
    let out_dir = theme::themes_dir();
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("creating themes dir {}: {e}", out_dir.display()))?;
    let out_path = out_dir.join(format!("{}.json", theme.effective_id()));
    let overwritten = out_path.exists();
    let json = serde_json::to_string_pretty(&theme).map_err(|e| e.to_string())?;
    std::fs::write(&out_path, json).map_err(|e| format!("writing {}: {e}", out_path.display()))?;

    println!(
        "imported theme '{}' (id {}, {} colors) -> {}{}",
        theme.name,
        theme.effective_id(),
        theme.colors.len(),
        out_path.display(),
        if overwritten { " (overwritten)" } else { "" }
    );
    println!(
        "run `kryvcord themes set {}` to select it",
        theme.effective_id()
    );
    println!(
        "note: not applied to Phoenix yet — needs a GPUI locator for your build (blocked in v0.1)"
    );
    Ok(())
}

#[cfg(feature = "mitm-experimental")]
fn parse_port(args: &[String]) -> Result<u16, String> {
    let mut port = 18080u16;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--port" {
            let next = args.get(i + 1).ok_or("missing value for --port")?;
            port = next.parse().map_err(|_| format!("invalid port: {next}"))?;
            i += 2;
        } else {
            i += 1;
        }
    }
    Ok(port)
}

async fn cmd_proxy(args: &[String]) -> Result<(), String> {
    #[cfg(not(feature = "mitm-experimental"))]
    {
        let _ = args;
        Err(
            "disabled: MITM proxy requires --features mitm-experimental \
             (off by default, not in v0.1). Nothing was started."
                .to_string(),
        )
    }
    #[cfg(feature = "mitm-experimental")]
    {
        let port = parse_port(args)?;
        let registry = Arc::new(Mutex::new(load_registry(args)));
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        println!("proxy on http://{addr} — point Phoenix at it with --proxy-server=http://{addr}");
        let dir = config_dir();
        tokio::select! {
            result = kryvcord_proxy::run(addr, registry, &dir) => {
                result.map_err(|e| e.to_string())
            }
            _ = tokio::signal::ctrl_c() => {
                println!("\nshutting down proxy");
                Ok(())
            }
        }
    }
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

#[allow(unused_mut)] // final_args/proxy_handle only mutate under mitm-experimental
async fn cmd_launch(args: &[String]) -> Result<(), String> {
    let (flag_args, discord_args): (&[String], &[String]) =
        match args.iter().position(|a| a == "--") {
            Some(idx) => (&args[..idx], &args[idx + 1..]),
            None => (args, &[]),
        };

    let exe: PathBuf = match flag_value(flag_args, "--exe") {
        Some(p) => PathBuf::from(p),
        None => kryvcord_launcher::default_discord_candidates()
            .into_iter()
            .find(|p| p.exists())
            .ok_or_else(|| {
                "no Phoenix executable found (run `kryvcord doctor`); \
                 enable Phoenix in Discord Settings or pass --exe <path>"
                    .to_string()
            })?,
    };

    let no_proxy = has_flag(flag_args, "--no-proxy");
    let no_loader = has_flag(flag_args, "--no-loader");

    let mut final_args: Vec<String> = discord_args.to_vec();
    let mut proxy_handle: Option<tokio::task::JoinHandle<()>> = None;
    #[cfg(feature = "mitm-experimental")]
    let port = parse_port(flag_args)?;
    #[cfg(feature = "mitm-experimental")]
    if !no_proxy {
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let registry = Arc::new(Mutex::new(load_registry(flag_args)));
        let dir = config_dir();
        proxy_handle = Some(tokio::spawn(async move {
            let _ = kryvcord_proxy::run(addr, registry, &dir).await;
        }));
        if !final_args.iter().any(|a| a.starts_with("--proxy-server")) {
            final_args.push(format!("--proxy-server=http://127.0.0.1:{port}"));
        }
        // The proxy needs a moment to bind before Phoenix connects.
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    #[cfg(not(feature = "mitm-experimental"))]
    if !no_proxy {
        eprintln!("[kryvcord] MITM proxy disabled in this build (no --features mitm-experimental); launching without proxy");
    }

    let dll: Option<PathBuf> = if no_loader {
        None
    } else {
        match flag_value(flag_args, "--dll") {
            Some(p) => {
                let path = PathBuf::from(&p);
                if !path.exists() {
                    return Err(format!("--dll {} does not exist", path.display()));
                }
                eprintln!(
                    "[kryvcord] warning: loading DLL {} into Discord at your explicit \
                     request. Kryvcord does not verify arbitrary DLLs: only pass a \
                     kryvcord.dll you built yourself.",
                    path.display()
                );
                if !kryvcord_launcher::is_kryvcord_dll_name(&path) {
                    eprintln!(
                        "[kryvcord] warning: {} does not look like Kryvcord's own loader \
                         DLL (kryvcord.dll); it will run with full access inside Discord.",
                        path.display()
                    );
                }
                Some(path)
            }
            None => kryvcord_launcher::default_dll_candidates()
                .into_iter()
                .find(|p| p.exists()),
        }
    };
    if !no_loader && dll.is_none() {
        eprintln!(
            "[kryvcord] warning: kryvcord.dll not found — launching without the in-process loader"
        );
    }

    let pid = kryvcord_launcher::launch(&exe, dll.as_deref(), &final_args)?;
    println!("launched {} (pid {pid})", exe.display());

    if let Some(_proxy) = proxy_handle {
        println!("proxy running — press Ctrl+C to stop Kryvcord (Discord keeps running)");
        tokio::signal::ctrl_c()
            .await
            .map_err(|e| format!("waiting for Ctrl+C: {e}"))?;
        println!("shutting down proxy");
    }
    Ok(())
}

async fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        None | Some("--help") | Some("-h") | Some("help") => {
            print_help();
            Ok(())
        }
        Some("doctor") => cmd_doctor(&args[1..]),
        Some("ca") => cmd_ca(),
        Some("plugins") => cmd_plugins(&args[1..]),
        Some("themes") | Some("theme") => cmd_themes(&args[1..]),
        Some("import-vencord") => cmd_import_vencord(&args[1..]),
        Some("probe") => cmd_probe(&args[1..]),
        Some("proxy") => cmd_proxy(&args[1..]).await,
        Some("launch") => cmd_launch(&args[1..]).await,
        Some("update") => cmd_update().await,
        Some(other) => {
            eprintln!("unknown command: {other}\n");
            print_help();
            Err(format!("unknown command: {other}"))
        }
    }
}

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("failed to start tokio runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kryvcord: {e}");
            ExitCode::FAILURE
        }
    }
}
