use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use sha1::{Digest, Sha1};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::apple::credentials::AppleCredentials;
use crate::apple::signature::sign_manifest;
use crate::error::MobilePassError;

pub(crate) const MANIFEST: &str = "manifest.json";
pub(crate) const SIGNATURE: &str = "signature";

pub(crate) fn package(
    files: &BTreeMap<String, Vec<u8>>,
    credentials: &AppleCredentials,
) -> Result<Vec<u8>, MobilePassError> {
    let manifest = manifest(files)?;
    let signature = sign_manifest(&manifest, credentials)?;

    let archive_error = |error: &dyn std::fmt::Display| MobilePassError::Archive(error.to_string());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let entries = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .chain([
            (MANIFEST, manifest.as_slice()),
            (SIGNATURE, signature.as_slice()),
        ]);
    for (name, bytes) in entries {
        zip.start_file(name, options)
            .map_err(|error| archive_error(&error))?;
        zip.write_all(bytes)
            .map_err(|error| archive_error(&error))?;
    }
    Ok(zip
        .finish()
        .map_err(|error| archive_error(&error))?
        .into_inner())
}

fn manifest(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, MobilePassError> {
    let hashes: BTreeMap<&str, String> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), hex(&Sha1::digest(bytes))))
        .collect();
    serde_json::to_vec(&hashes).map_err(|error| MobilePassError::Archive(error.to_string()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
