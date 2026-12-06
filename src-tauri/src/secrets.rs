//! API keys live in Windows Credential Manager, never in settings.json.

const SERVICE: &str = "TextFixr";

fn entry(profile_id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, profile_id).map_err(|e| e.to_string())
}

pub fn get(profile_id: &str) -> Option<String> {
    entry(profile_id)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.is_empty())
}

pub fn set(profile_id: &str, key: &str) -> Result<(), String> {
    entry(profile_id)?
        .set_password(key.trim())
        .map_err(|e| e.to_string())
}

pub fn delete(profile_id: &str) -> Result<(), String> {
    match entry(profile_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// `sk-…abcd` style hint. Never reveals the middle of the key.
pub fn mask(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "••••".into();
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn masks_keys() {
        assert_eq!(mask("sk-1234567890abcd"), "sk-…abcd");
        assert_eq!(mask("short"), "••••");
    }
}
