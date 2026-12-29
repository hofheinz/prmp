//! The server's self-signed certificate. Clients pin its SHA-256
//! fingerprint at pairing time, so no CA or hostname validation is involved.
//!
//! Files: `state_dir/tls/cert.der` and `key.der` (DER; the key PKCS#8,
//! mode 0600, the folder 0700), made on first start: ECDSA P-256, valid
//! 2025 to 2075, named after the host. They are kept for good; deleting
//! them makes a new certificate, and every app must then be paired again.
//! The fingerprint ([`Identity::fingerprint`]: lower-case hex of the
//! SHA-256 of the DER certificate) is what the pairing link's `fp=`
//! carries. The server speaks TLS 1.3 only, with ALPN `h2` and
//! `http/1.1`.

use crate::files::{self, Keep};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::path::Path;
use std::sync::Arc;

pub struct Identity {
    pub cert_der: Vec<u8>,
    key_der: Vec<u8>,
    /// SHA-256 of the DER certificate, lower-case hex.
    pub fingerprint: String,
}

impl Identity {
    /// Load `tls/cert.der` + `tls/key.der` from `dir`, creating them on first use.
    pub fn load_or_create(dir: &Path) -> anyhow::Result<Self> {
        let tls = dir.join("tls");
        let cert_path = tls.join("cert.der");
        let key_path = tls.join("key.der");
        // The certificate is written last: without it no app was paired yet.
        if !cert_path.exists() {
            std::fs::create_dir_all(&tls)?;
            set_mode(&tls, 0o700)?;
            let host = hostname().unwrap_or_else(|| "prmp".into());
            let mut params = rcgen::CertificateParams::new(vec![host.clone(), format!("{host}.local")])?;
            params.distinguished_name.push(rcgen::DnType::CommonName, format!("prmp on {host}"));
            params.not_before = rcgen::date_time_ymd(2025, 1, 1);
            params.not_after = rcgen::date_time_ymd(2075, 1, 1);
            let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
            let cert = params.self_signed(&key)?;
            files::write(&key_path, &key.serialize_der(), Keep::Secret)?;
            files::write(&cert_path, cert.der().as_ref(), Keep::Settings)?;
            tracing::info!("created TLS certificate for {host}");
        }
        anyhow::ensure!(
            key_path.exists(),
            "{} is missing: put it back from a backup, or remove {} too for a new certificate (every app must then be paired again)",
            key_path.display(),
            cert_path.display()
        );
        let cert_der = std::fs::read(&cert_path)?;
        let key_der = std::fs::read(&key_path)?;
        let fingerprint = crate::system::sha256_hex(&cert_der);
        Ok(Identity { cert_der, key_der, fingerprint })
    }

    pub fn server_config(&self) -> anyhow::Result<Arc<rustls::ServerConfig>> {
        // ring keeps the build simple on the Pi (no cmake/clang for aws-lc).
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.cert_der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone())),
            )?;
        cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(Arc::new(cfg))
    }

    /// Fingerprint grouped for reading aloud/comparing: "AB12 CD34 …" (first 16 bytes).
    pub fn fingerprint_short(&self) -> String {
        self.fingerprint[..32]
            .to_uppercase()
            .as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn hostname() -> Option<String> {
    nix::unistd::gethostname().ok()?.into_string().ok().filter(|h| !h.is_empty())
}

fn set_mode(p: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_created_once() {
        let dir = tempfile::tempdir().unwrap();
        let a = Identity::load_or_create(dir.path()).unwrap();
        let b = Identity::load_or_create(dir.path()).unwrap();
        assert_eq!(a.fingerprint, b.fingerprint);
        assert_eq!(a.fingerprint.len(), 64);
        assert_eq!(a.fingerprint_short().len(), 39);
        a.server_config().unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.path().join("tls/key.der")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // A key without its certificate (the power went in between): both
        // are made again. The other way round, say so.
        std::fs::remove_file(dir.path().join("tls/cert.der")).unwrap();
        let c = Identity::load_or_create(dir.path()).unwrap();
        assert_ne!(a.fingerprint, c.fingerprint);
        c.server_config().unwrap();
        std::fs::remove_file(dir.path().join("tls/key.der")).unwrap();
        assert!(Identity::load_or_create(dir.path()).is_err_and(|e| e.to_string().contains("key.der is missing")));
    }
}
