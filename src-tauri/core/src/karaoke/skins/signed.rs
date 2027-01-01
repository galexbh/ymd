//! The file of a list: the text, and who signed it.
//!
//! Nothing of the text is looked at before its signature is known to be that of the gallery.

use crate::model::{CmdResult, CommandError, ErrorCode};
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;

/// The file, as it comes.
#[derive(Deserialize)]
struct Signed {
    list: String,
    signature: String,
}

pub fn untrusted(why: &str) -> CommandError {
    CommandError::new(ErrorCode::GalleryUntrusted, format!("the gallery {why}"))
}

/// What serde says of a wrong value can quote it.
pub fn odd(what: &str, e: &serde_json::Error) -> CommandError {
    untrusted(&format!(
        "has {what} that is not what it should be, at column {}",
        e.column()
    ))
}

/// The text that `file` has, if `key` signed it.
pub fn list(file: &[u8], key: &str) -> CmdResult<String> {
    let Signed { list, signature } = serde_json::from_slice(file).map_err(|e| odd("a file", &e))?;
    let signed = PublicKey::from_base64(key).and_then(|key| {
        let signature = Signature::decode(&signature)?;
        key.verify(list.as_bytes(), &signature, false)
    });
    signed.map_err(|e| untrusted(&format!("is not signed by who it should be: {e}")))?;
    Ok(list)
}

/// Whether it can be a SHA-256.
pub fn is_sum(sha256: &str) -> bool {
    sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The old signatures of minisign are of the text itself. The gallery makes none, so one of those
    /// is of another place.
    #[test]
    fn an_old_kind_of_signature_is_refused() {
        let file = include_str!("../../../tests/fixtures/gallery/legacy.json");
        let key = include_str!("../../../tests/fixtures/gallery/legacy.pub");
        let key = key.lines().last().unwrap();
        // There is nothing else wrong with it.
        let Signed {
            list: text,
            signature,
        } = serde_json::from_str(file).unwrap();
        let signature = Signature::decode(&signature).unwrap();
        let known = PublicKey::from_base64(key).unwrap();
        known.verify(text.as_bytes(), &signature, true).unwrap();
        let refused = list(file.as_bytes(), key).unwrap_err();
        assert_eq!(refused.code, ErrorCode::GalleryUntrusted);
        assert!(refused.detail.contains("not signed"), "{}", refused.detail);
    }
}
