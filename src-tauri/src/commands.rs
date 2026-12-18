//! Tauri commands. Each is a thin wrapper over a plain function that tests can call
//! without a running app.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::State;

use crate::attention::{self, AttentionItem};
use crate::hooks::{HookReceiver, HookTracker, TranscriptTail};
use crate::mcp::Tool;
use crate::outbox::{Courier, Outgoing};
use crate::error::{AppError, AppResult};
use crate::sessions::{self, AppEvent, Update, status};
use crate::run::RunManager;
use crate::terminal::TerminalManager;
use crate::comments::{self, NewComment, ReviewComment};
use crate::review::{self, FileDiff, FileToRead, Range};
use crate::reviews::{self, Review, Submitted, ThreadReplySent};
use crate::scratchpad;
use crate::settings::{self, SettingsFile, SettingsKind};
use crate::specs::{self, SliceProgress, SpecFile};
use crate::staged::{self, StagedSession};
use crate::store::{NewSession, Repository, Session, Store, guard};
use crate::worktree::{self, WorktreePlan};
use crate::{backlog, git, intake, launch, modes, plugin, pm, run, store, vscode};

pub type StoreState = Arc<Mutex<Store>>;

// The repository and session commands below run git, which takes tens of milliseconds a
// run on Windows (and creating a worktree copies files), while every other command
// waits on the store's lock. So the store is read, let go of, and taken again to write:
// git never runs with it held.

/// Registers the repository containing `path`. Any path inside the repository works;
/// the repository's top-level directory is what gets stored.
pub fn add_repository_impl(store: &Mutex<Store>, path: &Path) -> AppResult<Repository> {
    let top = git::toplevel(path)?;
    let name = top
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| top.display().to_string());
    let base = git::detect_default_base(&top)?;
    let branch = pm::checked_out(&top, &base);
    let store = guard(store)?;
    let repo = store.insert_repository(&top.display().to_string(), &name, &base)?;
    pm::ensure_on(&store, &repo, &branch)?;
    Ok(repo)
}

/// Works out what creating a session would do, without changing anything.
pub fn preview_worktree_impl(
    store: &Mutex<Store>,
    repo_id: &str,
    branch_name: &str,
    base_branch: Option<&str>,
) -> AppResult<WorktreePlan> {
    let repo = guard(store)?.get_repository(repo_id)?;
    let root = repo.worktree_root.as_deref().map(PathBuf::from);
    worktree::plan(
        Path::new(&repo.path),
        root.as_deref(),
        branch_name,
        base_branch.unwrap_or(&repo.default_base),
    )
}

/// Creates the worktree and records the session, with the backlog task it's for and the
/// first message its agent starts with. The agent is not started here.
pub fn create_session_impl(
    store: &Mutex<Store>,
    repo_id: &str,
    branch_name: &str,
    base_branch: Option<&str>,
    working_mode: Option<&str>,
    task_id: Option<i64>,
    first_message: Option<&str>,
) -> AppResult<Session> {
    let first_message = first_message.map(str::trim).filter(|m| !m.is_empty());
    first_message.map_or(Ok(()), intake::check_first_message)?;
    let (repo, chosen) = {
        let store = guard(store)?;
        (store.get_repository(repo_id)?, chosen_claude_dir(&store, repo_id)?)
    };
    let claude_dir = launch::claude_dir(chosen.as_deref());
    let mode = modes::resolve(working_mode, repo.default_permission_mode.as_deref(), claude_dir.as_deref())?;
    let plan = preview_worktree_impl(store, repo_id, branch_name, base_branch)?;
    let repo_path = Path::new(&repo.path);

    worktree::create(repo_path, &plan)?;
    let recorded = guard(store).and_then(|store| {
        store.insert_session(&NewSession {
        repo_id,
        title: &plan.branch_name,
        branch_name: &plan.branch_name,
        base_branch: &plan.base_branch,
        worktree_path: &plan.worktree_path.to_string_lossy(),
        status: "IDLE",
        working_mode: &mode,
            copied_files: &plan.copy_files,
        })
        .and_then(|s| store.set_session_origin(&s.id, task_id, first_message))
    });
    // Undone without the lock: removing a worktree runs git too.
    if recorded.is_err() {
        let _ = worktree::remove(
            repo_path,
            &plan.worktree_path,
            &plan.branch_name,
            true,
            true,
        );
    }
    recorded
}

/// Removes a session's worktree (and optionally its branch), then forgets the session.
pub fn remove_session_impl(
    store: &Mutex<Store>,
    session_id: &str,
    force: bool,
    delete_branch: bool,
) -> AppResult<()> {
    let (session, repo) = {
        let store = guard(store)?;
        let session = store.get_session(session_id)?;
        pm::refuse(&session, "removed")?;
        let repo = store.get_repository(&session.repo_id)?;
        (session, repo)
    };
    worktree::remove(
        Path::new(&repo.path),
        Path::new(&session.worktree_path),
        &session.branch_name,
        force,
        delete_branch,
    )?;
    guard(store)?.delete_session(session_id)
}

/// Renames the session's branch, only between turns (a turn may be using it). Returns
/// the old name and the updated session.
pub fn rename_branch_impl(store: &Mutex<Store>, session_id: &str, new_name: &str) -> AppResult<(String, Session)> {
    let (session, repo) = {
        let store = guard(store)?;
        let session = store.get_session(session_id)?;
        pm::refuse(&session, "renamed")?;
        if [status::RUNNING, status::PLANNING, status::AWAITING_USER].contains(&session.status.as_str()) {
            return Err(AppError::Invalid(
                "the agent is in the middle of a turn; rename the branch once it's done".into(),
            ));
        }
        let repo = store.get_repository(&session.repo_id)?;
        (session, repo)
    };
    let old = session.branch_name;
    let new = worktree::rename_branch(Path::new(&repo.path), &old, new_name)?;
    let store = guard(store)?;
    store.set_branch_name(session_id, &old, &new)?;
    Ok((old, store.get_session(session_id)?))
}

/// The note that tells the agent its branch was renamed.
fn rename_note(old: &str, new: &str) -> String {
    format!(
        "[NOTE from Agent Studio]\n\
         The user renamed this session's branch from {old} to {new} (git branch -m). \
         The worktree folder is unchanged. Use the new name from now on.\n"
    )
}

/// Renames the session's branch (the worktree folder keeps its name). With
/// `tell_agent`, a note about it goes to the agent through the outbox.
#[tauri::command(async)]
pub fn rename_branch(
    store: State<'_, StoreState>,
    courier: State<'_, Courier>,
    emitter: State<'_, sessions::Emitter>,
    session_id: String,
    new_name: String,
    tell_agent: bool,
) -> AppResult<Session> {
    let (old, session) = rename_branch_impl(&store, &session_id, &new_name)?;
    emitter(sessions::AppEvent {
        name: "session-branch",
        payload: serde_json::json!({ "sessionId": session_id, "branchName": session.branch_name, "title": session.title }),
    });
    if tell_agent {
        let id = uuid::Uuid::new_v4().to_string();
        courier.push(&session_id, Outgoing { id, kind: "note", text: rename_note(&old, &session.branch_name) });
    }
    Ok(session)
}

#[tauri::command(async)]
pub fn add_repository(store: State<'_, StoreState>, path: String) -> AppResult<Repository> {
    add_repository_impl(&store, Path::new(&path))
}

#[tauri::command(async)]
pub fn inspect_folder(path: String) -> AppResult<git::FolderState> {
    git::inspect_folder(Path::new(&path))
}

/// Sets git up in a folder that isn't ready for worktrees (see `git::set_up`), with the
/// user's say-so, and registers it.
pub fn set_up_repository_impl(store: &Mutex<Store>, path: &Path, commit_files: bool) -> AppResult<Repository> {
    let top = git::set_up(path, commit_files)?;
    add_repository_impl(store, &top)
}

/// Checks that `name` can be a folder's name on Windows (and so everywhere else).
fn check_project_name(name: &str) -> AppResult<()> {
    let invalid = |why: &str| Err(AppError::Invalid(format!("The project name {why}")));
    if name.trim().is_empty() {
        return invalid("is empty");
    }
    if name != name.trim() || name.ends_with('.') {
        return invalid("can't start or end with a space, or end with a dot");
    }
    if name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c)) {
        return invalid(r#"can't contain < > : " / \ | ? *"#);
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return invalid("is a name Windows reserves");
    }
    Ok(())
}

/// Creates the folder `name` in `parent`, makes it a repository with an empty first
/// commit, and registers it. If any step fails, the folder is removed again: it held
/// nothing but what this made.
pub fn create_project_impl(store: &Mutex<Store>, parent: &Path, name: &str) -> AppResult<Repository> {
    check_project_name(name)?;
    if !parent.is_dir() {
        return Err(AppError::Invalid(format!("{} is not a folder", parent.display())));
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(AppError::Invalid(format!("{} already exists", dir.display())));
    }
    std::fs::create_dir(&dir)?;
    let made = git::init(&dir, false).and_then(|()| add_repository_impl(store, &dir));
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    made
}

#[tauri::command(async)]
pub fn create_project(store: State<'_, StoreState>, parent: String, name: String) -> AppResult<Repository> {
    create_project_impl(&store, Path::new(&parent), &name)
}

#[tauri::command(async)]
pub fn set_up_repository(store: State<'_, StoreState>, path: String, commit_files: bool) -> AppResult<Repository> {
    set_up_repository_impl(&store, Path::new(&path), commit_files)
}

#[tauri::command]
pub fn list_repositories(store: State<'_, StoreState>) -> AppResult<Vec<Repository>> {
    lock(&store)?.list_repositories()
}

/// The Claude config folder chosen for a repository's agents, its own or the app-wide
/// one; `None` leaves Claude Code to its default.
fn chosen_claude_dir(store: &Store, repo_id: &str) -> AppResult<Option<PathBuf>> {
    let repo = store.get_repository(repo_id)?;
    Ok(store.claude_config_dir(&repo)?.map(PathBuf::from))
}

/// The app-wide Claude config folder, `None` for Claude Code's default.
#[tauri::command]
pub fn claude_config_dir(store: State<'_, StoreState>) -> AppResult<Option<String>> {
    lock(&store)?.app_setting(store::CLAUDE_CONFIG_DIR_KEY)
}

/// Sets the app-wide Claude config folder; blank clears it. Returns what was saved.
#[tauri::command]
pub fn set_claude_config_dir(store: State<'_, StoreState>, dir: String) -> AppResult<Option<String>> {
    let dir = launch::parse_config_dir(&dir)?;
    lock(&store)?.set_app_setting(store::CLAUDE_CONFIG_DIR_KEY, dir.as_deref())?;
    Ok(dir)
}

/// Sets a repository's own Claude config folder; blank clears it, so the app-wide one
/// applies.
#[tauri::command]
pub fn set_repository_claude_config_dir(
    store: State<'_, StoreState>,
    repo_id: String,
    dir: String,
) -> AppResult<Repository> {
    let dir = launch::parse_config_dir(&dir)?;
    lock(&store)?.set_repository_claude_config_dir(&repo_id, dir.as_deref())
}

#[tauri::command(async)]
pub fn preview_worktree(
    store: State<'_, StoreState>,
    repo_id: String,
    branch_name: String,
    base_branch: Option<String>,
) -> AppResult<WorktreePlan> {
    preview_worktree_impl(&store, &repo_id, &branch_name, base_branch.as_deref())
}

#[tauri::command(async)]
pub fn create_session(
    store: State<'_, StoreState>,
    emitter: State<'_, sessions::Emitter>,
    repo_id: String,
    branch_name: String,
    base_branch: Option<String>,
    working_mode: Option<String>,
    task_id: Option<i64>,
    first_message: Option<String>,
    staged_id: Option<String>,
) -> AppResult<Session> {
    staged::consume(&store, &emitter, staged_id.as_deref(), || {
        create_session_impl(
            &store,
            &repo_id,
            &branch_name,
            base_branch.as_deref(),
            working_mode.as_deref(),
            task_id,
            first_message.as_deref(),
        )
    })
}

#[tauri::command]
pub fn list_sessions(
    store: State<'_, StoreState>,
    repo_id: Option<String>,
) -> AppResult<Vec<Session>> {
    lock(&store)?.list_sessions(repo_id.as_deref())
}

/// The sessions staged by project managers, oldest first; all repositories when `repo_id`
/// is None.
#[tauri::command]
pub fn list_staged(store: State<'_, StoreState>, repo_id: Option<String>) -> AppResult<Vec<StagedSession>> {
    lock(&store)?.list_staged(repo_id.as_deref())
}

/// Drops a staged session without creating anything. One that's already gone is fine.
#[tauri::command]
pub fn dismiss_staged(
    store: State<'_, StoreState>,
    emitter: State<'_, sessions::Emitter>,
    staged_id: String,
) -> AppResult<()> {
    staged::dismiss(&store, &emitter, &staged_id)
}

/// The spec files in a session's worktree (`.claude/specs/`), newest first.
#[tauri::command]
pub fn list_specs(store: State<'_, StoreState>, session_id: String) -> AppResult<Vec<SpecFile>> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    specs::list_specs(Path::new(&worktree))
}

/// How far the session has got through the slices of its newest spec, for its dashboard
/// card. None for the project manager, and whenever there's no spec with checkbox slices.
#[tauri::command(async)]
pub fn spec_progress(store: State<'_, StoreState>, session_id: String) -> AppResult<Option<SliceProgress>> {
    spec_progress_impl(&store, &session_id)
}

/// Reads the spec without the store locked.
pub fn spec_progress_impl(store: &Mutex<Store>, session_id: &str) -> AppResult<Option<SliceProgress>> {
    let session = guard(store)?.get_session(session_id)?;
    Ok(if pm::is_pm(&session) { None } else { specs::progress(Path::new(&session.worktree_path)) })
}

/// One spec file's text, by file name.
#[tauri::command]
pub fn read_spec(store: State<'_, StoreState>, session_id: String, name: String) -> AppResult<String> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    specs::read_spec(Path::new(&worktree), &name)
}

/// What a review opens on: the branch's commits, for picking one to review, and the change
/// set of the range shown, which is `picked`, `held` or a default (see `review::open`).
#[tauri::command(async)]
pub fn open_review(
    store: State<'_, StoreState>,
    session_id: String,
    picked: Option<Range>,
    held: Option<Range>,
) -> AppResult<OpenedReview> {
    git::timed("open_review", || open_review_impl(&store, &session_id, picked, held))
}

/// A review as it opens: its commits and changes, and the session's comments, placed on
/// the range's diff with the change sets read for it, and its reviews.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedReview {
    #[serde(flatten)]
    pub opened: review::Opened,
    pub comments: Vec<ReviewComment>,
    pub reviews: Vec<Review>,
}

pub fn open_review_impl(
    store: &Mutex<Store>,
    session_id: &str,
    picked: Option<Range>,
    held: Option<Range>,
) -> AppResult<OpenedReview> {
    // As with the comment commands below, git never runs with the store's lock held.
    let (session, stored, reviews) = {
        let store = guard(store)?;
        (store.get_session(session_id)?, store.list_comments(session_id)?, store.list_reviews(session_id)?)
    };
    let worktree = Path::new(&session.worktree_path);
    let mut opened = review::open(worktree, &session.base_branch, picked, held, !stored.is_empty())?;
    let known = [Some((opened.range.clone(), opened.changes.clone())), opened.all.take().map(|all| (Range::All, all))];
    let comments =
        comments::place_in(stored, worktree, &session.base_branch, Some(&opened.range), known.into_iter().flatten());
    Ok(OpenedReview { opened, comments, reviews })
}

/// Both sides of one changed file, for the diff view, from the change set the view holds
/// (see `review::file_diff_at`).
#[tauri::command(async)]
pub fn file_diff(store: State<'_, StoreState>, session_id: String, file: FileToRead) -> AppResult<FileDiff> {
    git::timed("file_diff", || {
        let session = lock(&store)?.get_session(&session_id)?;
        review::file_diff_at(Path::new(&session.worktree_path), &file)
    })
}

/// A session's review comments, placed on their lines in the files as they are now, and
/// on the diff of the range being viewed (all the changes by default).
#[tauri::command(async)]
pub fn list_comments(
    store: State<'_, StoreState>,
    session_id: String,
    range: Option<Range>,
) -> AppResult<Vec<ReviewComment>> {
    git::timed("list_comments", || list_comments_impl(&store, &session_id, &range.unwrap_or_default()))
}

// The comment commands below run git, which takes tens of milliseconds a run on Windows,
// and every other command (opening a file's diff, say) waits on the store's lock. So the
// store is read, let go of, and taken again to write: git never runs with it held.

pub fn list_comments_impl(store: &Mutex<Store>, session_id: &str, range: &Range) -> AppResult<Vec<ReviewComment>> {
    let (session, stored) = {
        let store = guard(store)?;
        (store.get_session(session_id)?, store.list_comments(session_id)?)
    };
    Ok(comments::place(stored, Path::new(&session.worktree_path), &session.base_branch, Some(range)))
}

/// Saves a draft comment on a line range of a changed file, in the diff of the range
/// being viewed (all the changes by default).
#[tauri::command(async)]
pub fn add_comment(
    store: State<'_, StoreState>,
    session_id: String,
    comment: NewComment,
    range: Option<Range>,
) -> AppResult<ReviewComment> {
    add_comment_impl(&store, &session_id, &comment, &range.unwrap_or_default())
}

pub fn add_comment_impl(
    store: &Mutex<Store>,
    session_id: &str,
    comment: &NewComment,
    range: &Range,
) -> AppResult<ReviewComment> {
    let session = guard(store)?.get_session(session_id)?;
    let d = comments::draft(Path::new(&session.worktree_path), &session.base_branch, comment, range)?;
    guard(store)?.insert_comment(session_id, comment, &d.anchor, d.text_ref.as_ref(), &d.body)
}

/// Changes a draft comment's text.
#[tauri::command]
pub fn edit_comment(store: State<'_, StoreState>, id: String, body: String) -> AppResult<ReviewComment> {
    let store = lock(&store)?;
    comments::edit(&store, &id, &body)
}

/// Deletes a draft comment.
#[tauri::command]
pub fn delete_comment(store: State<'_, StoreState>, id: String) -> AppResult<()> {
    lock(&store)?.delete_draft_comment(&id)
}

/// The Claude settings files that apply to a session, and whether each exists.
#[tauri::command]
pub fn list_settings_files(store: State<'_, StoreState>, session_id: String) -> AppResult<Vec<SettingsFile>> {
    let (worktree, chosen) = {
        let store = lock(&store)?;
        let session = store.get_session(&session_id)?;
        (session.worktree_path, chosen_claude_dir(&store, &session.repo_id)?)
    };
    Ok(settings::list(Path::new(&worktree), launch::claude_dir(chosen.as_deref()).as_deref()))
}

/// Opens Windows Terminal in the session's worktree, with the user's default profile.
#[tauri::command]
pub fn open_shell(store: State<'_, StoreState>, session_id: String) -> AppResult<()> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    shell_command(Path::new(&worktree))
        .spawn()
        .map(|_| ())
        .map_err(wt_error)
}

/// Opens a changed file (a path from the change set) in the VS Code window of the
/// session's worktree, at `line` if given.
#[tauri::command]
pub fn open_in_vscode(
    store: State<'_, StoreState>,
    session_id: String,
    path: String,
    line: Option<u32>,
) -> AppResult<()> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    let worktree = existing_dir(Path::new(&worktree))?;
    let file = vscode::worktree_file(worktree, &path)?;
    start_vscode(worktree, Some(&file), line)
}

/// Opens the session's folder (its worktree, or the main checkout for the PM session) in
/// VS Code, bringing up its window if one has it open.
#[tauri::command]
pub fn open_folder_in_vscode(store: State<'_, StoreState>, session_id: String) -> AppResult<()> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    start_vscode(existing_dir(Path::new(&worktree))?, None, None)
}

fn start_vscode(worktree: &Path, file: Option<&Path>, line: Option<u32>) -> AppResult<()> {
    let program = vscode::find_code(std::env::var_os("PATH").as_deref())?;
    vscode::open_command(&program, worktree, file, line)
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::Invalid(format!("could not start VS Code (code): {e}")))
}

fn wt_error(e: std::io::Error) -> AppError {
    AppError::Invalid(format!("could not open Windows Terminal (wt): {e}"))
}

/// The repository's run configurations with their commands, for the Run button.
#[tauri::command]
pub fn list_run_configurations(
    store: State<'_, StoreState>,
    repo_id: String,
) -> AppResult<Vec<run::RunConfiguration>> {
    lock(&store)?.run_configurations(&repo_id)
}

/// Replaces the repository's run configurations, and returns them as stored (trimmed,
/// with a default).
#[tauri::command]
pub fn set_run_configurations(
    store: State<'_, StoreState>,
    repo_id: String,
    configurations: Vec<run::RunConfiguration>,
) -> AppResult<Vec<run::RunConfiguration>> {
    let configurations = run::validate(&configurations)?;
    let mut store = lock(&store)?;
    store.set_run_configurations(&repo_id, &configurations)?;
    store.run_configurations(&repo_id)
}

/// The session's run commands that have been started, and where each stands.
#[tauri::command]
pub fn list_runs(runs: State<'_, RunManager>, session_id: String) -> Vec<run::RunState> {
    runs.states(&session_id)
}

/// Starts the commands of the repository's run configuration named `configuration` in
/// the session's worktree (or the main checkout, for the PM session), inside the app;
/// those already running are left alone, as are other configurations' commands.
#[tauri::command(async)]
pub fn start_runs(
    store: State<'_, StoreState>,
    runs: State<'_, RunManager>,
    session_id: String,
    configuration: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    let (worktree, configurations) = session_run_configurations(&store, &session_id)?;
    let config = run::configuration(&configurations, &configuration)?;
    // Every folder is checked before anything starts.
    let dirs = config.commands.iter().map(|c| run::folder(&worktree, c)).collect::<AppResult<Vec<_>>>()?;
    for (dir, c) in dirs.iter().zip(&config.commands) {
        runs.start(&session_id, &config.name, dir, c, cols, rows)?;
    }
    Ok(())
}

/// Stops one of the session's run commands, if it's running, and starts it again with
/// the repository's current definition of it in that configuration.
#[tauri::command(async)]
pub fn restart_run(
    store: State<'_, StoreState>,
    runs: State<'_, RunManager>,
    session_id: String,
    configuration: String,
    name: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    let (worktree, configurations) = session_run_configurations(&store, &session_id)?;
    let c = configurations
        .iter()
        .find(|c| c.name == configuration)
        .and_then(|c| c.commands.iter().find(|c| c.name == name))
        .ok_or_else(|| AppError::Invalid(format!("the run configuration {configuration} has no command named {name}")))?;
    let dir = run::folder(&worktree, c)?;
    runs.stop(&session_id, &configuration, &name)?;
    runs.start(&session_id, &configuration, &dir, c, cols, rows)
}

/// Stops one of the session's run commands: Ctrl+C, then ends whatever is left.
#[tauri::command(async)]
pub fn stop_run(runs: State<'_, RunManager>, session_id: String, configuration: String, name: String) -> AppResult<()> {
    runs.stop(&session_id, &configuration, &name)
}

/// Stops every one of the session's running commands (the Run panel's Stop all), one
/// at a time, each as `stop_run` does; other sessions' commands are left alone.
#[tauri::command(async)]
pub fn stop_runs(runs: State<'_, RunManager>, session_id: String) -> AppResult<()> {
    runs.stop_session(&session_id)
}

/// Sends the user's keystrokes to a running command.
#[tauri::command]
pub fn write_run(
    runs: State<'_, RunManager>,
    session_id: String,
    configuration: String,
    name: String,
    data: String,
) -> AppResult<()> {
    runs.write(&session_id, &configuration, &name, data.as_bytes())
}

#[tauri::command]
pub fn resize_run(
    runs: State<'_, RunManager>,
    session_id: String,
    configuration: String,
    name: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    runs.resize(&session_id, &configuration, &name, cols, rows)
}

/// The folder the session's commands run in, and the repository's run configurations.
fn session_run_configurations(
    store: &State<'_, StoreState>,
    session_id: &str,
) -> AppResult<(PathBuf, Vec<run::RunConfiguration>)> {
    let store = lock(store)?;
    let session = store.get_session(session_id)?;
    let configurations = store.run_configurations(&session.repo_id)?;
    drop(store);
    if configurations.is_empty() {
        return Err(AppError::Invalid("this repository has no run configurations yet".into()));
    }
    Ok((existing_dir(Path::new(&session.worktree_path))?.to_path_buf(), configurations))
}

/// Opens the session's folder (its worktree, or the main checkout for the PM session) in
/// the file manager.
#[tauri::command]
pub fn open_session_folder(app: tauri::AppHandle, store: State<'_, StoreState>, session_id: String) -> AppResult<()> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    open_dir(&app, existing_dir(Path::new(&worktree))?)
}

/// Opens the session's scratchpad (`.claude/scratchpad/` in its worktree) in the file
/// manager, creating it if the agent hasn't been started since it was added.
#[tauri::command]
pub fn open_scratchpad(app: tauri::AppHandle, store: State<'_, StoreState>, session_id: String) -> AppResult<()> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    open_dir(&app, &scratchpad::ensure(existing_dir(Path::new(&worktree))?)?)
}

/// Opens `dir` in the file manager.
fn open_dir(app: &tauri::AppHandle, dir: &Path) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Invalid(format!("could not open {}: {e}", dir.display())))
}

/// `dir`, if it is a folder that exists.
fn existing_dir(dir: &Path) -> AppResult<&Path> {
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(AppError::Invalid(format!("{} doesn't exist", dir.display())))
    }
}

/// Reads the repository's backlog through drbacklog, run in the main checkout. drbacklog
/// takes a moment to start, so this runs off the main thread.
#[tauri::command]
pub async fn load_backlog(store: State<'_, StoreState>, repo_id: String) -> AppResult<backlog::Backlog> {
    let path = lock(&store)?.get_repository(&repo_id)?.path;
    tauri::async_runtime::spawn_blocking(move || backlog::with_server(Path::new(&path), backlog::load))
        .await
        .map_err(|e| AppError::Invalid(format!("reading the backlog failed: {e}")))?
}

/// Makes `file` the repository's backlog (drbacklog saves the choice in `.drbacklog.json`
/// in the main checkout), creating it when `create` is set, and returns it.
#[tauri::command]
pub async fn choose_backlog_file(
    store: State<'_, StoreState>,
    repo_id: String,
    file: String,
    create: bool,
) -> AppResult<backlog::Backlog> {
    let path = lock(&store)?.get_repository(&repo_id)?.path;
    tauri::async_runtime::spawn_blocking(move || {
        backlog::with_server(Path::new(&path), |c| backlog::choose(c, &file, create))
    })
    .await
    .map_err(|e| AppError::Invalid(format!("choosing the backlog failed: {e}")))?
}

/// Drafts the branch name and first message for a feature session from a backlog task,
/// with a one-shot `claude -p` in the main checkout; the template when that fails.
#[tauri::command]
pub async fn draft_feature(
    store: State<'_, StoreState>,
    repo_id: String,
    task: backlog::Task,
    epic: Option<String>,
) -> AppResult<intake::Draft> {
    let (path, chosen) = {
        let store = lock(&store)?;
        (store.get_repository(&repo_id)?.path, chosen_claude_dir(&store, &repo_id)?)
    };
    tauri::async_runtime::spawn_blocking(move || {
        intake::draft(launch::find_claude_from_env(), chosen.as_deref(), Path::new(&path), &task, epic.as_deref())
    })
    .await
    .map_err(|e| AppError::Invalid(format!("drafting the feature failed: {e}")))
}

fn shell_command(worktree: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("wt");
    cmd.arg("-d").arg(worktree);
    cmd
}

/// Opens one of a session's settings files in the default editor.
#[tauri::command]
pub fn open_settings_file(
    app: tauri::AppHandle,
    store: State<'_, StoreState>,
    session_id: String,
    kind: SettingsKind,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let (worktree, chosen) = {
        let store = lock(&store)?;
        let session = store.get_session(&session_id)?;
        (session.worktree_path, chosen_claude_dir(&store, &session.repo_id)?)
    };
    let path = settings::path(kind, Path::new(&worktree), launch::claude_dir(chosen.as_deref()).as_deref())?;
    if !path.is_file() {
        return Err(AppError::Invalid(format!("{} doesn't exist", path.display())));
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Invalid(format!("could not open {}: {e}", path.display())))
}

/// Creates the session's `.claude/settings.local.json`, kept out of git.
#[tauri::command]
pub fn create_local_settings(store: State<'_, StoreState>, session_id: String) -> AppResult<SettingsFile> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    settings::create_local(Path::new(&worktree))
}

/// Open attention items across all sessions, most urgent first.
#[tauri::command]
pub fn list_attention(store: State<'_, StoreState>) -> AppResult<Vec<AttentionItem>> {
    lock(&store)?.open_attention()
}

/// The working mode a new session in this repository gets if none is chosen.
#[tauri::command]
pub fn default_working_mode(
    store: State<'_, StoreState>,
    repo_id: Option<String>,
) -> AppResult<String> {
    let (repo_default, chosen) = {
        let store = lock(&store)?;
        match repo_id {
            Some(id) => (store.get_repository(&id)?.default_permission_mode, chosen_claude_dir(&store, &id)?),
            None => (None, store.app_setting(store::CLAUDE_CONFIG_DIR_KEY)?.map(PathBuf::from)),
        }
    };
    modes::resolve(None, repo_default.as_deref(), launch::claude_dir(chosen.as_deref()).as_deref())
}

/// Runs off the main thread: it may wait for the session's agent to end.
#[tauri::command(async)]
pub fn remove_session(
    app: tauri::AppHandle,
    store: State<'_, StoreState>,
    terminals: State<'_, TerminalManager>,
    runs: State<'_, RunManager>,
    session_id: String,
    force: bool,
    delete_branch: bool,
) -> AppResult<()> {
    // Checked before the agent is ended, not only when the worktree would be deleted.
    pm::refuse(&lock(&store)?.get_session(&session_id)?, "removed")?;
    // The agent and the dev servers have to end before the worktree can be deleted: a
    // running server holds files in bin/ and obj/.
    runs.stop_session(&session_id)?;
    terminals.close_and_wait(&session_id, Duration::from_secs(10))?;
    remove_session_impl(&store, &session_id, force, delete_branch)?;
    runs.forget_session(&session_id);
    // The session's attention items went with it.
    crate::refresh_window_title(&app);
    Ok(())
}

/// Stops tracking a repository: ends its project manager's agent and dev commands, then
/// forgets the repository and what was recorded for it. Nothing in the repository's
/// folder changes. Refused while it has feature sessions, before anything is ended.
/// Runs off the main thread: it may wait for the agent to end.
#[tauri::command(async)]
pub fn remove_repository(
    app: tauri::AppHandle,
    store: State<'_, StoreState>,
    terminals: State<'_, TerminalManager>,
    runs: State<'_, RunManager>,
    repo_id: String,
) -> AppResult<()> {
    let manager = {
        let store = lock(&store)?;
        store.check_repository_removable(&repo_id)?;
        store.pm_session(&repo_id)?
    };
    if let Some(pm) = &manager {
        runs.stop_session(&pm.id)?;
        terminals.close_and_wait(&pm.id, Duration::from_secs(10))?;
    }
    lock(&store)?.delete_repository(&repo_id)?;
    if let Some(pm) = &manager {
        runs.forget_session(&pm.id);
    }
    // The manager's attention items went with it.
    crate::refresh_window_title(&app);
    Ok(())
}

/// The planning skills feature sessions load, for Settings → Planning skills.
#[tauri::command]
pub fn list_planning_skills(plugin: State<'_, plugin::Install>) -> AppResult<Vec<plugin::Skill>> {
    plugin.skills(plugin::DEFAULTS)
}

/// A planning skill's text and the default the app ships for it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanningSkillText {
    /// What's on disk; `None` if the user deleted the file.
    pub text: Option<String>,
    pub default_text: String,
}

#[tauri::command]
pub fn read_planning_skill(plugin: State<'_, plugin::Install>, path: String) -> AppResult<PlanningSkillText> {
    let (text, default_text) = plugin.read_file(plugin::DEFAULTS, &path)?;
    Ok(PlanningSkillText { text, default_text })
}

/// Saves the user's edit. Open sessions pick it up after `/reload-plugins`.
#[tauri::command]
pub fn save_planning_skill(plugin: State<'_, plugin::Install>, path: String, text: String) -> AppResult<()> {
    plugin.save(plugin::DEFAULTS, &path, &text)
}

#[tauri::command]
pub fn reset_planning_skill(plugin: State<'_, plugin::Install>, path: String) -> AppResult<()> {
    plugin.reset(plugin::DEFAULTS, &path)
}

#[tauri::command]
pub fn reset_planning_skills(plugin: State<'_, plugin::Install>) -> AppResult<()> {
    plugin.reset_all(plugin::DEFAULTS)
}

/// Opens a planning skill in the user's default editor.
#[tauri::command]
pub fn open_planning_skill(app: tauri::AppHandle, plugin: State<'_, plugin::Install>, path: String) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let file = plugin.file_path(plugin::DEFAULTS, &path)?;
    if !file.is_file() {
        return Err(AppError::Invalid(format!("{} doesn't exist; reset it to get the default back", file.display())));
    }
    app.opener()
        .open_path(file.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Invalid(format!("could not open {}: {e}", file.display())))
}

/// The text appended to a session's system prompt. Feature sessions get the review
/// protocol and where plans go; the project manager gets its role. Both get the scratchpad.
fn system_prompt(is_pm: bool, scratch: &Path) -> String {
    let scratch = scratchpad::prompt(scratch);
    let mut parts = if is_pm { vec![pm::SYSTEM_PROMPT] } else { vec![reviews::SYSTEM_PROMPT, specs::SYSTEM_PROMPT] };
    parts.push(&scratch);
    parts.join("\n\n")
}

/// The app's tools for a session, and the permission rules that let it call them without
/// a prompt. Only the project manager stages sessions, and the user approves each one;
/// feature sessions answer reviews, which shouldn't stop for a prompt per reply.
fn app_tools(session: &Session, store: &Arc<Mutex<Store>>, emit: &sessions::Emitter) -> (Vec<Tool>, &'static [&'static str]) {
    if pm::is_pm(session) {
        (vec![staged::tool(store.clone(), emit.clone(), &session.repo_id)], &[])
    } else {
        (vec![reviews::reply_tool(store.clone(), emit.clone(), &session.id)], &[reviews::REPLY_PERMISSION_NAME])
    }
}

/// Runs the session's agent interactively in a terminal of `cols` x `rows`, resuming
/// its conversation if it has one. One terminal per session, so only one process talks
/// to the conversation.
#[allow(clippy::too_many_arguments)] // Tauri passes each piece of app state separately.
#[tauri::command(async)]
pub fn open_terminal(
    store: State<'_, StoreState>,
    terminals: State<'_, TerminalManager>,
    hooks: State<'_, HookReceiver>,
    courier: State<'_, Courier>,
    emitter: State<'_, sessions::Emitter>,
    plugin: State<'_, plugin::Install>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    if terminals.is_open(&session_id) {
        return Ok(());
    }
    let (session, chosen) = {
        let store = lock(&store)?;
        let session = store.get_session(&session_id)?;
        let chosen = chosen_claude_dir(&store, &session.repo_id)?;
        (session, chosen)
    };
    let claude_dir = launch::claude_dir(chosen.as_deref());
    let has_conversation = move |id: &str| {
        claude_dir
            .as_deref()
            .is_some_and(|d| launch::conversation_exists(d, id))
    };
    let is_pm = pm::is_pm(&session);
    let scratch = scratchpad::ensure(Path::new(&session.worktree_path))?;
    let (tools, allow) = app_tools(&session, store.inner(), emitter.inner());
    let settings = hooks.settings_file(&session_id, allow)?;
    let prompt_file = settings.with_file_name(format!("{session_id}.prompt.md"));
    std::fs::write(&prompt_file, system_prompt(is_pm, &scratch))?;
    // The project manager plans in the backlog, so only feature sessions get the planning
    // skills; and only if they were installed.
    let plugin_dir = Some(plugin.dir.as_path()).filter(|dir| !is_pm && dir.is_dir());
    let mcp_config = hooks.mcp_config_file(&session_id)?;
    let spec = launch::LaunchSpec {
        claude_session_id: &session.claude_session_id,
        permission_mode: &session.working_mode,
        resume: session.conversation_started || has_conversation(&session.claude_session_id),
        system_prompt_file: &prompt_file,
        plugin_dir,
        mcp_config: Some(&mcp_config),
        first_message: session.first_message.as_deref(),
        config_dir: chosen.as_deref(),
    };
    let program = launch::find_claude_from_env()?;
    let cmd = launch::interactive_command(
        &program,
        &spec,
        Path::new(&session.worktree_path),
        &settings,
    )?;

    // The agent's hooks drive the session's status and attention items.
    // The project manager's edits on the main checkout aren't a change set to review.
    let (worktree, base, is_pm) = (session.worktree_path.clone(), session.base_branch.clone(), pm::is_pm(&session));
    let has_changes =
        Arc::new(move || !is_pm && git::has_changes(Path::new(&worktree), &base).unwrap_or(false));
    let tracker = Arc::new(Mutex::new(HookTracker::for_conversation(&session.claude_session_id)));
    let apply = Arc::new(Mutex::new(sessions::recorder(
        store.inner().clone(),
        emitter.inner().clone(),
        &session_id,
    )));
    let send = {
        let apply = apply.clone();
        move |updates: Vec<Update>| {
            if let Ok(mut apply) = apply.lock() {
                updates.into_iter().for_each(&mut *apply);
            }
        }
    };
    // Updates go to the session; the outbox hears what the agent is doing, so it knows
    // when a review can be sent.
    // A terminal in another session's conversation (an open item, made as the switch
    // was saved) takes nothing from the app or the user until it restarts.
    let relay = {
        let (send, courier, id) = (send.clone(), courier.inner().clone(), session_id.clone());
        let store = store.inner().clone();
        move |updates: Vec<Update>, ready: bool, busy: bool| {
            let prompt = updates.iter().find_map(|u| match u {
                Update::TurnStarted { text } => Some(text.clone()),
                _ => None,
            });
            let switched = updates.iter().any(|u| matches!(u, Update::ConversationChanged(_)));
            send(updates);
            if switched {
                let foreign = store
                    .lock()
                    .ok()
                    .and_then(|s| s.open_attention_of_kind(&id, attention::kind::FOREIGN_CONVERSATION).ok().flatten());
                courier.set_blocked(&id, foreign.is_some());
            }
            if let Some(prompt) = prompt {
                courier.on_prompt(&id, &prompt);
            }
            courier.set_agent(&id, ready, busy);
        }
    };
    {
        let (tracker, has_changes, relay) = (tracker.clone(), has_changes.clone(), relay.clone());
        hooks.register(&session_id, move |input| {
            let Ok(mut t) = tracker.lock() else { return };
            let updates = t.on_hook(input, &*has_changes);
            let (ready, busy) = (t.ready(), t.in_turn());
            drop(t);
            relay(updates, ready, busy);
        });
    }
    hooks.serve_tools(&session_id, tools);

    let store = store.inner().clone();
    let receiver = hooks.inner().clone();
    let (courier_last, emit_last) = (courier.inner().clone(), emitter.inner().clone());
    let relay_last = relay.clone();
    let alive = Arc::new(AtomicBool::new(true));
    let id = session.id.clone();
    let (tracker_last, has_changes_last, alive_last) = (tracker.clone(), has_changes.clone(), alive.clone());
    let opened = terminals.open(&session_id, cmd, cols, rows, move || {
        alive_last.store(false, Ordering::Relaxed);
        receiver.unregister(&id);
        // A conversation started in the terminal is resumed by the next launch. It's
        // looked up again: `/clear` or `/resume` may have moved the session to another.
        let claude_id = store.lock().ok().and_then(|s| s.get_session(&id).ok()).map(|s| s.claude_session_id);
        if claude_id.is_some_and(|c| has_conversation(&c))
            && let Ok(s) = store.lock()
        {
            let _ = s.mark_conversation_started(&id);
        }
        // It's no longer in another session's conversation.
        courier_last.set_blocked(&id, false);
        let resolved = store.lock().ok().and_then(|s| attention::conversation_switched(&s, &id, None).ok());
        for item in resolved.unwrap_or_default() {
            emit_last(AppEvent { name: "attention-changed", payload: serde_json::json!({ "item": item, "sessionId": id }) });
        }
        let updates = tracker_last.lock().map(|mut t| t.on_exit(&*has_changes_last));
        relay_last(updates.unwrap_or_default(), false, false);
    });
    match opened {
        Ok(()) => {
            // Up and waiting for the user's first message.
            send(vec![Update::Status(status::IDLE)]);
            watch_transcript(alive, tracker, has_changes, relay);
        }
        Err(_) => hooks.unregister(&session_id),
    }
    opened
}

/// Interrupts and rejected prompts fire no hook: while the terminal runs, the
/// conversation's transcript is read for them.
fn watch_transcript(
    alive: Arc<AtomicBool>,
    tracker: Arc<Mutex<HookTracker>>,
    has_changes: Arc<dyn Fn() -> bool + Send + Sync>,
    relay: impl Fn(Vec<Update>, bool, bool) + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut tail = TranscriptTail::default();
        while alive.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(300));
            let path = tracker.lock().ok().and_then(|t| t.transcript_path().map(Path::to_path_buf));
            let Some(path) = path else { continue };
            for line in tail.read_new(&path) {
                let Ok(mut t) = tracker.lock() else { continue };
                let updates = t.on_transcript_line(&line, &*has_changes);
                let (ready, busy) = (t.ready(), t.in_turn());
                drop(t);
                if !updates.is_empty() {
                    relay(updates, ready, busy);
                }
            }
        }
    });
}

/// Sends the user's keystrokes or pasted text to the session's terminal. The outbox
/// notes them: it won't send a review over unsent text.
#[tauri::command]
pub fn write_terminal(
    terminals: State<'_, TerminalManager>,
    courier: State<'_, Courier>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    // In another session's conversation: kept out of it (the view says so).
    if courier.is_blocked(&session_id) {
        return Ok(());
    }
    courier.on_input(&session_id, &data);
    terminals.write(&session_id, data.as_bytes())
}

/// What's waiting to be sent into the session's terminal, and why.
#[tauri::command]
pub fn terminal_outbox(courier: State<'_, Courier>, session_id: String) -> serde_json::Value {
    courier.waiting(&session_id)
}

/// Puts a waiting message in the terminal's input box, for the user to send.
#[tauri::command]
pub fn put_in_terminal_input(courier: State<'_, Courier>, session_id: String, id: String) -> AppResult<()> {
    courier.put_in_input(&session_id, &id)
}

/// Sends a message held because the input looked unsent, on the user's word that it's empty.
#[tauri::command]
pub fn send_terminal_outbox_anyway(courier: State<'_, Courier>, session_id: String) {
    courier.send_anyway(&session_id);
}

#[tauri::command]
pub fn resize_terminal(
    terminals: State<'_, TerminalManager>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    terminals.resize(&session_id, cols, rows)
}

/// Ends the session's terminal process; `terminal-exited` follows.
#[tauri::command]
pub fn close_terminal(terminals: State<'_, TerminalManager>, session_id: String) -> AppResult<()> {
    terminals.close(&session_id)
}

/// Ends the session's terminal process and returns once it has, its exit handled, so
/// the agent can be started again at once. Runs off the main thread.
#[tauri::command(async)]
pub fn end_terminal(terminals: State<'_, TerminalManager>, session_id: String) -> AppResult<()> {
    terminals.close_and_wait(&session_id, Duration::from_secs(10))
}

fn lock<'a>(store: &'a State<'_, StoreState>) -> AppResult<std::sync::MutexGuard<'a, Store>> {
    guard(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::temp_repo;

    fn new_store() -> StoreState {
        Arc::new(Mutex::new(Store::open_in_memory().unwrap()))
    }

    #[test]
    fn feature_sessions_are_told_to_plan_and_the_project_manager_is_not() {
        let scratch = Path::new("C:/repo/wt/.claude/scratchpad");
        let feature = system_prompt(false, scratch);
        assert!(feature.starts_with(reviews::SYSTEM_PROMPT), "{feature}");
        assert!(feature.contains(specs::SYSTEM_PROMPT));
        assert!(feature.contains("agent-studio:plan") && feature.contains(r"C:\repo\wt\.claude\scratchpad"));
        let pm_text = system_prompt(true, scratch);
        assert!(pm_text.starts_with(pm::SYSTEM_PROMPT), "{pm_text}");
        assert!(!pm_text.contains("agent-studio:plan") && !pm_text.contains("[CODE REVIEW"));
        assert!(pm_text.contains(r"C:\repo\wt\.claude\scratchpad"));
    }

    #[test]
    fn feature_sessions_reply_to_reviews_without_a_prompt_and_the_project_manager_stages() {
        let store = new_store();
        let emit: sessions::Emitter = Arc::new(|_| {});
        let (feature, pm_session) = {
            let s = store.lock().unwrap();
            let repo = s.insert_repository("C:\\r", "r", "main").unwrap();
            let new = |branch, worktree_path| NewSession {
                repo_id: &repo.id,
                title: "t",
                branch_name: branch,
                base_branch: "main",
                worktree_path,
                status: "IDLE",
                working_mode: "auto",
                copied_files: &[],
            };
            (s.insert_session(&new("feat", "C:\\r-feat")).unwrap(), s.insert_pm_session(&new("main", "C:\\r")).unwrap())
        };
        let names = |tools: &[Tool]| tools.iter().map(|t| t.name).collect::<Vec<_>>();
        let (tools, allow) = app_tools(&feature, &store, &emit);
        assert_eq!((names(&tools), allow), (vec!["reply_to_review"], &["mcp__agent-studio__reply_to_review"][..]));
        // The user approves each staged session, so its tool still asks.
        let (tools, allow) = app_tools(&pm_session, &store, &emit);
        assert_eq!((names(&tools), allow), (vec!["stage_session"], &[][..]));
    }

    /// A command without `async` runs on the main thread, and the window stops
    /// responding until it returns. These run git or start the agent's process.
    #[test]
    fn slow_commands_run_off_the_main_thread() {
        let source = include_str!("commands.rs");
        for name in [
            "open_review",
            "file_diff",
            "list_comments",
            "add_comment",
            "submit_review",
            "reply_to_comment",
            "open_terminal",
            "add_repository",
            "inspect_folder",
            "set_up_repository",
            "create_project",
            "preview_worktree",
            "create_session",
            "rename_branch",
            "remove_session",
            "remove_repository",
            "start_runs",
            "restart_run",
            "stop_run",
            "stop_runs",
        ] {
            let at = source.find(&format!("\npub fn {name}(")).unwrap_or_else(|| panic!("{name}"));
            let attribute = source[..at].lines().last().unwrap();
            assert_eq!(attribute, "#[tauri::command(async)]", "{name}");
        }
    }

    #[test]
    fn the_shell_opens_windows_terminal_in_the_worktree() {
        let cmd = shell_command(Path::new("C:/repo/.claude/worktrees/feat"));
        assert_eq!(cmd.get_program(), "wt");
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["-d", "C:/repo/.claude/worktrees/feat"]);
    }

    #[test]
    fn only_a_folder_that_exists_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(existing_dir(dir.path()).unwrap(), dir.path());
        let gone = dir.path().join("removed-worktree");
        assert!(existing_dir(&gone).is_err());
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(existing_dir(&file).is_err());
    }

    #[test]
    fn add_repository_stores_the_toplevel_name_and_base() {
        let store = new_store();
        let repo = temp_repo("master");
        let sub = repo.path().join("src");
        std::fs::create_dir(&sub).unwrap();

        let added = add_repository_impl(&store, &sub).unwrap();

        assert_eq!(
            Path::new(&added.path).canonicalize().unwrap(),
            repo.path().canonicalize().unwrap()
        );
        assert_eq!(
            added.name,
            repo.path().file_name().unwrap().to_string_lossy()
        );
        assert_eq!(added.default_base, "master");
    }

    #[test]
    fn adding_the_same_repository_twice_fails() {
        let store = new_store();
        let repo = temp_repo("main");
        add_repository_impl(&store, repo.path()).unwrap();
        let sub = repo.path().join("x");
        std::fs::create_dir(&sub).unwrap();
        // A different path inside the same repository is still a duplicate.
        assert!(add_repository_impl(&store, &sub).is_err());
    }

    #[test]
    fn non_repository_is_rejected() {
        let store = new_store();
        let dir = tempfile::tempdir().unwrap();
        assert!(add_repository_impl(&store, dir.path()).is_err());
        assert!(store.lock().unwrap().list_repositories().unwrap().is_empty());
    }

    #[test]
    fn a_folder_is_inspected_for_what_setting_up_would_do() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.txt"), "b").unwrap();
        std::fs::create_dir(dir.path().join("a")).unwrap();
        let state = git::inspect_folder(dir.path()).unwrap();
        assert_eq!(state.kind, "notGit");
        assert_eq!(state.entries, ["a", "b.txt"]);

        git::run(dir.path(), &["init", "-q"]).unwrap();
        // Inside a repository the top level is what gets inspected.
        let state = git::inspect_folder(&dir.path().join("a")).unwrap();
        assert_eq!(state.kind, "noCommits");
        assert_eq!(state.entries, ["a", "b.txt"]);

        let repo = temp_repo("main");
        assert_eq!(git::inspect_folder(repo.path()).unwrap().kind, "ready");
        assert!(git::inspect_folder(&dir.path().join("gone")).is_err());
    }

    #[test]
    fn setting_up_a_plain_folder_commits_its_files_and_sessions_can_start() {
        let store = new_store();
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("notes.md"), "hi").unwrap();
        std::fs::write(p.join(".gitignore"), "secret.txt\n").unwrap();
        std::fs::write(p.join("secret.txt"), "x").unwrap();

        let r = set_up_repository_impl(&store, p, true).unwrap();

        assert_eq!(r.default_base, "main");
        let tracked = git::run(p, &["ls-files"]).unwrap();
        assert_eq!(tracked.lines().collect::<Vec<_>>(), [".gitignore", "notes.md"]);
        let s = create_session_impl(&store, &r.id, "feat/x", None, Some("auto"), None, None).unwrap();
        assert!(Path::new(&s.worktree_path).join("notes.md").is_file());
    }

    #[test]
    fn setting_up_without_the_files_makes_an_empty_first_commit() {
        let store = new_store();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.md"), "hi").unwrap();

        set_up_repository_impl(&store, dir.path(), false).unwrap();

        assert_eq!(git::run(dir.path(), &["ls-files"]).unwrap(), "");
        assert_eq!(git::run(dir.path(), &["rev-list", "--count", "HEAD"]).unwrap(), "1");
        assert!(dir.path().join("notes.md").is_file());
    }

    #[test]
    fn a_repository_without_commits_gets_a_first_commit_on_its_own_branch() {
        let store = new_store();
        let dir = tempfile::tempdir().unwrap();
        git::run(dir.path(), &["init", "-q", "-b", "trunk"]).unwrap();

        let r = set_up_repository_impl(&store, dir.path(), true).unwrap();

        assert_eq!(r.default_base, "trunk");
        assert_eq!(git::run(dir.path(), &["rev-list", "--count", "HEAD"]).unwrap(), "1");
    }

    #[test]
    fn a_new_project_is_its_own_repository_with_a_first_commit() {
        let store = new_store();
        // The parent is inside another repository, which the project must not join.
        let outer = temp_repo("main");

        let r = create_project_impl(&store, outer.path(), "my-app").unwrap();

        let dir = outer.path().join("my-app");
        assert_eq!(Path::new(&r.path).canonicalize().unwrap(), dir.canonicalize().unwrap());
        assert_eq!(r.name, "my-app");
        assert_eq!(r.default_base, "main");
        assert_eq!(git::run(&dir, &["rev-list", "--count", "HEAD"]).unwrap(), "1");
        let s = create_session_impl(&store, &r.id, "feat/x", None, Some("auto"), None, None).unwrap();
        assert!(Path::new(&s.worktree_path).is_dir());
    }

    #[test]
    fn a_new_project_needs_a_free_valid_name_in_a_folder_that_exists() {
        let store = new_store();
        let parent = tempfile::tempdir().unwrap();
        std::fs::create_dir(parent.path().join("taken")).unwrap();
        for name in ["", " x", "x.", "a/b", "a\\b", "what?", "con", "COM1.txt", "taken"] {
            assert!(create_project_impl(&store, parent.path(), name).is_err(), "{name:?}");
        }
        assert!(create_project_impl(&store, &parent.path().join("gone"), "x").is_err());
        assert!(!parent.path().join("x").exists());
        assert!(store.lock().unwrap().list_repositories().unwrap().is_empty());
        // Close to a reserved name isn't one.
        create_project_impl(&store, parent.path(), "console").unwrap();
    }

    #[test]
    fn a_new_project_that_fails_leaves_no_folder_behind() {
        let store = new_store();
        let parent = tempfile::tempdir().unwrap();
        // A repository registered at the path the project gets (as git reports it) makes
        // registering the project fail after its folder and repository exist.
        let dir = parent.path().join("app");
        std::fs::create_dir(&dir).unwrap();
        git::run(&dir, &["init", "-q"]).unwrap();
        let top = git::toplevel(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        store.lock().unwrap().insert_repository(&top.display().to_string(), "app", "main").unwrap();

        assert!(create_project_impl(&store, parent.path(), "app").is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn setting_up_a_ready_repository_commits_nothing() {
        let store = new_store();
        let repo = temp_repo("main");
        set_up_repository_impl(&store, repo.path(), true).unwrap();
        assert_eq!(git::run(repo.path(), &["rev-list", "--count", "HEAD"]).unwrap(), "1");
    }

    #[test]
    fn create_then_remove_session() {
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();

        let s = create_session_impl(&store, &r.id, "feat/x", None, Some("auto"), None, None).unwrap();
        assert_eq!(s.base_branch, "main");
        assert_eq!(s.status, "IDLE");
        assert_eq!(s.working_mode, "auto");
        assert!(Path::new(&s.worktree_path).is_dir());
        // The repository's project manager, and the new session.
        assert_eq!(store.lock().unwrap().list_sessions(None).unwrap().len(), 2);

        remove_session_impl(&store, &s.id, false, true).unwrap();
        assert!(!Path::new(&s.worktree_path).exists());
        let left = store.lock().unwrap().list_sessions(None).unwrap();
        assert_eq!(left.len(), 1);
        assert!(pm::is_pm(&left[0]));
    }

    /// Every command waits on the store's lock, so the comment commands, which run on each
    /// reload of the review, let go of it while git runs.
    #[test]
    fn comment_commands_run_git_without_the_store_locked() {
        use crate::comments::Side;
        use crate::git::test_support::assert_unlocked_during_git as unlocked;
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();
        let s = create_session_impl(&store, &r.id, "feat/x", None, None, None, None).unwrap();
        std::fs::write(Path::new(&s.worktree_path).join("README.md"), "changed\n").unwrap();

        let new = NewComment {
            file_path: "README.md".into(),
            side: Side::Modified,
            start_line: 1,
            end_line: 1,
            body: "why?".into(),
        };
        let c = unlocked(&store, || add_comment_impl(&store, &s.id, &new, &Range::All).unwrap());
        let opened = unlocked(&store, || open_review_impl(&store, &s.id, None, None).unwrap());
        assert_eq!(opened.comments.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), [c.id.as_str()]);
        let listed = unlocked(&store, || list_comments_impl(&store, &s.id, &Range::All).unwrap());
        assert_eq!(listed.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), [c.id.as_str()]);
        let sent = unlocked(&store, || submit_review_impl(&store, &s.id, None, false).unwrap());
        assert_eq!(sent.review.comment_ids, [c.id.clone()]);
        // The drafts went with the first; a second has none to send.
        assert!(submit_review_impl(&store, &s.id, None, false).is_err());
        let replied = unlocked(&store, || reply_to_comment_impl(&store, &s.id, &c.id, "and?").unwrap());
        assert_eq!(replied.comment.id, c.id);
    }

    /// Opening places the comments as listing them does, with the change sets it read for
    /// the review rather than reading them again: only each commented file is read (task 52).
    #[test]
    fn opening_a_review_places_its_comments_without_reading_the_changes_again() {
        use crate::comments::Side;
        use crate::git::test_support::git_runs;
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();
        let s = create_session_impl(&store, &r.id, "feat/x", None, None, None, None).unwrap();
        let worktree = Path::new(&s.worktree_path);
        std::fs::write(worktree.join("README.md"), "changed\n").unwrap();
        for side in [Side::Original, Side::Modified] {
            let new = NewComment { file_path: "README.md".into(), side, start_line: 1, end_line: 1, body: "why?".into() };
            add_comment_impl(&store, &s.id, &new, &Range::Uncommitted).unwrap();
        }

        let (opened, runs) = git_runs(|| open_review_impl(&store, &s.id, None, None).unwrap());
        assert_eq!(opened.opened.range, Range::Uncommitted);
        assert_eq!(opened.comments, list_comments_impl(&store, &s.id, &Range::Uncommitted).unwrap());
        assert_eq!(opened.reviews, store.lock().unwrap().list_reviews(&s.id).unwrap());

        // Opening the changes, then what listing the comments takes beyond reading the
        // two change sets: the commented file's sides and the comments' own text.
        let (_, open_runs) = git_runs(|| review::open(worktree, &s.base_branch, None, None, true).unwrap());
        let (_, list_runs) = git_runs(|| list_comments_impl(&store, &s.id, &Range::Uncommitted).unwrap());
        let (_, set_runs) = git_runs(|| {
            for range in [Range::Uncommitted, Range::All] {
                review::change_set(worktree, &s.base_branch, &range).unwrap();
            }
        });
        assert_eq!(runs, open_runs + list_runs - set_runs);
    }

    /// Creating a session copies files and runs git several times; nothing else should
    /// wait on the store's lock meanwhile.
    #[test]
    fn session_commands_run_git_without_the_store_locked() {
        use crate::git::test_support::assert_unlocked_during_git as unlocked;
        let store = new_store();
        let repo = temp_repo("main");
        let r = unlocked(&store, || add_repository_impl(&store, repo.path()).unwrap());
        unlocked(&store, || preview_worktree_impl(&store, &r.id, "feat/x", None).unwrap());
        let s = unlocked(&store, || create_session_impl(&store, &r.id, "feat/x", None, None, None, None).unwrap());
        unlocked(&store, || rename_branch_impl(&store, &s.id, "feat/y").unwrap());
        unlocked(&store, || remove_session_impl(&store, &s.id, false, true).unwrap());
        assert!(store.lock().unwrap().get_session(&s.id).is_err());
    }

    #[test]
    fn the_project_manager_is_never_removed_or_renamed() {
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();
        let manager = store.lock().unwrap().pm_session(&r.id).unwrap().expect("added with the repository");
        assert_eq!(Path::new(&manager.worktree_path), Path::new(&r.path));

        let err = remove_session_impl(&store, &manager.id, true, true).unwrap_err().to_string();
        assert!(err.contains("main checkout"), "{err}");
        assert!(rename_branch_impl(&store, &manager.id, "other").is_err());
        assert!(repo.path().join(".git").exists());
        assert_eq!(git::current_branch(repo.path()).unwrap(), "main");
        assert!(store.lock().unwrap().get_session(&manager.id).is_ok());
    }

    #[test]
    fn a_session_branch_is_renamed_between_turns() {
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();
        let s = create_session_impl(&store, &r.id, "feat/x", None, Some("auto"), None, None).unwrap();

        store.lock().unwrap().set_session_state(&s.id, status::RUNNING, None).unwrap();
        assert!(rename_branch_impl(&store, &s.id, "feat/y").is_err(), "mid-turn");
        store.lock().unwrap().set_session_state(&s.id, status::NEEDS_REVIEW, None).unwrap();
        let (old, renamed) = rename_branch_impl(&store, &s.id, "feat/y").unwrap();
        assert_eq!(old, "feat/x");
        assert_eq!((renamed.branch_name.as_str(), renamed.title.as_str()), ("feat/y", "feat/y"));
        assert_eq!(renamed.worktree_path, s.worktree_path);
        assert_eq!(
            rename_note("feat/x", "feat/y"),
            "[NOTE from Agent Studio]\nThe user renamed this session's branch from feat/x to feat/y \
             (git branch -m). The worktree folder is unchanged. Use the new name from now on.\n"
        );
        // Removal deletes the renamed branch.
        remove_session_impl(&store, &s.id, false, true).unwrap();
        assert!(git::run(repo.path(), &["show-ref", "--verify", "--quiet", "refs/heads/feat/y"]).is_err());
    }

    #[test]
    fn invalid_mode_creates_nothing() {
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();

        assert!(create_session_impl(&store, &r.id, "feat/x", None, Some("plan"), None, None).is_err());
        assert!(!repo.path().join(".claude").exists());
        assert!(store.lock().unwrap().list_sessions(None).unwrap().iter().all(pm::is_pm));
    }

    #[test]
    fn spec_progress_reads_a_feature_spec_but_not_the_project_managers() {
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();
        let s = create_session_impl(&store, &r.id, "feat/x", None, None, None, None).unwrap();
        let spec = "### [x] Slice 1 — A\n### [ ] Slice 2 — B\n";
        for dir in [Path::new(&s.worktree_path), repo.path()] {
            std::fs::create_dir_all(dir.join(specs::SPECS_DIR)).unwrap();
            std::fs::write(dir.join(specs::SPECS_DIR).join("plan.md"), spec).unwrap();
        }

        let progress = spec_progress_impl(&store, &s.id).unwrap().unwrap();
        assert_eq!((progress.total, progress.current.unwrap().number), (2, 2));
        let sessions = store.lock().unwrap().list_sessions(None).unwrap();
        let pm = sessions.iter().find(|s| pm::is_pm(s)).unwrap();
        assert_eq!(spec_progress_impl(&store, &pm.id).unwrap(), None);
    }

    #[test]
    fn a_session_from_a_task_keeps_its_task_and_first_message() {
        let store = new_store();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();

        let s = create_session_impl(&store, &r.id, "feat/12-x", None, None, Some(12), Some("  Do x.\n")).unwrap();
        assert_eq!(s.task_id, Some(12));
        assert_eq!(s.first_message.as_deref(), Some("Do x."));
        let blank = create_session_impl(&store, &r.id, "feat/y", None, None, None, Some(" ")).unwrap();
        assert_eq!(blank.first_message, None);

        let long = "x".repeat(intake::MAX_FIRST_MESSAGE + 1);
        let err = create_session_impl(&store, &r.id, "feat/z", None, None, None, Some(&long)).unwrap_err();
        assert!(err.to_string().contains("too long"), "{err}");
        assert!(!repo.path().parent().unwrap().read_dir().unwrap().flatten().any(|e| {
            e.file_name().to_string_lossy().contains("feat-z")
        }));
    }
}

/// Sends the session's draft comments to the agent as one review message, then records
/// them as submitted. If sending fails, they stay drafts.
#[tauri::command(async)]
pub fn submit_review(
    store: State<'_, StoreState>,
    courier: State<'_, Courier>,
    session_id: String,
    summary: Option<String>,
    approve: bool,
) -> AppResult<Submitted> {
    let submitted = submit_review_impl(&store, &session_id, summary.as_deref(), approve)?;
    // Typed into the session's terminal when it can't mix with the user's own input
    // (and once the agent is started, if it isn't running).
    let kind = if approve { "approval" } else { "review" };
    let message = Outgoing { id: submitted.review.id.clone(), kind, text: submitted.text.clone() };
    courier.push(&session_id, message);
    Ok(submitted)
}

/// Records the session's drafts as a submitted review; the caller sends its text. Two
/// submits at once can't both send the same drafts: recording one takes them out of
/// draft, and the other's recording then fails.
pub fn submit_review_impl(
    store: &Mutex<Store>,
    session_id: &str,
    summary: Option<&str>,
    approve: bool,
) -> AppResult<Submitted> {
    let (session, stored, last_label) = {
        let store = guard(store)?;
        (store.get_session(session_id)?, store.list_comments(session_id)?, store.last_label_number(session_id)?)
    };
    let prepared = reviews::prepare_from(
        stored,
        last_label,
        Path::new(&session.worktree_path),
        (&session.branch_name, &session.base_branch),
        summary,
        approve,
    )?;
    // Recorded first, so a submit that lost the race leaves the winner's comments alone.
    let store = guard(store)?;
    let review = reviews::record(&store, session_id, &prepared)?;
    reviews::mark_sent(&store, &prepared)?;
    Ok(Submitted { review, text: prepared.text })
}

/// Marks a submitted or addressed comment resolved.
#[tauri::command]
pub fn resolve_comment(store: State<'_, StoreState>, id: String) -> AppResult<ReviewComment> {
    lock(&store)?.resolve_comment(&id)
}

/// Opens a resolved comment again (addressed if the agent has replied, else submitted).
#[tauri::command]
pub fn reopen_comment(store: State<'_, StoreState>, id: String) -> AppResult<ReviewComment> {
    lock(&store)?.reopen_comment(&id)
}

/// The session's submitted reviews and approvals, oldest first.
#[tauri::command]
pub fn list_reviews(store: State<'_, StoreState>, session_id: String) -> AppResult<Vec<Review>> {
    lock(&store)?.list_reviews(&session_id)
}

/// Sends the user's reply in a submitted comment's thread to the agent on its own, then
/// adds it to the thread. If sending fails, the thread is unchanged.
#[tauri::command(async)]
pub fn reply_to_comment(
    store: State<'_, StoreState>,
    courier: State<'_, Courier>,
    session_id: String,
    comment_id: String,
    body: String,
) -> AppResult<ThreadReplySent> {
    let sent = reply_to_comment_impl(&store, &session_id, &comment_id, &body)?;
    let id = uuid::Uuid::new_v4().to_string();
    courier.push(&session_id, Outgoing { id, kind: "reply", text: sent.text.clone() });
    Ok(sent)
}

/// Adds the user's reply to a comment's thread; the caller sends its text.
pub fn reply_to_comment_impl(
    store: &Mutex<Store>,
    session_id: &str,
    comment_id: &str,
    body: &str,
) -> AppResult<ThreadReplySent> {
    let (session, stored) = {
        let store = guard(store)?;
        (store.get_session(session_id)?, store.list_comments(session_id)?)
    };
    let reply = reviews::thread_reply_from(
        stored,
        Path::new(&session.worktree_path),
        &session.base_branch,
        comment_id,
        body,
    )?;
    let store = guard(store)?;
    reviews::mark_thread_reply_sent(&store, &reply)?;
    let comment = reviews::record_thread_reply(&store, &reply)?;
    Ok(ThreadReplySent { comment, text: reply.text })
}
