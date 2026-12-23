use std::fs;
use std::io::Write;
use std::path::PathBuf;

use directories::ProjectDirs;

use crate::model::AppState;

pub fn state_path() -> Result<PathBuf, String> {
    let project_dirs = ProjectDirs::from("com", "gabrielhalsya", "DesktopUtilities")
        .ok_or_else(|| "Could not resolve the per-user application data directory.".to_owned())?;
    let directory = project_dirs.data_dir();
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    Ok(directory.join("state.json"))
}

pub fn load_state() -> (AppState, PathBuf, Option<String>) {
    let path = match state_path() {
        Ok(path) => path,
        Err(error) => return (AppState::default(), std::env::temp_dir().join("desktop-utilities-state.json"), Some(error)),
    };
    if !path.exists() { return (AppState::default(), path, None); }
    match fs::read_to_string(&path) {
        Ok(contents) => match serde_json::from_str::<AppState>(&contents) {
            Ok(state) => (state, path, None),
            Err(error) => (AppState::default(), path, Some(format!("Could not parse settings; defaults loaded: {error}"))),
        },
        Err(error) => (AppState::default(), path, Some(format!("Could not read settings; defaults loaded: {error}"))),
    }
}

pub fn save_state(state: &AppState, path: &PathBuf) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| "Settings path has no parent directory.".to_owned())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let contents = serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?;
    let temporary = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&temporary).map_err(|error| error.to_string())?;
        file.write_all(&contents).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
    }
    replace_file(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        error.to_string()
    })
}

#[cfg(not(target_os = "windows"))]
fn replace_file(source: &PathBuf, destination: &PathBuf) -> std::io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(target_os = "windows")]
fn replace_file(source: &PathBuf, destination: &PathBuf) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing_name: *const u16, new_name: *const u16, flags: u32) -> i32;
    }

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    let source_wide: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination_wide: Vec<u16> = destination.as_os_str().encode_wide().chain(Some(0)).collect();
    let succeeded = unsafe {
        MoveFileExW(
            source_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };

    if succeeded == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
