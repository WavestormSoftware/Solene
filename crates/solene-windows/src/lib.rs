//! Windows functions that no safe crate offers. Empty elsewhere.

#![cfg(windows)]

use std::ptr;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

/// Encrypts with a key that only this Windows account has.
pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    crypt(data, Way::Encrypt)
}

/// Undoes [`seal`].
pub fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    crypt(data, Way::Decrypt)
}

#[derive(Clone, Copy)]
enum Way {
    Encrypt,
    Decrypt,
}

fn crypt(data: &[u8], way: Way) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: `input` describes `data`, which both functions only read, and
    // `output` is a valid place for the answer. Every other pointer may be null.
    let worked = unsafe {
        match way {
            Way::Encrypt => CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            ),
            Way::Decrypt => CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            ),
        }
    };
    if worked == 0 || output.pbData.is_null() {
        return None;
    }
    // SAFETY: The call succeeded, so `output` holds `cbData` initialized bytes
    // in memory that belongs to this function.
    let bytes = unsafe {
        let length = output.cbData as usize;
        let bytes = std::slice::from_raw_parts(output.pbData, length).to_vec();
        std::slice::from_raw_parts_mut(output.pbData, length).fill(0);
        LocalFree(output.pbData.cast());
        bytes
    };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_for_this_account() {
        let secret = b"correct horse";
        let sealed = seal(secret).unwrap();
        assert!(!sealed.windows(secret.len()).any(|part| part == secret));
        assert_eq!(unseal(&sealed).unwrap(), secret);
        assert!(unseal(b"not sealed").is_none());
    }
}
