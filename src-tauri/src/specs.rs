//! Spec files: the markdown plans a planning skill writes into a session's worktree, in
//! `.claude/specs/` (gitignored, so each lives and dies with its worktree). The Plan
//! view lists and reads them. Only files directly in that folder can be read.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Where specs live, relative to the worktree.
pub const SPECS_DIR: &str = ".claude/specs";

/// Larger files aren't plans; refuse rather than load them into the UI.
const MAX_SPEC_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecFile {
    /// The file name, e.g. `retry-sync.md`; what `read_spec` takes.
    pub name: String,
    /// Last modified, in milliseconds since the Unix epoch.
    pub modified_ms: u64,
    pub size: u64,
}

fn specs_dir(worktree: &Path) -> PathBuf {
    worktree.join(SPECS_DIR)
}

/// The markdown files in the worktree's specs folder, most recently modified first.
/// An absent folder means no specs.
pub fn list_specs(worktree: &Path) -> AppResult<Vec<SpecFile>> {
    let entries = match std::fs::read_dir(specs_dir(worktree)) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut specs = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata()?;
        if !meta.is_file() || !is_markdown(&name) {
            continue;
        }
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        specs.push(SpecFile {
            name,
            modified_ms,
            size: meta.len(),
        });
    }
    specs.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then(a.name.cmp(&b.name)));
    Ok(specs)
}

/// Reads one spec by file name. Refuses anything that isn't a markdown file directly
/// in the specs folder: other paths, `..`, and links that lead out of it.
pub fn read_spec(worktree: &Path, name: &str) -> AppResult<String> {
    let invalid = || AppError::Invalid(format!("\"{name}\" isn't a spec file"));
    let plain_name = !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && name != "."
        && name != "..";
    if !plain_name || !is_markdown(name) {
        return Err(invalid());
    }
    let dir = specs_dir(worktree).canonicalize().map_err(|_| invalid())?;
    let path = dir.join(name).canonicalize().map_err(|_| invalid())?;
    if path.parent() != Some(dir.as_path()) {
        return Err(invalid());
    }
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() {
        return Err(invalid());
    }
    if meta.len() > MAX_SPEC_BYTES {
        return Err(AppError::Invalid(format!(
            "{name} is too large to show ({} KB)",
            meta.len() / 1024
        )));
    }
    let bytes = std::fs::read(&path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_markdown(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn worktree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(SPECS_DIR)).unwrap();
        dir
    }

    fn write(dir: &Path, rel: &str, text: &str, age_secs: u64) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age_secs)).unwrap();
    }

    #[test]
    fn lists_markdown_specs_newest_first() {
        let w = worktree();
        write(w.path(), ".claude/specs/old.md", "# old", 100);
        write(w.path(), ".claude/specs/NEW.MD", "# new", 1);
        write(w.path(), ".claude/specs/notes.txt", "not a spec", 0);
        write(w.path(), ".claude/specs/nested/deep.md", "not listed", 0);
        let names: Vec<_> = list_specs(w.path()).unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["NEW.MD", "old.md"]);
    }

    #[test]
    fn no_specs_folder_means_no_specs() {
        let w = tempfile::tempdir().unwrap();
        assert!(list_specs(w.path()).unwrap().is_empty());
    }

    #[test]
    fn reads_a_spec_by_name() {
        let w = worktree();
        write(w.path(), ".claude/specs/plan.md", "# Plan\n\n1. Slice one\n", 0);
        assert_eq!(read_spec(w.path(), "plan.md").unwrap(), "# Plan\n\n1. Slice one\n");
    }

    #[test]
    fn refuses_anything_outside_the_specs_folder() {
        let w = worktree();
        write(w.path(), "README.md", "outside", 0);
        write(w.path(), ".claude/specs/nested/deep.md", "nested", 0);
        write(w.path(), ".claude/specs/notes.txt", "text", 0);
        for name in [
            "../../README.md",
            "..\\..\\README.md",
            "nested/deep.md",
            "C:\\Windows\\win.ini",
            "notes.txt",
            "missing.md",
            "",
            "..",
        ] {
            assert!(read_spec(w.path(), name).is_err(), "{name} should be refused");
        }
    }

    #[test]
    fn refuses_huge_files() {
        let w = worktree();
        let big = "x".repeat(MAX_SPEC_BYTES as usize + 1);
        write(w.path(), ".claude/specs/big.md", &big, 0);
        assert!(read_spec(w.path(), "big.md").unwrap_err().to_string().contains("too large"));
    }
}
