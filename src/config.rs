use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    // TODO: check for default connection strings (like from the env) and prefill it
    #[serde(default)]
    pub connections: Vec<ConnectionConfig>,
}

// TODO: align this struct to accept query params
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfig {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    #[serde(default)]
    pub password: String,
}

impl ConnectionConfig {
    #[warn(dead_code)]
    fn to_connection_string(&self) -> String {
        format!(
            "postgresql://{}:{}@{}:{}/{}",
            self.username, self.password, self.host, self.port, self.database
        )
    }
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = Self::path();
        assert!(path.exists());
        let content = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config at {}", path.display()))?;
        toml::from_str(&content).context("Failed to parse config")
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        let content = toml::to_string_pretty(self)?;
        fs::write(&path, content)?;
        Ok(())
    }

    pub fn path() -> PathBuf {
        let dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("pg-aura");
        if !dir.exists() {
            fs::create_dir_all(&dir).expect("Failed to create config folder");
        }
        let path = dir.join("connections.toml");
        if !path.exists() {
            fs::write(&path, "").expect("Failed to create config file");
        }
        path
    }
}
