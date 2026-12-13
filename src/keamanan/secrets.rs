//! API key: env ZERO_API_KEY_<PROFIL>, kalau tidak ada dari credential store OS.
use anyhow::Result;

const SERVICE: &str = "zero-agent";

pub fn env_name(profile: &str) -> String {
    let p: String = profile
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("ZERO_API_KEY_{p}")
}

/// Satu atau beberapa key dipisah koma (untuk rotasi).
pub fn keys(profile: &str) -> Vec<String> {
    let all = get(profile).unwrap_or_default();
    all.split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(String::from)
        .collect()
}

pub fn get(profile: &str) -> Option<String> {
    if let Ok(v) = std::env::var(env_name(profile)) {
        if !v.is_empty() {
            return Some(v);
        }
    }
    keyring::Entry::new(SERVICE, profile)
        .ok()?
        .get_password()
        .ok()
}

pub fn set(profile: &str, key: &str) -> Result<()> {
    keyring::Entry::new(SERVICE, profile)?.set_password(key)?;
    Ok(())
}
