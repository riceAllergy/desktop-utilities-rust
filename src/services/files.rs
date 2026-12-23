use chrono::{DateTime, Local};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct PathSnapshot {
    pub latest_modified: Option<DateTime<Local>>,
    pub fingerprint: String,
    pub entries: usize,
}

pub fn inspect_path(path: &str, recursive: bool) -> Result<PathSnapshot, String> {
    let root = Path::new(path);
    if !root.exists() {
        return Err("The configured path does not exist.".to_owned());
    }

    let mut latest: Option<SystemTime> = None;
    let mut total_entries = 0usize;
    let mut total_bytes = 0u64;
    let mut stack = vec![PathBuf::from(root)];

    while let Some(current) = stack.pop() {
        let metadata = fs::symlink_metadata(&current).map_err(|error| format!("{}: {error}", current.display()))?;
        total_entries = total_entries.saturating_add(1);
        if total_entries > 10_000 { return Err("The watched path contains more than 10,000 entries; narrow the folder or disable recursion.".to_owned()); }
        total_bytes = total_bytes.saturating_add(metadata.len());
        if let Ok(modified) = metadata.modified() {
            if latest.map(|value| modified > value).unwrap_or(true) { latest = Some(modified); }
        }

        if metadata.is_dir() && !metadata.file_type().is_symlink() && (recursive || current == root) {
            let entries = fs::read_dir(&current).map_err(|error| format!("{}: {error}", current.display()))?;
            for entry in entries.flatten() {
                let child = entry.path();
                if fs::symlink_metadata(&child).map(|value| value.is_dir()).unwrap_or(false) && !recursive { continue; }
                stack.push(child);
            }
        }
    }

    let latest_modified = latest.map(DateTime::<Local>::from);
    let fingerprint = format!("{}:{}:{}", total_entries, total_bytes, latest_modified.map(|value| value.timestamp()).unwrap_or_default());
    Ok(PathSnapshot { latest_modified, fingerprint, entries: total_entries })
}
