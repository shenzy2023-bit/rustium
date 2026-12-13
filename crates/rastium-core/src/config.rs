//! Kullanıcı ayarları (JSON).

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::tab::SuspendPolicy;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub homepage: String,
    pub search_engine: String,
    pub adblock: bool,
    pub suspend_idle_secs: u64,
    pub suspend_max_live: usize,
    pub memory_budget_mb: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            homepage: "https://example.org".to_owned(),
            search_engine: "https://duckduckgo.com/?q={query}".to_owned(),
            adblock: true,
            suspend_idle_secs: 600,
            suspend_max_live: 6,
            memory_budget_mb: None,
        }
    }
}

impl Settings {
    pub fn suspend_policy(&self) -> SuspendPolicy {
        SuspendPolicy {
            idle: Duration::from_secs(self.suspend_idle_secs),
            max_live: self.suspend_max_live,
            memory_budget: self.memory_budget_mb.map(|mb| mb * 1024 * 1024),
        }
    }

    /// Dosya yoksa varsayılanları döndürür; bozuksa hata.
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_through_disk() {
        let dir = std::env::temp_dir().join(format!("rastium-config-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        let s = Settings {
            suspend_max_live: 3,
            memory_budget_mb: Some(768),
            ..Settings::default()
        };
        s.save(&path).unwrap();

        let back = Settings::load(&path).unwrap();
        assert_eq!(back.suspend_max_live, 3);
        assert_eq!(back.suspend_policy().memory_budget, Some(768 * 1024 * 1024));
        let _ = fs::remove_dir_all(&dir);
    }
}
