//! Persistent per-skill enable/model-visibility settings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use rpi_rune_protocol::SkillSummary;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SkillSetting {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub model_visible: bool,
}

impl Default for SkillSetting {
    fn default() -> Self {
        Self {
            enabled: true,
            model_visible: true,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    skills: HashMap<String, SkillSetting>,
}

#[derive(Debug, Clone)]
pub struct SkillSettings {
    file: PathBuf,
    skills: HashMap<String, SkillSetting>,
}

impl SkillSettings {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("skill-settings.json");
        let skills = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<SettingsFile>(&text).ok())
            .map(|settings| settings.skills)
            .unwrap_or_default();
        Self { file, skills }
    }

    pub fn get(&self, path: &str) -> SkillSetting {
        self.skills
            .get(&key(Path::new(path)))
            .copied()
            .unwrap_or_default()
    }

    pub fn set(
        &mut self,
        path: &Path,
        enabled: Option<bool>,
        model_visible: Option<bool>,
    ) -> Result<SkillSetting, String> {
        let key = key(path);
        let setting = self.skills.entry(key).or_default();
        if let Some(enabled) = enabled {
            setting.enabled = enabled;
        }
        if let Some(model_visible) = model_visible {
            setting.model_visible = model_visible;
        }
        let setting = *setting;
        self.save()?;
        Ok(setting)
    }

    pub fn apply(&self, path: &str, summary: &mut SkillSummary) {
        let setting = self.get(path);
        summary.enabled = setting.enabled;
        summary.model_visible = setting.model_visible;
    }

    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&SettingsFile {
            skills: self.skills.clone(),
        })
        .map_err(|error| format!("serialize skill settings: {error}"))?;
        let temp = self.file.with_extension("json.tmp");
        std::fs::write(&temp, text)
            .map_err(|error| format!("write {}: {error}", temp.display()))?;
        if self.file.exists() {
            std::fs::remove_file(&self.file)
                .map_err(|error| format!("replace {}: {error}", self.file.display()))?;
        }
        std::fs::rename(&temp, &self.file)
            .map_err(|error| format!("publish {}: {error}", self.file.display()))?;
        Ok(())
    }
}

fn key(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase()
}
