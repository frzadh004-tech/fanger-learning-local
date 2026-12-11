use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub user_name: String,
    pub theme: String,
    pub mouse_enabled: bool,
    pub bracketed_paste: bool,
    pub notifications: bool,
    pub compact_layout: bool,
    pub ai_startup_status: bool,
    pub max_history: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            user_name: "Learner".into(),
            theme: "Fanger Pro".into(),
            mouse_enabled: true,
            bracketed_paste: true,
            notifications: true,
            compact_layout: false,
            ai_startup_status: false,
            max_history: 100,
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|p| p.join("fanger-academy").join("settings.toml"))
    }
    pub fn load_with_error() -> (Self, Option<String>) {
        let Some(path) = Self::path() else {
            return (
                Self::default(),
                Some("Could not resolve settings directory".into()),
            );
        };
        match path.try_exists() {
            Ok(false) => (Self::default(), None),
            Ok(true) => match Self::load_from_path(&path) {
                Ok(settings) => (settings, None),
                Err(error) => (
                    Self::default(),
                    Some(format!(
                        "Could not load settings at {}: {error}",
                        path.display()
                    )),
                ),
            },
            Err(error) => (
                Self::default(),
                Some(format!(
                    "Could not inspect settings at {}: {error}",
                    path.display()
                )),
            ),
        }
    }

    fn load_from_path(path: &std::path::Path) -> Result<Self, String> {
        let contents = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let settings: Self = toml::from_str(&contents).map_err(|error| error.to_string())?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.user_name.trim().is_empty() {
            return Err("Display name cannot be empty".into());
        }
        if self.user_name.chars().count() > 80 {
            return Err("Display name cannot exceed 80 characters".into());
        }
        if !crate::theme::built_in_names().contains(&self.theme.as_str())
            && self.theme != "Fanger Dark"
        {
            return Err("Unsupported theme".into());
        }
        if !(1..=10_000).contains(&self.max_history) {
            return Err("History limit must be between 1 and 10000".into());
        }
        Ok(())
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("Could not resolve settings directory")?;
        self.save_to_path(&path)
    }

    fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        self.validate()?;
        fs::create_dir_all(path.parent().ok_or("Settings path has no parent")?)
            .map_err(|e| e.to_string())?;
        let serialized = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&temporary, serialized).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        fs::rename(temporary, path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_toml_round_trip() {
        let s = Settings::default();
        let text = toml::to_string(&s).unwrap();
        let restored: Settings = toml::from_str(&text).unwrap();
        assert_eq!(restored.theme, s.theme);
        assert_eq!(restored.mouse_enabled, s.mouse_enabled);
    }

    #[test]
    fn rejects_invalid_settings() {
        let mut settings = Settings::default();
        settings.user_name.clear();
        assert!(settings.validate().is_err());
        settings.user_name = "Learner".into();
        settings.max_history = 0;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn settings_file_save_and_load_round_trip() {
        let root = std::env::temp_dir().join(format!(
            "fanger-academy-settings-test-{}",
            std::process::id()
        ));
        let path = root.join("settings.toml");
        let settings = Settings {
            user_name: "Audit Learner".into(),
            notifications: false,
            ..Settings::default()
        };
        settings.save_to_path(&path).unwrap();
        let restored = Settings::load_from_path(&path).unwrap();
        assert_eq!(restored.user_name, settings.user_name);
        assert!(!restored.notifications);
        fs::remove_dir_all(root).unwrap();
    }
}
