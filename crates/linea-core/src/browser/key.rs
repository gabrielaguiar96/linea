//! An extension's id is its public key's: the bridge answers only to ids that the app works out from the keys it knows.
use base64::Engine as _;
use sha2::{Digest, Sha256};

/// Chrome's rule: the sha256 of the key (the manifest's `key`, base64 of the DER), its first 32 hex digits written `a` to
/// `p`. `None` when that is no base64.
pub fn extension_id_from_key(key_base64: &str) -> Option<String> {
    let der = base64::engine::general_purpose::STANDARD.decode(key_base64).ok()?;
    let letter = |nibble: u8| char::from(b'a' + nibble);
    Some(Sha256::digest(der).iter().take(16).flat_map(|byte| [letter(byte >> 4), letter(byte & 15)]).collect())
}
