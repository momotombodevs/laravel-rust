use cms::builder::{SignedDataBuilder, SignerInfoBuilder, create_signing_time_attribute};
use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::signed_data::{EncapsulatedContentInfo, SignerIdentifier};
use cms::spki::AlgorithmIdentifierOwned;
use const_oid::db::{rfc5911, rfc5912};
use der::{Any, Encode};
use rsa::pkcs1v15::{Signature, SigningKey};
use sha2::{Digest, Sha256};

use crate::apple::credentials::AppleCredentials;
use crate::error::MobilePassError;

/// Signs `manifest.json` with a detached PKCS#7 (CMS `SignedData`) signature, as Wallet requires:
/// SHA-256 over the manifest, the signing time as a signed attribute, and the WWDR intermediate
/// next to the pass certificate so a device can build the chain to Apple's root.
pub(crate) fn sign_manifest(
    manifest: &[u8],
    credentials: &AppleCredentials,
) -> Result<Vec<u8>, MobilePassError> {
    let failed = |error: &dyn std::fmt::Display| MobilePassError::Signing(error.to_string());

    let detached = EncapsulatedContentInfo {
        econtent_type: rfc5911::ID_DATA,
        econtent: None,
    };
    let sha256 = AlgorithmIdentifierOwned {
        oid: rfc5912::ID_SHA_256,
        parameters: Some(Any::null()),
    };
    let digest = Sha256::digest(manifest);
    let signer = SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: credentials.certificate.tbs_certificate().issuer().clone(),
        serial_number: credentials
            .certificate
            .tbs_certificate()
            .serial_number()
            .clone(),
    });

    let mut signer_info = SignerInfoBuilder::new(signer, sha256.clone(), &detached, Some(&digest))
        .map_err(|error| failed(&error))?;
    signer_info
        .add_signed_attribute(create_signing_time_attribute().map_err(|error| failed(&error))?)
        .map_err(|error| failed(&error))?;

    SignedDataBuilder::new(&detached)
        .add_digest_algorithm(sha256)
        .map_err(|error| failed(&error))?
        .add_certificate(CertificateChoices::Certificate(credentials.wwdr.clone()))
        .map_err(|error| failed(&error))?
        .add_certificate(CertificateChoices::Certificate(
            credentials.certificate.clone(),
        ))
        .map_err(|error| failed(&error))?
        .add_signer_info::<SigningKey<Sha256>, Signature>(signer_info, &credentials.signing_key)
        .map_err(|error| failed(&error))?
        .build()
        .map_err(|error| failed(&error))?
        .to_der()
        .map_err(|error| failed(&error))
}
