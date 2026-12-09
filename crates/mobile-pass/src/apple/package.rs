use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use sha1::{Digest, Sha1};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::apple::credentials::AppleCredentials;
use crate::apple::signature::sign_manifest;
use crate::error::MobilePassError;

const MANIFEST: &str = "manifest.json";
const SIGNATURE: &str = "signature";

pub(crate) fn package(
    files: &BTreeMap<String, Vec<u8>>,
    credentials: &AppleCredentials,
) -> Result<Vec<u8>, MobilePassError> {
    let manifest = manifest(files)?;
    let signature = sign_manifest(&manifest, credentials)?;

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
            .map_err(MobilePassError::archive)?;
        zip.write_all(bytes).map_err(MobilePassError::archive)?;
    }
    Ok(zip.finish().map_err(MobilePassError::archive)?.into_inner())
}

fn manifest(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, MobilePassError> {
    let hashes: BTreeMap<&str, String> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), hex(&Sha1::digest(bytes))))
        .collect();
    serde_json::to_vec(&hashes).map_err(MobilePassError::archive)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
