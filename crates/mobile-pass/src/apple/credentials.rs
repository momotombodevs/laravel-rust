use der::pem::LineEnding;
use der::{Decode, DecodePem};
use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use sha2::Sha256;
use x509_cert::Certificate;

use crate::error::MobilePassError;

const CERTIFICATE: &str = "MOBILE_PASS_APPLE_CERTIFICATE";
const WWDR_CERTIFICATE: &str = "MOBILE_PASS_APPLE_WWDR_CERTIFICATE";

pub(crate) struct AppleCredentials {
    pub(crate) certificate: Certificate,
    pub(crate) wwdr: Certificate,
    pub(crate) signing_key: SigningKey<Sha256>,
    apns_identity_pem: Vec<u8>,
}

impl std::fmt::Debug for AppleCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppleCredentials").finish_non_exhaustive()
    }
}

impl AppleCredentials {
    pub(crate) fn from_pkcs12(
        pkcs12: &[u8],
        password: &str,
        wwdr: &[u8],
    ) -> Result<Self, MobilePassError> {
        let store =
            KeyStore::from_pkcs12(pkcs12, password, Pkcs12ImportPolicy::Relaxed).map_err(|_| {
                MobilePassError::invalid_credential(
                    CERTIFICATE,
                    "not a .p12 file, or the password is wrong",
                )
            })?;
        let (_, chain) = store.private_key_chain().ok_or_else(|| {
            MobilePassError::invalid_credential(CERTIFICATE, "the .p12 file holds no private key")
        })?;
        let leaf = chain.certs().first().ok_or_else(|| {
            MobilePassError::invalid_credential(CERTIFICATE, "the .p12 file holds no certificate")
        })?;

        let certificate = Certificate::from_der(leaf.as_der()).map_err(|error| {
            MobilePassError::invalid_credential(CERTIFICATE, format!("bad certificate: {error}"))
        })?;
        let private_key = rsa::PrivateKey::from_pkcs8_der(chain.key().as_der()).map_err(|_| {
            MobilePassError::invalid_credential(CERTIFICATE, "the private key is not an RSA key")
        })?;

        let apns_identity_pem = identity_pem(leaf.as_der(), chain.key().as_der())?;

        Ok(Self {
            certificate,
            wwdr: parse_wwdr(wwdr)?,
            signing_key: SigningKey::new(private_key),
            apns_identity_pem,
        })
    }

    pub(crate) fn apns_identity_pem(&self) -> &[u8] {
        &self.apns_identity_pem
    }
}

fn parse_wwdr(bytes: &[u8]) -> Result<Certificate, MobilePassError> {
    let parsed = if bytes.trim_ascii_start().starts_with(b"-----BEGIN") {
        Certificate::from_pem(bytes)
    } else {
        Certificate::from_der(bytes)
    };
    parsed.map_err(|error| {
        MobilePassError::invalid_credential(
            WWDR_CERTIFICATE,
            format!("not a PEM or DER certificate: {error}"),
        )
    })
}

fn identity_pem(certificate_der: &[u8], key_der: &[u8]) -> Result<Vec<u8>, MobilePassError> {
    let encode = |label, der| {
        der::pem::encode_string(label, LineEnding::LF, der)
            .map_err(|error| MobilePassError::invalid_credential(CERTIFICATE, error.to_string()))
    };
    let mut pem = encode("CERTIFICATE", certificate_der)?;
    pem.push_str(&encode("PRIVATE KEY", key_der)?);
    Ok(pem.into_bytes())
}
