//! Persistent project registry for the M1 host.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub path: String,
    pub name: String,
    /// Project resources (Skills today, MCP/plugins later) are inert until the
    /// user explicitly trusts the checkout.
    #[serde(default)]
    pub trusted: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ProjectFile {
    #[serde(default)]
    projects: Vec<Project>,
}

pub struct ProjectStore {
    file: PathBuf,
    projects: Vec<Project>,
}

impl ProjectStore {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("projects.json");
        let projects = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<ProjectFile>(&text).ok())
            .map(|file| file.projects)
            .unwrap_or_default();
        Self { file, projects }
    }

    pub fn list(&self) -> Vec<Project> {
        self.projects.clone()
    }

    pub fn get(&self, id: &str) -> Option<Project> {
        self.projects
            .iter()
            .find(|project| project.id == id)
            .cloned()
    }

    pub fn add(&mut self, path: &str) -> Result<Project, String> {
        let canonical =
            std::fs::canonicalize(path).map_err(|error| format!("cannot open {path}: {error}"))?;
        if !canonical.is_dir() {
            return Err(format!("{} is not a directory", canonical.display()));
        }
        let path = display_path(&canonical);
        if let Some(existing) = self
            .projects
            .iter()
            .find(|project| project.path.eq_ignore_ascii_case(&path))
        {
            return Ok(existing.clone());
        }

        let name = canonical
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("project")
            .to_string();
        let project = Project {
            id: project_id(&path),
            path,
            name,
            trusted: false,
        };
        self.projects.push(project.clone());
        self.save()?;
        Ok(project)
    }

    pub fn set_trusted(&mut self, id: &str, trusted: bool) -> Result<Project, String> {
        let index = self
            .projects
            .iter()
            .position(|project| project.id == id)
            .ok_or_else(|| format!("project {id} not found"))?;
        if self.projects[index].trusted != trusted {
            self.projects[index].trusted = trusted;
            self.save()?;
        }
        Ok(self.projects[index].clone())
    }

    fn save(&self) -> Result<(), String> {
        let file = ProjectFile {
            projects: self.projects.clone(),
        };
        let text = serde_json::to_string_pretty(&file)
            .map_err(|error| format!("serialize projects: {error}"))?;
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

/// Strip Windows' extended-length prefix so rpi's cwd encoding never sees a
/// `?` filename character.
fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.into_owned()
    }
}

/// Stable FNV-1a identifier over the case-folded path. Good enough for a local
/// registry; a real database will own ids in M2.
fn project_id(path: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in path.to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("prj_{hash:016x}")
}

pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RPI_RUNE_DATA_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("rpi-rune");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/rpi-rune");
    }
    PathBuf::from(".rpi-rune")
}
