//! The Claude settings files that apply to a session (design doc §5.6, Info tab). The
//! app lists them, opens them in the default editor and can create the worktree's local
//! settings; it never edits them. Settings commands, plugins and MCP stay in the
//! terminal.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::{git, modes, worktree};

/// Which settings file. Only these can be opened or created, so a path never comes from
/// the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsKind {
    /// `settings.json` in the Claude config folder, `~/.claude` by default.
    User,
    /// The worktree's `.claude/settings.json`, usually committed.
    Project,
    /// The worktree's `.claude/settings.local.json`, never committed.
    Local,
    /// The worktree's `.mcp.json`.
    Mcp,
}

const LOCAL_REL: &str = ".claude/settings.local.json";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
    pub kind: SettingsKind,
    pub path: String,
    pub exists: bool,
}

fn path_of(kind: SettingsKind, worktree: &Path, user: Option<&Path>) -> Option<PathBuf> {
    match kind {
        SettingsKind::User => user.map(Path::to_path_buf),
        SettingsKind::Project => Some(worktree.join(".claude").join("settings.json")),
        SettingsKind::Local => Some(worktree.join(".claude").join("settings.local.json")),
        SettingsKind::Mcp => Some(worktree.join(".mcp.json")),
    }
}

fn list_with(worktree: &Path, user: Option<&Path>) -> Vec<SettingsFile> {
    use SettingsKind::*;
    [User, Project, Local, Mcp]
        .into_iter()
        .filter_map(|kind| {
            let path = path_of(kind, worktree, user)?;
            Some(SettingsFile {
                kind,
                exists: path.is_file(),
                path: path.to_string_lossy().into_owned(),
            })
        })
        .collect()
}

/// The settings files for a session's worktree, in the order the UI shows them, with the
/// user's from the Claude config folder `claude_dir`.
pub fn list(worktree: &Path, claude_dir: Option<&Path>) -> Vec<SettingsFile> {
    list_with(worktree, claude_dir.map(modes::user_settings_path).as_deref())
}

/// The path of one settings file, for opening.
pub fn path(kind: SettingsKind, worktree: &Path, claude_dir: Option<&Path>) -> AppResult<PathBuf> {
    path_of(kind, worktree, claude_dir.map(modes::user_settings_path).as_deref())
        .ok_or_else(|| AppError::Invalid("no home folder to find user settings in".into()))
}

/// Creates the worktree's empty local settings file, keeping it out of git through the
/// clone's `.git/info/exclude` if nothing ignores it yet. Refuses if it already exists.
pub fn create_local(worktree: &Path) -> AppResult<SettingsFile> {
    let path = worktree.join(".claude").join("settings.local.json");
    if path.exists() {
        return Err(AppError::Invalid(format!("{} already exists", path.display())));
    }
    if git::run(worktree, &["check-ignore", "-q", LOCAL_REL]).is_err() {
        worktree::add_local_exclude(worktree, "local Claude settings", &format!("/{LOCAL_REL}"))?;
    }
    std::fs::create_dir_all(worktree.join(".claude"))?;
    std::fs::write(&path, "{}\n")?;
    Ok(SettingsFile {
        kind: SettingsKind::Local,
        path: path.to_string_lossy().into_owned(),
        exists: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::temp_repo;

    #[test]
    fn lists_the_four_files_with_existence() {
        let repo = temp_repo("main");
        let wt = repo.path();
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("settings.json");
        std::fs::write(&user, "{}").unwrap();
        std::fs::write(wt.join(".mcp.json"), "{}").unwrap();

        let files = list_with(wt, Some(&user));
        let summary: Vec<_> = files.iter().map(|f| (f.kind, f.exists)).collect();
        assert_eq!(
            summary,
            vec![
                (SettingsKind::User, true),
                (SettingsKind::Project, false),
                (SettingsKind::Local, false),
                (SettingsKind::Mcp, true),
            ]
        );
        assert!(files[2].path.ends_with("settings.local.json"));
        assert_eq!(list_with(wt, None).len(), 3, "no home: user settings left out");
    }

    #[test]
    fn creating_local_settings_keeps_them_out_of_git() {
        let repo = temp_repo("main");
        let wt = repo.path();
        // Ignore the machine's global excludes, which may already cover the file.
        let none = wt.join(".git").join("no-global-excludes");
        git::run(wt, &["config", "core.excludesFile", &none.to_string_lossy()]).unwrap();
        let file = create_local(wt).unwrap();
        assert!(file.exists);
        assert_eq!(std::fs::read_to_string(&file.path).unwrap(), "{}\n");
        assert_eq!(git::run(wt, &["status", "--porcelain"]).unwrap(), "", "file is ignored");
        let exclude = std::fs::read_to_string(wt.join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("/.claude/settings.local.json").count(), 1);

        let err = create_local(wt).unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn creating_local_settings_leaves_an_existing_ignore_alone() {
        let repo = temp_repo("main");
        let wt = repo.path();
        std::fs::write(wt.join(".gitignore"), "settings.local.json\n").unwrap();
        crate::git::test_support::commit_all(wt, "ignore");
        create_local(wt).unwrap();
        let exclude = std::fs::read_to_string(wt.join(".git/info/exclude")).unwrap_or_default();
        assert!(!exclude.contains("settings.local.json"), "{exclude}");
        assert_eq!(git::run(wt, &["status", "--porcelain"]).unwrap(), "");
    }
}
