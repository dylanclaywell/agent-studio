//! Tauri commands. Each is a thin wrapper over a plain function that tests can call
//! without a running app.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::State;

use crate::attention::AttentionItem;
use crate::controller::{Decision, Update, status};
use crate::hooks::{HookReceiver, HookTracker, TranscriptTail};
use crate::outbox::{Courier, Outgoing};
use crate::error::{AppError, AppResult};
use crate::sessions::SessionManager;
use crate::terminal::TerminalManager;
use crate::comments::{self, NewComment, ReviewComment};
use crate::review::{self, ChangeSet, FileDiff};
use crate::reviews::{self, Submitted, ThreadReplySent};
use crate::settings::{self, SettingsFile, SettingsKind};
use crate::specs::{self, SpecFile};
use crate::store::{HistoryEvent, NewSession, Repository, Session, Store};
use crate::worktree::{self, WorktreePlan};
use crate::{git, launch, modes};

pub type StoreState = Arc<Mutex<Store>>;

/// Registers the repository containing `path`. Any path inside the repository works;
/// the repository's top-level directory is what gets stored.
pub fn add_repository_impl(store: &Store, path: &Path) -> AppResult<Repository> {
    let top = git::toplevel(path)?;
    let name = top
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| top.display().to_string());
    let base = git::detect_default_base(&top)?;
    store.insert_repository(&top.display().to_string(), &name, &base)
}

/// Works out what creating a session would do, without changing anything.
pub fn preview_worktree_impl(
    store: &Store,
    repo_id: &str,
    branch_name: &str,
    base_branch: Option<&str>,
) -> AppResult<WorktreePlan> {
    let repo = store.get_repository(repo_id)?;
    let root = repo.worktree_root.as_deref().map(PathBuf::from);
    worktree::plan(
        Path::new(&repo.path),
        root.as_deref(),
        branch_name,
        base_branch.unwrap_or(&repo.default_base),
    )
}

/// Creates the worktree and records the session. The agent is not started here.
pub fn create_session_impl(
    store: &Store,
    repo_id: &str,
    branch_name: &str,
    base_branch: Option<&str>,
    working_mode: Option<&str>,
) -> AppResult<Session> {
    let repo = store.get_repository(repo_id)?;
    let mode = modes::resolve(working_mode, repo.default_permission_mode.as_deref())?;
    let plan = preview_worktree_impl(store, repo_id, branch_name, base_branch)?;
    let repo_path = Path::new(&repo.path);

    worktree::create(repo_path, &plan)?;
    let recorded = store.insert_session(&NewSession {
        repo_id,
        title: &plan.branch_name,
        branch_name: &plan.branch_name,
        base_branch: &plan.base_branch,
        worktree_path: &plan.worktree_path.to_string_lossy(),
        status: "IDLE",
        working_mode: &mode,
        copied_files: &plan.copy_files,
    });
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
    store: &Store,
    session_id: &str,
    force: bool,
    delete_branch: bool,
) -> AppResult<()> {
    let session = store.get_session(session_id)?;
    let repo = store.get_repository(&session.repo_id)?;
    worktree::remove(
        Path::new(&repo.path),
        Path::new(&session.worktree_path),
        &session.branch_name,
        force,
        delete_branch,
    )?;
    store.delete_session(session_id)
}

#[tauri::command]
pub fn add_repository(store: State<'_, StoreState>, path: String) -> AppResult<Repository> {
    let store = lock(&store)?;
    add_repository_impl(&store, Path::new(&path))
}

#[tauri::command]
pub fn list_repositories(store: State<'_, StoreState>) -> AppResult<Vec<Repository>> {
    lock(&store)?.list_repositories()
}

#[tauri::command]
pub fn preview_worktree(
    store: State<'_, StoreState>,
    repo_id: String,
    branch_name: String,
    base_branch: Option<String>,
) -> AppResult<WorktreePlan> {
    let store = lock(&store)?;
    preview_worktree_impl(&store, &repo_id, &branch_name, base_branch.as_deref())
}

#[tauri::command]
pub fn create_session(
    store: State<'_, StoreState>,
    repo_id: String,
    branch_name: String,
    base_branch: Option<String>,
    working_mode: Option<String>,
) -> AppResult<Session> {
    let store = lock(&store)?;
    create_session_impl(
        &store,
        &repo_id,
        &branch_name,
        base_branch.as_deref(),
        working_mode.as_deref(),
    )
}

#[tauri::command]
pub fn list_sessions(
    store: State<'_, StoreState>,
    repo_id: Option<String>,
) -> AppResult<Vec<Session>> {
    lock(&store)?.list_sessions(repo_id.as_deref())
}

/// The spec files in a session's worktree (`.claude/specs/`), newest first.
#[tauri::command]
pub fn list_specs(store: State<'_, StoreState>, session_id: String) -> AppResult<Vec<SpecFile>> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    specs::list_specs(Path::new(&worktree))
}

/// One spec file's text, by file name.
#[tauri::command]
pub fn read_spec(store: State<'_, StoreState>, session_id: String, name: String) -> AppResult<String> {
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    specs::read_spec(Path::new(&worktree), &name)
}

/// The session's change set: every file that differs from the merge base with its base
/// branch, committed or not.
#[tauri::command(async)]
pub fn list_changes(store: State<'_, StoreState>, session_id: String) -> AppResult<ChangeSet> {
    let session = lock(&store)?.get_session(&session_id)?;
    review::change_set(Path::new(&session.worktree_path), &session.base_branch)
}

/// Both sides of one changed file, for the diff view.
#[tauri::command(async)]
pub fn file_diff(store: State<'_, StoreState>, session_id: String, path: String) -> AppResult<FileDiff> {
    let session = lock(&store)?.get_session(&session_id)?;
    review::file_diff(Path::new(&session.worktree_path), &session.base_branch, &path)
}

/// A session's review comments, placed on their lines in the files as they are now.
#[tauri::command(async)]
pub fn list_comments(store: State<'_, StoreState>, session_id: String) -> AppResult<Vec<ReviewComment>> {
    let store = lock(&store)?;
    let session = store.get_session(&session_id)?;
    comments::list(
        &store,
        &session_id,
        Path::new(&session.worktree_path),
        &session.base_branch,
    )
}

/// Saves a draft comment on a line range of a changed file.
#[tauri::command(async)]
pub fn add_comment(
    store: State<'_, StoreState>,
    session_id: String,
    comment: NewComment,
) -> AppResult<ReviewComment> {
    let store = lock(&store)?;
    let session = store.get_session(&session_id)?;
    comments::add(
        &store,
        &session_id,
        Path::new(&session.worktree_path),
        &session.base_branch,
        &comment,
    )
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
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    Ok(settings::list(Path::new(&worktree)))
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
    let worktree = lock(&store)?.get_session(&session_id)?.worktree_path;
    let path = settings::path(kind, Path::new(&worktree))?;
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

/// The newest saved chat history row. The frontend calls this once it is listening for
/// events: rows up to it are earlier history, anything later arrives live.
#[tauri::command]
pub fn chat_history_cutoff(store: State<'_, StoreState>) -> AppResult<i64> {
    lock(&store)?.history_cutoff()
}

/// A session's saved chat events up to `up_to` (from `chat_history_cutoff`), oldest first.
#[tauri::command]
pub fn chat_history(
    store: State<'_, StoreState>,
    session_id: String,
    up_to: i64,
) -> AppResult<Vec<HistoryEvent>> {
    lock(&store)?.chat_history(&session_id, up_to)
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
    let repo_default = match repo_id {
        Some(id) => lock(&store)?.get_repository(&id)?.default_permission_mode,
        None => None,
    };
    modes::resolve(None, repo_default.as_deref())
}

#[tauri::command]
pub fn remove_session(
    app: tauri::AppHandle,
    store: State<'_, StoreState>,
    sessions: State<'_, SessionManager>,
    session_id: String,
    force: bool,
    delete_branch: bool,
) -> AppResult<()> {
    // The process has to end before its worktree can be deleted.
    sessions.stop(&session_id)?;
    remove_session_impl(&*lock(&store)?, &session_id, force, delete_branch)?;
    // The session's attention items went with it.
    crate::refresh_window_title(&app);
    Ok(())
}

/// Sends a chat message, starting the agent if it isn't running. `plan` starts a new
/// process in plan mode. Runs off the main thread: starting can take a few seconds.
#[tauri::command(async)]
pub fn send_message(
    sessions: State<'_, SessionManager>,
    terminals: State<'_, TerminalManager>,
    session_id: String,
    text: String,
    plan: Option<bool>,
) -> AppResult<()> {
    no_terminal(&terminals, &session_id)?;
    sessions.send_message(&session_id, &text, plan.unwrap_or(false))
}

#[tauri::command]
pub fn interrupt_session(sessions: State<'_, SessionManager>, session_id: String) -> AppResult<()> {
    sessions.interrupt(&session_id)
}

/// Stops the agent's process. Waits up to a few seconds for it to exit.
#[tauri::command(async)]
pub fn stop_session(sessions: State<'_, SessionManager>, session_id: String) -> AppResult<()> {
    sessions.stop(&session_id)
}

/// Answers the request behind an attention item. `decision` is `allowOnce`,
/// `allowForSession`, `deny` (with an optional message), or `answer` for a question,
/// with `answers` mapping each question's text to the chosen label(s).
#[tauri::command]
pub fn respond_permission(
    sessions: State<'_, SessionManager>,
    item_id: String,
    decision: String,
    message: Option<String>,
    answers: Option<BTreeMap<String, String>>,
) -> AppResult<()> {
    let decision = parse_decision(&decision, message, answers)?;
    sessions.respond_permission(&item_id, decision)
}

#[tauri::command]
pub fn set_permission_mode(
    sessions: State<'_, SessionManager>,
    session_id: String,
    mode: String,
) -> AppResult<()> {
    sessions.set_working_mode(&session_id, &mode)
}

/// One writer per session: while the session runs in a terminal, the app doesn't send
/// it messages through the headless process.
fn no_terminal(terminals: &TerminalManager, session_id: &str) -> AppResult<()> {
    if terminals.is_open(session_id) {
        return Err(AppError::Invalid(
            "this session is open in a terminal; continue there".into(),
        ));
    }
    Ok(())
}

/// Runs the session's agent interactively in a terminal of `cols` x `rows`, resuming
/// its conversation if it has one. Stops the session's headless process first, so only
/// one process talks to the conversation.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)] // Tauri passes each piece of app state separately.
pub fn open_terminal(
    store: State<'_, StoreState>,
    sessions: State<'_, SessionManager>,
    terminals: State<'_, TerminalManager>,
    hooks: State<'_, HookReceiver>,
    courier: State<'_, Courier>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    if terminals.is_open(&session_id) {
        return Ok(());
    }
    sessions.stop(&session_id)?;
    let session = lock(&store)?.get_session(&session_id)?;
    let claude_dir = launch::claude_dir_from_env();
    let has_conversation = move |id: &str| {
        claude_dir
            .as_deref()
            .is_some_and(|d| launch::conversation_exists(d, id))
    };
    let spec = launch::LaunchSpec {
        claude_session_id: &session.claude_session_id,
        permission_mode: &session.working_mode,
        resume: session.conversation_started || has_conversation(&session.claude_session_id),
    };
    let program = launch::find_claude_from_env()?;
    let settings = hooks.settings_file(&session_id)?;
    let cmd = launch::interactive_command(
        &program,
        &spec,
        Path::new(&session.worktree_path),
        &settings,
    )?;

    // The agent's hooks drive the session's status and attention items, as the headless
    // stream does.
    let (worktree, base) = (session.worktree_path.clone(), session.base_branch.clone());
    let has_changes = Arc::new(move || git::has_changes(Path::new(&worktree), &base).unwrap_or(false));
    let tracker = Arc::new(Mutex::new(HookTracker::default()));
    let apply = Arc::new(Mutex::new(sessions.terminal_updates(&session_id)));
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
    let relay = {
        let (send, courier, id) = (send.clone(), courier.inner().clone(), session_id.clone());
        move |updates: Vec<Update>, ready: bool, busy: bool| {
            let prompt = updates.iter().find_map(|u| match u {
                Update::TurnStarted { text } => Some(text.clone()),
                _ => None,
            });
            send(updates);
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

    let store = store.inner().clone();
    let receiver = hooks.inner().clone();
    let relay_last = relay.clone();
    let alive = Arc::new(AtomicBool::new(true));
    let (id, claude_id) = (session.id.clone(), session.claude_session_id.clone());
    let (tracker_last, has_changes_last, alive_last) = (tracker.clone(), has_changes.clone(), alive.clone());
    let opened = terminals.open(&session_id, cmd, cols, rows, move || {
        alive_last.store(false, Ordering::Relaxed);
        receiver.unregister(&id);
        // A conversation started in the terminal is resumed by the next launch, terminal
        // or headless.
        if has_conversation(&claude_id)
            && let Ok(s) = store.lock()
        {
            let _ = s.mark_conversation_started(&id);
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

fn parse_decision(
    decision: &str,
    message: Option<String>,
    answers: Option<BTreeMap<String, String>>,
) -> AppResult<Decision> {
    match decision {
        "answer" => match answers {
            Some(a) if !a.is_empty() => Ok(Decision::Answer(a)),
            _ => Err(AppError::Invalid("an answer needs at least one answered question".into())),
        },
        "allowOnce" => Ok(Decision::AllowOnce),
        "allowForSession" => Ok(Decision::AllowForSession),
        "deny" => Ok(Decision::Deny(
            message
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| "The user denied this action.".into()),
        )),
        other => Err(AppError::Invalid(format!("unknown decision \"{other}\""))),
    }
}

fn lock<'a>(store: &'a State<'_, StoreState>) -> AppResult<std::sync::MutexGuard<'a, Store>> {
    store
        .lock()
        .map_err(|_| AppError::Invalid("store lock poisoned".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::temp_repo;

    /// A command without `async` runs on the main thread, and the window stops
    /// responding until it returns. These run git or start the agent's process.
    #[test]
    fn slow_commands_run_off_the_main_thread() {
        let source = include_str!("commands.rs");
        for name in [
            "list_changes",
            "file_diff",
            "list_comments",
            "add_comment",
            "submit_review",
            "reply_to_comment",
            "send_message",
            "stop_session",
            "open_terminal",
        ] {
            let at = source.find(&format!("\npub fn {name}(")).unwrap_or_else(|| panic!("{name}"));
            let attribute = source[..at].lines().last().unwrap();
            assert_eq!(attribute, "#[tauri::command(async)]", "{name}");
        }
    }

    #[test]
    fn decisions_parse_and_deny_has_a_default_message() {
        assert_eq!(
            parse_decision("allowOnce", None, None).unwrap(),
            Decision::AllowOnce
        );
        assert_eq!(
            parse_decision("allowForSession", None, None).unwrap(),
            Decision::AllowForSession
        );
        assert_eq!(
            parse_decision("deny", Some("no".into()), None).unwrap(),
            Decision::Deny("no".into())
        );
        assert!(
            matches!(parse_decision("deny", Some(" ".into()), None).unwrap(), Decision::Deny(m) if !m.trim().is_empty())
        );
        assert!(parse_decision("maybe", None, None).is_err());
        let answers: BTreeMap<_, _> = [("Which color?".to_string(), "Blue".to_string())].into();
        assert_eq!(
            parse_decision("answer", None, Some(answers.clone())).unwrap(),
            Decision::Answer(answers)
        );
        assert!(parse_decision("answer", None, None).is_err());
        assert!(parse_decision("answer", None, Some(BTreeMap::new())).is_err());
    }

    #[test]
    fn add_repository_stores_the_toplevel_name_and_base() {
        let store = Store::open_in_memory().unwrap();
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
        let store = Store::open_in_memory().unwrap();
        let repo = temp_repo("main");
        add_repository_impl(&store, repo.path()).unwrap();
        let sub = repo.path().join("x");
        std::fs::create_dir(&sub).unwrap();
        // A different path inside the same repository is still a duplicate.
        assert!(add_repository_impl(&store, &sub).is_err());
    }

    #[test]
    fn non_repository_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert!(add_repository_impl(&store, dir.path()).is_err());
        assert!(store.list_repositories().unwrap().is_empty());
    }

    #[test]
    fn create_then_remove_session() {
        let store = Store::open_in_memory().unwrap();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();

        let s = create_session_impl(&store, &r.id, "feat/x", None, Some("auto")).unwrap();
        assert_eq!(s.base_branch, "main");
        assert_eq!(s.status, "IDLE");
        assert_eq!(s.working_mode, "auto");
        assert!(Path::new(&s.worktree_path).is_dir());
        assert_eq!(store.list_sessions(None).unwrap().len(), 1);

        remove_session_impl(&store, &s.id, false, true).unwrap();
        assert!(!Path::new(&s.worktree_path).exists());
        assert!(store.list_sessions(None).unwrap().is_empty());
    }

    #[test]
    fn invalid_mode_creates_nothing() {
        let store = Store::open_in_memory().unwrap();
        let repo = temp_repo("main");
        let r = add_repository_impl(&store, repo.path()).unwrap();

        assert!(create_session_impl(&store, &r.id, "feat/x", None, Some("plan")).is_err());
        assert!(!repo.path().join(".claude").exists());
        assert!(store.list_sessions(None).unwrap().is_empty());
    }
}

/// Sends the session's draft comments to the agent as one review message, then records
/// them as submitted. If sending fails, they stay drafts.
#[tauri::command(async)]
pub fn submit_review(
    store: State<'_, StoreState>,
    sessions: State<'_, SessionManager>,
    terminals: State<'_, TerminalManager>,
    courier: State<'_, Courier>,
    session_id: String,
    summary: Option<String>,
) -> AppResult<Submitted> {
    let prepared = {
        let store = lock(&store)?;
        let session = store.get_session(&session_id)?;
        let prepared = reviews::prepare(
            &store,
            &session_id,
            Path::new(&session.worktree_path),
            &session.branch_name,
            &session.base_branch,
            summary.as_deref(),
        )?;
        reviews::mark_sent(&store, &prepared)?;
        prepared
    };
    if terminals.is_open(&session_id) {
        // Typed into the terminal when it can't mix with the user's own input.
        let review = reviews::record(&*lock(&store)?, &session_id, &prepared)?;
        let message = Outgoing { id: review.id.clone(), kind: "review", text: prepared.text.clone() };
        courier.push(&session_id, message);
        return Ok(Submitted { review, text: prepared.text });
    }
    // The store lock is released first: sending records the message in the history.
    sessions.send_message(&session_id, &prepared.text, false)?;
    let store = lock(&store)?;
    let review = reviews::record(&store, &session_id, &prepared)?;
    Ok(Submitted { review, text: prepared.text })
}

/// Marks a submitted or addressed comment resolved.
#[tauri::command]
pub fn resolve_comment(store: State<'_, StoreState>, id: String) -> AppResult<ReviewComment> {
    lock(&store)?.resolve_comment(&id)
}

/// Sends the user's reply in a submitted comment's thread to the agent on its own, then
/// adds it to the thread. If sending fails, the thread is unchanged.
#[tauri::command(async)]
pub fn reply_to_comment(
    store: State<'_, StoreState>,
    sessions: State<'_, SessionManager>,
    terminals: State<'_, TerminalManager>,
    courier: State<'_, Courier>,
    session_id: String,
    comment_id: String,
    body: String,
) -> AppResult<ThreadReplySent> {
    let reply = {
        let store = lock(&store)?;
        let session = store.get_session(&session_id)?;
        let reply = reviews::prepare_thread_reply(
            &store,
            &session_id,
            Path::new(&session.worktree_path),
            &session.base_branch,
            &comment_id,
            &body,
        )?;
        reviews::mark_thread_reply_sent(&store, &reply)?;
        reply
    };
    if terminals.is_open(&session_id) {
        let comment = reviews::record_thread_reply(&*lock(&store)?, &reply)?;
        let id = uuid::Uuid::new_v4().to_string();
        courier.push(&session_id, Outgoing { id, kind: "reply", text: reply.text.clone() });
        return Ok(ThreadReplySent { comment, text: reply.text });
    }
    sessions.send_message(&session_id, &reply.text, false)?;
    let store = lock(&store)?;
    let comment = reviews::record_thread_reply(&store, &reply)?;
    Ok(ThreadReplySent { comment, text: reply.text })
}
