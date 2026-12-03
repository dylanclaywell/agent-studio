//! The change set a session is reviewed on (design doc §5.5): everything in the worktree
//! that differs from the merge base with the base branch, committed or not, including
//! untracked files that aren't ignored. Changes made on the base branch since the
//! session branched aren't part of it. Read with the git CLI only.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git;

/// Larger files aren't sent to the diff view.
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    pub base_branch: String,
    /// The commit the change set is measured from.
    pub merge_base: String,
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    /// Repo-relative, forward slashes.
    pub path: String,
    /// The path at the merge base, for renames.
    pub old_path: Option<String>,
    /// `added`, `modified`, `deleted`, `renamed` or `conflicted`.
    pub status: &'static str,
    /// Not yet known to git (new and never staged).
    pub untracked: bool,
    pub binary: bool,
    /// Line counts; None for binary files.
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    /// The text at the merge base; None if the file is new. Line endings are `\n`.
    pub original: Option<String>,
    /// The text in the worktree; None if the file was deleted. Line endings are `\n`.
    pub modified: Option<String>,
    /// Not shown as text (binary or too large); `original` and `modified` are None.
    pub binary: bool,
    pub too_large: bool,
}

/// The session's change set against `base_branch`.
pub fn change_set(worktree: &Path, base_branch: &str) -> AppResult<ChangeSet> {
    let merge_base = git::run(worktree, &["merge-base", base_branch, "HEAD"])?;
    let diff = |kind: &str| {
        git::run_raw(
            worktree,
            &["diff", "--no-ext-diff", "--no-textconv", "-M", "-z", kind, &merge_base],
        )
    };
    let counts = parse_numstat(&diff("--numstat")?);
    let mut files: Vec<ChangedFile> = parse_name_status(&diff("--name-status")?)
        .into_iter()
        .map(|(status, old_path, path)| {
            let (additions, deletions) = counts.get(&path).copied().unwrap_or((None, None));
            ChangedFile {
                binary: additions.is_none() && status != "conflicted",
                path,
                old_path,
                status,
                untracked: false,
                additions,
                deletions,
            }
        })
        .collect();

    let untracked = git::run_raw(worktree, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in split_z(&untracked) {
        let bytes = std::fs::read(worktree.join(&path)).unwrap_or_default();
        let binary = is_binary(&bytes);
        files.push(ChangedFile {
            path,
            old_path: None,
            status: "added",
            untracked: true,
            binary,
            additions: (!binary).then(|| count_lines(&bytes)),
            deletions: (!binary).then_some(0),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ChangeSet {
        base_branch: base_branch.to_string(),
        merge_base,
        files,
    })
}

/// Both sides of one changed file. Only files in the change set can be read.
pub fn file_diff(worktree: &Path, base_branch: &str, path: &str) -> AppResult<FileDiff> {
    let set = change_set(worktree, base_branch)?;
    let file = set
        .files
        .into_iter()
        .find(|f| f.path == path)
        .ok_or_else(|| AppError::Invalid(format!("{path} isn't in the session's changes")))?;

    let original = match file.status {
        "added" => None,
        _ => {
            let old = file.old_path.as_deref().unwrap_or(&file.path);
            Some(git::run_raw(worktree, &["show", &format!("{}:{old}", set.merge_base)])?)
        }
    };
    let modified = match file.status {
        "deleted" => None,
        _ => Some(std::fs::read(worktree.join(&file.path))?),
    };

    let too_large = [&original, &modified]
        .iter()
        .any(|side| side.as_ref().is_some_and(|b| b.len() > MAX_FILE_BYTES));
    let binary = !too_large
        && (file.binary
            || [&original, &modified]
                .iter()
                .any(|side| side.as_ref().is_some_and(|b| is_binary(b))));
    let as_text = |side: Option<Vec<u8>>| {
        if binary || too_large {
            None
        } else {
            side.map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
        }
    };
    Ok(FileDiff {
        path: file.path,
        old_path: file.old_path,
        original: as_text(original),
        modified: as_text(modified),
        binary,
        too_large,
    })
}

fn split_z(out: &[u8]) -> Vec<String> {
    out.split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

/// `git diff --name-status -z`: `X\0path\0`, or `R<score>\0old\0new\0` for renames and
/// copies. Returns (status, old path, path).
fn parse_name_status(out: &[u8]) -> Vec<(&'static str, Option<String>, String)> {
    let parts = split_z(out);
    let mut files = Vec::new();
    let mut i = 0;
    while i + 1 < parts.len() {
        let code = parts[i].chars().next().unwrap_or('M');
        if matches!(code, 'R' | 'C') && i + 2 < parts.len() {
            let status = if code == 'R' { "renamed" } else { "added" };
            let old = (code == 'R').then(|| parts[i + 1].clone());
            files.push((status, old, parts[i + 2].clone()));
            i += 3;
        } else {
            let status = match code {
                'A' => "added",
                'D' => "deleted",
                'U' => "conflicted",
                _ => "modified",
            };
            files.push((status, None, parts[i + 1].clone()));
            i += 2;
        }
    }
    files
}

/// `git diff --numstat -z`: `added\tdeleted\tpath\0`, or `added\tdeleted\t\0old\0new\0`
/// for renames. Binary files show `-` counts (None here). Keyed by the new path.
fn parse_numstat(out: &[u8]) -> HashMap<String, (Option<u64>, Option<u64>)> {
    let parts: Vec<String> = out
        .split(|b| *b == 0)
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    let mut counts = HashMap::new();
    let mut i = 0;
    while i < parts.len() {
        let mut fields = parts[i].splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (fields.next(), fields.next(), fields.next()) else {
            i += 1;
            continue;
        };
        let (path, step) = if path.is_empty() && i + 2 < parts.len() {
            (parts[i + 2].clone(), 3)
        } else {
            (path.to_string(), 1)
        };
        counts.insert(path, (a.parse().ok(), d.parse().ok()));
        i += step;
    }
    counts
}

/// Git's own test: a NUL byte in the first 8000 bytes.
fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

fn count_lines(bytes: &[u8]) -> u64 {
    let newlines = bytes.iter().filter(|b| **b == b'\n').count() as u64;
    if bytes.last().is_some_and(|b| *b != b'\n') {
        newlines + 1
    } else {
        newlines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::{commit_all, temp_repo};
    use std::fs;

    /// A repo on `feat` with one change of each kind against `main`, plus a change made
    /// on `main` after branching that must not show up.
    fn session_repo() -> tempfile::TempDir {
        let repo = temp_repo("main");
        let p = repo.path();
        fs::write(p.join(".gitignore"), "*.log\n").unwrap();
        fs::write(p.join("keep.txt"), "one\ntwo\nthree\n").unwrap();
        fs::write(p.join("gone.txt"), "bye\n").unwrap();
        fs::write(p.join("old-name.txt"), "a\nb\nc\nd\ne\nf\n").unwrap();
        commit_all(p, "base");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();

        // Committed on the branch.
        fs::write(p.join("keep.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        fs::remove_file(p.join("gone.txt")).unwrap();
        git::run(p, &["mv", "old-name.txt", "new-name.txt"]).unwrap();
        commit_all(p, "branch work");
        // Uncommitted.
        fs::write(p.join("staged.txt"), "s\n").unwrap();
        git::run(p, &["add", "staged.txt"]).unwrap();
        fs::write(p.join("untracked.txt"), "u1\nu2").unwrap();
        fs::write(p.join("image.bin"), [0u8, 1, 2, 3]).unwrap();
        fs::write(p.join("debug.log"), "ignored\n").unwrap();

        // On main after branching.
        git::run(p, &["stash", "-u", "-q"]).unwrap();
        git::run(p, &["checkout", "-q", "main"]).unwrap();
        fs::write(p.join("main-only.txt"), "m\n").unwrap();
        commit_all(p, "main moves on");
        git::run(p, &["checkout", "-q", "feat"]).unwrap();
        git::run(p, &["stash", "pop", "-q"]).unwrap();
        repo
    }

    /// (path, status, untracked, additions, deletions)
    type Summary = (String, &'static str, bool, Option<u64>, Option<u64>);

    fn summary(set: &ChangeSet) -> Vec<Summary> {
        set.files
            .iter()
            .map(|f| (f.path.clone(), f.status, f.untracked, f.additions, f.deletions))
            .collect()
    }

    #[test]
    fn change_set_covers_the_branch_work_only() {
        let repo = session_repo();
        let set = change_set(repo.path(), "main").unwrap();
        let s = |p: &str| p.to_string();
        assert_eq!(
            summary(&set),
            vec![
                (s("gone.txt"), "deleted", false, Some(0), Some(1)),
                (s("image.bin"), "added", true, None, None),
                (s("keep.txt"), "modified", false, Some(2), Some(1)),
                (s("new-name.txt"), "renamed", false, Some(0), Some(0)),
                (s("staged.txt"), "added", false, Some(1), Some(0)),
                (s("untracked.txt"), "added", true, Some(2), Some(0)),
            ]
        );
        let renamed = set.files.iter().find(|f| f.path == "new-name.txt").unwrap();
        assert_eq!(renamed.old_path.as_deref(), Some("old-name.txt"));
        assert!(set.files.iter().find(|f| f.path == "image.bin").unwrap().binary);
        assert_eq!(set.base_branch, "main");
        assert_eq!(set.merge_base.len(), 40);
    }

    #[test]
    fn an_untouched_branch_has_no_changes() {
        let repo = temp_repo("main");
        git::run(repo.path(), &["checkout", "-q", "-b", "feat"]).unwrap();
        assert!(change_set(repo.path(), "main").unwrap().files.is_empty());
    }

    #[test]
    fn file_diff_returns_both_sides() {
        let repo = session_repo();
        let p = repo.path();
        let d = file_diff(p, "main", "keep.txt").unwrap();
        assert_eq!(d.original.as_deref(), Some("one\ntwo\nthree\n"));
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\nfour\n"));
        assert!(!d.binary && !d.too_large);

        let added = file_diff(p, "main", "untracked.txt").unwrap();
        assert_eq!((added.original, added.modified.as_deref()), (None, Some("u1\nu2")));

        let deleted = file_diff(p, "main", "gone.txt").unwrap();
        assert_eq!((deleted.original.as_deref(), deleted.modified), (Some("bye\n"), None));

        let renamed = file_diff(p, "main", "new-name.txt").unwrap();
        assert_eq!(renamed.old_path.as_deref(), Some("old-name.txt"));
        assert_eq!(renamed.original, renamed.modified);
        assert!(renamed.original.is_some());
    }

    #[test]
    fn file_diff_withholds_binary_and_large_files() {
        let repo = session_repo();
        let p = repo.path();
        let bin = file_diff(p, "main", "image.bin").unwrap();
        assert!(bin.binary);
        assert_eq!((bin.original, bin.modified), (None, None));

        fs::write(p.join("big.txt"), "x".repeat(MAX_FILE_BYTES + 1)).unwrap();
        let big = file_diff(p, "main", "big.txt").unwrap();
        assert!(big.too_large && !big.binary);
        assert_eq!(big.modified, None);
    }

    #[test]
    fn file_diff_reads_only_changed_files() {
        let repo = session_repo();
        let p = repo.path();
        for path in ["README.md", "debug.log", "main-only.txt", "../outside.txt", ".git/config"] {
            let err = file_diff(p, "main", path).unwrap_err();
            assert!(err.to_string().contains("isn't in the session's changes"), "{path}: {err}");
        }
    }

    #[test]
    fn file_diff_ignores_crlf_line_endings() {
        let repo = session_repo();
        let p = repo.path();
        fs::write(p.join("keep.txt"), "one\r\nTWO\r\nthree\r\n").unwrap();
        let d = file_diff(p, "main", "keep.txt").unwrap();
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\n"));
    }

    #[test]
    fn parses_renames_in_numstat_and_name_status() {
        let ns = parse_name_status(b"M\0a.txt\0R090\0old.txt\0new.txt\0D\0gone\0");
        assert_eq!(
            ns,
            vec![
                ("modified", None, "a.txt".into()),
                ("renamed", Some("old.txt".into()), "new.txt".into()),
                ("deleted", None, "gone".into()),
            ]
        );
        let counts = parse_numstat(b"1\t2\ta.txt\x003\t0\t\0old.txt\0new.txt\0-\t-\tpic.png\0");
        assert_eq!(counts["a.txt"], (Some(1), Some(2)));
        assert_eq!(counts["new.txt"], (Some(3), Some(0)));
        assert_eq!(counts["pic.png"], (None, None));
        assert_eq!(counts.len(), 3);
    }
}
