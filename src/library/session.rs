#[cfg(windows)]
fn transform(bytes: &[u8], protect: bool) -> Option<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().ok()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // DPAPI borrows the input during the call and returns a LocalAlloc buffer.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(result)
    }
}

#[cfg(not(windows))]
fn transform(_: &[u8], _: bool) -> Option<Vec<u8>> {
    None
}

pub fn seal(email: &str, token: &str) -> Vec<u8> {
    transform(&serde_json::to_vec(&(email, token)).unwrap(), true).unwrap_or_default()
}
pub fn open(data: &[u8]) -> Option<(String, String)> {
    serde_json::from_slice(&transform(data, false)?).ok()
}

#[cfg(all(test, windows))]
#[test]
fn protected_session_round_trip() {
    let data = seal("viewer", "test-token");
    assert_eq!(open(&data), Some(("viewer".into(), "test-token".into())));
    assert!(open(&data[..data.len() / 2]).is_none());
}
