//! Feature sessions the project manager proposes with the `stage_session` tool: no
//! worktree or agent until the user creates the session from it.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::mcp::Tool;
use crate::sessions::{AppEvent, Emitter};
use crate::store::{Session, Store, guard};
use crate::{intake, worktree};

/// The tool's name in the CLI's hook inputs: `mcp__<server>__<tool>`.
pub const PERMISSION_NAME: &str = "mcp__agent-studio__stage_session";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedSession {
    pub id: String,
    pub repo_id: String,
    /// The backlog task it's for.
    pub task_id: Option<i64>,
    pub title: String,
    pub branch_name: String,
    pub first_message: String,
    pub created_at: String,
}

/// The fields supplied when staging a session.
pub struct NewStaged<'a> {
    pub repo_id: &'a str,
    pub task_id: Option<i64>,
    pub title: &'a str,
    pub branch_name: &'a str,
    pub first_message: &'a str,
}

/// The event for a change to a repository's staged sessions, with the title of the one
/// that's new, if any: only a new one notifies the user (notify.rs).
fn changed(repo_id: &str, added: Option<&str>) -> AppEvent {
    AppEvent { name: "staged-changed", payload: json!({ "repoId": repo_id, "added": added }) }
}

/// Drops a staged session. One that's already gone is fine.
pub fn dismiss(store: &Mutex<Store>, emit: &Emitter, id: &str) -> AppResult<()> {
    let removed = guard(store)?.delete_staged(id)?;
    if let Some(s) = removed {
        emit(changed(&s.repo_id, None));
    }
    Ok(())
}

/// Creates a session with `create`, then drops the staged session it came from, if any.
/// A failed create keeps it, so the user can try again.
pub fn consume(
    store: &Mutex<Store>,
    emit: &Emitter,
    staged_id: Option<&str>,
    create: impl FnOnce() -> AppResult<Session>,
) -> AppResult<Session> {
    let session = create()?;
    // The session exists by now, so a failure here isn't the create's: the card stays, and
    // the user can dismiss it.
    if let Some(id) = staged_id
        && let Err(e) = dismiss(store, emit, id)
    {
        eprintln!("could not drop the staged session {id}: {e}");
    }
    Ok(session)
}

/// What the project manager asks for, trimmed.
#[derive(Debug, PartialEq)]
struct Request {
    title: String,
    branch_name: String,
    task_id: Option<i64>,
    notes: Option<String>,
}

/// Reads the tool's arguments. The errors are for the agent.
fn parse(args: &Value) -> AppResult<Request> {
    let invalid = |m: String| AppError::Invalid(m);
    let text = |name: &str| match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
        Some(_) => Err(invalid(format!("{name} must be a string"))),
    };
    let required = |name: &str| text(name)?.ok_or_else(|| invalid(format!("{name} is required")));
    let task_id = match args.get("taskId") {
        None | Some(Value::Null) => None,
        Some(id) => Some(
            id.as_i64()
                .filter(|id| *id > 0)
                .ok_or_else(|| invalid("taskId must be the backlog task's number".into()))?,
        ),
    };
    // The title may go on the first message's opening line, so it's kept to one.
    let title = required("title")?.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(Request { title, branch_name: required("branchName")?, task_id, notes: text("notes")? })
}

/// Checks the request as creating the session would, and saves it. Nothing is stored if
/// the branch can't be created or the first message is too long. Returns it, and whether
/// it's new rather than an update.
fn stage(store: &Mutex<Store>, repo_id: &str, request: &Request) -> AppResult<(StagedSession, bool)> {
    let repo = guard(store)?.get_repository(repo_id)?;
    let subject = request.task_id.map_or_else(|| request.title.clone(), intake::task_subject);
    let first_message = intake::first_message(&subject, request.notes.as_deref().unwrap_or(""));
    intake::check_first_message(&first_message)?;
    // Runs git, so the store isn't held.
    let plan = worktree::plan(
        Path::new(&repo.path),
        repo.worktree_root.as_deref().map(Path::new),
        &request.branch_name,
        &repo.default_base,
    )?;
    guard(store)?.save_staged(&NewStaged {
        repo_id,
        task_id: request.task_id,
        title: &request.title,
        branch_name: &plan.branch_name,
        first_message: &first_message,
    })
}

/// The tool, for the repository's project manager. Its description has to be enough to
/// use it well: a resumed conversation keeps the system prompt it started with.
pub fn tool(store: Arc<Mutex<Store>>, emit: Emitter, repo_id: &str) -> Tool {
    let repo_id = repo_id.to_string();
    Tool {
        name: "stage_session",
        description: "Stage a feature session in Agent Studio for the user to review. This does not \
            start anything: it adds a card to the repository's dashboard, and the user edits it and \
            creates the session, or dismisses it, when they choose. Use it when the user asks you to \
            start, stage or set up work on a feature or backlog task. Call it once per session; calling \
            it again for the same task, or the same branch without a task, updates what's staged. You \
            won't be told what the user does with it.",
        input_schema: json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "What the session is for, in a few words. For a backlog task, the task's title."
                },
                "branchName": {
                    "type": "string",
                    "description": "The new git branch: lowercase kebab-case, prefixed feat/ for new behavior or \
                        fix/ for a bug, then the task number if there is one. Example: feat/12-export-reviews."
                },
                "taskId": {
                    "type": "integer",
                    "description": "The backlog task's number, when the session is for one."
                },
                "notes": {
                    "type": "string",
                    "description": "What the session's agent should know before it plans the work: where to begin, \
                        what was decided, what to settle with the user first. It reads the backlog task itself, so \
                        don't repeat it. Without a task, describe the work here."
                }
            },
            "required": ["title", "branchName"],
            "additionalProperties": false
        }),
        call: Box::new(move |args| {
            let (staged, added) = parse(args)
                .and_then(|request| stage(&store, &repo_id, &request))
                .map_err(|e| format!("Nothing was staged: {e}"))?;
            emit(changed(&repo_id, added.then_some(staged.title.as_str())));
            Ok(format!(
                "Staged \"{}\" on {}. It hasn't started: it waits in Agent Studio for the user to create the session \
                 or dismiss it.",
                staged.title, staged.branch_name
            ))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{self, test_support::temp_repo};

    /// A store with the repository in `dir` registered, and the tool for it.
    fn setup(dir: &Path) -> (Arc<Mutex<Store>>, String, Tool, Arc<Mutex<Vec<AppEvent>>>) {
        let store = Store::open_in_memory().unwrap();
        let repo = store.insert_repository(&dir.display().to_string(), "r", "main").unwrap();
        let store = Arc::new(Mutex::new(store));
        let events: Arc<Mutex<Vec<AppEvent>>> = Arc::default();
        let sink = events.clone();
        let tool = tool(store.clone(), Arc::new(move |e| sink.lock().unwrap().push(e)), &repo.id);
        (store, repo.id, tool, events)
    }

    fn list(store: &Mutex<Store>) -> Vec<StagedSession> {
        store.lock().unwrap().list_staged(None).unwrap()
    }

    #[test]
    fn the_permission_name_matches_the_served_tool() {
        assert_eq!(PERMISSION_NAME, format!("mcp__{}__{}", crate::mcp::SERVER_NAME, setup(Path::new("C:/nowhere")).2.name));
    }

    #[test]
    fn arguments_are_trimmed_and_the_optional_ones_may_be_missing() {
        let full = json!({ "title": " Dark\n mode ", "branchName": "feat/7-dark-mode", "taskId": 7, "notes": "a\nb\n" });
        assert_eq!(
            parse(&full).unwrap(),
            Request {
                title: "Dark mode".into(),
                branch_name: "feat/7-dark-mode".into(),
                task_id: Some(7),
                notes: Some("a\nb".into()),
            }
        );
        let least = parse(&json!({ "title": "t", "branchName": "b", "taskId": null, "notes": " " })).unwrap();
        assert_eq!((least.task_id, least.notes), (None, None));
    }

    #[test]
    fn a_bad_argument_is_named() {
        let problem = |args: Value| parse(&args).unwrap_err().to_string();
        assert!(problem(Value::Null).contains("title is required"));
        assert!(problem(json!({ "title": "t", "branchName": " " })).contains("branchName is required"));
        assert!(problem(json!({ "title": 3, "branchName": "b" })).contains("title must be a string"));
        for id in [json!("7"), json!(0), json!(1.5)] {
            let args = json!({ "title": "t", "branchName": "b", "taskId": id });
            assert!(problem(args).contains("taskId must be"));
        }
    }

    #[test]
    fn a_call_stores_the_session_and_reports_the_change() {
        let dir = temp_repo("main");
        let (store, repo_id, tool, events) = setup(dir.path());
        let reply = (tool.call)(&json!({
            "title": "Dark mode", "branchName": "feat/7-dark-mode", "taskId": 7, "notes": "Begin with style.css."
        }));
        let reply = reply.unwrap();
        assert!(reply.contains("feat/7-dark-mode") && reply.contains("hasn't started"), "{reply}");
        (tool.call)(&json!({ "title": "Tidy the sidebar", "branchName": "fix/sidebar" })).unwrap();

        let staged = list(&store);
        let shown: Vec<_> = staged.iter().map(|s| (s.title.as_str(), s.task_id, s.first_message.as_str())).collect();
        assert_eq!(
            shown,
            [
                ("Dark mode", Some(7), "/agent-studio:plan #7\n\nBegin with style.css."),
                ("Tidy the sidebar", None, "/agent-studio:plan Tidy the sidebar"),
            ]
        );
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].name, "staged-changed");
        assert_eq!(events[0].payload, json!({ "repoId": repo_id, "added": "Dark mode" }));
        assert!(git::run(dir.path(), &["branch", "--list", "feat/*", "fix/*"]).unwrap().is_empty(), "no branch is made");
    }

    #[test]
    fn staging_the_same_work_again_updates_it_in_place() {
        let dir = temp_repo("main");
        let (store, _, tool, events) = setup(dir.path());
        let stage = |args: Value| (tool.call)(&args);
        stage(json!({ "title": "A", "branchName": "feat/7-a", "taskId": 7 })).unwrap();
        stage(json!({ "title": "B", "branchName": "feat/b" })).unwrap();
        let before = list(&store);

        stage(json!({ "title": "A2", "branchName": "feat/7-a2", "taskId": 7 })).unwrap();
        stage(json!({ "title": "B2", "branchName": "feat/b", "notes": "n" })).unwrap();
        let after = list(&store);
        let ids = |l: &[StagedSession]| l.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&after), ids(&before));
        assert_eq!((after[0].title.as_str(), after[0].branch_name.as_str()), ("A2", "feat/7-a2"));
        assert_eq!(after[1].first_message, "/agent-studio:plan B2\n\nn");
        let added: Vec<_> = events.lock().unwrap().iter().map(|e| e.payload["added"].clone()).collect();
        assert_eq!(added, [json!("A"), json!("B"), Value::Null, Value::Null], "only new ones are announced");

        // Other work can't take a staged branch.
        let err = stage(json!({ "title": "C", "branchName": "feat/b", "taskId": 8 })).unwrap_err();
        assert!(err.contains("already used by the staged session \"B2\""), "{err}");
        assert_eq!(list(&store), after);
    }

    #[test]
    fn a_refused_request_stores_nothing() {
        let dir = temp_repo("main");
        git::run(dir.path(), &["branch", "feat/taken"]).unwrap();
        let (store, _, tool, events) = setup(dir.path());
        let long = "x".repeat(intake::MAX_FIRST_MESSAGE);
        for (args, why) in [
            (json!({ "branchName": "feat/x" }), "title is required"),
            (json!({ "title": "t", "branchName": "feat..x" }), "not a valid branch name"),
            (json!({ "title": "t", "branchName": "feat/taken" }), "already exists"),
            (json!({ "title": "t", "branchName": "feat/x", "notes": long }), "too long"),
        ] {
            let err = (tool.call)(&args).unwrap_err();
            assert!(err.starts_with("Nothing was staged") && err.contains(why), "{err}");
        }
        assert!(list(&store).is_empty());
        assert!(events.lock().unwrap().is_empty());
    }

    #[test]
    fn creating_the_session_drops_the_staged_one_and_a_failed_create_keeps_it() {
        let dir = temp_repo("main");
        let (store, repo_id, tool, _) = setup(dir.path());
        for branch in ["feat/a", "feat/b"] {
            (tool.call)(&json!({ "title": branch, "branchName": branch })).unwrap();
        }
        let staged = list(&store);
        let events: Arc<Mutex<Vec<AppEvent>>> = Arc::default();
        let sink = events.clone();
        let emit: Emitter = Arc::new(move |e| sink.lock().unwrap().push(e));
        let create = |id: Option<&str>, branch: &str| {
            consume(&store, &emit, id, || {
                crate::commands::create_session_impl(&store, &repo_id, branch, None, None, None, Some("Go"))
            })
        };

        assert!(create(Some(&staged[0].id), "not..valid").is_err());
        assert_eq!(list(&store), staged);
        assert!(events.lock().unwrap().is_empty());

        // The user may have renamed the branch in the form.
        assert_eq!(create(Some(&staged[0].id), "feat/renamed").unwrap().branch_name, "feat/renamed");
        assert_eq!(list(&store), staged[1..]);
        assert_eq!(events.lock().unwrap().len(), 1);

        create(None, "feat/unrelated").unwrap();
        assert_eq!(list(&store), staged[1..]);
    }

    #[test]
    fn staged_sessions_go_when_dismissed_or_with_their_repository() {
        let dir = temp_repo("main");
        let (store, repo_id, tool, _) = setup(dir.path());
        for branch in ["feat/a", "feat/b"] {
            (tool.call)(&json!({ "title": branch, "branchName": branch })).unwrap();
        }
        let store = store.lock().unwrap();
        let other = store.insert_repository("C:/other", "o", "main").unwrap();
        assert!(store.list_staged(Some(&other.id)).unwrap().is_empty());
        let staged = store.list_staged(Some(&repo_id)).unwrap();
        assert_eq!(store.delete_staged(&staged[0].id).unwrap().as_ref(), Some(&staged[0]));
        assert_eq!(store.delete_staged(&staged[0].id).unwrap(), None, "already gone");
        assert_eq!(store.list_staged(None).unwrap(), staged[1..]);

        store.delete_repository(&repo_id).unwrap();
        assert!(store.list_staged(None).unwrap().is_empty());
    }
}
