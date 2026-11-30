//! Read-only project file listing and preview for the desktop shell.

use std::io::Read;
use std::path::{Path, PathBuf};

use rpi_rune_protocol::{FileContent, FileEntry, FileListing};

use crate::state::HostState;

const MAX_PREVIEW_BYTES: u64 = 256 * 1024;
const HIDDEN: &[&str] = &[".git", ".rpi", "target", "node_modules"];

pub fn list(state: &HostState, project_id: &str, path: &str) -> Result<FileListing, String> {
    let project = state
        .projects
        .lock()
        .map_err(|_| "project registry lock poisoned".to_string())?
        .get(project_id)
        .ok_or_else(|| format!("project {project_id} not found"))?;
    let (root, relative) = resolve_dir(&project.path, path)?;
    let target = if relative.is_empty() {
        root.clone()
    } else {
        root.join(&relative)
    };
    let target = target
        .canonicalize()
        .map_err(|error| format!("open {}: {error}", target.display()))?;
    if !target.starts_with(&root) {
        return Err("path escapes the project root".to_string());
    }
    if !target.is_dir() {
        return Err(format!("{} is not a directory", relative));
    }

    let mut entries = Vec::new();
    let read_dir = std::fs::read_dir(&target)
        .map_err(|error| format!("read {}: {error}", target.display()))?;
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || HIDDEN.contains(&name.as_str()) {
            continue;
        }
        let is_dir = entry.path().is_dir();
        let child = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        entries.push(FileEntry {
            name,
            path: child,
            is_dir,
        });
    }
    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });

    Ok(FileListing {
        path: relative.clone(),
        parent: parent_of(&relative),
        entries,
    })
}

pub fn read(state: &HostState, project_id: &str, path: &str) -> Result<FileContent, String> {
    let project = state
        .projects
        .lock()
        .map_err(|_| "project registry lock poisoned".to_string())?
        .get(project_id)
        .ok_or_else(|| format!("project {project_id} not found"))?;
    let (root, relative) = resolve_dir(&project.path, path)?;
    if relative.is_empty() {
        return Err("a file path is required".to_string());
    }
    let target = root.join(&relative);
    let target = target
        .canonicalize()
        .map_err(|error| format!("open {}: {error}", target.display()))?;
    if !target.starts_with(&root) {
        return Err("path escapes the project root".to_string());
    }
    if !target.is_file() {
        return Err(format!("{} is not a file", relative));
    }
    let size = target
        .metadata()
        .map_err(|error| format!("stat {}: {error}", target.display()))?
        .len();
    let mut bytes = Vec::new();
    std::fs::File::open(&target)
        .map_err(|error| format!("open {}: {error}", target.display()))?
        .take(MAX_PREVIEW_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("read {}: {error}", target.display()))?;
    let truncated = size > MAX_PREVIEW_BYTES || bytes.len() as u64 > MAX_PREVIEW_BYTES;
    if bytes.len() as u64 > MAX_PREVIEW_BYTES {
        bytes.truncate(MAX_PREVIEW_BYTES as usize);
    }
    let text = String::from_utf8(bytes).ok();
    Ok(FileContent {
        path: relative,
        binary: text.is_none(),
        text,
        truncated,
        size,
    })
}

fn resolve_dir(project_path: &str, path: &str) -> Result<(PathBuf, String), String> {
    let root = Path::new(project_path)
        .canonicalize()
        .map_err(|error| format!("open project {project_path}: {error}"))?;
    let relative = path.replace('\\', "/").trim_matches('/').to_string();
    Ok((root, relative))
}

fn parent_of(path: &str) -> Option<String> {
    let path = path.trim_matches('/');
    if path.is_empty() {
        return None;
    }
    let parent = Path::new(path).parent()?;
    let parent = parent.to_string_lossy().replace('\\', "/");
    Some(parent)
}
