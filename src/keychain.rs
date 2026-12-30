//! Reads one password from the macOS Keychain. The only file that touches it.
//!
//! The password also protects what else the browser encrypts, such as saved logins. Never print, log or store it.
//! It is read directly rather than through `/usr/bin/security`, because approving that tool would let any script read it.

use crate::model::KeyError;
use crate::paths::KeychainItem;
use security_framework::os::macos::keychain::SecKeychain;
use security_framework::os::macos::passwords::find_generic_password;

const ITEM_NOT_FOUND: i32 = -25300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    /// macOS may open a dialog and wait for an answer.
    Allowed,
    /// Fail at once unless piglet was approved before.
    Never,
}

pub fn password(item: KeychainItem, prompt: Prompt) -> Result<Vec<u8>, KeyError> {
    // Dialogs stay off until this is dropped.
    let _no_dialogs = match prompt {
        Prompt::Never => Some(SecKeychain::disable_user_interaction().map_err(|_| KeyError::Locked)?),
        Prompt::Allowed => None,
    };
    find_generic_password(None, item.service, item.account)
        .map(|(password, _)| password.as_ref().to_vec())
        .map_err(|err| match err.code() {
            ITEM_NOT_FOUND => KeyError::Unknown,
            _ => KeyError::Locked,
        })
}
