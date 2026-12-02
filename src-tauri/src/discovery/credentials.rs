use super::*;
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
/// DPAPI encryption bound to this app identity, a purpose tag and the profile path.
pub(crate) fn dpapi(
    profile: &std::path::Path,
    purpose: &str,
    input: &[u8],
    protect: bool,
) -> Result<Vec<u8>> {
    let entropy = format!(
        "{}|{}|{}",
        crate::profile::IDENTITY,
        purpose,
        profile.display()
    )
    .into_bytes();
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr() as *mut u8,
    };
    let extra = CRYPT_INTEGER_BLOB {
        cbData: entropy.len() as u32,
        pbData: entropy.as_ptr() as *mut u8,
    };
    let mut out: CRYPT_INTEGER_BLOB = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &data,
                std::ptr::null(),
                &extra,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                std::ptr::null_mut(),
                &extra,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    if ok == 0 {
        return Err("Windows credential encryption/decryption failed for this profile".into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe {
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        LocalFree(out.pbData as _);
    }
    Ok(bytes)
}
impl Service {
    pub(super) fn crypt(&self, p: Provider, input: &[u8], protect: bool) -> Result<Vec<u8>> {
        dpapi(&self.lib.profile, p.key(), input, protect)
    }
    pub(super) fn credential(&self, p: Provider) -> Result<Option<String>> {
        let raw: Option<Vec<u8>> = self
            .preferences()?
            .query_row(
                "SELECT encrypted FROM provider_credentials WHERE provider=?",
                [p.key()],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        raw.map(|b| {
            String::from_utf8(self.crypt(p, &b, false)?).map_err(|_| "Invalid encrypted key".into())
        })
        .transpose()
    }
    pub(super) fn redact(&self, _provider: Provider, text: &str) -> String {
        let mut safe = text.chars().take(131072).collect::<String>();
        for provider in [Provider::Openai, Provider::Gemini, Provider::Ollama] {
            if let Ok(Some(key)) = self.credential(provider) {
                if !key.is_empty() {
                    safe = safe.replace(&key, "[redacted]");
                }
            }
        }
        safe
    }
}
