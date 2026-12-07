use std::io::Read;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::error::MobilePassError;

const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub(crate) fn read_credential(
    variable: &'static str,
    value: &str,
) -> Result<Vec<u8>, MobilePassError> {
    let value = value.trim();
    if value.starts_with("-----BEGIN") || value.starts_with('{') {
        return Ok(value.as_bytes().to_vec());
    }
    let path = Path::new(value);
    if path.is_file() {
        return read_file(variable, path);
    }
    let compact: String = value.split_whitespace().collect();
    STANDARD.decode(compact).map_err(|_| {
        MobilePassError::invalid_credential(variable, "it is neither a readable file nor base64")
    })
}

pub(crate) fn read_file(variable: &'static str, path: &Path) -> Result<Vec<u8>, MobilePassError> {
    let unreadable = |reason: String| MobilePassError::invalid_credential(variable, reason);
    let file = std::fs::File::open(path)
        .map_err(|error| unreadable(format!("{} can't be read: {error}", path.display())))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| unreadable(format!("{} can't be read: {error}", path.display())))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(unreadable(format!(
            "{} is larger than 1 MB",
            path.display()
        )));
    }
    Ok(bytes)
}
