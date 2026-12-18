//! Thin wrapper around the `git` command line.
//!
//! The git CLI is the source of truth for every operation that changes a repository
//! (see CLAUDE.md). This module only spawns `git` and interprets its output.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::error::{AppError, AppResult};

/// Runs `git -C <dir> <args>` and returns trimmed stdout, or an error carrying stderr.
pub fn run(dir: &Path, args: &[&str]) -> AppResult<String> {
    let out = run_raw(dir, args)?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Like `run`, but returns stdout as it came: for file contents and `-z` output.
pub fn run_raw(dir: &Path, args: &[&str]) -> AppResult<Vec<u8>> {
    #[cfg(test)]
    {
        test_support::RUNS.with(|n| n.set(n.get() + 1));
        test_support::ON_RUN.with(|f| f.borrow().as_ref().map(|f| f()));
    }
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir);
    // Worktrees sit deep inside the repository, so paths in them can pass Windows' 260
    // characters, which git for Windows refuses ("Filename too long") unless this is on.
    if cfg!(windows) {
        cmd.args(["-c", "core.longpaths=true"]);
    }
    cmd.args(args);
    hide_console_window(&mut cmd);
    // Commits made by the code under test (a new repository's first commit) don't
    // depend on the machine having a git identity.
    #[cfg(test)]
    for (key, value) in [
        ("GIT_AUTHOR_NAME", "test"),
        ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
        ("GIT_COMMITTER_NAME", "test"),
        ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
    ] {
        cmd.env(key, value);
    }

    let start = Instant::now();
    let output = cmd.output();
    note_run(args, start.elapsed());
    let output = output.map_err(|e| AppError::Git(format!("could not run git: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Git(format!(
            "git {} failed: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(output.stdout)
}

/// Returns the top-level directory of the repository containing `path`.
pub fn toplevel(path: &Path) -> AppResult<PathBuf> {
    if !path.is_dir() {
        return Err(AppError::Invalid(format!(
            "{} is not a directory",
            path.display()
        )));
    }
    let out = run(path, &["rev-parse", "--show-toplevel"]).map_err(|_| {
        AppError::Invalid(format!("{} is not inside a git repository", path.display()))
    })?;
    // git prints forward slashes on Windows; normalize to the platform separator.
    Ok(PathBuf::from(
        out.replace('/', std::path::MAIN_SEPARATOR_STR),
    ))
}

/// What a folder picked to add as a repository holds, so the app can offer to set git
/// up in it when it isn't ready: worktrees need a repository with at least one commit.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderState {
    /// The folder setup works in: the repository's top level, or the folder itself.
    pub path: String,
    /// `ready` (a repository with a commit), `noCommits` (a repository whose branch has
    /// no commit yet) or `notGit`.
    pub kind: &'static str,
    /// The folder's top-level entries other than `.git`, sorted: what a first commit
    /// could hold.
    pub entries: Vec<String>,
}

pub fn inspect_folder(path: &Path) -> AppResult<FolderState> {
    let (dir, kind) = match toplevel(path) {
        Ok(top) if run(&top, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() => (top, "ready"),
        Ok(top) => (top, "noCommits"),
        Err(e) if !path.is_dir() => return Err(e),
        // A `.git` that git won't read (the ownership check, a broken repository) is no
        // place for `git init`.
        Err(_) if path.join(".git").exists() => {
            return Err(AppError::Invalid(format!(
                "{} has a .git folder that git can't read; run git status there to see why",
                path.display()
            )));
        }
        Err(_) => (path.to_path_buf(), "notGit"),
    };
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name != ".git" {
            entries.push(name);
        }
    }
    entries.sort();
    Ok(FolderState { path: dir.display().to_string(), kind, entries })
}

/// Makes `path` a repository worktrees can start from: `git init` (on `main`) when it
/// isn't one, then a first commit when its branch has none. The commit holds the
/// folder's files, less what `.gitignore` excludes, when `commit_files` is set, and is
/// empty otherwise; in an existing repository, files already staged go in either way.
/// It uses the user's git identity, so without one git's error says what to set.
/// Returns the repository's top level.
pub fn set_up(path: &Path, commit_files: bool) -> AppResult<PathBuf> {
    let folder = inspect_folder(path)?;
    let dir = PathBuf::from(&folder.path);
    match folder.kind {
        "notGit" => init(&dir, commit_files)?,
        "noCommits" => first_commit(&dir, commit_files)?,
        _ => {}
    }
    Ok(dir)
}

/// `git init` on `main` in `dir`, then its first commit (see `set_up`). Unlike `set_up`,
/// this doesn't look for a repository `dir` is already inside: a new project in a
/// folder under some other repository gets its own.
pub fn init(dir: &Path, commit_files: bool) -> AppResult<()> {
    run(dir, &["init", "-q", "-b", "main"])?;
    first_commit(dir, commit_files)
}

fn first_commit(dir: &Path, commit_files: bool) -> AppResult<()> {
    if commit_files {
        run(dir, &["add", "-A"])?;
    }
    run(dir, &["commit", "-q", "--allow-empty", "-m", "Initial commit"])?;
    Ok(())
}

/// Picks the branch new worktrees should start from: `main`, then `master`,
/// otherwise whatever branch the main checkout is on.
pub fn detect_default_base(repo: &Path) -> AppResult<String> {
    for candidate in ["main", "master"] {
        let refname = format!("refs/heads/{candidate}");
        if run(repo, &["show-ref", "--verify", "--quiet", &refname]).is_ok() {
            return Ok(candidate.to_string());
        }
    }
    run(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
}

/// The branch the checkout at `repo` is on (`HEAD` when detached).
pub fn current_branch(repo: &Path) -> AppResult<String> {
    run(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
}

/// Whether a worktree has anything to review against `base`: uncommitted changes
/// (including untracked files that aren't ignored) or commits not on `base`.
pub fn has_changes(worktree: &Path, base: &str) -> AppResult<bool> {
    if !run(worktree, &["status", "--porcelain"])?.is_empty() {
        return Ok(true);
    }
    let ahead = run(worktree, &["rev-list", "--count", &format!("{base}..HEAD")])?;
    Ok(ahead != "0")
}

// Timing, for finding what's slow (task 52): `timed` wraps a command's work, and in debug
// builds (`pnpm tauri dev`) prints how long it took and how many git runs it made, with
// each run and its duration, to the terminal the app was started from. Git runs outside
// a `timed` scope aren't printed, so background polling doesn't drown the log.

thread_local! {
    /// How many times this thread has run git.
    static SPAWNS: Cell<usize> = const { Cell::new(0) };
    /// How many `timed` scopes this thread is inside.
    static SCOPES: Cell<usize> = const { Cell::new(0) };
    /// The label of the `timed` scope this thread is in, for its runs' lines: commands
    /// run at once on other threads, so their lines interleave.
    static LABEL: Cell<&'static str> = const { Cell::new("") };
}

fn note_run(args: &[&str], took: Duration) {
    SPAWNS.with(|n| n.set(n.get() + 1));
    if cfg!(debug_assertions) && SCOPES.with(Cell::get) > 0 {
        let label = LABEL.with(Cell::get);
        eprintln!("[timing] {label}   git {}: {:.1} ms", args.join(" "), millis(took));
    }
}

fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Runs `f` and says how long it took and how many times it ran git on this thread.
pub fn measure<T>(f: impl FnOnce() -> T) -> (T, Duration, usize) {
    let (start, before) = (Instant::now(), SPAWNS.with(Cell::get));
    SCOPES.with(|n| n.set(n.get() + 1));
    let out = f();
    SCOPES.with(|n| n.set(n.get() - 1));
    (out, start.elapsed(), SPAWNS.with(Cell::get) - before)
}

/// Runs `a` on another thread while `b` runs on this one, and returns both. A git run
/// costs some 75 ms on Windows, nearly all of it starting the process (task 52), so runs
/// that don't depend on each other take half as long side by side. Runs made in `a`
/// count as this thread's, for `timed` and the tests' run counts, and print under its
/// label. A panic in `a` carries on in this thread.
pub fn both<A: Send, B>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B) -> (A, B) {
    let (label, scopes) = (LABEL.with(Cell::get), SCOPES.with(Cell::get));
    std::thread::scope(|s| {
        let other = s.spawn(move || {
            LABEL.with(|l| l.set(label));
            SCOPES.with(|n| n.set(scopes));
            let before = SPAWNS.with(Cell::get);
            let out = a();
            (out, SPAWNS.with(Cell::get) - before)
        });
        let b = b();
        let (a, runs) = other.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        SPAWNS.with(|n| n.set(n.get() + runs));
        // The test hook can't go to the other thread, so it's called here for each of its
        // runs. A lock this thread holds was held for them too: a guard can't be sent.
        #[cfg(test)]
        for _ in 0..runs {
            test_support::RUNS.with(|n| n.set(n.get() + 1));
            test_support::ON_RUN.with(|f| f.borrow().as_ref().map(|f| f()));
        }
        (a, b)
    })
}

/// Runs `f`, a command's work, and in debug builds prints its time and git runs under
/// `label`. Returns what `f` returned, unchanged.
pub fn timed<T>(label: &'static str, f: impl FnOnce() -> T) -> T {
    let outer = LABEL.with(|l| l.replace(label));
    let (out, took, runs) = measure(f);
    LABEL.with(|l| l.set(outer));
    if cfg!(debug_assertions) {
        eprintln!("[timing] {label}: {:.1} ms, {runs} git runs", millis(took));
    }
    out
}

/// A GUI app on Windows would otherwise flash a console window for every git call.
#[cfg(windows)]
pub(crate) fn hide_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console_window(_cmd: &mut Command) {}

#[cfg(test)]
pub mod test_support {
    use super::*;
    use tempfile::TempDir;

    thread_local! {
        /// How many times this thread has run git.
        pub static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// Called each time this thread runs git, if set.
        pub static ON_RUN: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
    }

    /// Runs `f` and says how many times it ran git.
    pub fn git_runs<T>(f: impl FnOnce() -> T) -> (T, usize) {
        let before = RUNS.with(|n| n.get());
        let out = f();
        (out, RUNS.with(|n| n.get()) - before)
    }

    /// Runs `f`, which must run git, and fails if it does so while `lock` is held. Git
    /// takes tens of milliseconds a run on Windows, and every command waits on the
    /// store's lock, so the lock is let go of first.
    pub fn assert_unlocked_during_git<S: 'static, T>(
        lock: &std::sync::Arc<std::sync::Mutex<S>>,
        f: impl FnOnce() -> T,
    ) -> T {
        let held = std::rc::Rc::new(std::cell::Cell::new(0));
        let (l, h) = (lock.clone(), held.clone());
        ON_RUN.with(|r| {
            *r.borrow_mut() = Some(Box::new(move || {
                if l.try_lock().is_err() {
                    h.set(h.get() + 1);
                }
            }))
        });
        let (out, runs) = git_runs(f);
        ON_RUN.with(|r| *r.borrow_mut() = None);
        assert!(runs > 0, "ran no git");
        assert_eq!(held.get(), 0, "ran git with the lock held, {} of {runs} times", held.get());
        out
    }

    /// Creates a throwaway repository with one commit on `branch`.
    pub fn temp_repo(branch: &str) -> TempDir {
        let dir = tempfile::tempdir().expect("create temp dir");
        let p = dir.path();
        run(p, &["init", "-q", "-b", branch]).unwrap();
        std::fs::write(p.join("README.md"), "test\n").unwrap();
        commit_all(p, "init");
        dir
    }

    /// Stages everything and commits with a throwaway identity.
    pub fn commit_all(repo: &Path, message: &str) {
        run(repo, &["add", "."]).unwrap();
        run(
            repo,
            &[
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-q",
                "-m",
                message,
            ],
        )
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::temp_repo;
    use super::*;

    /// Timing a command changes nothing about what git returns, output or error, and
    /// counts every run made inside it.
    #[test]
    fn timing_leaves_git_results_unchanged() {
        let repo = temp_repo("main");
        let p = repo.path();
        let plain = run(p, &["rev-parse", "HEAD"]).unwrap();
        let ((ok, err), _, runs) = measure(|| (run(p, &["rev-parse", "HEAD"]), run(p, &["rev-parse", "no-such-ref"])));
        assert_eq!(ok.unwrap(), plain);
        assert!(matches!(err, Err(AppError::Git(m)) if m.contains("no-such-ref")));
        assert_eq!(runs, 2);
        assert_eq!(timed("label", || run(p, &["rev-parse", "HEAD"]).unwrap()), plain);
    }

    /// Git runs on the other thread count as the caller's, for `timed` and for tests.
    #[test]
    fn both_returns_both_and_counts_the_other_threads_runs() {
        let repo = temp_repo("main");
        let p = repo.path();
        let ((a, b), _, runs) = measure(|| both(|| run(p, &["rev-parse", "HEAD"]), || run(p, &["rev-parse", "HEAD"])));
        assert_eq!(a.unwrap(), b.unwrap());
        assert_eq!(runs, 2);
        let ((_, _), test_runs) = test_support::git_runs(|| both(|| run(p, &["status"]), || ()));
        assert_eq!(test_runs, 1);
    }

    /// Git run on the other thread while the store's lock is held is still caught.
    #[test]
    #[should_panic(expected = "ran git with the lock held")]
    fn the_lock_check_sees_runs_on_the_other_thread() {
        let repo = temp_repo("main");
        let p = repo.path();
        let lock = std::sync::Arc::new(std::sync::Mutex::new(()));
        test_support::assert_unlocked_during_git(&lock, || {
            let _held = lock.lock().unwrap();
            let _ = both(|| run(p, &["status"]), || ());
        });
    }

    #[test]
    fn toplevel_resolves_from_a_subdirectory() {
        let repo = temp_repo("main");
        let sub = repo.path().join("nested");
        std::fs::create_dir(&sub).unwrap();

        let top = toplevel(&sub).unwrap();
        assert_eq!(
            top.canonicalize().unwrap(),
            repo.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn toplevel_rejects_a_plain_directory() {
        let dir = tempfile::tempdir().unwrap();
        let err = toplevel(dir.path()).unwrap_err();
        assert!(matches!(err, AppError::Invalid(_)), "got {err:?}");
    }

    #[test]
    fn toplevel_rejects_a_missing_path() {
        let dir = tempfile::tempdir().unwrap();
        let err = toplevel(&dir.path().join("nope")).unwrap_err();
        assert!(matches!(err, AppError::Invalid(_)), "got {err:?}");
    }

    #[test]
    fn has_changes_sees_edits_new_files_and_commits_but_not_ignored_files() {
        use super::test_support::commit_all;
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join(".gitignore"), ".env\n").unwrap();
        commit_all(p, "ignore");
        run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        assert!(!has_changes(p, "main").unwrap());

        std::fs::write(p.join(".env"), "SECRET=1").unwrap();
        assert!(
            !has_changes(p, "main").unwrap(),
            "ignored files don't count"
        );

        std::fs::write(p.join("new.txt"), "x").unwrap();
        assert!(has_changes(p, "main").unwrap(), "untracked file");

        commit_all(p, "add new.txt");
        assert!(has_changes(p, "main").unwrap(), "commit ahead of base");

        run(p, &["checkout", "-q", "main"]).unwrap();
        run(p, &["merge", "-q", "--ff-only", "feat"]).unwrap();
        run(p, &["checkout", "-q", "feat"]).unwrap();
        assert!(!has_changes(p, "main").unwrap(), "merged into base");

        std::fs::write(p.join("README.md"), "edited\n").unwrap();
        assert!(has_changes(p, "main").unwrap(), "modified tracked file");
    }

    #[test]
    fn default_base_prefers_main_then_master_then_head() {
        assert_eq!(
            detect_default_base(temp_repo("main").path()).unwrap(),
            "main"
        );
        assert_eq!(
            detect_default_base(temp_repo("master").path()).unwrap(),
            "master"
        );
        assert_eq!(
            detect_default_base(temp_repo("trunk").path()).unwrap(),
            "trunk"
        );
    }
}
