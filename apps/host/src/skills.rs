//! Project and global Skills discovery, reading and editing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpi_harness::skills::load_skills;
use rpi_harness::types::Skill;
use rpi_rune_protocol::{
    SkillCreateParams, SkillFile, SkillState, SkillStateParams, SkillSummary, SkillsListing,
};
use rpi_tools::{ExecutionEnv, OsExecutionEnv};

use crate::state::HostState;

const MAX_SKILL_BYTES: u64 = 512 * 1024;

type SkillRoots = Vec<(String, PathBuf)>;
type SkillContext = (Option<crate::store::Project>, SkillRoots);

pub async fn list(state: &HostState, project_id: Option<&str>) -> Result<SkillsListing, String> {
    let (project, roots) = roots(state, project_id)?;
    let project_trusted = project.as_ref().map(|project| project.trusted);
    let cwd = project
        .as_ref()
        .map(|project| project.path.clone())
        .unwrap_or_else(|| ".".to_string());
    let env: Arc<dyn ExecutionEnv> = Arc::new(OsExecutionEnv::with_cwd(PathBuf::from(cwd)));

    let mut skills = Vec::new();
    for (scope, root) in roots {
        if !root.exists() {
            continue;
        }
        let loaded = load_skills(&env, &[root.to_string_lossy().into_owned()]).await;
        for skill in loaded.skills {
            skills.push(SkillSummary {
                name: skill.name,
                description: skill.description,
                path: skill_display_path(&skill.file_path),
                scope: scope.clone(),
                valid: true,
                error: None,
                enabled: true,
                model_visible: true,
            });
        }
        for diagnostic in loaded.diagnostics {
            skills.push(SkillSummary {
                name: Path::new(&diagnostic.path)
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("invalid skill")
                    .to_string(),
                description: String::new(),
                path: skill_display_path(&diagnostic.path),
                scope: scope.clone(),
                valid: false,
                error: Some(format!(
                    "{}: {}",
                    diagnostic.code.as_str(),
                    diagnostic.message
                )),
                enabled: true,
                model_visible: true,
            });
        }
    }
    skills.sort_by(|left, right| {
        left.scope
            .cmp(&right.scope)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    if let Ok(settings) = state.skill_settings.lock() {
        for skill in &mut skills {
            let path = skill.path.clone();
            settings.apply(&path, skill);
        }
    }
    Ok(SkillsListing {
        skills,
        project_trusted,
    })
}

pub async fn active_skills(
    project_path: &str,
    project_trusted: bool,
    settings: &crate::skill_settings::SkillSettings,
) -> Vec<Skill> {
    let env: Arc<dyn ExecutionEnv> =
        Arc::new(OsExecutionEnv::with_cwd(PathBuf::from(project_path)));
    let mut roots = Vec::new();
    if project_trusted {
        roots.push(project_skills_dir(Path::new(project_path)));
    }
    if let Some(global) = global_skills_dir() {
        roots.push(global);
    }
    let mut active = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        let loaded = load_skills(&env, &[root.to_string_lossy().into_owned()]).await;
        for mut skill in loaded.skills {
            let setting = settings.get(&skill.file_path);
            if !setting.enabled {
                continue;
            }
            if !setting.model_visible {
                skill.disable_model_invocation = Some(true);
            }
            if seen.insert(skill.name.clone()) {
                active.push(skill);
            }
        }
    }
    active
}

pub fn read(state: &HostState, project_id: Option<&str>, path: &str) -> Result<SkillFile, String> {
    let (project, roots) = roots(state, project_id)?;
    reject_untrusted_project_path(project.as_ref(), path)?;
    let target = allowed_existing(&roots, path)?;
    let size = std::fs::metadata(&target)
        .map_err(|error| format!("stat {}: {error}", target.display()))?
        .len();
    if size > MAX_SKILL_BYTES {
        return Err(format!("skill is too large: {size} bytes"));
    }
    let content = std::fs::read_to_string(&target)
        .map_err(|error| format!("read {}: {error}", target.display()))?;
    Ok(SkillFile {
        path: display_path(&target),
        content,
    })
}

pub fn write(
    state: &HostState,
    project_id: Option<&str>,
    path: &str,
    content: &str,
) -> Result<SkillFile, String> {
    if content.len() as u64 > MAX_SKILL_BYTES {
        return Err("skill content is too large".to_string());
    }
    let (project, roots) = roots(state, project_id)?;
    reject_untrusted_project_path(project.as_ref(), path)?;
    let target = allowed_writable(&roots, path)?;
    if target.extension().and_then(|extension| extension.to_str()) != Some("md") {
        return Err("skill files must end in .md".to_string());
    }
    let parent = target
        .parent()
        .ok_or_else(|| "skill path has no parent".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("create {}: {error}", parent.display()))?;
    let temp = target.with_extension("md.tmp");
    std::fs::write(&temp, content).map_err(|error| format!("write {}: {error}", temp.display()))?;
    if target.exists() {
        std::fs::remove_file(&target)
            .map_err(|error| format!("replace {}: {error}", target.display()))?;
    }
    std::fs::rename(&temp, &target)
        .map_err(|error| format!("publish {}: {error}", target.display()))?;
    Ok(SkillFile {
        path: display_path(&target),
        content: content.to_string(),
    })
}

pub fn create(state: &HostState, params: SkillCreateParams) -> Result<SkillFile, String> {
    let (project, roots) = roots(state, params.project_id.as_deref())?;
    let scope = match params.scope.as_str() {
        "global" => "global",
        "project" => "project",
        _ => return Err("scope must be project or global".to_string()),
    };
    if scope == "project" && project.as_ref().is_some_and(|project| !project.trusted) {
        return Err("trust the project before creating project skills".to_string());
    }
    let root = roots
        .iter()
        .find(|(known, _)| known == scope)
        .map(|(_, root)| root.clone())
        .ok_or_else(|| format!("{scope} skills root is unavailable"))?;
    let name = sanitize_name(&params.name)?;
    let directory = root.join(&name);
    let file = directory.join("SKILL.md");
    if file.exists() {
        return Err(format!("{} already exists", file.display()));
    }
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("create {}: {error}", directory.display()))?;
    let content = format!(
        "---\nname: {name}\ndescription: Describe what this skill does.\n---\n\n# {name}\n\nWrite the instructions for the model here.\n"
    );
    std::fs::write(&file, &content)
        .map_err(|error| format!("write {}: {error}", file.display()))?;
    Ok(SkillFile {
        path: display_path(&file),
        content,
    })
}

pub fn set_state(state: &HostState, params: SkillStateParams) -> Result<SkillState, String> {
    let (project, roots) = roots(state, params.project_id.as_deref())?;
    reject_untrusted_project_path(project.as_ref(), &params.path)?;
    let target = allowed_existing(&roots, &params.path)?;
    let mut settings = state
        .skill_settings
        .lock()
        .map_err(|_| "skill settings lock poisoned".to_string())?;
    let setting = settings.set(&target, params.enabled, params.model_visible)?;
    Ok(SkillState {
        path: display_path(&target),
        enabled: setting.enabled,
        model_visible: setting.model_visible,
    })
}

fn roots(state: &HostState, project_id: Option<&str>) -> Result<SkillContext, String> {
    let project = match project_id {
        Some(project_id) => Some(
            state
                .projects
                .lock()
                .map_err(|_| "project registry lock poisoned".to_string())?
                .get(project_id)
                .ok_or_else(|| format!("project {project_id} not found"))?,
        ),
        None => None,
    };
    let mut roots = Vec::new();
    if let Some(project) = &project {
        if project.trusted {
            roots.push((
                "project".to_string(),
                project_skills_dir(Path::new(&project.path)),
            ));
        }
    }
    if let Some(global) = global_skills_dir() {
        roots.push(("global".to_string(), global));
    }
    Ok((project, roots))
}

fn project_skills_dir(project: &Path) -> PathBuf {
    project.join(".rpi").join("skills")
}

fn global_skills_dir() -> Option<PathBuf> {
    let agent = std::env::var_os("RPI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join(".rpi").join("agent"))
        })?;
    Some(agent.join("skills"))
}

fn allowed_existing(roots: &[(String, PathBuf)], path: &str) -> Result<PathBuf, String> {
    let target = Path::new(path)
        .canonicalize()
        .map_err(|error| format!("open {path}: {error}"))?;
    for (_, root) in roots {
        if let Ok(root) = root.canonicalize() {
            if target.starts_with(&root) && target.is_file() {
                return Ok(target);
            }
        }
    }
    Err("skill path is outside the managed skill directories".to_string())
}

fn allowed_writable(roots: &[(String, PathBuf)], path: &str) -> Result<PathBuf, String> {
    let target = Path::new(path);
    let parent = target
        .parent()
        .ok_or_else(|| "skill path has no parent".to_string())?;
    let parent = parent
        .canonicalize()
        .map_err(|error| format!("open {}: {error}", parent.display()))?;
    for (_, root) in roots {
        if let Ok(root) = root.canonicalize() {
            if parent == root || parent.starts_with(&root) {
                return Ok(target.to_path_buf());
            }
        }
    }
    Err("skill path is outside the managed skill directories".to_string())
}

fn skill_display_path(path: &str) -> String {
    std::fs::canonicalize(path)
        .map(|path| display_path(&path))
        .unwrap_or_else(|_| display_path(Path::new(path)))
}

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

fn reject_untrusted_project_path(
    project: Option<&crate::store::Project>,
    path: &str,
) -> Result<(), String> {
    let Some(project) = project else {
        return Ok(());
    };
    if project.trusted {
        return Ok(());
    }
    let root = project_skills_dir(Path::new(&project.path));
    if is_under_existing(&root, Path::new(path)) {
        return Err("trust the project before reading or editing project skills".to_string());
    }
    Ok(())
}

fn is_under_existing(root: &Path, path: &Path) -> bool {
    let Some(root) = root.canonicalize().ok() else {
        return false;
    };
    let Some(parent) = path.parent().and_then(|parent| parent.canonicalize().ok()) else {
        return false;
    };
    parent == root || parent.starts_with(&root)
}

fn sanitize_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err("skill name must be 1-64 characters".to_string());
    }
    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
    {
        return Err("skill name may use letters, digits, - and _ only".to_string());
    }
    Ok(name.to_string())
}
