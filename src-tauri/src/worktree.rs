//! Worktree provisioning and teardown.
//!
//! A session's worktree lives at `<worktree root>/<branch with "/" replaced by "-">`.
//! The default root is `<repo>/.claude/worktrees`, the same place Claude Code's own
//! `--worktree` flag uses; a repository can override it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git;

pub const INCLUDE_FILE: &str = ".worktreeinclude";

/// What `create` will do, computed without touching the repository.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreePlan {
    pub branch_name: String,
    pub base_branch: String,
    pub worktree_path: PathBuf,
    /// Repo-relative paths (forward slashes) that will be copied into the worktree.
    pub copy_files: Vec<String>,
}

pub fn default_root(repo: &Path) -> PathBuf {
    repo.join(".claude").join("worktrees")
}

/// Directory name for a branch. Branch names may contain `/` and a few characters
/// Windows forbids in paths; those become `-`.
pub fn dir_name(branch: &str) -> String {
    branch
        .chars()
        .map(|c| match c {
            '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '-',
            c => c,
        })
        .collect()
}

/// Files to copy into a new worktree: those matching `.worktreeinclude` (gitignore
/// syntax) that are also gitignored. Same rule as Claude Code's `--worktree`; a
/// listed file that is untracked but not ignored is skipped.
pub fn include_files(repo: &Path) -> AppResult<Vec<String>> {
    if !repo.join(INCLUDE_FILE).is_file() {
        return Ok(Vec::new());
    }
    let exclude_from = format!("--exclude-from={INCLUDE_FILE}");
    let listed = ls_files(repo, &["--others", "--ignored", &exclude_from])?;
    let ignored: HashSet<String> =
        ls_files(repo, &["--others", "--ignored", "--exclude-standard"])?
            .into_iter()
            .collect();

    // Git lists a nested worktree or repository as a single "dir/" entry instead of
    // descending into it, so dropping those keeps other worktrees out of the copy.
    let mut files: Vec<String> = listed
        .into_iter()
        .filter(|f| !f.ends_with('/') && ignored.contains(f))
        .collect();
    files.sort();
    Ok(files)
}

fn ls_files(repo: &Path, args: &[&str]) -> AppResult<Vec<String>> {
    let mut full = vec!["ls-files", "-z"];
    full.extend_from_slice(args);
    let out = git::run(repo, &full)?;
    Ok(out
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect())
}

/// Validates the request and works out the worktree path and copy list.
pub fn plan(
    repo: &Path,
    worktree_root: Option<&Path>,
    branch: &str,
    base: &str,
) -> AppResult<WorktreePlan> {
    let branch = branch.trim();
    if git::run(repo, &["check-ref-format", "--branch", branch]).is_err() {
        return Err(AppError::Invalid(format!(
            "\"{branch}\" is not a valid branch name"
        )));
    }
    if branch_exists(repo, branch) {
        return Err(AppError::Invalid(format!(
            "branch \"{branch}\" already exists"
        )));
    }
    if !branch_exists(repo, base) {
        return Err(AppError::Invalid(format!(
            "base branch \"{base}\" does not exist"
        )));
    }

    let root = worktree_root
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_root(repo));
    let worktree_path = root.join(dir_name(branch));
    if worktree_path.exists() {
        return Err(AppError::Invalid(format!(
            "{} already exists",
            worktree_path.display()
        )));
    }

    Ok(WorktreePlan {
        branch_name: branch.to_string(),
        base_branch: base.to_string(),
        worktree_path,
        copy_files: include_files(repo)?,
    })
}

fn branch_exists(repo: &Path, branch: &str) -> bool {
    let refname = format!("refs/heads/{branch}");
    git::run(repo, &["show-ref", "--verify", "--quiet", &refname]).is_ok()
}

/// Creates the worktree and branch, then copies the include files. If copying fails,
/// the worktree and branch are removed again so nothing is left half-made.
pub fn create(repo: &Path, plan: &WorktreePlan) -> AppResult<()> {
    exclude_if_inside(repo, &plan.worktree_path)?;

    let path = plan.worktree_path.to_string_lossy();
    git::run(
        repo,
        &["worktree", "add", "-b", &plan.branch_name, &path, &plan.base_branch],
    )?;

    if let Err(e) = copy_files(repo, &plan.worktree_path, &plan.copy_files) {
        let _ = remove(repo, &plan.worktree_path, &plan.branch_name, true, true);
        return Err(e);
    }
    Ok(())
}

fn copy_files(repo: &Path, worktree: &Path, files: &[String]) -> AppResult<()> {
    for rel in files {
        let to = worktree.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(repo.join(rel), &to)?;
    }
    Ok(())
}

/// A worktree inside the repository shows up as untracked in the main checkout unless
/// it is ignored. If it isn't already, its root is added to `.git/info/exclude`, which
/// is local to this clone and never committed.
fn exclude_if_inside(repo: &Path, worktree: &Path) -> AppResult<()> {
    let Ok(rel) = worktree.strip_prefix(repo) else {
        return Ok(());
    };
    let Some(root_rel) = rel.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    let pattern = format!("/{}/", root_rel.to_string_lossy().replace('\\', "/"));
    let probe = format!("{}/probe", pattern.trim_matches('/'));
    if git::run(repo, &["check-ignore", "-q", "--no-index", &probe]).is_ok() {
        return Ok(());
    }

    let common = PathBuf::from(git::run(repo, &["rev-parse", "--git-common-dir"])?);
    let common = if common.is_absolute() {
        common
    } else {
        repo.join(common)
    };
    let info = common.join("info");
    std::fs::create_dir_all(&info)?;
    let exclude = info.join("exclude");
    let mut contents = std::fs::read_to_string(&exclude).unwrap_or_default();
    if !contents.is_empty() && !contents.ends_with('\n') {
        contents.push('\n');
    }
    contents.push_str("# Added by Agent Studio: session worktrees\n");
    contents.push_str(&pattern);
    contents.push('\n');
    std::fs::write(&exclude, contents)?;
    Ok(())
}

/// Removes the worktree, prunes stale entries, and optionally deletes the branch.
/// Without `force`, git refuses to remove a worktree with uncommitted changes.
pub fn remove(
    repo: &Path,
    worktree: &Path,
    branch: &str,
    force: bool,
    delete_branch: bool,
) -> AppResult<()> {
    let path = worktree.to_string_lossy();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&path);
    git::run(repo, &args)?;
    git::run(repo, &["worktree", "prune"])?;
    if delete_branch {
        git::run(repo, &["branch", "-D", branch])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::{commit_all, temp_repo};

    fn write(repo: &Path, rel: &str, contents: &str) {
        let p = repo.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, contents).unwrap();
    }

    /// A repo that ignores `.claude/`, `.env.local` and `ignored-only.txt`, with an
    /// include file listing `.claude/`, `.env.local` and `untracked-listed.txt`.
    fn repo_with_includes() -> tempfile::TempDir {
        let repo = temp_repo("main");
        let p = repo.path();
        write(p, ".gitignore", ".claude/\n.env.local\nignored-only.txt\n");
        commit_all(p, "ignore");
        write(p, ".claude/rules.md", "rule");
        write(p, ".env.local", "PORT=3000");
        write(p, "ignored-only.txt", "x");
        write(p, "untracked-listed.txt", "y");
        write(p, INCLUDE_FILE, ".claude/\n.env.local\nuntracked-listed.txt\n");
        repo
    }

    #[test]
    fn include_files_are_listed_and_ignored() {
        let repo = repo_with_includes();
        assert_eq!(
            include_files(repo.path()).unwrap(),
            [".claude/rules.md", ".env.local"]
        );
    }

    #[test]
    fn no_include_file_means_nothing_to_copy() {
        let repo = temp_repo("main");
        assert!(include_files(repo.path()).unwrap().is_empty());
    }

    #[test]
    fn dir_name_replaces_path_separators() {
        assert_eq!(dir_name("feat/user-auth"), "feat-user-auth");
    }

    #[test]
    fn plan_uses_the_default_root() {
        let repo = repo_with_includes();
        let plan = plan(repo.path(), None, "feat/x", "main").unwrap();
        assert_eq!(
            plan.worktree_path,
            repo.path().join(".claude").join("worktrees").join("feat-x")
        );
        assert_eq!(plan.copy_files, [".claude/rules.md", ".env.local"]);
    }

    #[test]
    fn plan_rejects_bad_names_existing_branches_and_missing_bases() {
        let repo = temp_repo("main");
        let p = repo.path();
        assert!(plan(p, None, "bad name", "main").is_err());
        assert!(plan(p, None, "main", "main").is_err());
        assert!(plan(p, None, "feat/x", "nope").is_err());
    }

    #[test]
    fn create_makes_the_worktree_and_copies_files() {
        let repo = repo_with_includes();
        let p = repo.path();
        let plan = plan(p, None, "feat/x", "main").unwrap();
        create(p, &plan).unwrap();

        let wt = &plan.worktree_path;
        assert_eq!(std::fs::read_to_string(wt.join(".claude/rules.md")).unwrap(), "rule");
        assert!(wt.join(".env.local").is_file());
        assert!(!wt.join("untracked-listed.txt").exists());
        assert!(branch_exists(p, "feat/x"));
    }

    #[test]
    fn second_worktree_does_not_copy_the_first() {
        let repo = repo_with_includes();
        let p = repo.path();
        create(p, &plan(p, None, "a", "main").unwrap()).unwrap();
        let second = plan(p, None, "b", "main").unwrap();
        assert!(
            second.copy_files.iter().all(|f| !f.starts_with(".claude/worktrees")),
            "{:?}",
            second.copy_files
        );
    }

    #[test]
    fn worktree_inside_an_unignored_folder_is_excluded_locally() {
        // Nothing ignores .claude/ here, so the app must add an exclude entry.
        let repo = temp_repo("main");
        let p = repo.path();
        create(p, &plan(p, None, "feat/x", "main").unwrap()).unwrap();

        assert_eq!(git::run(p, &["status", "--porcelain"]).unwrap(), "");
        let exclude = std::fs::read_to_string(p.join(".git/info/exclude")).unwrap();
        assert!(exclude.contains("/.claude/worktrees/"), "{exclude}");

        // A second worktree doesn't add a duplicate entry.
        create(p, &plan(p, None, "feat/y", "main").unwrap()).unwrap();
        let exclude = std::fs::read_to_string(p.join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("/.claude/worktrees/").count(), 1);
    }

    #[test]
    fn remove_deletes_the_worktree_and_optionally_the_branch() {
        let repo = temp_repo("main");
        let p = repo.path();
        let plan = plan(p, None, "feat/x", "main").unwrap();
        create(p, &plan).unwrap();

        remove(p, &plan.worktree_path, "feat/x", false, true).unwrap();
        assert!(!plan.worktree_path.exists());
        assert!(!branch_exists(p, "feat/x"));
    }

    #[test]
    fn remove_refuses_a_dirty_worktree_unless_forced() {
        let repo = temp_repo("main");
        let p = repo.path();
        let plan = plan(p, None, "feat/x", "main").unwrap();
        create(p, &plan).unwrap();
        write(&plan.worktree_path, "README.md", "changed");

        assert!(remove(p, &plan.worktree_path, "feat/x", false, false).is_err());
        assert!(plan.worktree_path.exists());
        remove(p, &plan.worktree_path, "feat/x", true, false).unwrap();
        assert!(!plan.worktree_path.exists());
        assert!(branch_exists(p, "feat/x"));
    }
}
