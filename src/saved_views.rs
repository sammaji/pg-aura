use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::filter::FilterRow;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedView {
    pub name: String,
    pub schema: String,
    pub table: String,
    pub filters: Vec<FilterRow>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct SavedViews {
    pub views: Vec<SavedView>,
}

impl SavedViews {
    pub fn load() -> Self {
        let path = match dirs::config_dir() {
            Some(p) => p.join("pg-aura").join("views.toml"),
            None => return Self::default(),
        };
        if !path.exists() {
            return Self::default();
        }
        let content = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(_) => return Self::default(),
        };
        toml::from_str(&content).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let dir = dirs::config_dir()
            .ok_or_else(|| anyhow::anyhow!("no config dir"))?
            .join("pg-aura");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("views.toml");
        let content = toml::to_string(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    pub fn views_for<'a>(&'a self, schema: &str, table: &str) -> Vec<(usize, &'a SavedView)> {
        self.views
            .iter()
            .enumerate()
            .filter(|(_, v)| v.schema == schema && v.table == table)
            .collect()
    }
}
