use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoLinkConfig {
    pub resolution: String,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub audio_enabled: bool,
    pub capture_cursor: bool,
}

impl Default for CoLinkConfig {
    fn default() -> Self {
        Self {
            resolution: "720p".into(),
            fps: 60,
            bitrate_mbps: 6,
            audio_enabled: true,
            capture_cursor: false,
        }
    }
}

impl CoLinkConfig {
    pub fn sanitized(mut self) -> Self {
        if !matches!(self.resolution.as_str(), "480p" | "720p" | "1080p") {
            self.resolution = "720p".into();
        }
        if self.fps != 30 && self.fps != 60 {
            self.fps = 60;
        }
        self.bitrate_mbps = self.bitrate_mbps.clamp(1, 16);
        self
    }

    pub fn target_dimensions(&self) -> (usize, usize) {
        match self.resolution.as_str() {
            "480p" => (854, 480),
            "1080p" => (1920, 1080),
            _ => (1280, 720),
        }
    }
}

pub fn config_file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("CoLink").join("config.json"))
}

pub fn load_config() -> CoLinkConfig {
    let Some(path) = config_file_path() else {
        return CoLinkConfig::default();
    };
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str::<CoLinkConfig>(&raw)
            .map(CoLinkConfig::sanitized)
            .unwrap_or_default(),
        Err(_) => CoLinkConfig::default(),
    }
}

pub fn save_config(config: &CoLinkConfig) -> Result<CoLinkConfig, String> {
    let clean = config.clone().sanitized();
    let path = config_file_path()
        .ok_or_else(|| "Diretorio de configuracao do usuario indisponivel.".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar pasta CoLink: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(&clean).map_err(|e| format!("Falha ao serializar: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Falha ao salvar config.json: {e}"))?;
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_invalid_config_values() {
        let cfg = CoLinkConfig {
            resolution: "4k".into(),
            fps: 144,
            bitrate_mbps: 99,
            audio_enabled: true,
            capture_cursor: false,
        }
        .sanitized();

        assert_eq!(cfg.resolution, "720p");
        assert_eq!(cfg.fps, 60);
        assert_eq!(cfg.bitrate_mbps, 16);
        assert_eq!(cfg.target_dimensions(), (1280, 720));
    }
}
