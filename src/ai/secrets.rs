use keyring::Entry;

const SERVICE: &str = "fanger-academy";

pub fn set_api_key(provider_id: &str, key: &str) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("API key cannot be empty".into());
    }
    let entry =
        Entry::new(SERVICE, provider_id).map_err(|e| format!("Keyring unavailable: {e}"))?;
    entry
        .set_password(key)
        .map_err(|e| format!("Could not save API key in system keyring: {e}"))
}

pub fn get_api_key(provider_id: &str) -> Result<String, String> {
    let entry =
        Entry::new(SERVICE, provider_id).map_err(|e| format!("Keyring unavailable: {e}"))?;
    entry
        .get_password()
        .map_err(|e| format!("Could not read API key from system keyring: {e}"))
}

pub fn get_api_key_if_present(provider_id: &str) -> Result<Option<String>, String> {
    let entry =
        Entry::new(SERVICE, provider_id).map_err(|e| format!("Keyring unavailable: {e}"))?;
    match entry.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(format!(
            "Could not read API key from system keyring: {error}"
        )),
    }
}

pub fn delete_api_key(provider_id: &str) -> Result<(), String> {
    let entry =
        Entry::new(SERVICE, provider_id).map_err(|e| format!("Keyring unavailable: {e}"))?;
    entry
        .delete_credential()
        .map_err(|e| format!("Could not remove API key: {e}"))
}
