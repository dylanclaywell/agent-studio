//! SQLite persistence for app state.
//!
//! The database lives in the app data directory, never in a user's repository.
//! Schema changes are appended to `MIGRATIONS`; `PRAGMA user_version` records how
//! many have been applied. Never edit a migration that has shipped; add a new one.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::{AppError, AppResult};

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
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub id: String,
    pub path: String,
    pub name: String,
    pub default_base: String,
    pub worktree_root: Option<String>,
    pub default_permission_mode: Option<String>,
    pub created_at: String,
}

pub struct Store {
    conn: Connection,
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
                "SELECT id, path, name, default_base, worktree_root, default_permission_mode, created_at
                 FROM repositories WHERE id = ?1",
                [id],
                row_to_repository,
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid(format!("no repository with id {id}")))
    }

    pub fn list_repositories(&self) -> AppResult<Vec<Repository>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, name, default_base, worktree_root, default_permission_mode, created_at
             FROM repositories ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], row_to_repository)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn duplicate_path_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        store.insert_repository("C:\\a", "a", "main").unwrap();
        let err = store.insert_repository("C:\\a", "a", "main").unwrap_err();
        assert!(matches!(err, AppError::Invalid(_)), "got {err:?}");
    }
}
