//! The project manager: one agent per repository, running in its main checkout rather
//! than a worktree, for the backlog, planning and docs (design doc §5.9). It's a session
//! of kind `pm`; the app never removes its folder or renames its branch.

use std::path::Path;

use crate::error::{AppError, AppResult};
use crate::store::{NewSession, Repository, Session, Store};
use crate::{git, modes};

pub const KIND: &str = "pm";
pub const TITLE: &str = "Project manager";

/// Appended to the project manager's system prompt (launch.rs) in place of the review
/// conventions feature sessions get. One line, with no quotes or percent signs.
pub const SYSTEM_PROMPT: &str = "You are the project manager agent for this repository, \
started by Agent Studio, running in the main checkout rather than a feature worktree. Your \
work is the big picture: the backlog (through the drbacklog tools when available), planning \
and breaking down features, and docs. Features are built in separate Agent Studio sessions, \
each in its own worktree; don't implement them here. When the user wants \
work started on one, stage it with the stage_session tool when available: that only puts it \
on their dashboard, where they review it and create the session, so say it is staged, not \
started. Don't commit, switch branches, rebase or merge unless the user asks: the user \
merges feature branches into this checkout, and uncommitted changes here block that, so \
list the files you changed at the end of a turn.";

pub fn is_pm(session: &Session) -> bool {
    session.kind == KIND
}

/// Refuses what would touch the main checkout's folder or branch.
pub fn refuse(session: &Session, action: &str) -> AppResult<()> {
    if is_pm(session) {
        return Err(AppError::Invalid(format!(
            "the project manager runs in the repository's main checkout, so it can't be {action}"
        )));
    }
    Ok(())
}

/// The repository's project manager, recorded if it has none yet. Its branch is
/// whatever the main checkout is on now (the default base if git can't tell).
pub fn ensure(store: &Store, repo: &Repository) -> AppResult<Session> {
    if let Some(s) = store.pm_session(&repo.id)? {
        return Ok(s);
    }
    ensure_on(store, repo, &checked_out(Path::new(&repo.path), &repo.default_base))
}

/// The branch the repository's main checkout is on, which its project manager works on
/// (the default base if git can't tell).
pub fn checked_out(repo: &Path, default_base: &str) -> String {
    git::current_branch(repo).unwrap_or_else(|_| default_base.to_string())
}

/// `ensure` with the branch already read (`checked_out`), so that no git runs while the
/// store is locked.
pub fn ensure_on(store: &Store, repo: &Repository, branch: &str) -> AppResult<Session> {
    if let Some(s) = store.pm_session(&repo.id)? {
        return Ok(s);
    }
    let chosen = store.claude_config_dir(repo)?.map(std::path::PathBuf::from);
    let claude_dir = crate::launch::claude_dir(chosen.as_deref());
    let mode = modes::resolve(None, repo.default_permission_mode.as_deref(), claude_dir.as_deref())?;
    store.insert_pm_session(&NewSession {
        repo_id: &repo.id,
        title: TITLE,
        branch_name: branch,
        base_branch: &repo.default_base,
        worktree_path: &repo.path,
        status: "IDLE",
        working_mode: &mode,
        copied_files: &[],
    })
}

/// Gives every registered repository its project manager. A repository that fails is
/// reported and skipped.
pub fn ensure_all(store: &Store) -> AppResult<()> {
    for repo in store.list_repositories()? {
        if let Err(e) = ensure(store, &repo) {
            eprintln!("could not set up the project manager for {}: {e}", repo.path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::temp_repo;

    #[test]
    fn each_repository_gets_one_project_manager_in_its_main_checkout() {
        let dir = temp_repo("main");
        let store = Store::open_in_memory().unwrap();
        let repo = store.insert_repository(&dir.path().display().to_string(), "r", "main").unwrap();
        let pm = ensure(&store, &repo).unwrap();
        assert!(is_pm(&pm));
        assert_eq!(pm.title, TITLE);
        assert_eq!(pm.worktree_path, repo.path);
        assert_eq!(pm.branch_name, "main");
        assert_eq!(pm.status, "IDLE");

        // Asking again returns the same one, and the database refuses a second.
        assert_eq!(ensure(&store, &repo).unwrap().id, pm.id);
        ensure_all(&store).unwrap();
        assert_eq!(store.list_sessions(Some(&repo.id)).unwrap().len(), 1);
        let second = NewSession {
            repo_id: &repo.id,
            title: TITLE,
            branch_name: "main",
            base_branch: "main",
            worktree_path: &repo.path,
            status: "IDLE",
            working_mode: "default",
            copied_files: &[],
        };
        assert!(store.insert_pm_session(&second).is_err());
    }

    #[test]
    fn feature_sessions_are_not_the_project_manager() {
        let store = Store::open_in_memory().unwrap();
        let repo = store.insert_repository("C:/nowhere", "r", "main").unwrap();
        // git can't read the folder: the branch falls back to the default base.
        let pm = ensure(&store, &repo).unwrap();
        assert_eq!(pm.branch_name, "main");
        let feature = store
            .insert_session(&NewSession {
                repo_id: &repo.id,
                title: "feat/x",
                branch_name: "feat/x",
                base_branch: "main",
                worktree_path: "C:/nowhere/.claude/worktrees/x",
                status: "IDLE",
                working_mode: "default",
                copied_files: &[],
            })
            .unwrap();
        assert_eq!(feature.kind, "feature");
        assert!(refuse(&feature, "removed").is_ok());
        assert!(refuse(&pm, "removed").unwrap_err().to_string().contains("main checkout"));
        assert_eq!(store.pm_session(&repo.id).unwrap().unwrap().id, pm.id);
    }
}
