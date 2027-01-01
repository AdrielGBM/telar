//! The credential manager of the person logged in, as generic credentials this machine keeps.

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_NO_SUCH_LOGON_SESSION, ERROR_NOT_FOUND,
    GetLastError,
};
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use zeroize::Zeroize;

use super::parts::Entries;
use crate::{SecretBytes, SecretError};

pub(crate) struct Credentials;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn last_error() -> SecretError {
    // SAFETY: it only reads the code the thread's last call left.
    let code = unsafe { GetLastError() };
    let said = io::Error::from_raw_os_error(code.cast_signed()).to_string();
    match code {
        ERROR_NOT_FOUND => SecretError::NothingKept,
        ERROR_CANCELLED | ERROR_ACCESS_DENIED => SecretError::Refused,
        ERROR_NO_SUCH_LOGON_SESSION => SecretError::NoStore(said),
        _ => SecretError::Failed(said),
    }
}

impl Entries for Credentials {
    fn name(&self) -> String {
        "the credential manager".to_owned()
    }

    fn read(&self, target: &str) -> Result<SecretBytes, SecretError> {
        let target = wide(target);
        let mut found: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `target` ends in a null and `found` is where the call leaves what it allocates.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut found) } == 0 {
            return Err(last_error());
        }
        // SAFETY: the call succeeded, so `found` is a credential that is this function's until it is freed below.
        let credential = unsafe { &*found };
        let secret = if credential.CredentialBlob.is_null() {
            Vec::new()
        } else {
            // SAFETY: the blob is that many bytes of the same allocation, which nothing else reaches.
            let blob = unsafe {
                std::slice::from_raw_parts_mut(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                )
            };
            let secret = blob.to_vec();
            blob.zeroize();
            secret
        };
        // SAFETY: it is what `CredReadW` allocated, freed once.
        unsafe { CredFree(found.cast_const().cast()) };
        Ok(SecretBytes::from(secret))
    }

    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), SecretError> {
        let mut target = wide(target);
        let size = u32::try_from(bytes.len())
            .map_err(|_| SecretError::Failed("an entry is too large".to_owned()))?;
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: size,
            CredentialBlob: bytes.as_ptr().cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..CREDENTIALW::default()
        };
        // SAFETY: every pointer in `credential` is null or to memory that outlives the call, which only reads it.
        match unsafe { CredWriteW(&raw const credential, 0) } {
            0 => Err(last_error()),
            _ => Ok(()),
        }
    }

    fn delete(&self, target: &str) -> Result<(), SecretError> {
        let target = wide(target);
        // SAFETY: `target` ends in a null and outlives the call.
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
            return Ok(());
        }
        match last_error() {
            SecretError::NothingKept => Ok(()),
            error => Err(error),
        }
    }
}
