//! Decrypting with the right password, the wrong one, and damaged files.

mod common;

use common::{PASSWORD, encrypt};
use piglet::decrypt::decrypt_json;

#[test]
fn opens_a_file_encrypted_by_openssl() {
    let json = decrypt_json(include_bytes!("encrypted_by_openssl.bin"), PASSWORD).expect("decrypt");
    assert!(json.starts_with(b"{\"roots\"") && json.ends_with(b"}"));
}

#[test]
fn opens_every_length_of_file() {
    for length in 0..40 {
        let content = format!("{{{}", "x".repeat(length));
        assert_eq!(
            decrypt_json(&encrypt(&content, PASSWORD), PASSWORD),
            Some(content.into_bytes())
        );
    }
}

#[test]
fn wrong_passwords_never_give_a_result() {
    let sealed = encrypt("{\"roots\": {}}", PASSWORD);
    // Enough attempts for some to leave valid padding by chance.
    for n in 0..600 {
        assert_eq!(decrypt_json(&sealed, format!("wrong {n}").as_bytes()), None);
    }
    assert_eq!(decrypt_json(&sealed, b""), None);
}

#[test]
fn damaged_and_unknown_files_are_refused() {
    let sealed = encrypt("{\"roots\": {}}", PASSWORD);
    assert_eq!(decrypt_json(&sealed[..sealed.len() - 1], PASSWORD), None, "cut off");
    assert_eq!(decrypt_json(b"v10", PASSWORD), None, "nothing after the prefix");
    assert_eq!(decrypt_json(b"", PASSWORD), None);
    assert_eq!(
        decrypt_json(&[b"v20", &sealed[3..]].concat(), PASSWORD),
        None,
        "newer format"
    );
}
