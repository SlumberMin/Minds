//! Credential storage via Windows Credential Manager.
//!
//! Secrets (API keys, tokens) live in the OS credential vault, not in config
//! files. Each credential is keyed by a target name like `minds:provider:openai`.
//! On non-Windows targets this is a no-op that always fails — callers should
//! fall back to config-file storage with a warning.

/// Read a credential by target name.
#[cfg(windows)]
pub fn read(target: &str) -> Option<String> {
    use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredFree, CredReadW};
    use windows::core::PWSTR;
    // SAFETY: CredReadW allocates a buffer that CredFree must release; we copy
    // the credential bytes before freeing and never access the pointer after.
    unsafe {
        let mut cred_ptr: *mut windows::Win32::Security::Credentials::CREDENTIALW =
            std::ptr::null_mut();
        let target_wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        let ok = CredReadW(
            PWSTR(target_wide.as_ptr() as *mut _),
            CRED_TYPE_GENERIC,
            0,
            &mut cred_ptr,
        );
        if ok.is_err() {
            return None;
        }
        let cred = &*cred_ptr;
        let bytes =
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
        let value = String::from_utf8_lossy(bytes).into_owned();
        CredFree(cred_ptr as *mut _);
        Some(value)
    }
}

#[cfg(not(windows))]
pub fn read(_target: &str) -> Option<String> {
    None
}

/// Write a credential. Overwrites if the target already exists.
#[cfg(windows)]
pub fn write(target: &str, value: &str) -> std::io::Result<()> {
    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };
    use windows::core::PWSTR;
    // SAFETY: the CREDENTIALW struct is fully initialized; the wide strings
    // outlive the call and the blob pointer is valid for its length.
    unsafe {
        let target_wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        let blob = value.as_bytes();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target_wide.as_ptr() as *mut _),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr() as *mut _,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        CredWriteW(&cred, 0).map_err(std::io::Error::other)
    }
}

#[cfg(not(windows))]
pub fn write(_target: &str, _value: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "credential store is Windows-only",
    ))
}

/// Delete a credential. Returns Ok if it didn't exist.
#[cfg(windows)]
pub fn delete(target: &str) -> std::io::Result<()> {
    use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    use windows::core::PWSTR;
    // SAFETY: the wide string is null-terminated and outlives the call.
    unsafe {
        let target_wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        match CredDeleteW(PWSTR(target_wide.as_ptr() as *mut _), CRED_TYPE_GENERIC, 0) {
            Ok(()) => Ok(()),
            Err(e) => {
                // 0x80070490 is ERROR_NOT_FOUND (0x490) wrapped as HRESULT.
                if e.code().0 == -2147023728 {
                    // i32 representation of 0x80070490
                    Ok(())
                } else {
                    Err(std::io::Error::other(e))
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn delete(_target: &str) -> std::io::Result<()> {
    Ok(())
}

/// Target name for a provider's API key.
pub fn provider_target(name: &str) -> String {
    format!("minds:provider:{name}")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_delete() {
        let target = "minds:test:roundtrip";
        let _ = delete(target);
        assert!(read(target).is_none());
        write(target, "sk-test-12345").expect("write");
        assert_eq!(read(target), Some("sk-test-12345".into()));
        write(target, "sk-test-67890").expect("overwrite");
        assert_eq!(read(target), Some("sk-test-67890".into()));
        delete(target).expect("delete");
        assert!(read(target).is_none());
    }

    #[test]
    fn delete_missing_is_ok() {
        delete("minds:test:never-existed").expect("delete missing");
    }

    #[test]
    fn provider_target_format() {
        assert_eq!(provider_target("openai"), "minds:provider:openai");
    }
}
