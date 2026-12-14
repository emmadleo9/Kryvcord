//! Kryvcord MITM proxy: the network transport layer.
//!
//! Terminates TLS for Discord hosts with the per-install constrained CA,
//! runs REST and Gateway traffic through the plugin registry, and tunnels
//! everything else untouched. See `docs/ARCHITECTURE.md`.

pub mod ca;
pub mod codec;
pub mod server;

pub use ca::{ensure_ca, Ca};
pub use server::serve;

/// Convenience entry: load/generate the CA under `config_dir/ca`, then
/// serve the proxy on `addr` until the serve future is dropped.
pub async fn run(
    addr: std::net::SocketAddr,
    registry: std::sync::Arc<tokio::sync::Mutex<kryvcord_core::Registry>>,
    config_dir: &std::path::Path,
) -> std::io::Result<()> {
    let ca = ensure_ca(config_dir)?;
    serve(addr, registry, ca).await
}
