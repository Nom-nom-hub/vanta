//! TLS client configuration built on rustls with verification always enabled.
//!
//! There is no API to disable certificate or hostname checks. Tests can add a
//! test trust anchor through [`TlsConfig::from_root_certificates`], which
//! still performs full chain, validity-date, and hostname verification.

use std::sync::Arc;

use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, RootCertStore};

use crate::error::NetworkError;

/// Immutable TLS client configuration.
#[derive(Clone)]
pub struct TlsConfig {
    config: Arc<ClientConfig>,
}

impl std::fmt::Debug for TlsConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsConfig").finish_non_exhaustive()
    }
}

impl TlsConfig {
    /// Loads the operating-system trust store and builds a verifying config.
    ///
    /// # Errors
    /// Returns `TrustStore` if the trust store cannot be loaded or contains no
    /// usable roots, or `Tls` if rustls rejects the configuration.
    pub fn system() -> Result<Self, NetworkError> {
        let roots = system_trust_store()?;
        Self::from_root_store(roots)
    }

    /// Builds a verifying config from explicit DER-encoded root certificates.
    ///
    /// This is used by tests with a local test CA. It never skips
    /// verification: the roots simply replace the trust anchors.
    ///
    /// # Errors
    /// Returns `TrustStore` for invalid certificates or `Tls` for rustls
    /// configuration failures.
    pub fn from_root_certificates(root_certs_der: &[Vec<u8>]) -> Result<Self, NetworkError> {
        if root_certs_der.is_empty() {
            return Err(NetworkError::TrustStore {
                message: "no root certificates were provided".to_string(),
            });
        }
        let mut roots = RootCertStore::empty();
        for (index, der) in root_certs_der.iter().enumerate() {
            roots
                .add(CertificateDer::from(der.as_slice()))
                .map_err(|error| NetworkError::TrustStore {
                    message: format!("root certificate {index} rejected: {error}"),
                })?;
        }
        Self::from_root_store(roots)
    }

    /// Builds a verifying config from an already assembled root store.
    ///
    /// # Errors
    /// Returns `Tls` if rustls rejects configuration.
    pub fn from_root_store(roots: RootCertStore) -> Result<Self, NetworkError> {
        if roots.is_empty() {
            return Err(NetworkError::TrustStore {
                message: "trust store has no root certificates".to_string(),
            });
        }
        // ring is selected to avoid aws-lc-rs native build weight; post-quantum
        // key exchange is not offered by this provider (ADR-0031).
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| NetworkError::Tls {
                host: String::new(),
                message: format!("protocol configuration rejected: {error}"),
            })?
            .with_root_certificates(roots)
            .with_no_client_auth();
        // HTTP/1.1 is the only implemented application protocol.
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Self {
            config: Arc::new(config),
        })
    }

    pub(crate) fn config(&self) -> Arc<ClientConfig> {
        self.config.clone()
    }
}

/// Loads the operating-system trust store, returning an error instead of
/// silently continuing with no roots.
///
/// # Errors
/// Returns `TrustStore` when the platform store reports errors or yields no
/// usable certificates.
pub fn system_trust_store() -> Result<RootCertStore, NetworkError> {
    let loaded = rustls_native_certs::load_native_certs();
    if !loaded.errors.is_empty() {
        let details = loaded
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(NetworkError::TrustStore {
            message: format!("failed to load platform trust store: {details}"),
        });
    }
    if loaded.certs.is_empty() {
        return Err(NetworkError::TrustStore {
            message: "platform trust store contains no certificates".to_string(),
        });
    }
    let mut roots = RootCertStore::empty();
    let mut rejected = 0usize;
    for cert in loaded.certs {
        if roots.add(cert).is_err() {
            rejected += 1;
        }
    }
    if roots.is_empty() {
        return Err(NetworkError::TrustStore {
            message: "platform trust store has no usable certificates".to_string(),
        });
    }
    if rejected > 0 {
        return Err(NetworkError::TrustStore {
            message: format!("platform trust store contained {rejected} unusable certificates"),
        });
    }
    Ok(roots)
}

/// Builds a rustls client config from system roots.
///
/// # Errors
/// Returns a typed trust-store or TLS configuration error.
pub fn build_client_config() -> Result<ClientConfig, NetworkError> {
    let config = TlsConfig::system()?;
    Ok((*config.config).clone())
}
