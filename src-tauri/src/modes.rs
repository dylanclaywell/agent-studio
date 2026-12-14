//! Permission modes: which ones a session may run in, and how the default is chosen.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Working modes as the CLI reports them. `plan` is not a working mode (planning is a
/// separate start option), and `default` is passed to the CLI as `--permission-mode manual`.
pub const WORKING_MODES: &[&str] = &[
    "auto",
    "default",
    "acceptEdits",
    "dontAsk",
    "bypassPermissions",
];

/// Chooses a session's working mode: the explicit request, then the repository's
/// default, then the user's `defaultMode` in the `settings.json` of the Claude config
/// folder `claude_dir` (see [`crate::launch::claude_dir`]), then `default`.
pub fn resolve(
    requested: Option<&str>,
    repo_default: Option<&str>,
    claude_dir: Option<&Path>,
) -> AppResult<String> {
    if let Some(mode) = requested {
        return validate(mode);
    }
    if let Some(mode) = repo_default {
        return validate(mode);
    }
    Ok(claude_dir
        .map(user_settings_path)
        .and_then(|p| user_default_mode(&p))
        .unwrap_or_else(|| "default".to_string()))
}

/// Accepts only the working modes in [`WORKING_MODES`].
pub fn validate(mode: &str) -> AppResult<String> {
    if WORKING_MODES.contains(&mode) {
        Ok(mode.to_string())
    } else {
        Err(AppError::Invalid(format!(
            "unknown permission mode \"{mode}\""
        )))
    }
}

/// The user settings file in a Claude config folder.
pub fn user_settings_path(claude_dir: &Path) -> PathBuf {
    claude_dir.join("settings.json")
}

/// Reads `permissions.defaultMode` from a Claude settings file. Missing files,
/// unreadable JSON, and modes this app doesn't run in (e.g. `plan`) all yield None.
fn user_default_mode(settings: &Path) -> Option<String> {
    let text = std::fs::read_to_string(settings).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let mode = json.get("permissions")?.get("defaultMode")?.as_str()?;
    validate(mode).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_file(contents: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, contents).unwrap();
        (dir, path)
    }

    #[test]
    fn request_wins_then_repository_default() {
        assert_eq!(
            resolve(Some("acceptEdits"), Some("auto"), None).unwrap(),
            "acceptEdits"
        );
        assert_eq!(resolve(None, Some("auto"), None).unwrap(), "auto");
    }

    #[test]
    fn unknown_or_plan_mode_is_rejected() {
        assert!(resolve(Some("plan"), None, None).is_err());
        assert!(resolve(Some("yolo"), None, None).is_err());
    }

    #[test]
    fn the_users_default_comes_from_the_chosen_config_folder() {
        let (dir, _p) = settings_file(r#"{ "permissions": { "defaultMode": "acceptEdits" } }"#);
        assert_eq!(resolve(None, None, Some(dir.path())).unwrap(), "acceptEdits");
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(resolve(None, None, Some(empty.path())).unwrap(), "default");
        assert_eq!(resolve(None, None, None).unwrap(), "default");
    }

    #[test]
    fn user_default_mode_reads_settings() {
        let (_d, p) = settings_file(r#"{ "permissions": { "defaultMode": "auto" } }"#);
        assert_eq!(user_default_mode(&p).as_deref(), Some("auto"));
    }

    #[test]
    fn user_default_mode_ignores_missing_invalid_and_plan() {
        let (_d, p) = settings_file(r#"{ "permissions": { "defaultMode": "plan" } }"#);
        assert_eq!(user_default_mode(&p), None);
        let (_d2, p2) = settings_file("not json");
        assert_eq!(user_default_mode(&p2), None);
        assert_eq!(
            user_default_mode(Path::new("Z:\\no\\such\\file.json")),
            None
        );
    }
}
