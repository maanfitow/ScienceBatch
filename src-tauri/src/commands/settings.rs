use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{command, Manager};

const SETTINGS_FILE_NAME: &str = "settings.json";
const MAX_SETTINGS_BYTES: usize = 256 * 1024;

/// Reads the persisted settings JSON file from `path`, returning `Ok(None)` if it does not exist.
pub fn read_settings_file(path: &Path) -> Result<Option<String>, String> {
    match std::fs::metadata(path) {
        Ok(meta) => {
            if meta.len() > MAX_SETTINGS_BYTES as u64 {
                return Err(format!(
                    "settings.too_large: Settings file exceeds {MAX_SETTINGS_BYTES} bytes."
                ));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(format!(
                "settings.io_failed: Failed to inspect settings file '{}': {err}",
                path.display()
            ));
        }
    }

    match std::fs::read_to_string(path) {
        Ok(content) => {
            if content.len() > MAX_SETTINGS_BYTES {
                return Err(format!(
                    "settings.too_large: Settings file exceeds {MAX_SETTINGS_BYTES} bytes."
                ));
            }
            Ok(Some(content))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!(
            "settings.io_failed: Failed to read settings file '{}': {err}",
            path.display()
        )),
    }
}

/// Validates that `content` is a bounded JSON object and writes it atomically to `path`.
pub fn write_settings_file_atomic(path: &Path, content: &str) -> Result<(), String> {
    if content.len() > MAX_SETTINGS_BYTES {
        return Err(format!(
            "settings.too_large: Settings payload exceeds {MAX_SETTINGS_BYTES} bytes."
        ));
    }

    let value: serde_json::Value = serde_json::from_str(content)
        .map_err(|err| format!("settings.invalid_json: Failed to parse settings JSON: {err}"))?;
    if !value.is_object() {
        return Err("settings.invalid_json: Settings must be a valid JSON object.".to_string());
    }

    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "settings.io_failed: Failed to create settings directory '{}': {err}",
                    parent.display()
                )
            })?;
            parent
        }
        _ => Path::new("."),
    };

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(SETTINGS_FILE_NAME);
    let tmp_path = parent.join(format!("{file_name}.tmp.{}", std::process::id()));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "settings.io_failed: Failed to write temporary settings file '{}': {err}",
            tmp_path.display()
        ));
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            if let Err(rm_err) = std::fs::remove_file(path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!(
                    "settings.io_failed: Failed to replace settings file '{}': {rm_err}",
                    path.display()
                ));
            }
            if let Err(retry_err) = std::fs::rename(&tmp_path, path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!(
                    "settings.io_failed: Failed to rename temporary settings file to '{}': {retry_err}",
                    path.display()
                ));
            }
        } else {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!(
                "settings.io_failed: Failed to save settings file '{}': {err}",
                path.display()
            ));
        }
    }

    Ok(())
}

fn resolve_settings_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let config_dir = app.path().app_config_dir().map_err(|err| {
        format!("settings.path_failed: Failed to resolve application config directory: {err}")
    })?;
    Ok(config_dir.join(SETTINGS_FILE_NAME))
}

/// Loads the persisted application settings JSON string from the user's config directory.
#[command]
pub async fn load_app_settings(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = resolve_settings_path(&app)?;
    tokio::task::spawn_blocking(move || read_settings_file(&path))
        .await
        .map_err(|err| format!("settings.task_failed: Load settings task failed: {err}"))?
}

/// Validates and atomically persists the application settings JSON string to the user's config directory.
#[command]
pub async fn save_app_settings(app: tauri::AppHandle, content: String) -> Result<(), String> {
    let path = resolve_settings_path(&app)?;
    tokio::task::spawn_blocking(move || write_settings_file_atomic(&path, &content))
        .await
        .map_err(|err| format!("settings.task_failed: Save settings task failed: {err}"))?
}

/// Returns the resolved filesystem path of the application settings file.
#[command]
pub async fn get_app_settings_path(app: tauri::AppHandle) -> Result<String, String> {
    let path = resolve_settings_path(&app)?;
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::{
        read_settings_file, write_settings_file_atomic, MAX_SETTINGS_BYTES, SETTINGS_FILE_NAME,
    };

    #[test]
    fn read_missing_settings_file_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        assert_eq!(read_settings_file(&path).unwrap(), None);
    }

    #[test]
    fn write_and_read_settings_round_trip_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join(SETTINGS_FILE_NAME);
        let payload = r#"{"theme":"dark","uiZoom":1.25}"#;

        write_settings_file_atomic(&path, payload).unwrap();
        assert_eq!(read_settings_file(&path).unwrap(), Some(payload.to_string()));

        // Overwrite existing file atomically as well.
        let updated = r#"{"theme":"light","uiZoom":1.0}"#;
        write_settings_file_atomic(&path, updated).unwrap();
        assert_eq!(read_settings_file(&path).unwrap(), Some(updated.to_string()));

        let entries: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![SETTINGS_FILE_NAME.to_string()]);
    }

    #[test]
    fn write_settings_rejects_invalid_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        let err = write_settings_file_atomic(&path, "{not valid json").unwrap_err();
        assert!(err.starts_with("settings.invalid_json:"), "unexpected error: {err}");
        assert!(!path.exists());
    }

    #[test]
    fn write_settings_rejects_non_object_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        for payload in ["[]", "\"str\"", "123"] {
            let err = write_settings_file_atomic(&path, payload).unwrap_err();
            assert!(
                err.starts_with("settings.invalid_json:"),
                "unexpected error for {payload}: {err}"
            );
            assert!(!path.exists());
        }
    }

    #[test]
    fn write_and_read_settings_reject_oversized_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);

        let oversized_value = "a".repeat(MAX_SETTINGS_BYTES + 1);
        let oversized_json = format!(r#"{{"pad":"{oversized_value}"}}"#);
        let write_err = write_settings_file_atomic(&path, &oversized_json).unwrap_err();
        assert!(
            write_err.starts_with("settings.too_large:"),
            "unexpected write error: {write_err}"
        );
        assert!(!path.exists());

        std::fs::write(&path, oversized_json.as_bytes()).unwrap();
        let read_err = read_settings_file(&path).unwrap_err();
        assert!(
            read_err.starts_with("settings.too_large:"),
            "unexpected read error: {read_err}"
        );
    }
}
