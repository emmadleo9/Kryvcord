//! Per-install local CA for CONNECT/TLS interception.
//!
//! The CA certificate carries X.509 name constraints permitting only
//! Discord domains, so even a leaked key cannot mint browser-trusted
//! certificates for other sites. Files live in `<config_dir>/ca/`:
//! `kryvcord-ca.cer` (public cert, install into your user Root store) and
//! `kryvcord-ca.key.pem` (private key — treat like a password).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, DnValue, GeneralSubtree,
    IsCa, Issuer, KeyPair, KeyUsagePurpose, NameConstraints, PKCS_ECDSA_P256_SHA256,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;
use sha2::{Digest, Sha256};

pub const CA_CERT_FILE: &str = "kryvcord-ca.cer";
pub const CA_KEY_FILE: &str = "kryvcord-ca.key.pem";
pub const CA_COMMON_NAME: &str = "Kryvcord Local CA (this computer only)";

/// Domains the CA may issue for (name constraints + proxy allowlist).
pub const INTERCEPT_DOMAINS: &[&str] = &["discord.com", "discordapp.com", "discord.gg"];

pub struct Ca {
    pub dir: PathBuf,
    pub cert_pem: String,
    pub key_pem: String,
    /// DER bytes of the CA certificate.
    pub cert_der: Vec<u8>,
    cache: Mutex<HashMap<String, Arc<ServerConfig>>>,
}

/// True if `host` (lowercase, no port) is a Discord domain we intercept.
pub fn is_intercept_host(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    INTERCEPT_DOMAINS
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{}", d)))
}

/// SHA-256 fingerprint (`AA:BB:…`) of a PEM/DER certificate, for display.
pub fn fingerprint_hex(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    digest
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(":")
}

fn constrained_params() -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut name = DistinguishedName::new();
    name.push(
        DnType::CommonName,
        DnValue::Utf8String(CA_COMMON_NAME.to_string()),
    );
    params.distinguished_name = name;
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    params.name_constraints = Some(NameConstraints {
        permitted_subtrees: INTERCEPT_DOMAINS
            .iter()
            .map(|d| GeneralSubtree::DnsName(d.to_string()))
            .collect(),
        excluded_subtrees: Vec::new(),
    });
    params
}

impl Ca {
    pub fn fingerprint(&self) -> String {
        fingerprint_hex(&self.cert_der)
    }

    /// Load the CA from `dir`, generating it on first use.
    #[allow(deprecated)]
    pub fn load_or_generate(dir: &Path) -> std::io::Result<Ca> {
        // rustls needs a process-default crypto provider; we use ring.
        let _ = rustls::crypto::ring::default_provider().install_default();

        let cert_path = dir.join(CA_CERT_FILE);
        let key_path = dir.join(CA_KEY_FILE);

        if cert_path.exists() && key_path.exists() {
            let cert_pem = std::fs::read_to_string(&cert_path)?;
            let key_pem = std::fs::read_to_string(&key_path)?;
            // Validate the pair parses before trusting it.
            let _ = KeyPair::from_pem(&key_pem)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let certs: Vec<CertificateDer<'static>> =
                rustls_pemfile::certs(&mut cert_pem.as_bytes())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let cert_der = certs
                .first()
                .map(|c| c.as_ref().to_vec())
                .unwrap_or_default();
            return Ok(Ca {
                dir: dir.to_path_buf(),
                cert_pem,
                key_pem,
                cert_der,
                cache: Mutex::new(HashMap::new()),
            });
        }

        std::fs::create_dir_all(dir)?;
        let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let params = constrained_params();
        let cert = params
            .self_signed(&key_pair)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let cert_pem = cert.pem();
        let key_pem = key_pair.serialize_pem();
        std::fs::write(&cert_path, &cert_pem)?;
        std::fs::write(&key_path, &key_pem)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
        }
        eprintln!(
            "[kryvcord] generated local CA at {} (fingerprint {})",
            cert_path.display(),
            fingerprint_hex(&cert.der())
        );
        eprintln!(
            "[kryvcord] trust it for your user only with:\n  certutil -addstore -user Root \"{}\"",
            cert_path.display()
        );
        Ok(Ca {
            dir: dir.to_path_buf(),
            cert_der: cert.der().to_vec(),
            cert_pem,
            key_pem,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// TLS server config presenting a fresh leaf for `host`, signed by our
    /// CA (leafs are cached per host). Callers must check
    /// [`is_intercept_host`] first — name constraints make clients reject
    /// leaves for other names anyway.
    pub fn server_config_for(&self, host: &str) -> Arc<ServerConfig> {
        if let Some(cfg) = self.cache.lock().unwrap().get(host) {
            return cfg.clone();
        }
        let cfg = self
            .build_server_config(host)
            .unwrap_or_else(|e| panic!("failed to build TLS config for {host}: {e}"));
        self.cache
            .lock()
            .unwrap()
            .insert(host.to_string(), cfg.clone());
        cfg
    }

    fn build_server_config(&self, host: &str) -> Result<Arc<ServerConfig>, String> {
        let leaf_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .map_err(|e| e.to_string())?;
        let mut params = CertificateParams::new(vec![host.to_string()])
            .map_err(|e| e.to_string())?;
        let mut name = DistinguishedName::new();
        name.push(DnType::CommonName, DnValue::Utf8String(host.to_string()));
        params.distinguished_name = name;
        params.key_usages = vec![
            KeyUsagePurpose::DigitalSignature,
            KeyUsagePurpose::KeyEncipherment,
        ];
        params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        // `Issuer` is not Clone in rcgen 0.14; rebuild it from the stored
        // PEM pair per leaf (leaf configs are cached, so this is rare).
        let ca_key = KeyPair::from_pem(&self.key_pem).map_err(|e| e.to_string())?;
        let issuer = Issuer::from_ca_cert_pem(&self.cert_pem, ca_key)
            .map_err(|e| e.to_string())?;
        let leaf = params
            .signed_by(&leaf_key, &issuer)
            .map_err(|e| e.to_string())?;

        let certs = vec![
            CertificateDer::from(leaf.der().to_vec()),
            CertificateDer::from(self.cert_der.clone()),
        ];
        let key = PrivateKeyDer::Pkcs8(leaf_key.serialize_der().into());
        let mut config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|e| e.to_string())?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }
}

/// Load (or generate) the CA under `config_dir/ca` and return it.
pub fn ensure_ca(config_dir: &Path) -> std::io::Result<Arc<Ca>> {
    Ok(Arc::new(Ca::load_or_generate(&config_dir.join("ca"))?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intercept_allowlist() {
        assert!(is_intercept_host("discord.com"));
        assert!(is_intercept_host("gateway.discord.gg"));
        assert!(is_intercept_host("cdn.discordapp.com"));
        assert!(!is_intercept_host("evil-discord.com"));
        assert!(!is_intercept_host("discord.com.evil.com"));
        assert!(!is_intercept_host("example.com"));
    }

    #[test]
    fn ca_generation_is_stable_and_builds_leaf() {
        let dir = std::env::temp_dir().join(format!("kryvcord-ca-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ca1 = Ca::load_or_generate(&dir).unwrap();
        let fp1 = ca1.fingerprint();
        assert!(fp1.contains(':'));
        let cfg = ca1.server_config_for("gateway.discord.gg");
        assert!(!cfg.alpn_protocols.is_empty());
        // Reload: same CA (files reused), not regenerated.
        drop(ca1);
        let ca2 = Ca::load_or_generate(&dir).unwrap();
        assert_eq!(ca2.fingerprint(), fp1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
