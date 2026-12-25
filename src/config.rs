use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_MODEL: &str = "gemini-2.5-flash";

pub const AVAILABLE_MODELS: &[(&str, &str)] = &[
    ("gemini-2.5-flash", "Fast everyday coding & chat"),
    ("gemini-2.5-pro", "Deeper reasoning & large refactors"),
    ("gemini-2.5-flash-lite", "Ultra-fast, lowest latency"),
    ("gemini-2.0-flash", "Stable previous-gen flash"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub reduced_motion: bool,
}

fn default_model() -> String {
    DEFAULT_MODEL.to_string()
}

fn default_theme() -> String {
    "Gemini Dark".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_key: None,
            model: default_model(),
            theme: default_theme(),
            system_prompt: None,
            reduced_motion: false,
        }
    }
}

impl Config {
    pub fn config_path() -> Option<PathBuf> {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return Some(PathBuf::from(xdg).join("gemini-tui").join("config.json"));
            }
        }
        std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(".config").join("gemini-tui").join("config.json"))
    }

    pub fn load() -> Self {
        let mut cfg = Self::config_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Config>(&s).ok())
            .unwrap_or_default();

        if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
            let trimmed = env_key.trim();
            if !trimmed.is_empty() {
                cfg.api_key = Some(trimmed.to_string());
            }
        } else if let Ok(env_key) = std::env::var("GOOGLE_API_KEY") {
            let trimmed = env_key.trim();
            if !trimmed.is_empty() {
                cfg.api_key = Some(trimmed.to_string());
            }
        }

        if std::env::var("REDUCED_MOTION")
            .ok()
            .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes"))
        {
            cfg.reduced_motion = true;
        }

        cfg
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::config_path()
            .ok_or_else(|| "Could not determine config directory".to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, body).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(path)
    }

    pub fn has_key(&self) -> bool {
        self.api_key.as_deref().is_some_and(|k| !k.trim().is_empty())
    }
}
