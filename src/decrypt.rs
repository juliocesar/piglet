//! Decrypts files that Chromium browsers encrypt on macOS.
//!
//! The format is the one in Chromium's `keychain_key_provider.mm` and `encryptor.cc`: a `v10` prefix, then AES-128-CBC
//! with a key derived from the browser's Keychain password.

use aes::Aes128;
use cbc::Decryptor;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use sha1::Sha1;

const PREFIX: &[u8] = b"v10";
const SALT: &[u8] = b"saltysalt";
const ROUNDS: u32 = 1003;
const IV: [u8; 16] = [b' '; 16];

/// The JSON inside, or `None` when the password is wrong, the file is damaged, or its format is a newer one.
pub fn decrypt_json(sealed: &[u8], password: &[u8]) -> Option<Vec<u8>> {
    let body = sealed.strip_prefix(PREFIX)?;
    let mut key = [0; 16];
    pbkdf2::pbkdf2_hmac::<Sha1>(password, SALT, ROUNDS, &mut key);
    let json = Decryptor::<Aes128>::new(&key.into(), &IV.into())
        .decrypt_padded_vec::<Pkcs7>(body)
        .ok()?;
    // The format carries no checksum, and a wrong key can still leave valid padding by chance.
    json.starts_with(b"{").then_some(json)
}
