//! SQLite persistence for app state.
//!
//! The database lives in the app data directory, never in a user's repository.
//! Schema changes are appended to `MIGRATIONS`; `PRAGMA user_version` records how
//! many have been applied. Never edit a migration that has shipped; add a new one.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::attention::{self, AttentionItem, NewItem};
use crate::comments::{Anchor, NewComment, ReviewComment, Side, TextRef, ThreadMessage};
use crate::error::{AppError, AppResult};
use crate::reviews::{Review, SubmittedComment};
use crate::run::{RunCommand, RunConfiguration};
use crate::staged::{NewStaged, StagedSession};

const MIGRATIONS: &[&str] = &[
    // 1: registered repositories
    "CREATE TABLE repositories (
        id                      TEXT PRIMARY KEY,
        path                    TEXT NOT NULL UNIQUE,
        name                    TEXT NOT NULL,
        default_base            TEXT NOT NULL,
        worktree_root           TEXT,
        default_permission_mode TEXT,
        created_at              TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
    );",
    // 2: sessions (one worktree + branch + Claude session each)
    "CREATE TABLE sessions (
        id                TEXT PRIMARY KEY,
        repo_id           TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        title             TEXT NOT NULL,
        branch_name       TEXT NOT NULL,
        base_branch       TEXT NOT NULL,
        worktree_path     TEXT NOT NULL UNIQUE,
        claude_session_id TEXT NOT NULL UNIQUE,
        status            TEXT NOT NULL,
        working_mode      TEXT NOT NULL,
        current_mode      TEXT,
        copied_files      TEXT NOT NULL DEFAULT '[]',
        assigned_port     INTEGER,
        created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
    );
    CREATE INDEX sessions_repo_id ON sessions(repo_id);",
    // 3: session cost, and whether the CLI conversation exists yet (--session-id vs --resume)
    "ALTER TABLE sessions ADD COLUMN cost_usd REAL NOT NULL DEFAULT 0;
    ALTER TABLE sessions ADD COLUMN conversation_started INTEGER NOT NULL DEFAULT 0;",
    // 4: attention items (things waiting on the user)
    "CREATE TABLE attention_items (
        id          TEXT PRIMARY KEY,
        session_id  TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        kind        TEXT NOT NULL,
        priority    INTEGER NOT NULL,
        summary     TEXT NOT NULL,
        payload     TEXT NOT NULL DEFAULT 'null',
        request_id  TEXT,
        created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        resolved_at TEXT
    );
    CREATE INDEX attention_items_open ON attention_items(session_id) WHERE resolved_at IS NULL;",
    // 5: chat history (history.rs): the events a session's chat is rebuilt from
    "CREATE TABLE chat_history (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        name       TEXT NOT NULL,
        payload    TEXT NOT NULL
    );
    CREATE INDEX chat_history_session ON chat_history(session_id, id);",
    // 6: review comments (comments.rs)
    "CREATE TABLE review_comments (
        id             TEXT PRIMARY KEY,
        session_id     TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        review_id      TEXT,
        file_path      TEXT NOT NULL,
        side           TEXT NOT NULL,
        start_line     INTEGER NOT NULL,
        end_line       INTEGER NOT NULL,
        code_snippet   TEXT NOT NULL,
        context_before TEXT NOT NULL,
        context_after  TEXT NOT NULL,
        anchor_ref     TEXT NOT NULL,
        body           TEXT NOT NULL,
        status         TEXT NOT NULL DEFAULT 'draft',
        created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
    );
    CREATE INDEX review_comments_session ON review_comments(session_id);",
    // 7: submitted reviews (reviews.rs); a submitted comment's ID in the message (C1, ...)
    "CREATE TABLE reviews (
        id           TEXT PRIMARY KEY,
        session_id   TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        summary      TEXT,
        submitted_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
    );
    ALTER TABLE review_comments ADD COLUMN label TEXT;",
    // 8: the agent's reply to a submitted comment (reviews.rs)
    "ALTER TABLE review_comments ADD COLUMN reply TEXT;",
    // 9: review threads (reviews.rs): the messages after a comment, the agent's replies
    // included (moved from `reply`); which message carried a comment to the agent, whether
    // the running turn was asked about it, and whether a turn ended without answering it
    "CREATE TABLE comment_messages (
        id         TEXT PRIMARY KEY,
        comment_id TEXT NOT NULL REFERENCES review_comments(id) ON DELETE CASCADE,
        author     TEXT NOT NULL,
        body       TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
    );
    CREATE INDEX comment_messages_comment ON comment_messages(comment_id, created_at);
    INSERT INTO comment_messages (id, comment_id, author, body)
        SELECT lower(hex(randomblob(16))), id, 'agent', reply
        FROM review_comments WHERE reply IS NOT NULL;
    ALTER TABLE review_comments DROP COLUMN reply;
    ALTER TABLE review_comments ADD COLUMN sent_ref TEXT;
    ALTER TABLE review_comments ADD COLUMN in_turn INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE review_comments ADD COLUMN missed_reply INTEGER NOT NULL DEFAULT 0;",
    // 10: the headless chat is gone (its history with it); Claude keeps its own transcripts
    "DROP TABLE chat_history;",
    // 11: a session is a feature (in its own worktree) or a repository's project manager
    // (in the main checkout); at most one project manager per repository
    "ALTER TABLE sessions ADD COLUMN kind TEXT NOT NULL DEFAULT 'feature';
    CREATE UNIQUE INDEX sessions_one_pm ON sessions(repo_id) WHERE kind = 'pm';",
    // 12: the backlog task a feature session was started from, and its first message
    "ALTER TABLE sessions ADD COLUMN task_id INTEGER;
    ALTER TABLE sessions ADD COLUMN first_message TEXT;",
    // 13: a repository's dev commands, started together by the Run button (run.rs)
    "CREATE TABLE run_commands (
        repo_id  TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        name     TEXT NOT NULL,
        folder   TEXT NOT NULL,
        command  TEXT NOT NULL,
        PRIMARY KEY (repo_id, position)
    );",
    // 14: the commit (and path there) whose text a comment was written on, when it was
    // written while viewing part of the changes; NULL for the default text
    "ALTER TABLE review_comments ADD COLUMN text_ref TEXT;
    ALTER TABLE review_comments ADD COLUMN text_path TEXT;",
    // 15: whether a review was an approval; earlier ones weren't recorded and read as reviews
    "ALTER TABLE reviews ADD COLUMN approval INTEGER NOT NULL DEFAULT 0;",
    // 16: the Claude config folder (CLAUDE_CONFIG_DIR) agents run with: app-wide, and a
    // repository's own, which wins; unset means Claude Code's default
    "CREATE TABLE app_settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    ALTER TABLE repositories ADD COLUMN claude_config_dir TEXT;",
    // 17: feature sessions the project manager proposed, until the user creates or
    // dismisses them (staged.rs); no worktree or agent exists for them
    "CREATE TABLE staged_sessions (
        id            TEXT PRIMARY KEY,
        repo_id       TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        task_id       INTEGER,
        title         TEXT NOT NULL,
        branch_name   TEXT NOT NULL,
        first_message TEXT NOT NULL,
        created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        UNIQUE (repo_id, branch_name)
    );
    CREATE UNIQUE INDEX staged_one_per_task ON staged_sessions(repo_id, task_id) WHERE task_id IS NOT NULL;",
    // 18: named run configurations (backlog #45), each owning its run commands; one per
    // repository is the default. A repository's existing commands become its "Dev".
    "CREATE TABLE run_configurations (
        repo_id    TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        position   INTEGER NOT NULL,
        name       TEXT NOT NULL,
        is_default INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (repo_id, position)
    );
    CREATE UNIQUE INDEX run_configurations_one_default ON run_configurations(repo_id) WHERE is_default = 1;
    INSERT INTO run_configurations (repo_id, position, name, is_default)
        SELECT DISTINCT repo_id, 0, 'Dev', 1 FROM run_commands;
    CREATE TABLE run_commands_18 (
        repo_id       TEXT NOT NULL,
        configuration INTEGER NOT NULL,
        position      INTEGER NOT NULL,
        name          TEXT NOT NULL,
        folder        TEXT NOT NULL,
        command       TEXT NOT NULL,
        PRIMARY KEY (repo_id, configuration, position),
        FOREIGN KEY (repo_id, configuration) REFERENCES run_configurations(repo_id, position) ON DELETE CASCADE
    );
    INSERT INTO run_commands_18 (repo_id, configuration, position, name, folder, command)
        SELECT repo_id, 0, position, name, folder, command FROM run_commands;
    DROP TABLE run_commands;
    ALTER TABLE run_commands_18 RENAME TO run_commands;",
];

/// The `app_settings` key of the app-wide Claude config folder.
pub const CLAUDE_CONFIG_DIR_KEY: &str = "claude_config_dir";

const REPOSITORY_COLUMNS: &str =
    "id, path, name, default_base, worktree_root, default_permission_mode, created_at, claude_config_dir";

const STAGED_COLUMNS: &str = "id, repo_id, task_id, title, branch_name, first_message, created_at";

const ATTENTION_COLUMNS: &str =
    "id, session_id, kind, priority, summary, payload, request_id, created_at, resolved_at";

/// Statuses that mean a CLI process was running. No process survives an app restart.
const LIVE_STATUSES: &[&str] = &["PLANNING", "RUNNING", "AWAITING_USER"];

const SESSION_COLUMNS: &str = "id, repo_id, title, branch_name, base_branch, worktree_path,
    claude_session_id, status, working_mode, current_mode, copied_files, assigned_port,
    created_at, updated_at, cost_usd, conversation_started, kind, task_id, first_message";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub id: String,
    pub path: String,
    pub name: String,
    pub default_base: String,
    pub worktree_root: Option<String>,
    pub default_permission_mode: Option<String>,
    /// The Claude config folder for this repository's agents, over the app-wide one.
    pub claude_config_dir: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub repo_id: String,
    pub title: String,
    pub branch_name: String,
    pub base_branch: String,
    pub worktree_path: String,
    pub claude_session_id: String,
    /// One of the `SessionStatus` values in the design doc, e.g. "IDLE".
    pub status: String,
    pub working_mode: String,
    pub current_mode: Option<String>,
    pub copied_files: Vec<String>,
    pub assigned_port: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    /// Total spent on this session's turns, in US dollars.
    pub cost_usd: f64,
    /// The CLI has a conversation for `claude_session_id`, so the next launch resumes it.
    pub conversation_started: bool,
    /// `feature`, in its own worktree, or `pm`, the repository's project manager in its
    /// main checkout (design doc §5.9).
    pub kind: String,
    /// The backlog task the session was started from.
    pub task_id: Option<i64>,
    /// What the agent was started with: the CLI's startup prompt on its first launch.
    pub first_message: Option<String>,
}

/// The fields a caller supplies when recording a new session.
pub struct NewSession<'a> {
    pub repo_id: &'a str,
    pub title: &'a str,
    pub branch_name: &'a str,
    pub base_branch: &'a str,
    pub worktree_path: &'a str,
    pub status: &'a str,
    pub working_mode: &'a str,
    pub copied_files: &'a [String],
}

pub struct Store {
    conn: Connection,
}

/// Locks the shared store. Don't run git while holding it: everything else waits on it.
pub fn guard(store: &Mutex<Store>) -> AppResult<MutexGuard<'_, Store>> {
    store.lock().map_err(|_| AppError::Invalid("store lock poisoned".into()))
}

impl Store {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> AppResult<()> {
        let applied: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(applied as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn insert_repository(
        &self,
        path: &str,
        name: &str,
        default_base: &str,
    ) -> AppResult<Repository> {
        let exists: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM repositories WHERE path = ?1",
                [path],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Err(AppError::Invalid(format!("{path} is already registered")));
        }

        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO repositories (id, path, name, default_base) VALUES (?1, ?2, ?3, ?4)",
            params![id, path, name, default_base],
        )?;
        self.get_repository(&id)
    }

    pub fn get_repository(&self, id: &str) -> AppResult<Repository> {
        self.conn
            .query_row(
                &format!("SELECT {REPOSITORY_COLUMNS} FROM repositories WHERE id = ?1"),
                [id],
                row_to_repository,
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid(format!("no repository with id {id}")))
    }

    pub fn list_repositories(&self) -> AppResult<Vec<Repository>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {REPOSITORY_COLUMNS} FROM repositories ORDER BY name COLLATE NOCASE"
        ))?;
        let rows = stmt.query_map([], row_to_repository)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Refuses removing a repository that still has feature sessions: their worktrees
    /// and branches are on disk, and each is removed with its session first.
    pub fn check_repository_removable(&self, id: &str) -> AppResult<Repository> {
        let repo = self.get_repository(id)?;
        let mut stmt = self.conn.prepare(
            "SELECT title FROM sessions WHERE repo_id = ?1 AND kind = 'feature'
             ORDER BY title COLLATE NOCASE",
        )?;
        let titles: Vec<String> = stmt
            .query_map([id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        if !titles.is_empty() {
            return Err(AppError::Invalid(format!(
                "{} still has sessions; remove them first: {}",
                repo.name,
                titles.join(", ")
            )));
        }
        Ok(repo)
    }

    /// Forgets a repository and, through the schema's cascades, its project manager
    /// session (with that session's attention items and reviews), its run commands and its
    /// staged sessions. Nothing on disk changes. Refused while it has feature sessions.
    pub fn delete_repository(&self, id: &str) -> AppResult<()> {
        self.check_repository_removable(id)?;
        self.conn
            .execute("DELETE FROM repositories WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Sets or clears (`None`) the repository's Claude config folder.
    pub fn set_repository_claude_config_dir(&self, id: &str, dir: Option<&str>) -> AppResult<Repository> {
        self.conn.execute(
            "UPDATE repositories SET claude_config_dir = ?2 WHERE id = ?1",
            params![id, dir],
        )?;
        self.get_repository(id)
    }

    /// An app-wide setting, or `None` when it isn't set.
    pub fn app_setting(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM app_settings WHERE key = ?1", [key], |row| row.get(0))
            .optional()?)
    }

    /// Sets an app-wide setting, or clears it with `None`.
    pub fn set_app_setting(&self, key: &str, value: Option<&str>) -> AppResult<()> {
        match value {
            Some(value) => self.conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?,
            None => self.conn.execute("DELETE FROM app_settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    /// The Claude config folder chosen for a repository's agents: its own, else the
    /// app-wide one. `None` leaves Claude Code to its default.
    pub fn claude_config_dir(&self, repo: &Repository) -> AppResult<Option<String>> {
        match &repo.claude_config_dir {
            Some(dir) => Ok(Some(dir.clone())),
            None => self.app_setting(CLAUDE_CONFIG_DIR_KEY),
        }
    }

    /// The repository's run configurations with their commands, each in the order saved.
    pub fn run_configurations(&self, repo_id: &str) -> AppResult<Vec<RunConfiguration>> {
        let mut stmt = self.conn.prepare(
            "SELECT name, is_default FROM run_configurations WHERE repo_id = ?1 ORDER BY position",
        )?;
        let rows = stmt.query_map([repo_id], |row| {
            Ok(RunConfiguration { name: row.get(0)?, is_default: row.get(1)?, commands: Vec::new() })
        })?;
        let mut configurations: Vec<RunConfiguration> = rows.collect::<Result<_, _>>()?;
        let mut stmt = self.conn.prepare(
            "SELECT configuration, name, folder, command FROM run_commands
             WHERE repo_id = ?1 ORDER BY configuration, position",
        )?;
        let rows = stmt.query_map([repo_id], |row| {
            let at: i64 = row.get(0)?;
            Ok((at, RunCommand { name: row.get(1)?, folder: row.get(2)?, command: row.get(3)? }))
        })?;
        for row in rows {
            let (at, command) = row?;
            if let Some(c) = configurations.get_mut(at as usize) {
                c.commands.push(command);
            }
        }
        Ok(configurations)
    }

    /// Replaces the repository's run configurations and their commands, in that order.
    pub fn set_run_configurations(&mut self, repo_id: &str, configurations: &[RunConfiguration]) -> AppResult<()> {
        self.get_repository(repo_id)?;
        let tx = self.conn.transaction()?;
        // Their commands go with them (ON DELETE CASCADE).
        tx.execute("DELETE FROM run_configurations WHERE repo_id = ?1", [repo_id])?;
        for (i, c) in configurations.iter().enumerate() {
            tx.execute(
                "INSERT INTO run_configurations (repo_id, position, name, is_default) VALUES (?1, ?2, ?3, ?4)",
                params![repo_id, i as i64, c.name, c.is_default],
            )?;
            for (j, command) in c.commands.iter().enumerate() {
                tx.execute(
                    "INSERT INTO run_commands (repo_id, configuration, position, name, folder, command)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![repo_id, i as i64, j as i64, command.name, command.folder, command.command],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Records a session. The id and the Claude session id are generated here.
    pub fn insert_session(&self, s: &NewSession) -> AppResult<Session> {
        self.insert_session_of_kind(s, "feature")
    }

    /// Records a repository's project manager session. A second one for the same
    /// repository is refused.
    pub fn insert_pm_session(&self, s: &NewSession) -> AppResult<Session> {
        self.insert_session_of_kind(s, "pm")
    }

    /// The repository's project manager session, if it has one.
    pub fn pm_session(&self, repo_id: &str) -> AppResult<Option<Session>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE repo_id = ?1 AND kind = 'pm'"),
                [repo_id],
                row_to_session,
            )
            .optional()?)
    }

    fn insert_session_of_kind(&self, s: &NewSession, kind: &str) -> AppResult<Session> {
        let id = uuid::Uuid::new_v4().to_string();
        let claude_session_id = uuid::Uuid::new_v4().to_string();
        let copied = serde_json::to_string(s.copied_files)
            .map_err(|e| AppError::Invalid(format!("could not encode file list: {e}")))?;
        self.conn.execute(
            "INSERT INTO sessions (id, repo_id, title, branch_name, base_branch, worktree_path,
                 claude_session_id, status, working_mode, copied_files, kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                s.repo_id,
                s.title,
                s.branch_name,
                s.base_branch,
                s.worktree_path,
                claude_session_id,
                s.status,
                s.working_mode,
                copied,
                kind
            ],
        )?;
        self.get_session(&id)
    }

    /// Saves a staged session. One already staged for the same task, or on the same branch
    /// when neither has a task, is updated in place: it keeps its id and its position.
    /// Refused when another staged session has the branch. Returns it, and whether it's new.
    pub fn save_staged(&self, s: &NewStaged) -> AppResult<(StagedSession, bool)> {
        let staged = self.list_staged(Some(s.repo_id))?;
        let same = |e: &&StagedSession| match s.task_id {
            Some(_) => e.task_id == s.task_id,
            None => e.task_id.is_none() && e.branch_name == s.branch_name,
        };
        let id = staged.iter().find(same).map(|e| e.id.clone());
        if let Some(other) = staged
            .iter()
            .find(|e| e.branch_name == s.branch_name && Some(&e.id) != id.as_ref())
        {
            return Err(AppError::Invalid(format!(
                "branch \"{}\" is already used by the staged session \"{}\"",
                s.branch_name, other.title
            )));
        }
        let added = id.is_none();
        let id = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let saved = self.conn.query_row(
            &format!(
                "INSERT INTO staged_sessions (id, repo_id, task_id, title, branch_name, first_message)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET title = excluded.title,
                     branch_name = excluded.branch_name, first_message = excluded.first_message
                 RETURNING {STAGED_COLUMNS}"
            ),
            params![id, s.repo_id, s.task_id, s.title, s.branch_name, s.first_message],
            row_to_staged,
        )?;
        Ok((saved, added))
    }

    /// Staged sessions, oldest first; all repositories when `repo_id` is None.
    pub fn list_staged(&self, repo_id: Option<&str>) -> AppResult<Vec<StagedSession>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {STAGED_COLUMNS} FROM staged_sessions
             WHERE ?1 IS NULL OR repo_id = ?1
             ORDER BY created_at, rowid"
        ))?;
        let rows = stmt.query_map([repo_id], row_to_staged)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Forgets a staged session and returns it, or `None` if it was already gone.
    pub fn delete_staged(&self, id: &str) -> AppResult<Option<StagedSession>> {
        Ok(self
            .conn
            .query_row(
                &format!("DELETE FROM staged_sessions WHERE id = ?1 RETURNING {STAGED_COLUMNS}"),
                [id],
                row_to_staged,
            )
            .optional()?)
    }

    /// Records the backlog task a session was started from and its first message.
    pub fn set_session_origin(&self, id: &str, task_id: Option<i64>, first_message: Option<&str>) -> AppResult<Session> {
        self.conn.execute(
            "UPDATE sessions SET task_id = ?2, first_message = ?3 WHERE id = ?1",
            params![id, task_id, first_message],
        )?;
        self.get_session(id)
    }

    pub fn get_session(&self, id: &str) -> AppResult<Session> {
        self.conn
            .query_row(
                &format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE id = ?1"),
                [id],
                row_to_session,
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid(format!("no session with id {id}")))
    }

    /// Sessions, most recently updated first; all repositories when `repo_id` is None.
    pub fn list_sessions(&self, repo_id: Option<&str>) -> AppResult<Vec<Session>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SESSION_COLUMNS} FROM sessions
             WHERE ?1 IS NULL OR repo_id = ?1
             ORDER BY updated_at DESC"
        ))?;
        let rows = stmt.query_map([repo_id], row_to_session)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Records the status and (if given) the CLI's current mode, and bumps `updated_at`.
    pub fn set_session_state(
        &self,
        id: &str,
        status: &str,
        current_mode: Option<&str>,
    ) -> AppResult<()> {
        self.update_session(
            id,
            "status = ?2, current_mode = COALESCE(?3, current_mode)",
            params![id, status, current_mode],
        )
    }

    /// Records a renamed branch. A title that was the old branch name follows it.
    pub fn set_branch_name(&self, id: &str, old: &str, new: &str) -> AppResult<()> {
        self.update_session(
            id,
            "branch_name = ?2, title = CASE WHEN title = ?3 THEN ?2 ELSE title END",
            params![id, new, old],
        )
    }

    pub fn mark_conversation_started(&self, id: &str) -> AppResult<()> {
        self.update_session(id, "conversation_started = 1", params![id])
    }

    /// Points the session at the conversation its terminal switched to (`/clear`,
    /// `/resume`), so the next launch resumes that one. A conversation another session
    /// owns isn't taken over: the session keeps its own, and that session is returned.
    /// Whether the new conversation can be resumed is left to the next launch to check.
    pub fn switch_conversation(&self, id: &str, claude_session_id: &str) -> AppResult<Option<Session>> {
        let owner: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM sessions WHERE claude_session_id = ?1",
                params![claude_session_id],
                |row| row.get(0),
            )
            .optional()?;
        match owner {
            Some(owner) if owner == id => Ok(None),
            Some(owner) => Ok(Some(self.get_session(&owner)?)),
            None => {
                self.update_session(
                    id,
                    "claude_session_id = ?2, conversation_started = 0",
                    params![id, claude_session_id],
                )?;
                Ok(None)
            }
        }
    }

    /// Marks sessions that were live when the app last stopped as `ERROR`, and returns
    /// their ids. Run at startup: their processes are gone, and any permission request
    /// they were waiting on went with them. The next message resumes the conversation.
    pub fn recover_interrupted_sessions(&self) -> AppResult<Vec<String>> {
        let placeholders = vec!["?"; LIVE_STATUSES.len()].join(", ");
        let mut stmt = self.conn.prepare(&format!(
            "UPDATE sessions SET status = 'ERROR',
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE status IN ({placeholders}) RETURNING id"
        ))?;
        let ids = stmt.query_map(rusqlite::params_from_iter(LIVE_STATUSES), |r| r.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    fn update_session(
        &self,
        id: &str,
        set: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> AppResult<()> {
        let changed = self.conn.execute(
            &format!(
                "UPDATE sessions SET {set}, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE id = ?1"
            ),
            params,
        )?;
        if changed == 0 {
            return Err(AppError::Invalid(format!("no session with id {id}")));
        }
        Ok(())
    }

    pub fn delete_session(&self, id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn insert_attention(&self, session_id: &str, item: &NewItem) -> AppResult<AttentionItem> {
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO attention_items (id, session_id, kind, priority, summary, payload, request_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                session_id,
                item.kind,
                attention::priority(item.kind),
                item.summary,
                item.payload.to_string(),
                item.request_id
            ],
        )?;
        self.get_attention(&id)
    }

    pub fn get_attention(&self, id: &str) -> AppResult<AttentionItem> {
        self.conn
            .query_row(
                &format!("SELECT {ATTENTION_COLUMNS} FROM attention_items WHERE id = ?1"),
                [id],
                row_to_attention,
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid(format!("no attention item with id {id}")))
    }

    pub fn insert_comment(
        &self,
        session_id: &str,
        new: &NewComment,
        anchor: &Anchor,
        text_ref: Option<&TextRef>,
        body: &str,
    ) -> AppResult<ReviewComment> {
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO review_comments (id, session_id, file_path, side, start_line, end_line,
                code_snippet, context_before, context_after, anchor_ref, body, text_ref, text_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                id,
                session_id,
                new.file_path,
                new.side.as_str(),
                new.start_line,
                new.end_line,
                anchor.code_snippet,
                anchor.context_before,
                anchor.context_after,
                anchor.anchor_ref,
                body,
                text_ref.map(|r| &r.commit),
                text_ref.map(|r| &r.path)
            ],
        )?;
        self.get_comment(&id)
    }

    pub fn get_comment(&self, id: &str) -> AppResult<ReviewComment> {
        let comment = self
            .conn
            .query_row(
                &format!("SELECT {COMMENT_COLUMNS} FROM review_comments WHERE id = ?1"),
                [id],
                row_to_comment,
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid(format!("no comment with id {id}")))?;
        let mut comments = [comment];
        self.fill_threads(&mut comments, "m.comment_id = ?1", id)?;
        let [comment] = comments;
        Ok(comment)
    }

    /// A session's comments, by file, then position, then age.
    pub fn list_comments(&self, session_id: &str) -> AppResult<Vec<ReviewComment>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COMMENT_COLUMNS} FROM review_comments WHERE session_id = ?1
             ORDER BY file_path, start_line, created_at, rowid"
        ))?;
        let rows = stmt.query_map([session_id], row_to_comment)?;
        let mut comments: Vec<ReviewComment> = rows.collect::<Result<_, _>>()?;
        self.fill_threads(&mut comments, "c.session_id = ?1", session_id)?;
        Ok(comments)
    }

    /// Puts each comment's thread messages on it, oldest first. `filter` picks the
    /// messages (`m`, joined to their comment `c`) by `?1`.
    fn fill_threads(&self, comments: &mut [ReviewComment], filter: &str, value: &str) -> AppResult<()> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT m.comment_id, m.author, m.body, m.created_at
             FROM comment_messages m JOIN review_comments c ON c.id = m.comment_id
             WHERE {filter} ORDER BY m.created_at, m.rowid"
        ))?;
        let rows = stmt.query_map([value], |r| {
            Ok((
                r.get::<_, String>(0)?,
                ThreadMessage { author: r.get(1)?, body: r.get(2)?, created_at: r.get(3)? },
            ))
        })?;
        for row in rows {
            let (comment_id, message) = row?;
            if let Some(c) = comments.iter_mut().find(|c| c.id == comment_id) {
                c.thread.push(message);
            }
        }
        Ok(())
    }

    /// Changes a draft's text; submitted comments can't be edited.
    pub fn update_draft_comment(&self, id: &str, body: &str) -> AppResult<ReviewComment> {
        let changed = self.conn.execute(
            "UPDATE review_comments SET body = ?2 WHERE id = ?1 AND status = 'draft'",
            params![id, body],
        )?;
        if changed == 0 {
            return Err(AppError::Invalid(format!("no draft comment with id {id}")));
        }
        self.get_comment(id)
    }

    /// Deletes a draft; submitted comments stay with their review.
    pub fn delete_draft_comment(&self, id: &str) -> AppResult<()> {
        let changed = self.conn.execute(
            "DELETE FROM review_comments WHERE id = ?1 AND status = 'draft'",
            [id],
        )?;
        if changed == 0 {
            return Err(AppError::Invalid(format!("no draft comment with id {id}")));
        }
        Ok(())
    }

    /// Records a submitted review: each comment gets the review, its label, and the
    /// lines (and anchor) it was sent with, and stops being a draft. All or nothing.
    pub fn insert_review(
        &self,
        session_id: &str,
        summary: Option<&str>,
        approval: bool,
        comments: &[SubmittedComment],
    ) -> AppResult<Review> {
        let id = uuid::Uuid::new_v4().to_string();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO reviews (id, session_id, summary, approval) VALUES (?1, ?2, ?3, ?4)",
            params![id, session_id, summary, approval],
        )?;
        for c in comments {
            let changed = tx.execute(
                "UPDATE review_comments SET review_id = ?2, label = ?3, status = 'submitted',
                    start_line = ?4, end_line = ?5, code_snippet = ?6, context_before = ?7,
                    context_after = ?8, anchor_ref = ?9
                 WHERE id = ?1 AND session_id = ?10 AND status = 'draft'",
                params![
                    c.id,
                    id,
                    c.label,
                    c.start_line,
                    c.end_line,
                    c.anchor.code_snippet,
                    c.anchor.context_before,
                    c.anchor.context_after,
                    c.anchor.anchor_ref,
                    session_id
                ],
            )?;
            if changed == 0 {
                return Err(AppError::Invalid(format!("no draft comment with id {}", c.id)));
            }
        }
        tx.commit()?;
        self.get_review(&id)
    }

    /// Remembers which message carries these comments to the agent (`sent_ref` is its
    /// content hash), so the turn that message starts can be told apart (`mark_in_turn`).
    /// The highest comment ID number (the 3 of C3) the session's reviews have used, or 0.
    pub fn last_label_number(&self, session_id: &str) -> AppResult<u32> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(MAX(CAST(substr(label, 2) AS INTEGER)), 0) FROM review_comments
             WHERE session_id = ?1 AND label IS NOT NULL",
            [session_id],
            |r| r.get(0),
        )?)
    }

    pub fn mark_sent(&self, ids: &[String], sent_ref: &str) -> AppResult<()> {
        for id in ids {
            self.conn.execute(
                "UPDATE review_comments SET sent_ref = ?2 WHERE id = ?1",
                params![id, sent_ref],
            )?;
        }
        Ok(())
    }

    /// A turn began with the message whose hash is `sent_ref`: its comments are now the
    /// ones the turn should answer. Returns how many.
    pub fn mark_in_turn(&self, session_id: &str, sent_ref: &str) -> AppResult<usize> {
        Ok(self.conn.execute(
            "UPDATE review_comments SET in_turn = 1 WHERE session_id = ?1 AND sent_ref = ?2",
            params![session_id, sent_ref],
        )?)
    }

    /// The comment a reply labelled `label` (C1, ...) answers. Labels restart with each
    /// review, so this prefers a comment the turn was asked about, then one still waiting
    /// for a reply, then the newest review's. Resolved and draft comments aren't answered.
    pub fn reply_target(&self, session_id: &str, label: &str) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT c.id FROM review_comments c LEFT JOIN reviews r ON r.id = c.review_id
                 WHERE c.session_id = ?1 AND c.label = ?2 AND c.status IN ('submitted', 'addressed')
                 ORDER BY c.in_turn DESC, c.status = 'submitted' DESC, r.submitted_at DESC, r.rowid DESC
                 LIMIT 1",
                params![session_id, label],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Adds a message to a comment's thread; `author` is `user` or `agent`. An agent's
    /// message answers the comment; a user's asks it again.
    pub fn add_thread_message(&self, comment_id: &str, author: &str, body: &str) -> AppResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO comment_messages (id, comment_id, author, body) VALUES (?1, ?2, ?3, ?4)",
            params![uuid::Uuid::new_v4().to_string(), comment_id, author, body],
        )?;
        let status = if author == "agent" { "addressed" } else { "submitted" };
        tx.execute(
            "UPDATE review_comments SET status = ?2, missed_reply = 0 WHERE id = ?1",
            params![comment_id, status],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Adds the agent's replies (comment ID, body) to their threads, all or none. The
    /// comments stay as they are until the turn ends (`finish_turn`), but a reply clears a
    /// missed one's mark.
    pub fn add_agent_replies(&self, replies: &[(String, String)]) -> AppResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (comment_id, body) in replies {
            tx.execute(
                "INSERT INTO comment_messages (id, comment_id, author, body) VALUES (?1, ?2, 'agent', ?3)",
                params![uuid::Uuid::new_v4().to_string(), comment_id, body],
            )?;
            tx.execute("UPDATE review_comments SET missed_reply = 0 WHERE id = ?1", [comment_id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A turn ended: comments waiting for a reply that the agent has since answered
    /// (`add_agent_replies`) are addressed, and the ones the turn was asked about and
    /// didn't answer are marked as missed, so their threads don't wait for ever. Returns
    /// how many were missed.
    pub fn finish_turn(&self, session_id: &str) -> AppResult<usize> {
        self.conn.execute(
            "UPDATE review_comments SET status = 'addressed'
             WHERE session_id = ?1 AND status = 'submitted'
               AND (SELECT author FROM comment_messages m WHERE m.comment_id = review_comments.id
                    ORDER BY m.created_at DESC, m.rowid DESC LIMIT 1) = 'agent'",
            [session_id],
        )?;
        let missed = self.conn.execute(
            "UPDATE review_comments SET missed_reply = 1
             WHERE session_id = ?1 AND in_turn = 1 AND status = 'submitted'",
            [session_id],
        )?;
        self.conn.execute(
            "UPDATE review_comments SET in_turn = 0 WHERE session_id = ?1 AND in_turn = 1",
            [session_id],
        )?;
        Ok(missed)
    }

    /// Marks a submitted or addressed comment resolved.
    pub fn resolve_comment(&self, id: &str) -> AppResult<ReviewComment> {
        let changed = self.conn.execute(
            "UPDATE review_comments SET status = 'resolved'
             WHERE id = ?1 AND status IN ('submitted', 'addressed')",
            [id],
        )?;
        if changed == 0 {
            return Err(AppError::Invalid(format!("no submitted comment with id {id}")));
        }
        self.get_comment(id)
    }

    /// Opens a resolved comment again: addressed if the agent has replied in its thread,
    /// else submitted (waiting for a reply).
    pub fn reopen_comment(&self, id: &str) -> AppResult<ReviewComment> {
        let changed = self.conn.execute(
            "UPDATE review_comments SET status = CASE
                 WHEN EXISTS (SELECT 1 FROM comment_messages WHERE comment_id = ?1 AND author = 'agent')
                 THEN 'addressed' ELSE 'submitted' END
             WHERE id = ?1 AND status = 'resolved'",
            [id],
        )?;
        if changed == 0 {
            return Err(AppError::Invalid(format!("no resolved comment with id {id}")));
        }
        self.get_comment(id)
    }

    /// The session's reviews and approvals, oldest first.
    pub fn list_reviews(&self, session_id: &str) -> AppResult<Vec<Review>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM reviews WHERE session_id = ?1 ORDER BY submitted_at, rowid")?;
        let ids: Vec<String> = stmt.query_map([session_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        ids.iter().map(|id| self.get_review(id)).collect()
    }

    pub fn get_review(&self, id: &str) -> AppResult<Review> {
        let (session_id, summary, approval, submitted_at) = self
            .conn
            .query_row(
                "SELECT session_id, summary, approval, submitted_at FROM reviews WHERE id = ?1",
                [id],
                |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid(format!("no review with id {id}")))?;
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM review_comments WHERE review_id = ?1 ORDER BY CAST(substr(label, 2) AS INTEGER)")?;
        let comment_ids = stmt.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(Review { id: id.to_string(), session_id, summary, approval, comment_ids, submitted_at })
    }

    /// Open items across all sessions, most urgent first, then oldest first.
    pub fn open_attention(&self) -> AppResult<Vec<AttentionItem>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {ATTENTION_COLUMNS} FROM attention_items WHERE resolved_at IS NULL
             ORDER BY priority, created_at, rowid"
        ))?;
        let rows = stmt.query_map([], row_to_attention)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn open_attention_of_kind(
        &self,
        session_id: &str,
        kind: &str,
    ) -> AppResult<Option<AttentionItem>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {ATTENTION_COLUMNS} FROM attention_items
                     WHERE session_id = ?1 AND kind = ?2 AND resolved_at IS NULL"
                ),
                [session_id, kind],
                row_to_attention,
            )
            .optional()?)
    }

    pub fn resolve_attention_for_request(
        &self,
        session_id: &str,
        request_id: &str,
    ) -> AppResult<Vec<AttentionItem>> {
        self.resolve_attention_where("session_id = ?1 AND request_id = ?2", params![
            session_id, request_id
        ])
    }

    pub fn resolve_attention_of_kinds(
        &self,
        session_id: &str,
        kinds: &[&str],
    ) -> AppResult<Vec<AttentionItem>> {
        let kinds = serde_json::to_string(kinds).unwrap_or_default();
        self.resolve_attention_where(
            "session_id = ?1 AND kind IN (SELECT value FROM json_each(?2))",
            params![session_id, kinds],
        )
    }

    pub fn resolve_all_attention_of_kinds(&self, kinds: &[&str]) -> AppResult<Vec<AttentionItem>> {
        let kinds = serde_json::to_string(kinds).unwrap_or_default();
        self.resolve_attention_where("kind IN (SELECT value FROM json_each(?1))", params![kinds])
    }

    /// Resolves the open items matching `filter`, and returns them as resolved.
    fn resolve_attention_where(
        &self,
        filter: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> AppResult<Vec<AttentionItem>> {
        let mut stmt = self.conn.prepare(&format!(
            "UPDATE attention_items SET resolved_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE resolved_at IS NULL AND {filter} RETURNING {ATTENTION_COLUMNS}"
        ))?;
        let rows = stmt.query_map(params, row_to_attention)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

const COMMENT_COLUMNS: &str = "id, session_id, review_id, file_path, side, start_line, end_line,
    code_snippet, context_before, context_after, anchor_ref, body, status, created_at, label, missed_reply,
    text_ref, text_path";

fn row_to_comment(row: &rusqlite::Row) -> rusqlite::Result<ReviewComment> {
    let side: String = row.get(4)?;
    Ok(ReviewComment {
        id: row.get(0)?,
        session_id: row.get(1)?,
        review_id: row.get(2)?,
        file_path: row.get(3)?,
        side: Side::parse(&side),
        start_line: row.get(5)?,
        end_line: row.get(6)?,
        code_snippet: row.get(7)?,
        context_before: row.get(8)?,
        context_after: row.get(9)?,
        anchor_ref: row.get(10)?,
        body: row.get(11)?,
        status: row.get(12)?,
        outdated: false,
        created_at: row.get(13)?,
        label: row.get(14)?,
        missed_reply: row.get(15)?,
        thread: Vec::new(),
        text_ref: match (row.get::<_, Option<String>>(16)?, row.get::<_, Option<String>>(17)?) {
            (Some(commit), Some(path)) => Some(TextRef { commit, path }),
            _ => None,
        },
        view_lines: None,
    })
}

fn row_to_attention(row: &rusqlite::Row) -> rusqlite::Result<AttentionItem> {
    let payload: String = row.get(5)?;
    Ok(AttentionItem {
        id: row.get(0)?,
        session_id: row.get(1)?,
        kind: row.get(2)?,
        priority: row.get(3)?,
        summary: row.get(4)?,
        // Written by insert_attention from a Value, so it parses; fall back rather than fail.
        payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
        request_id: row.get(6)?,
        created_at: row.get(7)?,
        resolved_at: row.get(8)?,
    })
}

fn row_to_session(row: &rusqlite::Row) -> rusqlite::Result<Session> {
    let copied: String = row.get(10)?;
    Ok(Session {
        id: row.get(0)?,
        repo_id: row.get(1)?,
        title: row.get(2)?,
        branch_name: row.get(3)?,
        base_branch: row.get(4)?,
        worktree_path: row.get(5)?,
        claude_session_id: row.get(6)?,
        status: row.get(7)?,
        working_mode: row.get(8)?,
        current_mode: row.get(9)?,
        copied_files: serde_json::from_str(&copied).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(10, rusqlite::types::Type::Text, e.into())
        })?,
        assigned_port: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
        cost_usd: row.get(14)?,
        conversation_started: row.get(15)?,
        kind: row.get(16)?,
        task_id: row.get(17)?,
        first_message: row.get(18)?,
    })
}

fn row_to_repository(row: &rusqlite::Row) -> rusqlite::Result<Repository> {
    Ok(Repository {
        id: row.get(0)?,
        path: row.get(1)?,
        name: row.get(2)?,
        default_base: row.get(3)?,
        worktree_root: row.get(4)?,
        default_permission_mode: row.get(5)?,
        created_at: row.get(6)?,
        claude_config_dir: row.get(7)?,
    })
}

fn row_to_staged(row: &rusqlite::Row) -> rusqlite::Result<StagedSession> {
    Ok(StagedSession {
        id: row.get(0)?,
        repo_id: row.get(1)?,
        task_id: row.get(2)?,
        title: row.get(3)?,
        branch_name: row.get(4)?,
        first_message: row.get(5)?,
        created_at: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repositorys_claude_config_dir_wins_over_the_app_wide_one() {
        let store = Store::open_in_memory().unwrap();
        let repo = store.insert_repository("C:\\r", "r", "main").unwrap();
        assert_eq!(repo.claude_config_dir, None);
        assert_eq!(store.claude_config_dir(&repo).unwrap(), None, "nothing set: the default");

        store.set_app_setting(CLAUDE_CONFIG_DIR_KEY, Some("C:\\work")).unwrap();
        store.set_app_setting(CLAUDE_CONFIG_DIR_KEY, Some("C:\\work2")).unwrap();
        assert_eq!(store.claude_config_dir(&repo).unwrap().as_deref(), Some("C:\\work2"));

        let repo = store.set_repository_claude_config_dir(&repo.id, Some("C:\\personal")).unwrap();
        assert_eq!(store.list_repositories().unwrap()[0].claude_config_dir.as_deref(), Some("C:\\personal"));
        assert_eq!(store.claude_config_dir(&repo).unwrap().as_deref(), Some("C:\\personal"));

        let repo = store.set_repository_claude_config_dir(&repo.id, None).unwrap();
        store.set_app_setting(CLAUDE_CONFIG_DIR_KEY, None).unwrap();
        assert_eq!(store.claude_config_dir(&repo).unwrap(), None);
    }

    #[test]
    fn migrations_run_once_and_record_the_version() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("nested").join("state.db");

        let store = Store::open(&db).unwrap();
        store.insert_repository("C:\\r", "r", "main").unwrap();
        drop(store);

        // Reopening must not re-run migration 1 (which would fail on CREATE TABLE).
        let store = Store::open(&db).unwrap();
        let version: i64 = store
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
        assert_eq!(store.list_repositories().unwrap().len(), 1);
    }

    /// A database from before migration 3, with a session in it, upgrades in place.
    #[test]
    fn version_2_database_upgrades_with_its_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.execute_batch(MIGRATIONS[1]).unwrap();
            conn.pragma_update(None, "user_version", 2).unwrap();
            conn.execute_batch(
                "INSERT INTO repositories (id, path, name, default_base) VALUES ('r', 'C:\\r', 'r', 'main');
                 INSERT INTO sessions (id, repo_id, title, branch_name, base_branch, worktree_path,
                     claude_session_id, status, working_mode)
                 VALUES ('s', 'r', 't', 'b', 'main', 'C:\\r\\wt', 'c', 'IDLE', 'auto');",
            )
            .unwrap();
        }
        let store = Store::open(&db).unwrap();
        let s = store.get_session("s").unwrap();
        assert_eq!(s.cost_usd, 0.0);
        assert!(!s.conversation_started);
        assert_eq!(s.status, "IDLE");
    }

    /// Replies saved on comments before threads (migration 9) become thread messages.
    #[test]
    fn version_8_replies_move_into_threads() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        {
            let conn = Connection::open(&db).unwrap();
            for sql in &MIGRATIONS[..8] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 8).unwrap();
            conn.execute_batch(
                "INSERT INTO repositories (id, path, name, default_base) VALUES ('r', 'C:\\r', 'r', 'main');
                 INSERT INTO sessions (id, repo_id, title, branch_name, base_branch, worktree_path,
                     claude_session_id, status, working_mode)
                 VALUES ('s', 'r', 't', 'b', 'main', 'C:\\r\\wt', 'c', 'IDLE', 'auto');
                 INSERT INTO review_comments (id, session_id, file_path, side, start_line, end_line,
                     code_snippet, context_before, context_after, anchor_ref, body, status, label, reply)
                 VALUES ('a', 's', 'f', 'modified', 1, 1, 'x', '', '', 'h', 'why?', 'addressed', 'C1', 'Because.'),
                        ('b', 's', 'f', 'modified', 2, 2, 'y', '', '', 'h', 'and?', 'submitted', 'C2', NULL);",
            )
            .unwrap();
        }
        let store = Store::open(&db).unwrap();
        let a = store.get_comment("a").unwrap();
        assert_eq!(a.thread.len(), 1);
        assert_eq!((a.thread[0].author.as_str(), a.thread[0].body.as_str()), ("agent", "Because."));
        assert!(store.get_comment("b").unwrap().thread.is_empty());
        assert!(!a.missed_reply);
    }

    /// Reviews from before approvals were recorded (migration 15) read as reviews.
    #[test]
    fn version_14_reviews_are_not_approvals() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        {
            let conn = Connection::open(&db).unwrap();
            for sql in &MIGRATIONS[..14] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 14).unwrap();
            conn.execute_batch(
                "INSERT INTO repositories (id, path, name, default_base) VALUES ('r', 'C:\\r', 'r', 'main');
                 INSERT INTO sessions (id, repo_id, title, branch_name, base_branch, worktree_path,
                     claude_session_id, status, working_mode)
                 VALUES ('s', 'r', 't', 'b', 'main', 'C:\\r\\wt', 'c', 'IDLE', 'auto');
                 INSERT INTO reviews (id, session_id, summary) VALUES ('v', 's', 'LGTM');",
            )
            .unwrap();
        }
        let store = Store::open(&db).unwrap();
        let review = store.get_review("v").unwrap();
        assert_eq!(review.summary.as_deref(), Some("LGTM"));
        assert!(!review.approval);
    }

    #[test]
    fn insert_and_list_repositories_sorted_by_name() {
        let store = Store::open_in_memory().unwrap();
        store.insert_repository("C:\\b", "beta", "main").unwrap();
        let alpha = store.insert_repository("C:\\a", "Alpha", "master").unwrap();

        assert_eq!(alpha.default_base, "master");
        assert!(!alpha.created_at.is_empty());
        let names: Vec<_> = store
            .list_repositories()
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["Alpha", "beta"]);
    }

    fn new_session<'a>(repo_id: &'a str, path: &'a str, files: &'a [String]) -> NewSession<'a> {
        NewSession {
            repo_id,
            title: "feat/x",
            branch_name: "feat/x",
            base_branch: "main",
            worktree_path: path,
            status: "IDLE",
            working_mode: "auto",
            copied_files: files,
        }
    }

    #[test]
    fn sessions_round_trip_and_filter_by_repository() {
        let store = Store::open_in_memory().unwrap();
        let a = store.insert_repository("C:\\a", "a", "main").unwrap();
        let b = store.insert_repository("C:\\b", "b", "main").unwrap();
        let files = vec![".claude/rules.md".to_string()];

        let s = store
            .insert_session(&new_session(&a.id, "C:\\a\\wt1", &files))
            .unwrap();
        store
            .insert_session(&new_session(&b.id, "C:\\b\\wt1", &[]))
            .unwrap();

        assert_eq!(s.copied_files, files);
        assert_eq!(s.working_mode, "auto");
        assert_ne!(s.id, s.claude_session_id);
        assert_eq!(store.list_sessions(Some(&a.id)).unwrap(), [s.clone()]);
        assert_eq!(store.list_sessions(None).unwrap().len(), 2);

        store.delete_session(&s.id).unwrap();
        assert!(store.list_sessions(Some(&a.id)).unwrap().is_empty());
    }

    #[test]
    fn a_session_follows_its_terminal_to_a_new_conversation_but_not_into_anothers() {
        let store = Store::open_in_memory().unwrap();
        let r = store.insert_repository("C:\\a", "a", "main").unwrap();
        let s = store.insert_session(&new_session(&r.id, "C:\\a\\wt1", &[])).unwrap();
        let other = store.insert_session(&new_session(&r.id, "C:\\a\\wt2", &[])).unwrap();
        store.mark_conversation_started(&s.id).unwrap();

        // Back in its own conversation: nothing changes.
        assert!(store.switch_conversation(&s.id, &s.claude_session_id).unwrap().is_none());
        assert!(store.get_session(&s.id).unwrap().conversation_started);

        // `/clear`: the next launch resumes the new one, if it was ever written.
        assert!(store.switch_conversation(&s.id, "new-conversation").unwrap().is_none());
        let after = store.get_session(&s.id).unwrap();
        assert_eq!(after.claude_session_id, "new-conversation");
        assert!(!after.conversation_started);

        // `/resume` into another session's conversation: it isn't taken over.
        let owner = store.switch_conversation(&s.id, &other.claude_session_id).unwrap();
        assert_eq!(owner.map(|o| o.id), Some(other.id.clone()));
        assert_eq!(store.get_session(&s.id).unwrap().claude_session_id, "new-conversation");
        assert_eq!(store.get_session(&other.id).unwrap(), other);
    }

    #[test]
    fn a_session_records_the_task_and_first_message_it_started_with() {
        let store = Store::open_in_memory().unwrap();
        let r = store.insert_repository("C:\\a", "a", "main").unwrap();
        let s = store.insert_session(&new_session(&r.id, "C:\\a\\wt1", &[])).unwrap();
        assert_eq!((s.task_id, s.first_message.as_deref()), (None, None));

        let s = store.set_session_origin(&s.id, Some(12), Some("Backlog task #12")).unwrap();
        assert_eq!(s.task_id, Some(12));
        assert_eq!(s.first_message.as_deref(), Some("Backlog task #12"));
        assert_eq!(store.get_session(&s.id).unwrap(), s);
    }

    #[test]
    fn session_state_and_conversation_updates() {
        let store = Store::open_in_memory().unwrap();
        let a = store.insert_repository("C:\\a", "a", "main").unwrap();
        let s = store
            .insert_session(&new_session(&a.id, "C:\\a\\wt1", &[]))
            .unwrap();
        assert_eq!(s.cost_usd, 0.0);
        assert!(!s.conversation_started);

        store
            .set_session_state(&s.id, "RUNNING", Some("plan"))
            .unwrap();
        store.set_session_state(&s.id, "IDLE", None).unwrap();
        store.mark_conversation_started(&s.id).unwrap();

        let got = store.get_session(&s.id).unwrap();
        assert_eq!(got.status, "IDLE");
        assert_eq!(
            got.current_mode.as_deref(),
            Some("plan"),
            "None keeps the mode"
        );
        assert!(got.conversation_started);
        assert!(got.updated_at >= s.updated_at);

        assert!(store.set_session_state("missing", "IDLE", None).is_err());
    }

    #[test]
    fn startup_marks_live_sessions_as_errors() {
        let store = Store::open_in_memory().unwrap();
        let a = store.insert_repository("C:\\a", "a", "main").unwrap();
        let mut ids = Vec::new();
        for (i, status) in [
            "RUNNING",
            "PLANNING",
            "AWAITING_USER",
            "IDLE",
            "NEEDS_REVIEW",
        ]
        .iter()
        .enumerate()
        {
            let s = store
                .insert_session(&new_session(&a.id, &format!("C:\\a\\wt{i}"), &[]))
                .unwrap();
            store.set_session_state(&s.id, status, None).unwrap();
            ids.push(s.id);
        }

        let mut recovered = store.recover_interrupted_sessions().unwrap();
        recovered.sort();
        let mut expected = ids[..3].to_vec();
        expected.sort();
        assert_eq!(recovered, expected);

        let status = |id: &str| store.get_session(id).unwrap().status;
        assert!(ids[..3].iter().all(|id| status(id) == "ERROR"));
        assert_eq!(status(&ids[3]), "IDLE");
        assert_eq!(status(&ids[4]), "NEEDS_REVIEW");
        assert!(store.recover_interrupted_sessions().unwrap().is_empty());
    }

    #[test]
    fn session_requires_an_existing_repository() {
        let store = Store::open_in_memory().unwrap();
        assert!(
            store
                .insert_session(&new_session("missing", "C:\\x", &[]))
                .is_err()
        );
    }

    #[test]
    fn duplicate_path_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        store.insert_repository("C:\\a", "a", "main").unwrap();
        let err = store.insert_repository("C:\\a", "a", "main").unwrap_err();
        assert!(matches!(err, AppError::Invalid(_)), "got {err:?}");
    }

    /// Run commands from before configurations (migration 18) become each repository's
    /// default configuration, "Dev", in their order; a repository without any gets none.
    #[test]
    fn version_17_run_commands_become_a_default_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.db");
        {
            let conn = Connection::open(&db).unwrap();
            for sql in &MIGRATIONS[..17] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 17).unwrap();
            conn.execute_batch(
                "INSERT INTO repositories (id, path, name, default_base) VALUES
                     ('r', 'C:\\r', 'r', 'main'), ('s', 'C:\\s', 's', 'main'), ('t', 'C:\\t', 't', 'main');
                 INSERT INTO run_commands (repo_id, position, name, folder, command) VALUES
                     ('r', 1, 'Client', 'web', 'pnpm dev'),
                     ('r', 0, 'API', 'src/Server', 'dotnet watch run'),
                     ('s', 0, 'Docs', '', 'pnpm docs');",
            )
            .unwrap();
        }
        let mut store = Store::open(&db).unwrap();
        let rc = |name: &str, folder: &str, command: &str| RunCommand {
            name: name.into(),
            folder: folder.into(),
            command: command.into(),
        };
        let dev = |commands: Vec<RunCommand>| RunConfiguration { name: "Dev".into(), is_default: true, commands };
        assert_eq!(
            store.run_configurations("r").unwrap(),
            [dev(vec![rc("API", "src/Server", "dotnet watch run"), rc("Client", "web", "pnpm dev")])]
        );
        assert_eq!(store.run_configurations("s").unwrap(), [dev(vec![rc("Docs", "", "pnpm docs")])]);
        assert!(store.run_configurations("t").unwrap().is_empty());
        // The rebuilt table still goes with its repository.
        store.set_run_configurations("t", &[dev(vec![])]).unwrap();
        store.delete_repository("r").unwrap();
        let left: i64 = store.conn.query_row("SELECT COUNT(*) FROM run_commands", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn run_configurations_are_replaced_in_order_and_kept_per_repository() {
        let mut store = Store::open_in_memory().unwrap();
        let a = store.insert_repository("C:\\a", "a", "main").unwrap();
        let b = store.insert_repository("C:\\b", "b", "main").unwrap();
        let rc = |name: &str| RunCommand { name: name.into(), folder: "src".into(), command: "pnpm dev".into() };
        let config = |name: &str, is_default: bool, commands: &[RunCommand]| RunConfiguration {
            name: name.into(),
            is_default,
            commands: commands.to_vec(),
        };
        assert!(store.run_configurations(&a.id).unwrap().is_empty());

        let first = [config("Dev", true, &[rc("API"), rc("Client")]), config("Tests", false, &[rc("Tests")])];
        store.set_run_configurations(&a.id, &first).unwrap();
        store.set_run_configurations(&b.id, &[config("Dev", true, &[rc("Other")])]).unwrap();
        assert_eq!(store.run_configurations(&a.id).unwrap(), first);

        // Reordered, renamed, one left empty: the new set replaces the old one whole.
        let second = [
            config("Unit tests", true, &[rc("Tests")]),
            config("Empty", false, &[]),
            config("Dev", false, &[rc("Client"), rc("API"), rc("Docs")]),
        ];
        store.set_run_configurations(&a.id, &second).unwrap();
        assert_eq!(store.run_configurations(&a.id).unwrap(), second);
        store.set_run_configurations(&a.id, &[]).unwrap();
        assert!(store.run_configurations(&a.id).unwrap().is_empty());
        assert_eq!(store.run_configurations(&b.id).unwrap(), [config("Dev", true, &[rc("Other")])]);

        // Two defaults are refused by the schema too, and leave what was there.
        let two = [config("A", true, &[]), config("B", true, &[])];
        assert!(store.set_run_configurations(&b.id, &two).is_err());
        assert_eq!(store.run_configurations(&b.id).unwrap().len(), 1);
        assert!(store.set_run_configurations("missing", &[config("x", true, &[])]).is_err());
    }

    #[test]
    fn deleting_a_repository_forgets_its_manager_and_commands_but_not_other_repositories() {
        let mut store = Store::open_in_memory().unwrap();
        let a = store.insert_repository("C:\\a", "a", "main").unwrap();
        let b = store.insert_repository("C:\\b", "b", "main").unwrap();
        let dev = RunConfiguration {
            name: "Dev".into(),
            is_default: true,
            commands: vec![RunCommand { name: "API".into(), folder: "src".into(), command: "pnpm dev".into() }],
        };
        let pm_a = store.insert_pm_session(&new_session(&a.id, "C:\\a", &[])).unwrap();
        let pm_b = store.insert_pm_session(&new_session(&b.id, "C:\\b", &[])).unwrap();
        for (repo, pm) in [(&a, &pm_a), (&b, &pm_b)] {
            store.set_run_configurations(&repo.id, &[dev.clone()]).unwrap();
            let item = NewItem {
                kind: attention::kind::QUESTION,
                summary: "waiting".into(),
                payload: serde_json::Value::Null,
                request_id: None,
            };
            store.insert_attention(&pm.id, &item).unwrap();
        }

        store.delete_repository(&a.id).unwrap();

        assert_eq!(store.list_repositories().unwrap(), [b.clone()]);
        assert!(store.get_session(&pm_a.id).is_err());
        assert!(store.run_configurations(&a.id).unwrap().is_empty());
        let open = store.open_attention().unwrap();
        assert_eq!(open.iter().map(|i| &i.session_id).collect::<Vec<_>>(), [&pm_b.id]);
        assert_eq!(store.pm_session(&b.id).unwrap(), Some(pm_b));
        assert_eq!(store.run_configurations(&b.id).unwrap(), [dev]);
        assert!(store.delete_repository(&a.id).is_err(), "already gone");
    }

    #[test]
    fn a_repository_with_feature_sessions_is_not_deleted() {
        let store = Store::open_in_memory().unwrap();
        let r = store.insert_repository("C:\\a", "a", "main").unwrap();
        store.insert_pm_session(&new_session(&r.id, "C:\\a", &[])).unwrap();
        let feature = store
            .insert_session(&NewSession { title: "Login page", ..new_session(&r.id, "C:\\a\\wt1", &[]) })
            .unwrap();

        let err = store.delete_repository(&r.id).unwrap_err();
        assert!(err.to_string().contains("Login page"), "got {err}");
        assert_eq!(store.list_sessions(Some(&r.id)).unwrap().len(), 2);

        store.delete_session(&feature.id).unwrap();
        store.delete_repository(&r.id).unwrap();
        assert!(store.list_repositories().unwrap().is_empty());
    }
}
