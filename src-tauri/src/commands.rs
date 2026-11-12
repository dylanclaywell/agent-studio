//! Tauri commands. Each is a thin wrapper over a plain function that tests can call
//! without a running app.

use std::path::Path;
use std::sync::Mutex;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::git;
use crate::store::{Repository, Store};

pub type StoreState = Mutex<Store>;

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

#[tauri::command]
pub fn add_repository(store: State<'_, StoreState>, path: String) -> AppResult<Repository> {
    let store = lock(&store)?;
    add_repository_impl(&store, Path::new(&path))
}

#[tauri::command]
pub fn list_repositories(store: State<'_, StoreState>) -> AppResult<Vec<Repository>> {
    lock(&store)?.list_repositories()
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
}
