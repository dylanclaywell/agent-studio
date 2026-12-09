//! Each session's scratchpad: `.claude/scratchpad/` in its worktree (the main checkout
//! for the PM session), kept out of git through `.git/info/exclude`. The agent is told
//! about it in its system prompt and the user opens it from the terminal view. Claude
//! Code has a scratchpad of its own, but it's a new temp folder on every launch and the
//! CLI doesn't report where, so the app can't open it.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::{git, worktree};

const REL: &str = ".claude/scratchpad";

/// The session's scratchpad folder, created and excluded from git if it isn't yet.
pub fn ensure(worktree: &Path) -> AppResult<PathBuf> {
    let probe = format!("{REL}/probe");
    if git::run(worktree, &["check-ignore", "-q", "--no-index", &probe]).is_err() {
        worktree::add_local_exclude(worktree, "session scratchpads", &format!("/{REL}/"))?;
    }
    let dir = worktree.join(REL);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The system prompt's sentence about the scratchpad. The prompt goes on the command
/// line as one argument, so a path that would break it is refused.
pub fn prompt(dir: &Path) -> AppResult<String> {
    let dir = dir.to_string_lossy().replace('/', "\\");
    if dir.contains(['\n', '\r', '"', '%']) {
        return Err(AppError::Invalid(format!("can't tell the agent about its scratchpad: {dir}")));
    }
    Ok(format!(
        "Your scratchpad for this session is {dir} (kept out of git, and the user can open it \
         from Agent Studio). Use it instead of the scratchpad directory Claude Code gives you, \
         for temporary files, working notes and intermediate output."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::temp_repo;

    #[test]
    fn the_scratchpad_is_created_and_kept_out_of_git() {
        let repo = temp_repo("main");
        let dir = ensure(repo.path()).unwrap();
        assert!(dir.is_dir());
        assert!(dir.ends_with(".claude/scratchpad"));
        std::fs::write(dir.join("notes.md"), "x").unwrap();
        let status = git::run(repo.path(), &["status", "--porcelain", "--untracked-files=all"]).unwrap();
        assert_eq!(status, "");
    }

    #[test]
    fn the_exclude_is_added_once() {
        let repo = temp_repo("main");
        ensure(repo.path()).unwrap();
        ensure(repo.path()).unwrap();
        let exclude = std::fs::read_to_string(repo.path().join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("/.claude/scratchpad/").count(), 1, "{exclude}");
    }

    #[test]
    fn an_existing_ignore_rule_is_enough() {
        let repo = temp_repo("main");
        std::fs::write(repo.path().join(".gitignore"), ".claude/\n").unwrap();
        ensure(repo.path()).unwrap();
        let exclude = std::fs::read_to_string(repo.path().join(".git/info/exclude")).unwrap_or_default();
        assert!(!exclude.contains("scratchpad"), "{exclude}");
    }

    #[test]
    fn one_exclude_covers_every_worktree_of_the_clone() {
        let repo = temp_repo("main");
        let wt = repo.path().join("wt");
        git::run(repo.path(), &["worktree", "add", "-q", "-b", "feat", &wt.to_string_lossy()]).unwrap();
        ensure(repo.path()).unwrap();
        let dir = ensure(&wt).unwrap();
        std::fs::write(dir.join("notes.md"), "x").unwrap();
        let status = git::run(&wt, &["status", "--porcelain", "--untracked-files=all"]).unwrap();
        assert_eq!(status, "");
        let exclude = std::fs::read_to_string(repo.path().join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("/.claude/scratchpad/").count(), 1, "{exclude}");
    }

    #[test]
    fn the_prompt_names_the_folder_and_is_safe_on_a_command_line() {
        let text = prompt(Path::new("C:/repo/.claude/worktrees/feat/.claude/scratchpad")).unwrap();
        assert!(text.contains(r"C:\repo\.claude\worktrees\feat\.claude\scratchpad"), "{text}");
        assert!(!text.contains(['\n', '\r', '"', '%']), "{text}");
        assert!(!text.contains("  "), "joined lines left a double space");
        assert!(prompt(Path::new("C:/100%/scratchpad")).is_err());
    }
}
