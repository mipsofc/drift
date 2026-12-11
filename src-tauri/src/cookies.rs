//! Cookies settings: import/export in the `.ckz` format of the
//! "Cookie Backup and Restore" Chrome extension (candh/cookies-backup-chrome).
//!
//! The extension encrypts `JSON.stringify(chrome.cookies.getAll({}))` with
//! `sjcl.encrypt(password, json, { ks: 256 })`. With its bundled SJCL that
//! means: PBKDF2-HMAC-SHA256 (10,000 iterations, 8-byte salt), AES-256-CCM
//! with a 64-bit tag, 16-byte IV clamped to CCM's nonce length for the
//! payload size, empty associated data, and a JSON object of base64 fields
//! `{iv,v,iter,ks,ts,mode,adata,cipher,salt,ct}`. Passwords are trimmed by
//! the extension on both encrypt and decrypt, so both paths trim here too.
//!
//! Imported text is untrusted: size-capped, decrypted fully before anything
//! is applied, each entry validated, and nothing changes on any error.

use base64::Engine;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Webview};

#[cfg(windows)]
pub(crate) fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    let mut buf = vec![0u8; len];
    unsafe {
        BCryptGenRandom(None, &mut buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
            .ok()
            .map_err(|_| "Secure random generation failed.".to_owned())?;
    }
    Ok(buf)
}

#[cfg(not(windows))]
pub(crate) fn random_bytes(_len: usize) -> Result<Vec<u8>, String> {
    Err("Secure random generation is unavailable on this platform.".into())
}

/// Windows Hello / PIN confirmation for cookie export. Fails closed when no
/// verifier is available or the user cancels.
#[cfg(windows)]
pub(crate) async fn verify_hello(message: &str) -> Result<(), String> {
    use windows::Security::Credentials::UI::{
        UserConsentVerifier, UserConsentVerifierAvailability, UserConsentVerificationResult,
    };
    use windows::core::HSTRING;
    let availability = UserConsentVerifier::CheckAvailabilityAsync()
        .map_err(|_| "Windows Hello is unavailable.".to_owned())?
        .await
        .map_err(|_| "Windows Hello is unavailable.".to_owned())?;
    if availability != UserConsentVerifierAvailability::Available {
        return Err("Set up Windows Hello or a PIN before backing up cookies.".into());
    }
    let message = HSTRING::from(message);
    let result = UserConsentVerifier::RequestVerificationAsync(&message)
        .map_err(|_| "Windows Hello verification could not start.".to_owned())?
        .await
        .map_err(|_| "Windows Hello verification failed.".to_owned())?;
    if result == UserConsentVerificationResult::Verified {
        Ok(())
    } else {
        Err("Windows Hello verification was cancelled.".into())
    }
}

#[cfg(not(windows))]
pub(crate) async fn verify_hello(_message: &str) -> Result<(), String> {
    Err("Windows Hello is available in the Windows app.".into())
}

const MAX_CKZ_BYTES: usize = 10 * 1024 * 1024;
const MAX_COOKIES: usize = 20_000;
const MAX_COOKIE_VALUE_BYTES: usize = 8192;

#[derive(Default)]
pub struct PendingCookieImport(pub Mutex<Option<PendingCookiesImport>>);

pub(crate) struct PendingCookiesImport {
    records: Vec<CookieRecord>,
    skipped: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieImportPreview {
    pub sites: usize,
    pub cookies: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieImportResult {
    pub imported: usize,
    pub skipped: usize,
    pub failed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SameSite {
    Lax,
    Strict,
    NoneKind,
    Unspecified,
}

#[derive(Clone, Debug)]
struct CookieRecord {
    name: String,
    value: String,
    domain: String,
    path: String,
    expires: Option<f64>,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
    host_only: bool,
    session: bool,
}

impl CookieRecord {
    fn site_key(&self) -> String {
        self.domain.trim_start_matches('.').to_ascii_lowercase()
    }
}

// ---------------------------------------------------------------- SJCL/CCM

fn b64_decode(text: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| match c {
        '-' => '+',
        '_' => '/',
        other => other,
    }).collect();
    let padded = match cleaned.len() % 4 {
        0 => cleaned,
        2 => format!("{cleaned}=="),
        3 => format!("{cleaned}="),
        _ => return Err("invalid base64".into()),
    };
    base64::engine::general_purpose::STANDARD.decode(&padded).map_err(|_| "invalid base64".to_owned())
}

fn effective_nonce_len(iv_len: usize, payload_len: usize) -> Option<usize> {
    if iv_len == 0 || iv_len > 16 {
        return None;
    }
    // SJCL's CCM length-field size: smallest f in [2,4] that fits the length,
    // raised so the nonce fits in 15-f bytes.
    let mut f = 2usize;
    while f < 4 && payload_len >= (1usize << (8 * f)) {
        f += 1;
    }
    let needed = 15usize.saturating_sub(iv_len);
    let l = f.max(needed);
    let nonce_len = iv_len.min(15 - l);
    (7..=13).contains(&nonce_len).then_some(nonce_len)
}

fn ccm_typed<C, N>(encrypt: bool, key: &[u8], nonce: &[u8], aad: &[u8], data: &[u8]) -> Result<Vec<u8>, String>
where
    C: aes::cipher::BlockCipher + aes::cipher::BlockSizeUser<BlockSize = typenum::consts::U16> + aes::cipher::BlockEncrypt + ccm::KeyInit,
    N: ccm::aead::generic_array::ArrayLength<u8> + ccm::NonceSize,
    ccm::Ccm<C, typenum::consts::U8, N>: ccm::aead::Aead + ccm::KeyInit,
{
    use ccm::aead::{Aead, Payload};
    use ccm::KeyInit as _;
    use ccm::aead::generic_array::GenericArray;
    let cipher = ccm::Ccm::<C, typenum::consts::U8, N>::new(ccm::Key::<ccm::Ccm<C, typenum::consts::U8, N>>::from_slice(key));
    let nonce = GenericArray::from_slice(nonce);
    let payload = Payload { msg: data, aad };
    let result = if encrypt { cipher.encrypt(nonce, payload) } else { cipher.decrypt(nonce, payload) };
    result.map_err(|_| "corrupt".to_owned())
}

fn ccm_crypt(encrypt: bool, key: &[u8], nonce: &[u8], aad: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    use typenum::consts::{U10, U11, U12, U13, U7, U8, U9};
    match (key.len(), nonce.len()) {
        (16, 7) => ccm_typed::<aes::Aes128, U7>(encrypt, key, nonce, aad, data),
        (16, 8) => ccm_typed::<aes::Aes128, U8>(encrypt, key, nonce, aad, data),
        (16, 9) => ccm_typed::<aes::Aes128, U9>(encrypt, key, nonce, aad, data),
        (16, 10) => ccm_typed::<aes::Aes128, U10>(encrypt, key, nonce, aad, data),
        (16, 11) => ccm_typed::<aes::Aes128, U11>(encrypt, key, nonce, aad, data),
        (16, 12) => ccm_typed::<aes::Aes128, U12>(encrypt, key, nonce, aad, data),
        (16, 13) => ccm_typed::<aes::Aes128, U13>(encrypt, key, nonce, aad, data),
        (24, 7) => ccm_typed::<aes::Aes192, U7>(encrypt, key, nonce, aad, data),
        (24, 8) => ccm_typed::<aes::Aes192, U8>(encrypt, key, nonce, aad, data),
        (24, 9) => ccm_typed::<aes::Aes192, U9>(encrypt, key, nonce, aad, data),
        (24, 10) => ccm_typed::<aes::Aes192, U10>(encrypt, key, nonce, aad, data),
        (24, 11) => ccm_typed::<aes::Aes192, U11>(encrypt, key, nonce, aad, data),
        (24, 12) => ccm_typed::<aes::Aes192, U12>(encrypt, key, nonce, aad, data),
        (24, 13) => ccm_typed::<aes::Aes192, U13>(encrypt, key, nonce, aad, data),
        (32, 7) => ccm_typed::<aes::Aes256, U7>(encrypt, key, nonce, aad, data),
        (32, 8) => ccm_typed::<aes::Aes256, U8>(encrypt, key, nonce, aad, data),
        (32, 9) => ccm_typed::<aes::Aes256, U9>(encrypt, key, nonce, aad, data),
        (32, 10) => ccm_typed::<aes::Aes256, U10>(encrypt, key, nonce, aad, data),
        (32, 11) => ccm_typed::<aes::Aes256, U11>(encrypt, key, nonce, aad, data),
        (32, 12) => ccm_typed::<aes::Aes256, U12>(encrypt, key, nonce, aad, data),
        (32, 13) => ccm_typed::<aes::Aes256, U13>(encrypt, key, nonce, aad, data),
        _ => Err("invalid".into()),
    }
}

fn pbkdf2_key(password: &[u8], salt: &[u8], iterations: u32, key_len: usize) -> Vec<u8> {
    let mut key = vec![0u8; key_len];
    let _ = pbkdf2::pbkdf2::<hmac::Hmac<sha2::Sha256>>(password, salt, iterations, &mut key);
    key
}

fn sjcl_decrypt(password: &str, text: &str) -> Result<String, String> {
    let invalid = || "That file is not a valid .ckz file.".to_owned();
    let value: serde_json::Value = serde_json::from_str(text.trim()).map_err(|_| invalid())?;
    let obj = value.as_object().ok_or_else(invalid)?;
    let get_str = |k: &str| obj.get(k).and_then(|v| v.as_str());
    if get_str("mode").unwrap_or("ccm") != "ccm" || get_str("cipher").unwrap_or("aes") != "aes" {
        return Err(invalid());
    }
    if obj.get("v").and_then(|v| v.as_i64()).unwrap_or(1) != 1 {
        return Err(invalid());
    }
    let iter = obj.get("iter").and_then(|v| v.as_u64()).unwrap_or(10_000);
    if iter <= 100 || iter > 1_000_000 {
        return Err(invalid());
    }
    let ks = obj.get("ks").and_then(|v| v.as_u64()).unwrap_or(128);
    if !matches!(ks, 128 | 192 | 256) {
        return Err(invalid());
    }
    let ts = obj.get("ts").and_then(|v| v.as_u64()).unwrap_or(64);
    if ts != 64 {
        return Err("This .ckz file uses a format Drift can't read.".into());
    }
    let iv = b64_decode(get_str("iv").ok_or_else(invalid)?).map_err(|_| invalid())?;
    let salt = b64_decode(get_str("salt").ok_or_else(invalid)?).map_err(|_| invalid())?;
    let ciphertext = b64_decode(get_str("ct").ok_or_else(invalid)?).map_err(|_| invalid())?;
    let aad = match obj.get("adata") {
        None => Vec::new(),
        Some(serde_json::Value::String(s)) if s.is_empty() => Vec::new(),
        Some(serde_json::Value::String(s)) => b64_decode(s).map_err(|_| invalid())?,
        Some(_) => return Err(invalid()),
    };
    if salt.is_empty() || salt.len() > 64 || ciphertext.len() <= 8 {
        return Err("Password incorrect or file damaged.".into());
    }
    let nonce_len = effective_nonce_len(iv.len(), ciphertext.len() - 8).ok_or_else(invalid)?;
    let mut key = pbkdf2_key(password.as_bytes(), &salt, iter as u32, (ks / 8) as usize);
    let plaintext = ccm_crypt(false, &key, &iv[..nonce_len], &aad, &ciphertext);
    for byte in key.iter_mut() { *byte = 0; }
    let plaintext = plaintext.map_err(|_| "Password incorrect or file damaged.".to_owned())?;
    String::from_utf8(plaintext).map_err(|_| "Password incorrect or file damaged.".to_owned())
}

#[derive(Serialize)]
struct SjclEnvelope {
    iv: String,
    v: u32,
    iter: u32,
    ks: u32,
    ts: u32,
    mode: String,
    adata: String,
    cipher: String,
    salt: String,
    ct: String,
}

fn sjcl_encrypt(password: &str, plaintext: &str) -> Result<String, String> {
    use base64::Engine;
    let salt = random_bytes(8)?;
    let iv = random_bytes(16)?;
    let nonce_len = effective_nonce_len(iv.len(), plaintext.len()).ok_or("invalid")?;
    let mut key = pbkdf2_key(password.as_bytes(), &salt, 10_000, 32);
    let ciphertext = ccm_crypt(true, &key, &iv[..nonce_len], b"", plaintext.as_bytes());
    for byte in key.iter_mut() { *byte = 0; }
    let ciphertext = ciphertext.map_err(|_| "The backup could not be encrypted.".to_owned())?;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    serde_json::to_string(&SjclEnvelope {
        iv: encode(&iv),
        v: 1,
        iter: 10_000,
        ks: 256,
        ts: 64,
        mode: "ccm".into(),
        adata: String::new(),
        cipher: "aes".into(),
        salt: encode(&salt),
        ct: encode(&ciphertext),
    }).map_err(|_| "The backup could not be encrypted.".to_owned())
}

// ------------------------------------------------------------ cookie records

fn now_unix_secs() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn parse_cookie_record(value: &serde_json::Value, now: f64) -> Result<CookieRecord, ()> {
    let obj = value.as_object().ok_or(())?;
    let get_str = |k: &str| obj.get(k).and_then(|v| v.as_str());
    let get_bool = |k: &str, default: bool| -> Result<bool, ()> {
        match obj.get(k) {
            None => Ok(default),
            Some(serde_json::Value::Bool(b)) => Ok(*b),
            Some(_) => Err(()),
        }
    };

    let name = get_str("name").ok_or(())?;
    if name.is_empty() || name.len() > 512
        || name.chars().any(|c| c.is_control() || matches!(c, ' ' | ';' | ',' | '=' | '"' | '(' | ')' | '<' | '>' | '@' | ':' | '\\' | '/' | '[' | ']' | '?' | '{' | '}')) {
        return Err(());
    }
    let value_str = get_str("value").unwrap_or("");
    if value_str.len() > MAX_COOKIE_VALUE_BYTES || value_str.chars().any(|c| c.is_control()) {
        return Err(());
    }

    let raw_domain = get_str("domain").ok_or(())?.trim().trim_end_matches('.');
    if raw_domain.is_empty() || raw_domain.len() > 253
        || raw_domain.chars().any(|c| c.is_control() || matches!(c, ' ' | '/' | ':' | '@' | '\\')) {
        return Err(());
    }
    let domain_cookie = raw_domain.starts_with('.');
    let host = raw_domain.trim_start_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err(());
    }
    let domain = if domain_cookie { format!(".{host}") } else { host };

    let path = match get_str("path") {
        None => "/".to_owned(),
        Some(p) if p.starts_with('/') && !p.chars().any(|c| c.is_control()) && p.len() <= 4096 => p.to_owned(),
        Some(_) => return Err(()),
    };

    let host_only = get_bool("hostOnly", !domain_cookie)?;
    let mut session = get_bool("session", obj.get("expirationDate").is_none())?;
    let expires = if session {
        None
    } else {
        match obj.get("expirationDate") {
            None => { session = true; None }
            Some(v) => {
                let f = v.as_f64().ok_or(())?;
                if !f.is_finite() || f < 0.0 { return Err(()); }
                if f <= now { return Err(()); } // expired: skipped, like the extension
                Some(f)
            }
        }
    };
    let same_site = match get_str("sameSite") {
        None => SameSite::Unspecified,
        Some(s) => match s.to_ascii_lowercase().as_str() {
            "lax" => SameSite::Lax,
            "strict" => SameSite::Strict,
            "no_restriction" => SameSite::NoneKind,
            "unspecified" => SameSite::Unspecified,
            _ => SameSite::Unspecified,
        },
    };

    Ok(CookieRecord {
        name: name.to_owned(),
        value: value_str.to_owned(),
        domain,
        path,
        expires,
        secure: get_bool("secure", false)?,
        http_only: get_bool("httpOnly", false)?,
        same_site,
        host_only,
        session,
    })
}

fn parse_cookie_records(plaintext: &str) -> Result<(Vec<CookieRecord>, usize), String> {
    let value: serde_json::Value = serde_json::from_str(plaintext)
        .map_err(|_| "The decrypted contents are not valid cookies.".to_owned())?;
    let items = value.as_array().ok_or_else(|| "The decrypted contents are not valid cookies.".to_owned())?;
    if items.len() > MAX_COOKIES {
        return Err("That file holds too many cookies.".into());
    }
    let now = now_unix_secs();
    let mut records = Vec::new();
    let mut skipped = 0usize;
    for item in items {
        match parse_cookie_record(item, now) {
            Ok(record) => records.push(record),
            Err(()) => skipped += 1,
        }
    }
    Ok((records, skipped))
}

fn preview_of(records: &[CookieRecord], skipped: usize) -> CookieImportPreview {
    let mut sites = std::collections::HashSet::new();
    for record in records {
        sites.insert(record.site_key());
    }
    CookieImportPreview { sites: sites.len(), cookies: records.len(), skipped }
}

fn stage_import(app: &AppHandle, text: &str, password: &str) -> Result<CookieImportPreview, String> {
    let password = password.trim();
    if password.is_empty() {
        return Err("Enter the .ckz password.".into());
    }
    let plaintext = sjcl_decrypt(password, text)?;
    let (records, skipped) = parse_cookie_records(&plaintext)?;
    let preview = preview_of(&records, skipped);
    let state = app.state::<PendingCookieImport>();
    let mut pending = state.0.lock()
        .map_err(|_| "The import could not be prepared.".to_owned())?;
    *pending = Some(PendingCookiesImport { records, skipped });
    Ok(preview)
}

// ------------------------------------------------------------ CookieManager

#[cfg(windows)]
fn apply_record(
    manager: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieManager,
    record: &CookieRecord,
) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Cookie, COREWEBVIEW2_COOKIE_SAME_SITE_KIND,
        COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
        COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
    };
    use windows_core::HSTRING;
    unsafe {
        let name = HSTRING::from(record.name.as_str());
        let value = HSTRING::from(record.value.as_str());
        let domain = HSTRING::from(record.domain.as_str());
        let path = HSTRING::from(record.path.as_str());
        let cookie: ICoreWebView2Cookie = manager.CreateCookie(&name, &value, &domain, &path)
            .map_err(|_| "create".to_owned())?;
        cookie.SetIsSecure(record.secure).map_err(|_| "secure".to_owned())?;
        cookie.SetIsHttpOnly(record.http_only).map_err(|_| "httponly".to_owned())?;
        let same_site = match record.same_site {
            SameSite::Lax => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
            SameSite::Strict => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
            SameSite::NoneKind | SameSite::Unspecified => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
        };
        let _ = cookie.SetSameSite(same_site as COREWEBVIEW2_COOKIE_SAME_SITE_KIND);
        if !record.session {
            if let Some(expires) = record.expires {
                cookie.SetExpires(expires).map_err(|_| "expires".to_owned())?;
            }
        }
        manager.AddOrUpdateCookie(&cookie).map_err(|_| "add".to_owned())?;
        Ok(())
    }
}

#[cfg(windows)]
async fn with_cookie_manager<T: Send + 'static>(
    app: &AppHandle,
    operation: impl FnOnce(
        &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieManager,
        std::sync::mpsc::Sender<Result<T, String>>,
    ) + Send + 'static,
) -> Result<T, String> {
    use windows_core::Interface;
    crate::extensions::with_profile(app, move |profile, tx| {
        let callback_tx = tx.clone();
        let manager = unsafe {
            profile.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile5>()
                .and_then(|p| p.CookieManager())
        };
        match manager {
            Ok(manager) => operation(&manager, callback_tx),
            Err(_) => { let _ = callback_tx.send(Err("Cookies are unavailable in this WebView2 runtime.".into())); }
        }
    }).await
}

#[cfg(windows)]
async fn apply_cookies(app: &AppHandle, records: Vec<CookieRecord>) -> Result<usize, String> {
    with_cookie_manager(app, move |manager, tx| {
        let mut imported = 0usize;
        for record in &records {
            if apply_record(manager, record).is_ok() {
                imported += 1;
            }
        }
        let _ = tx.send(Ok(imported));
    }).await
}

#[cfg(not(windows))]
async fn apply_cookies(_app: &AppHandle, _records: Vec<CookieRecord>) -> Result<usize, String> {
    Err("Cookie import is available in the Windows app.".into())
}

#[cfg(windows)]
async fn all_cookie_records(app: &AppHandle) -> Result<Vec<CookieRecord>, String> {
    use webview2_com::GetCookiesCompletedHandler;
    use windows::core::HSTRING;
    with_cookie_manager(app, move |manager, tx| {
        let callback_tx = tx.clone();
        unsafe {
            let handler = GetCookiesCompletedHandler::create(Box::new(move |error, list| {
                let result = (|| -> Result<Vec<CookieRecord>, String> {
                    error.map_err(|_| "Cookies could not be read.".to_owned())?;
                    let list = list.ok_or_else(|| "Cookies could not be read.".to_owned())?;
                    read_cookie_list(&list)
                })();
                let _ = callback_tx.send(result);
                Ok(())
            }));
            if manager.GetCookies(&HSTRING::from(""), &handler).is_err() {
                let _ = tx.send(Err("Cookies could not be read.".into()));
            }
        }
    }).await
}

#[cfg(windows)]
unsafe fn read_cookie_list(
    list: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieList,
) -> Result<Vec<CookieRecord>, String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COOKIE_SAME_SITE_KIND;
    use windows_core::BOOL;
    let mut count = 0u32;
    list.Count(&mut count).map_err(|_| "Cookies could not be read.".to_owned())?;
    let mut records = Vec::new();
    for index in 0..count {
        let cookie = list.GetValueAtIndex(index).map_err(|_| "A cookie could not be read.".to_owned())?;
        let text = |get: &dyn Fn(&mut windows_core::PWSTR) -> windows_core::Result<()>| -> String {
            let mut raw = Default::default();
            match get(&mut raw) {
                Ok(()) => webview2_com::take_pwstr(raw),
                Err(_) => String::new(),
            }
        };
        let name = text(&|p| cookie.Name(p));
        let value = text(&|p| cookie.Value(p));
        let domain = text(&|p| cookie.Domain(p));
        let path = text(&|p| cookie.Path(p));
        let mut expires = 0.0f64;
        let _ = cookie.Expires(&mut expires);
        let mut secure = BOOL::default();
        let _ = cookie.IsSecure(&mut secure);
        let mut http_only = BOOL::default();
        let _ = cookie.IsHttpOnly(&mut http_only);
        let mut session = BOOL::default();
        let _ = cookie.IsSession(&mut session);
        let mut same_site_kind = COREWEBVIEW2_COOKIE_SAME_SITE_KIND(0);
        let _ = cookie.SameSite(&mut same_site_kind);
        let same_site = match same_site_kind.0 {
            1 => SameSite::Lax,
            2 => SameSite::Strict,
            _ => SameSite::Unspecified,
        };
        let host_only = !domain.starts_with('.');
        records.push(CookieRecord {
            name,
            value,
            domain,
            path: if path.is_empty() { "/".into() } else { path },
            expires: (!session.as_bool() && expires > 0.0).then_some(expires),
            secure: secure.as_bool(),
            http_only: http_only.as_bool(),
            same_site,
            host_only,
            session: session.as_bool(),
        });
    }
    Ok(records)
}

#[cfg(not(windows))]
async fn all_cookie_records(_app: &AppHandle) -> Result<Vec<CookieRecord>, String> {
    Err("Cookie backup is available in the Windows app.".into())
}

fn record_to_chrome_json(record: &CookieRecord) -> serde_json::Value {
    let mut cookie = serde_json::json!({
        "name": record.name,
        "value": record.value,
        "domain": record.domain,
        "path": record.path,
        "secure": record.secure,
        "httpOnly": record.http_only,
        "hostOnly": record.host_only,
        "session": record.session,
        "sameSite": match record.same_site {
            SameSite::Lax => "lax",
            SameSite::Strict => "strict",
            SameSite::NoneKind => "no_restriction",
            SameSite::Unspecified => "unspecified",
        },
        "storeId": "0",
    });
    if !record.session {
        if let Some(expires) = record.expires {
            cookie["expirationDate"] = serde_json::json!(expires);
        }
    }
    cookie
}

// ------------------------------------------------------------------- dialogs

#[cfg(windows)]
async fn pick_ckz_file(app: &AppHandle) -> Result<Option<std::path::PathBuf>, String> {
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = mpsc::channel();
    let mut dialog = app.dialog().file()
        .set_title("Choose a .ckz cookie backup")
        .add_filter("CKZ files", &["ckz"]);
    if let Some(window) = app.get_window("main") {
        dialog = dialog.set_parent(&window);
    }
    dialog.pick_file(move |selection| { let _ = tx.send(selection); });
    let selection = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(300)))
        .await
        .map_err(|_| "The file picker did not finish.".to_owned())?
        .map_err(|_| "The file picker did not finish.".to_owned())?;
    Ok(selection.and_then(|file| file.into_path().ok()))
}

#[cfg(windows)]
async fn save_ckz_path(app: &AppHandle) -> Result<Option<std::path::PathBuf>, String> {
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = mpsc::channel();
    let mut dialog = app.dialog().file()
        .set_title("Save cookie backup")
        .set_file_name("cookies.ckz")
        .add_filter("CKZ files", &["ckz"]);
    if let Some(window) = app.get_window("main") {
        dialog = dialog.set_parent(&window);
    }
    dialog.save_file(move |selection| { let _ = tx.send(selection); });
    let selection = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(300)))
        .await
        .map_err(|_| "The file picker did not finish.".to_owned())?
        .map_err(|_| "The file picker did not finish.".to_owned())?;
    Ok(selection.and_then(|file| file.into_path().ok()))
}

// ------------------------------------------------------------------ commands

#[tauri::command]
pub async fn cookie_import_file(caller: Webview, app: AppHandle, password: String) -> Result<Option<CookieImportPreview>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        if password.trim().is_empty() {
            return Err("Enter the .ckz password.".into());
        }
        let Some(path) = pick_ckz_file(&app).await? else { return Ok(None); };
        let metadata = std::fs::metadata(&path)
            .map_err(|_| "That file could not be read.".to_owned())?;
        if metadata.len() > MAX_CKZ_BYTES as u64 {
            return Err("That file is too large.".into());
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|_| "That file is not a valid .ckz file.".to_owned())?;
        Ok(Some(stage_import(&app, &text, &password)?))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, password);
        Err("Cookie import is available in the Windows app.".into())
    }
}

#[tauri::command]
pub async fn cookie_import_paste(caller: Webview, app: AppHandle, text: String, password: String) -> Result<CookieImportPreview, String> {
    crate::caller_ok(&caller)?;
    if text.len() > MAX_CKZ_BYTES {
        return Err("That text is too large.".into());
    }
    stage_import(&app, &text, &password)
}

#[tauri::command]
pub async fn cookie_import_confirm(caller: Webview, app: AppHandle) -> Result<CookieImportResult, String> {
    crate::caller_ok(&caller)?;
    let pending = app.state::<PendingCookieImport>().0.lock()
        .map_err(|_| "No import is waiting to confirm.".to_owned())?
        .take()
        .ok_or_else(|| "No import is waiting to confirm.".to_owned())?;
    let total = pending.records.len();
    let imported = apply_cookies(&app, pending.records).await?;
    Ok(CookieImportResult {
        imported,
        skipped: pending.skipped,
        failed: total - imported,
    })
}

#[tauri::command]
pub async fn cookie_import_cancel(caller: Webview, app: AppHandle) -> Result<(), String> {
    crate::caller_ok(&caller)?;
    if let Ok(mut pending) = app.state::<PendingCookieImport>().0.lock() {
        *pending = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn cookie_backup(caller: Webview, app: AppHandle, password: String, confirm_password: String) -> Result<Option<String>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let password = password.trim().to_owned();
        let confirm = confirm_password.trim().to_owned();
        if password.chars().count() < 8 {
            return Err("Backup password must be at least 8 characters.".into());
        }
        if password != confirm {
            return Err("Passwords do not match.".into());
        }
        let Some(path) = save_ckz_path(&app).await? else { return Ok(None); };
        verify_hello("Confirm to export your cookies").await?;
        let records = all_cookie_records(&app).await?;
        if records.is_empty() {
            return Err("No cookies to back up.".into());
        }
        let cookies: Vec<serde_json::Value> = records.iter().map(record_to_chrome_json).collect();
        let plaintext = serde_json::to_string(&cookies)
            .map_err(|_| "The backup could not be prepared.".to_owned())?;
        let encrypted = sjcl_encrypt(&password, &plaintext)?;
        std::fs::write(&path, encrypted)
            .map_err(|_| "The backup file could not be written.".to_owned())?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "cookies.ckz".into());
        Ok(Some(name))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, password, confirm_password);
        Err("Cookie backup is available in the Windows app.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sjcl_roundtrip_short_and_long() {
        let short = "{\"hello\":\"world\"}";
        let encrypted = sjcl_encrypt("correct horse battery", short).unwrap();
        assert_eq!(sjcl_decrypt("correct horse battery", &encrypted).unwrap(), short);
        let long = format!("\"{}\"", "a".repeat(70_000));
        let encrypted = sjcl_encrypt("correct horse battery", &long).unwrap();
        assert_eq!(sjcl_decrypt("correct horse battery", &encrypted).unwrap(), long);
    }

    #[test]
    fn sjcl_wrong_password_is_corrupt_not_invalid() {
        let encrypted = sjcl_encrypt("right-password", "{}").unwrap();
        let err = sjcl_decrypt("wrong-password", &encrypted).unwrap_err();
        assert!(err.contains("Password incorrect"), "{err}");
        let err = sjcl_decrypt("right-password", "not json").unwrap_err();
        assert!(err.contains("not a valid"), "{err}");
    }

    #[test]
    fn sjcl_interop_write_when_requested() {
        // Dev verification only: with DRIFT_CKZ_WRITE_OUT set, emit a backup
        // made by sjcl_encrypt so the extension's real sjcl.js can decrypt it.
        if let Ok(out) = std::env::var("DRIFT_CKZ_WRITE_OUT") {
            let plaintext = include_str!("../../tests/fixtures/sample-cookies.json");
            let encrypted = sjcl_encrypt("interop-password", plaintext).unwrap();
            std::fs::write(&out, encrypted).unwrap();
        }
    }

    #[test]
    fn extension_fixture_decrypts_and_parses() {
        // Generated with the extension's bundled sjcl.js:
        // sjcl.encrypt('test-password-1', JSON.stringify(cookies), {ks:256})
        let ckz = include_str!("../../tests/fixtures/sample-cookies.ckz");
        let plaintext = sjcl_decrypt("test-password-1", ckz).unwrap();
        let expected: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/sample-cookies.json")).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&plaintext).unwrap(), expected);
        let (records, skipped) = parse_cookie_records(&plaintext).unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(skipped, 1, "the expired cookie is skipped");
        let preview = preview_of(&records, skipped);
        assert_eq!(preview.sites, 3);
        let session_cookie = records.iter().find(|r| r.name == "sessionid").unwrap();
        assert!(session_cookie.secure && session_cookie.http_only && !session_cookie.host_only);
        assert_eq!(session_cookie.same_site, SameSite::Lax);
        let pref = records.iter().find(|r| r.name == "pref").unwrap();
        assert!(pref.host_only && pref.session && pref.expires.is_none());
    }

    #[test]
    fn malformed_entries_are_skipped_not_applied() {
        let plaintext = r#"[
            {"name":"ok","value":"v","domain":".example.com","path":"/","secure":true,"httpOnly":true,"hostOnly":false,"session":true,"sameSite":"lax"},
            {"name":"","value":"v","domain":"x.test"},
            {"name":"bad-domain","value":"v","domain":"https://evil.test/","path":"/"},
            {"name":"bad-bool","value":"v","domain":"x.test","secure":"yes"},
            "not an object",
            {"name":"expired","value":"v","domain":"x.test","session":false,"expirationDate":1}
        ]"#;
        let (records, skipped) = parse_cookie_records(plaintext).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(skipped, 5);
    }

    #[test]
    fn nonce_len_matches_sjcl_clamping() {
        assert_eq!(effective_nonce_len(16, 100), Some(13));
        assert_eq!(effective_nonce_len(16, 70_000), Some(12));
        assert_eq!(effective_nonce_len(8, 100), Some(8));
        assert_eq!(effective_nonce_len(13, 100), Some(13));
    }
}
