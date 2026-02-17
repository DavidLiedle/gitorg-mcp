use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub defaults: DefaultsConfig,
}

#[derive(Debug, Deserialize, Default)]
pub struct AuthConfig {
    pub token: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct DefaultsConfig {
    pub orgs: Option<Vec<String>>,
}

fn config_path() -> Option<PathBuf> {
    // Check XDG_CONFIG_HOME first, then fall back to ~/.config
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let p = PathBuf::from(xdg).join("gitorg").join("config.toml");
        if p.exists() {
            return Some(p);
        }
    }
    dirs::home_dir().map(|h| h.join(".config").join("gitorg").join("config.toml"))
}

pub fn load_token() -> Result<String, String> {
    // 1. Environment variable takes precedence
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        if !token.is_empty() {
            return Ok(token);
        }
    }

    // 2. Config file
    let path = config_path().ok_or(
        "Could not determine config path. Set GITHUB_TOKEN env var or create ~/.config/gitorg/config.toml",
    )?;

    if !path.exists() {
        return Err(format!(
            "No GitHub token found. Set GITHUB_TOKEN env var or create {} with:\n\n[auth]\ntoken = \"ghp_yourtoken\"",
            path.display()
        ));
    }

    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

    let config: Config = toml::from_str(&content)
        .map_err(|e| format!("Failed to parse {}: {}", path.display(), e))?;

    config.auth.token.filter(|t| !t.is_empty()).ok_or_else(|| {
        format!(
            "No token in {}. Add:\n\n[auth]\ntoken = \"ghp_yourtoken\"",
            path.display()
        )
    })
}

pub fn load_default_orgs() -> Option<Vec<String>> {
    let path = config_path()?;
    let content = std::fs::read_to_string(path).ok()?;
    let config: Config = toml::from_str(&content).ok()?;
    config.defaults.orgs.filter(|o| !o.is_empty())
}
