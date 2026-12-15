//! Kryvcord MITM proxy: the network transport layer.
//!
//! DISABLED BY DEFAULT — NOT part of v0.1. All MITM code in this crate
//! (`ca`, `codec`, `server`, and [`run`]'s real implementation) sits behind
//! the `mitm-experimental` Cargo feature, which is off unless explicitly
//! enabled with `--features mitm-experimental`. Without the feature this
//! crate is an inert stub: no CA is generated, no TLS is terminated, and
//! [`run`] returns an error.
//!
//! Risks of enabling `mitm-experimental` (read before even considering it):
//! - It terminates TLS for Discord domains with a locally generated CA
//!   whose private key (`%LOCALAPPDATA%\Kryvcord\ca\kryvcord-ca.key.pem`)
//!   must be installed into the Windows user Root store via `certutil`.
//!   Anyone/process with that key + store entry can impersonate Discord
//!   domains to this user. X.509 name constraints limit leaf issuance to
//!   `discord.com` / `discordapp.com` / `discord.gg`, but the key is still
//!   effectively a password for those domains. On Windows the key file
//!   gets no ACL hardening beyond default user-profile permissions.
//! - Decrypted REST/Gateway traffic passes through the plugin API
//!   (`kryvcord-api::Event`), but plugins never see credentials: every
//!   event is sanitized before dispatch (`Event::sanitized` — sensitive
//!   headers incl. `Authorization` and values under sensitive JSON keys
//!   such as Identify `token` are replaced with `[redacted]`), and
//!   `Registry::dispatch` re-sanitizes as defense in depth. Upstream
//!   forwarding still uses the original bytes on `Pass`. This removes
//!   the plugin-API credential leak; it does not remove the MITM risks
//!   above (decrypted traffic still transits this process), so the
//!   feature stays off by default and out of v0.1.
//! - Intercepted traffic is observable/modifiable by every loaded plugin.
//!   Built-ins only today; there is no sandbox.

#[cfg(feature = "mitm-experimental")]
pub mod ca;
#[cfg(feature = "mitm-experimental")]
pub mod codec;
#[cfg(feature = "mitm-experimental")]
pub mod server;

#[cfg(feature = "mitm-experimental")]
pub use ca::{ensure_ca, Ca};
#[cfg(feature = "mitm-experimental")]
pub use server::serve;

/// Convenience entry: load/generate the CA under `config_dir/ca`, then
/// serve the proxy on `addr` until the serve future is dropped.
///
/// With `mitm-experimental` disabled (the default) this always errors and
/// touches nothing on disk.
#[cfg(feature = "mitm-experimental")]
pub async fn run(
    addr: std::net::SocketAddr,
    registry: std::sync::Arc<tokio::sync::Mutex<kryvcord_core::Registry>>,
    config_dir: &std::path::Path,
) -> std::io::Result<()> {
    let ca = ensure_ca(config_dir)?;
    serve(addr, registry, ca).await
}

#[cfg(not(feature = "mitm-experimental"))]
pub async fn run(
    _addr: std::net::SocketAddr,
    _registry: std::sync::Arc<tokio::sync::Mutex<kryvcord_core::Registry>>,
    _config_dir: &std::path::Path,
) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "MITM proxy disabled: rebuild with --features mitm-experimental \
         (off by default, not in v0.1 — see kryvcord-proxy crate docs for risks)",
    ))
}
