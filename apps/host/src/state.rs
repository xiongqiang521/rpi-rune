//! Shared host state for M1: project registry and open session runtimes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::sessions::SessionRuntime;
use crate::skill_settings::SkillSettings;
use crate::store::{default_data_dir, ProjectStore};

pub struct HostState {
    pub projects: Mutex<ProjectStore>,
    pub skill_settings: Mutex<SkillSettings>,
    pub sessions: tokio::sync::Mutex<HashMap<String, Arc<SessionRuntime>>>,
}

impl HostState {
    pub fn load() -> Result<Self, String> {
        let data_dir = default_data_dir();
        std::fs::create_dir_all(&data_dir)
            .map_err(|error| format!("create data dir {}: {error}", data_dir.display()))?;
        let projects = ProjectStore::load(&data_dir);
        let skill_settings = SkillSettings::load(&data_dir);
        Ok(Self {
            projects: Mutex::new(projects),
            skill_settings: Mutex::new(skill_settings),
            sessions: tokio::sync::Mutex::new(HashMap::new()),
        })
    }
}
