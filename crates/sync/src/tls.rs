use std::error::Error as StdError;
use std::fmt;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, OtherError, SignatureScheme};

pub const OWN_CERTIFICATE: &str = "This server uses its own security certificate, so Folio needs its fingerprint. Paste the whole address the server shows (it ends in #pin=…), or an invite link from it.";
pub const PIN_MISMATCH: &str = "This server's security certificate doesn't match the fingerprint Folio was given. If the server made a new certificate, add it again with the address it shows now.";

pub fn fingerprint(cert_der: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, cert_der);
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug)]
struct PinMismatch;

impl fmt::Display for PinMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the certificate doesn't match the pinned fingerprint")
    }
}

impl StdError for PinMismatch {}

#[derive(Debug)]
struct Pinned {
    pin: String,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if fingerprint(end_entity) == self.pin {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(CertificateError::Other(
                OtherError(Arc::new(PinMismatch)),
            )))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn pinned_config(pin: &str) -> Arc<ClientConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned {
            pin: pin.to_ascii_lowercase(),
            provider,
        }))
        .with_no_client_auth();
    Arc::new(config)
}

#[cfg(target_os = "android")]
const ANDROID_ROOTS: [&str; 2] = [
    "/apex/com.android.conscrypt/cacerts",
    "/system/etc/security/cacerts",
];

#[cfg(target_os = "android")]
pub fn trusted_config() -> Option<Arc<ClientConfig>> {
    use rustls::pki_types::pem::PemObject;
    use std::sync::OnceLock;

    static CONFIG: OnceLock<Option<Arc<ClientConfig>>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = rustls::RootCertStore::empty();
            for folder in ANDROID_ROOTS {
                for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                    if let Ok(cert) = CertificateDer::from_pem_file(file.path()) {
                        let _ = roots.add(cert);
                    }
                }
                if !roots.is_empty() {
                    break;
                }
            }
            let config = ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
            Some(Arc::new(config))
        })
        .clone()
}

#[cfg(not(target_os = "android"))]
pub fn trusted_config() -> Option<Arc<ClientConfig>> {
    None
}

pub fn config_for(pin: Option<&str>) -> Option<Arc<ClientConfig>> {
    pin.map(pinned_config).or_else(trusted_config)
}

pub fn certificate_problem(error: &(dyn StdError + 'static), pinned: bool) -> Option<&'static str> {
    let mut next = Some(error);
    while let Some(e) = next {
        if let Some(rustls::Error::InvalidCertificate(cert)) = find_rustls(e) {
            return match cert {
                CertificateError::Other(OtherError(other)) if other.is::<PinMismatch>() => {
                    Some(PIN_MISMATCH)
                }
                CertificateError::UnknownIssuer if !pinned => Some(OWN_CERTIFICATE),
                _ => None,
            };
        }
        next = e.source();
    }
    None
}

fn find_rustls<'a>(mut e: &'a (dyn StdError + 'static)) -> Option<&'a rustls::Error> {
    loop {
        if let Some(found) = e.downcast_ref::<rustls::Error>() {
            return Some(found);
        }
        e = e.downcast_ref::<std::io::Error>()?.get_ref()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::is_pin;

    #[test]
    fn fingerprints_are_lowercase_sha256_hex() {
        let pin = fingerprint(b"certificate");
        assert_eq!(
            pin,
            "03d66dd08835c1ca3f128cceacd1f31ac94163096b20f445ae84285bc0832d72"
        );
        assert!(is_pin(&pin));
        assert!(!is_pin(&pin[1..]));
        assert!(!is_pin(&format!("{}g", &pin[1..])));
    }

    #[test]
    fn certificate_problems_are_found_inside_io_errors() {
        let mismatch = rustls::Error::InvalidCertificate(CertificateError::Other(OtherError(
            Arc::new(PinMismatch),
        )));
        let io = std::io::Error::new(std::io::ErrorKind::InvalidData, mismatch);
        assert_eq!(certificate_problem(&io, true), Some(PIN_MISMATCH));

        let unknown = rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer);
        let inner = std::io::Error::new(std::io::ErrorKind::InvalidData, unknown);
        let io = std::io::Error::other(inner);
        assert_eq!(certificate_problem(&io, false), Some(OWN_CERTIFICATE));
        assert_eq!(certificate_problem(&io, true), None);

        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert_eq!(certificate_problem(&refused, false), None);
    }
}
