//! The change set a session is reviewed on (design doc §5.5): everything in the worktree
//! that differs from the merge base with the base branch, committed or not, including
//! untracked files that aren't ignored. Changes made on the base branch since the
//! session branched aren't part of it. Read with the git CLI only.
//!
//! The view can be narrowed to a `Range` of it: the uncommitted changes, or one commit on
//! the branch.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::git;

/// Larger files aren't sent to the diff view.
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

/// Which part of the session's changes to show.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Range {
    /// Everything since the merge base, committed or not.
    #[default]
    All,
    /// The worktree against HEAD, untracked files included.
    Uncommitted,
    /// One commit on the branch against its first parent.
    Commit { sha: String },
}

/// A commit on the session's branch, since the merge base.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchCommit {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    /// Author date, ISO 8601.
    pub date: String,
    /// Its first parent, which a one-commit range is read against.
    #[serde(skip)]
    pub parent: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    pub base_branch: String,
    /// Where the session branched from the base branch.
    pub merge_base: String,
    /// The commit the diff's left side is read from.
    pub from: String,
    /// The commit its right side is read from; None for the worktree.
    pub to: Option<String>,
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
    /// The text at the range's start; None if the file is new. Line endings are `\n`.
    pub original: Option<String>,
    /// The text at the range's end (the worktree, unless it's a commit); None if the file
    /// was deleted. Line endings are `\n`.
    pub modified: Option<String>,
    /// Not shown as text (binary or too large); `original` and `modified` are None.
    pub binary: bool,
    pub too_large: bool,
    /// The commit `original` was read from.
    #[serde(skip)]
    pub from: String,
    /// The commit `modified` was read from; None for the worktree.
    #[serde(skip)]
    pub to: Option<String>,
}

/// The commits on the branch since the merge base with `base_branch`, newest first.
/// History merged into the branch is left out (first parents only). Reviews read them
/// with their changes, in `open`.
#[cfg(test)]
pub fn commits(worktree: &Path, base_branch: &str) -> AppResult<Vec<BranchCommit>> {
    let merge_base = git::run(worktree, &["merge-base", base_branch, "HEAD"])?;
    commits_since(worktree, &merge_base)
}

/// `commits` with the merge base already known.
fn commits_since(worktree: &Path, merge_base: &str) -> AppResult<Vec<BranchCommit>> {
    let out = git::run(
        worktree,
        &["log", "--first-parent", "--format=%H%x1f%h%x1f%aI%x1f%P%x1f%s", &format!("{merge_base}..HEAD")],
    )?;
    Ok(out
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(5, '\x1f');
            Some(BranchCommit {
                sha: f.next()?.to_string(),
                short_sha: f.next()?.to_string(),
                date: f.next()?.to_string(),
                parent: f.next()?.split(' ').next().unwrap_or_default().to_string(),
                subject: f.next().unwrap_or_default().to_string(),
            })
        })
        .collect())
}

/// The commits a range's sides are read from: (left, right), right None for the worktree.
/// A commit has to be one of the branch's own.
fn sides(worktree: &Path, merge_base: &str, range: &Range) -> AppResult<(String, Option<String>)> {
    match range {
        Range::All => Ok((merge_base.to_string(), None)),
        Range::Uncommitted => Ok((git::run(worktree, &["rev-parse", "HEAD"])?, None)),
        Range::Commit { sha } => commit_sides(&commits_since(worktree, merge_base)?, sha),
    }
}

/// `sides` with HEAD and the branch's commits already known.
fn known_sides(
    range: &Range,
    merge_base: &str,
    head: &str,
    commits: &[BranchCommit],
) -> AppResult<(String, Option<String>)> {
    match range {
        Range::All => Ok((merge_base.to_string(), None)),
        Range::Uncommitted => Ok((head.to_string(), None)),
        Range::Commit { sha } => commit_sides(commits, sha),
    }
}

fn commit_sides(commits: &[BranchCommit], sha: &str) -> AppResult<(String, Option<String>)> {
    let commit = commits
        .iter()
        .find(|c| c.sha == sha)
        .ok_or_else(|| AppError::Invalid(format!("{sha} isn't a commit on the session's branch")))?;
    Ok((commit.parent.clone(), Some(sha.to_string())))
}

/// The session's changes against `base_branch`, or the part of them `range` picks.
pub fn change_set(worktree: &Path, base_branch: &str, range: &Range) -> AppResult<ChangeSet> {
    let merge_base = git::run(worktree, &["merge-base", base_branch, "HEAD"])?;
    let (from, to) = sides(worktree, &merge_base, range)?;
    let (tracked, untracked) = git::both(
        || tracked_changes(worktree, &from, to.as_deref()),
        // Untracked files are only in the worktree, never in a commit.
        || if to.is_none() { untracked_changes(worktree) } else { Ok(Vec::new()) },
    );
    assemble(base_branch, merge_base, from, to, tracked?, untracked)
}

/// The change set of `tracked` files between `from` and `to`, with the `untracked` ones
/// when `to` is the worktree.
fn assemble(
    base_branch: &str,
    merge_base: String,
    from: String,
    to: Option<String>,
    mut files: Vec<ChangedFile>,
    untracked: AppResult<Vec<ChangedFile>>,
) -> AppResult<ChangeSet> {
    if to.is_none() {
        files.extend(untracked?);
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ChangeSet { base_branch: base_branch.to_string(), merge_base, from, to, files })
}

/// The files git knows of that differ between `from` and `to` (the worktree when None).
fn tracked_changes(worktree: &Path, from: &str, to: Option<&str>) -> AppResult<Vec<ChangedFile>> {
    let diff = |kind: &str| {
        let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "-M", "-z", kind, from];
        args.extend(to);
        git::run_raw(worktree, &args)
    };
    let (numstat, name_status) = git::both(|| diff("--numstat"), || diff("--name-status"));
    let counts = parse_numstat(&numstat?);
    Ok(parse_name_status(&name_status?)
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
        .collect())
}

/// The worktree's untracked files that aren't ignored.
fn untracked_changes(worktree: &Path) -> AppResult<Vec<ChangedFile>> {
    let untracked = git::run_raw(worktree, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(split_z(&untracked)
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(worktree.join(&path)).unwrap_or_default();
            let binary = is_binary(&bytes);
            ChangedFile {
                path,
                old_path: None,
                status: "added",
                untracked: true,
                binary,
                additions: (!binary).then(|| count_lines(&bytes)),
                deletions: (!binary).then_some(0),
            }
        })
        .collect())
}

/// What a review opens on (see `open`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// The branch's commits, newest first.
    pub commits: Vec<BranchCommit>,
    /// The range shown: the one asked for, or the one it fell back to.
    pub range: Range,
    pub changes: ChangeSet,
    /// All the changes, when asked for (to place comments) and the range shown is another.
    #[serde(skip)]
    pub all: Option<ChangeSet>,
}

/// The commits and the change set a review opens on, in one go: git runs that don't
/// depend on each other go side by side, since each costs some 75 ms on Windows (task 52).
/// That's the merge base, HEAD and the untracked files first, then the commits with the
/// range's diff, then a fallback's diff only if one is needed.
///
/// The range is `picked` if it's still on the branch, or else `held` (the range a comment
/// being written is on) if it is, or else the uncommitted changes. With nothing picked, an
/// empty range other than all of them falls back to all of them. That needs no git when
/// HEAD is the merge base, since all the changes are then the same diff.
///
/// `with_all` reads all the changes as well, beside the range's diff, for placing the
/// session's comments (their own text is in all the changes); a fallback then reuses them.
pub fn open(
    worktree: &Path,
    base_branch: &str,
    picked: Option<Range>,
    held: Option<Range>,
    with_all: bool,
) -> AppResult<Opened> {
    let (merge_base, (head, untracked)) = git::both(
        || git::run(worktree, &["merge-base", base_branch, "HEAD"]),
        || git::both(|| git::run(worktree, &["rev-parse", "HEAD"]), || untracked_changes(worktree)),
    );
    let (merge_base, head) = (merge_base?, head?);

    // Without a commit to check against the branch's, the range is known already, so its
    // diff can run beside the log.
    let early = match (&picked, &held) {
        (Some(Range::Commit { .. }), _) | (None, Some(Range::Commit { .. })) => None,
        (Some(r), _) | (None, Some(r)) => Some(r.clone()),
        (None, None) => Some(Range::Uncommitted),
    };
    let read_all = with_all && early != Some(Range::All);
    let ((commits, early_tracked), mut all_tracked) = git::both(
        || {
            git::both(
                || commits_since(worktree, &merge_base),
                || {
                    early.as_ref().map(|r| {
                        let (from, to) = known_sides(r, &merge_base, &head, &[])?;
                        tracked_changes(worktree, &from, to.as_deref())
                    })
                },
            )
        },
        || read_all.then(|| tracked_changes(worktree, &merge_base, None)),
    );
    let commits = commits?;
    let on_branch = |r: Option<Range>| {
        r.filter(|r| match r {
            Range::Commit { sha } => commits.iter().any(|c| &c.sha == sha),
            _ => true,
        })
    };
    let picked = on_branch(picked);
    let mut range = picked.clone().or_else(|| on_branch(held)).unwrap_or(Range::Uncommitted);
    let (mut from, mut to) = known_sides(&range, &merge_base, &head, &commits)?;
    let mut tracked = match early_tracked {
        Some(tracked) if early.as_ref() == Some(&range) => tracked?,
        _ => tracked_changes(worktree, &from, to.as_deref())?,
    };

    // Untracked files count only for a range that ends at the worktree; a failure to list
    // them is reported by `assemble` then, and only then.
    let empty = tracked.is_empty() && (to.is_some() || untracked.as_ref().is_ok_and(Vec::is_empty));
    if picked.is_none() && range != Range::All && empty {
        // HEAD at the merge base leaves all the changes the same diff as the uncommitted ones.
        if !(range == Range::Uncommitted && head == merge_base) {
            tracked = match all_tracked.take() {
                Some(all) => all?,
                None => tracked_changes(worktree, &merge_base, None)?,
            };
        }
        (range, from, to) = (Range::All, merge_base.clone(), None);
    }
    // A failure here only costs the comments a read of their own.
    let all = match (range != Range::All, all_tracked, &untracked) {
        (true, Some(Ok(tracked)), Ok(untracked)) => {
            let (merge_base, untracked) = (merge_base.clone(), Ok(untracked.clone()));
            Some(assemble(base_branch, merge_base.clone(), merge_base, None, tracked, untracked)?)
        }
        _ => None,
    };
    let changes = assemble(base_branch, merge_base, from, to, tracked, untracked)?;
    Ok(Opened { commits, range, changes, all })
}

/// Both sides of one changed file. Only files in the range's changes can be read.
pub fn file_diff(worktree: &Path, base_branch: &str, path: &str, range: &Range) -> AppResult<FileDiff> {
    file_diff_in(worktree, &change_set(worktree, base_branch, range)?, path)
}

/// `file_diff` in a change set already read, for reading several files of it.
pub fn file_diff_in(worktree: &Path, set: &ChangeSet, path: &str) -> AppResult<FileDiff> {
    let file = set
        .files
        .iter()
        .find(|f| f.path == path)
        .cloned()
        .ok_or_else(|| AppError::Invalid(format!("{path} isn't in the session's changes")))?;
    read_sides(
        worktree,
        &FileToRead {
            path: file.path,
            old_path: file.old_path,
            status: file.status.to_string(),
            binary: file.binary,
            from: set.from.clone(),
            to: set.to.clone(),
        },
    )
}

/// One changed file as the diff view has it from the change set it holds: its entry and
/// the set's sides. Reading it this way doesn't rebuild the change set, which takes
/// five git runs at some 75 ms each on Windows (task 52).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileToRead {
    pub path: String,
    pub old_path: Option<String>,
    pub status: String,
    pub binary: bool,
    /// The commit the left side is read from.
    pub from: String,
    /// The commit the right side is read from; None for the worktree.
    pub to: Option<String>,
}

/// Both sides of a file from a change set the caller holds: one git run for a file in
/// the worktree, none for a new one. It's trusted to be in the changes, as of when the
/// set was read; a reload brings the set up to date. Paths that leave the worktree, or
/// sides that aren't commit ids, are refused, so nothing outside the repository and its
/// worktree is read and nothing reaches git as an option.
pub fn file_diff_at(worktree: &Path, file: &FileToRead) -> AppResult<FileDiff> {
    for path in std::iter::once(&file.path).chain(&file.old_path) {
        if !in_worktree(path) {
            return Err(AppError::Invalid(format!("{path} isn't a path in the worktree")));
        }
    }
    for side in std::iter::once(&file.from).chain(&file.to) {
        if !is_commit_id(side) {
            return Err(AppError::Invalid(format!("{side} isn't a commit id")));
        }
    }
    read_sides(worktree, file)
}

/// A relative path that stays inside the worktree and out of `.git`.
fn in_worktree(path: &str) -> bool {
    use std::path::Component;
    !path.is_empty()
        && Path::new(path).components().all(|c| match c {
            Component::Normal(part) => !part.eq_ignore_ascii_case(".git"),
            _ => false,
        })
}

/// A full commit id, as change sets hold them (SHA-1 or SHA-256).
fn is_commit_id(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read_sides(worktree: &Path, file: &FileToRead) -> AppResult<FileDiff> {
    let original = match file.status.as_str() {
        "added" => None,
        _ => {
            let old = file.old_path.as_deref().unwrap_or(&file.path);
            Some(git::run_raw(worktree, &["show", &format!("{}:{old}", file.from)])?)
        }
    };
    let modified = match (file.status.as_str(), &file.to) {
        ("deleted", _) => None,
        (_, Some(to)) => Some(git::run_raw(worktree, &["show", &format!("{to}:{}", file.path)])?),
        (_, None) => Some(std::fs::read(worktree.join(&file.path))?),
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
        path: file.path.clone(),
        old_path: file.old_path.clone(),
        original: as_text(original),
        modified: as_text(modified),
        binary,
        too_large,
        from: file.from.clone(),
        to: file.to.clone(),
    })
}

/// A file's text at a commit, as `file_diff` gives it: None if it's binary or too large.
pub fn text_at(worktree: &Path, commit: &str, path: &str) -> AppResult<Option<String>> {
    let bytes = git::run_raw(worktree, &["show", &format!("{commit}:{path}")])?;
    if bytes.len() > MAX_FILE_BYTES || is_binary(&bytes) {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n")))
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
        let set = change_set(repo.path(), "main", &Range::All).unwrap();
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
        assert!(change_set(repo.path(), "main", &Range::All).unwrap().files.is_empty());
    }

    #[test]
    fn file_diff_returns_both_sides() {
        let repo = session_repo();
        let p = repo.path();
        let d = file_diff(p, "main", "keep.txt", &Range::All).unwrap();
        assert_eq!(d.original.as_deref(), Some("one\ntwo\nthree\n"));
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\nfour\n"));
        assert!(!d.binary && !d.too_large);

        let added = file_diff(p, "main", "untracked.txt", &Range::All).unwrap();
        assert_eq!((added.original, added.modified.as_deref()), (None, Some("u1\nu2")));

        let deleted = file_diff(p, "main", "gone.txt", &Range::All).unwrap();
        assert_eq!((deleted.original.as_deref(), deleted.modified), (Some("bye\n"), None));

        let renamed = file_diff(p, "main", "new-name.txt", &Range::All).unwrap();
        assert_eq!(renamed.old_path.as_deref(), Some("old-name.txt"));
        assert_eq!(renamed.original, renamed.modified);
        assert!(renamed.original.is_some());
    }

    #[test]
    fn file_diff_withholds_binary_and_large_files() {
        let repo = session_repo();
        let p = repo.path();
        let bin = file_diff(p, "main", "image.bin", &Range::All).unwrap();
        assert!(bin.binary);
        assert_eq!((bin.original, bin.modified), (None, None));

        fs::write(p.join("big.txt"), "x".repeat(MAX_FILE_BYTES + 1)).unwrap();
        let big = file_diff(p, "main", "big.txt", &Range::All).unwrap();
        assert!(big.too_large && !big.binary);
        assert_eq!(big.modified, None);
    }

    #[test]
    fn file_diff_reads_only_changed_files() {
        let repo = session_repo();
        let p = repo.path();
        for path in ["README.md", "debug.log", "main-only.txt", "../outside.txt", ".git/config"] {
            let err = file_diff(p, "main", path, &Range::All).unwrap_err();
            assert!(err.to_string().contains("isn't in the session's changes"), "{path}: {err}");
        }
    }

    fn to_read(set: &ChangeSet, path: &str) -> FileToRead {
        let f = set.files.iter().find(|f| f.path == path).unwrap();
        FileToRead {
            path: f.path.clone(),
            old_path: f.old_path.clone(),
            status: f.status.to_string(),
            binary: f.binary,
            from: set.from.clone(),
            to: set.to.clone(),
        }
    }

    /// Switching files reads only the file: each git run costs some 75 ms on Windows, and
    /// rebuilding the change set took five more (task 52).
    #[test]
    fn file_diff_at_reads_a_file_from_the_set_held() {
        use crate::git::test_support::git_runs;
        let repo = session_repo();
        let p = repo.path();
        let set = change_set(p, "main", &Range::All).unwrap();
        for f in &set.files {
            let (d, runs) = git_runs(|| file_diff_at(p, &to_read(&set, &f.path)).unwrap());
            assert_eq!(d, file_diff_in(p, &set, &f.path).unwrap(), "{}", f.path);
            // The left side from git unless the file is new; the right one from disk.
            assert_eq!(runs, usize::from(f.status != "added"), "{}", f.path);
        }

        let (repo, first, _) = two_commit_repo();
        let p = repo.path();
        let set = change_set(p, "main", &Range::Commit { sha: first }).unwrap();
        let (d, runs) = git_runs(|| file_diff_at(p, &to_read(&set, "keep.txt")).unwrap());
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\nfour\n"));
        assert_eq!(runs, 2);
    }

    #[test]
    fn file_diff_at_refuses_paths_outside_the_worktree_and_odd_sides() {
        let repo = session_repo();
        let p = repo.path();
        let set = change_set(p, "main", &Range::All).unwrap();
        let keep = to_read(&set, "keep.txt");
        let outside = if cfg!(windows) { r"C:\Windows\win.ini" } else { "/etc/passwd" };
        for path in ["", "../outside.txt", "a/../../outside.txt", ".git/config", "sub/.GIT/x", outside] {
            let err = file_diff_at(p, &FileToRead { path: path.into(), ..keep.clone() }).unwrap_err();
            assert!(err.to_string().contains("isn't a path in the worktree"), "{path}: {err}");
            let renamed = FileToRead { old_path: Some(path.into()), status: "renamed".into(), ..keep.clone() };
            assert!(file_diff_at(p, &renamed).is_err(), "old path {path}");
        }
        // Sides go to git as `<side>:<path>`, so one starting with `-` would be an option.
        for side in ["--output=x", "HEAD", "main", &set.from[..39]] {
            let err = file_diff_at(p, &FileToRead { from: side.into(), ..keep.clone() }).unwrap_err();
            assert!(err.to_string().contains("isn't a commit id"), "{side}: {err}");
            assert!(file_diff_at(p, &FileToRead { to: Some(side.into()), ..keep.clone() }).is_err());
        }
    }

    /// Worktrees sit deep inside the repository (`.claude/worktrees/<name>`), so a file's
    /// full path can pass Windows' 260 characters, which git refuses ("Filename too long")
    /// unless `core.longpaths` is on.
    #[cfg(windows)]
    #[test]
    fn file_diff_reads_files_with_long_paths() {
        let repo = temp_repo("main");
        let p = repo.path();
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        let dir = ["a-directory-with-a-rather-long-name"; 8].join("/");
        let path = format!("{dir}/file.txt");
        assert!(p.join(&path).as_os_str().len() > 260);
        fs::create_dir_all(p.join(&dir)).unwrap();
        fs::write(p.join(&path), "one\n").unwrap();
        git::test_support::commit_all(p, "long");
        fs::write(p.join(&path), "two\n").unwrap();

        for range in [Range::All, Range::Uncommitted] {
            let set = change_set(p, "main", &range).unwrap();
            assert_eq!(set.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), [path.as_str()]);
            let d = file_diff(p, "main", &path, &range).unwrap();
            assert_eq!(d.modified.as_deref(), Some("two\n"), "{range:?}");
        }
    }

    #[test]
    fn file_diff_ignores_crlf_line_endings() {
        let repo = session_repo();
        let p = repo.path();
        fs::write(p.join("keep.txt"), "one\r\nTWO\r\nthree\r\n").unwrap();
        let d = file_diff(p, "main", "keep.txt", &Range::All).unwrap();
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\n"));
    }

    /// `session_repo` with a second commit on the branch that changes keep.txt again, and
    /// keep.txt changed once more in the worktree. Returns the two commits, oldest first.
    fn two_commit_repo() -> (tempfile::TempDir, String, String) {
        let repo = session_repo();
        let p = repo.path();
        let first = git::run(p, &["rev-parse", "HEAD"]).unwrap();
        fs::write(p.join("keep.txt"), "one\nTWO\nthree\nfour\nfive\n").unwrap();
        // Only keep.txt: the staged and untracked files stay uncommitted.
        git::run(p, &["commit", "-q", "-m", "second", "--", "keep.txt"]).unwrap();
        let second = git::run(p, &["rev-parse", "HEAD"]).unwrap();
        fs::write(p.join("keep.txt"), "one\nTWO\nthree\nfour\nfive\nsix\n").unwrap();
        (repo, first, second)
    }

    fn paths(set: &ChangeSet) -> Vec<&str> {
        set.files.iter().map(|f| f.path.as_str()).collect()
    }

    /// Opening reads the same commits and changes as reading them apart, in fewer runs:
    /// the merge base, HEAD, the untracked files, the log and the range's two diffs (task 52).
    #[test]
    fn open_reads_the_commits_and_the_uncommitted_changes() {
        use crate::git::test_support::git_runs;
        let (repo, first, second) = two_commit_repo();
        let p = repo.path();
        let (opened, runs) = git_runs(|| open(p, "main", None, None, false).unwrap());
        assert_eq!(opened.range, Range::Uncommitted);
        assert_eq!(opened.changes, change_set(p, "main", &Range::Uncommitted).unwrap());
        assert_eq!(opened.commits, commits(p, "main").unwrap());
        assert_eq!(opened.commits[0].parent, first);
        assert_eq!(runs, 6);

        // A picked commit is read against its parent, with no git beyond the log.
        let in_second = Range::Commit { sha: second };
        let (opened, runs) = git_runs(|| open(p, "main", Some(in_second.clone()), None, false).unwrap());
        assert_eq!(opened.range, in_second);
        assert_eq!(opened.changes, change_set(p, "main", &in_second).unwrap());
        assert_eq!(runs, 6);
    }

    /// For comments, all the changes are read beside the range's diff, and a fallback to
    /// them reuses that read.
    #[test]
    fn open_reads_all_the_changes_as_well_when_asked() {
        use crate::git::test_support::git_runs;
        let (repo, _, _) = two_commit_repo();
        let p = repo.path();
        let (opened, runs) = git_runs(|| open(p, "main", None, None, true).unwrap());
        assert_eq!(opened.range, Range::Uncommitted);
        assert_eq!(opened.all, Some(change_set(p, "main", &Range::All).unwrap()));
        assert_eq!(runs, 8);

        commit_all(p, "the rest");
        let (opened, runs) = git_runs(|| open(p, "main", None, None, true).unwrap());
        assert_eq!(opened.range, Range::All);
        assert_eq!(opened.changes, change_set(p, "main", &Range::All).unwrap());
        // The shown set is all the changes; there's no other to send.
        assert_eq!(opened.all, None);
        assert_eq!(runs, 8);
    }

    /// With nothing uncommitted, the review falls back to all the changes, as it did when
    /// the view asked for them again.
    #[test]
    fn open_falls_back_to_all_the_changes_when_none_are_uncommitted() {
        use crate::git::test_support::git_runs;
        let (repo, _, _) = two_commit_repo();
        let p = repo.path();
        commit_all(p, "the rest");
        let (opened, runs) = git_runs(|| open(p, "main", None, None, false).unwrap());
        assert_eq!(opened.range, Range::All);
        assert_eq!(opened.changes, change_set(p, "main", &Range::All).unwrap());
        assert!(!opened.changes.files.is_empty());
        assert_eq!(runs, 8);

        // A range the user picked is kept, empty or not.
        let opened = open(p, "main", Some(Range::Uncommitted), None, false).unwrap();
        assert_eq!(opened.range, Range::Uncommitted);
        assert!(opened.changes.files.is_empty());
    }

    /// With no commits on the branch, all the changes are the uncommitted ones: there's no
    /// second diff to run.
    #[test]
    fn open_skips_the_fallback_when_head_is_the_merge_base() {
        use crate::git::test_support::git_runs;
        let repo = temp_repo("main");
        let p = repo.path();
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        let (opened, runs) = git_runs(|| open(p, "main", None, None, false).unwrap());
        assert_eq!(opened.range, Range::All);
        assert_eq!(opened.changes, change_set(p, "main", &Range::All).unwrap());
        assert_eq!(runs, 6);
    }

    /// A picked commit that's gone (amended or rebased away) falls back to the range a
    /// comment being written is on, if that's still there, or else to the default.
    #[test]
    fn open_falls_back_from_a_commit_no_longer_on_the_branch() {
        let (repo, first, _) = two_commit_repo();
        let p = repo.path();
        let gone = Some(Range::Commit { sha: git::run(p, &["rev-parse", "main"]).unwrap() });
        let in_first = Range::Commit { sha: first };

        let opened = open(p, "main", gone.clone(), Some(in_first.clone()), false).unwrap();
        assert_eq!(opened.range, in_first);
        assert_eq!(opened.changes, change_set(p, "main", &in_first).unwrap());

        let opened = open(p, "main", gone.clone(), gone, false).unwrap();
        assert_eq!(opened.range, Range::Uncommitted);
        assert_eq!(opened.changes, change_set(p, "main", &Range::Uncommitted).unwrap());
    }

    #[test]
    fn commits_are_the_branch_own_newest_first() {
        let (repo, first, second) = two_commit_repo();
        let commits = commits(repo.path(), "main").unwrap();
        let shas: Vec<&str> = commits.iter().map(|c| c.sha.as_str()).collect();
        assert_eq!(shas, vec![second.as_str(), first.as_str()]);
        assert_eq!(commits[0].subject, "second");
        assert_eq!(commits[1].subject, "branch work");
        assert!(second.starts_with(&commits[0].short_sha));
        assert!(!commits[0].date.is_empty());
    }

    #[test]
    fn an_untouched_branch_has_no_commits() {
        let repo = temp_repo("main");
        git::run(repo.path(), &["checkout", "-q", "-b", "feat"]).unwrap();
        assert!(commits(repo.path(), "main").unwrap().is_empty());
    }

    #[test]
    fn uncommitted_range_is_the_worktree_against_head() {
        let (repo, _, second) = two_commit_repo();
        let p = repo.path();
        let set = change_set(p, "main", &Range::Uncommitted).unwrap();
        assert_eq!(paths(&set), vec!["image.bin", "keep.txt", "staged.txt", "untracked.txt"]);
        assert_eq!((set.from.as_str(), set.to.as_deref()), (second.as_str(), None));

        let d = file_diff(p, "main", "keep.txt", &Range::Uncommitted).unwrap();
        assert_eq!(d.original.as_deref(), Some("one\nTWO\nthree\nfour\nfive\n"));
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\nfour\nfive\nsix\n"));
        // Committed work isn't in it.
        assert!(file_diff(p, "main", "gone.txt", &Range::Uncommitted).is_err());
    }

    #[test]
    fn commit_range_is_that_commit_against_its_parent() {
        let (repo, first, second) = two_commit_repo();
        let p = repo.path();
        let in_first = Range::Commit { sha: first.clone() };
        let set = change_set(p, "main", &in_first).unwrap();
        // No uncommitted or untracked files, and not the later commit's work.
        assert_eq!(paths(&set), vec!["gone.txt", "keep.txt", "new-name.txt"]);
        assert_eq!(set.from, set.merge_base);
        assert_eq!(set.to.as_deref(), Some(first.as_str()));
        let d = file_diff(p, "main", "keep.txt", &in_first).unwrap();
        assert_eq!(d.original.as_deref(), Some("one\ntwo\nthree\n"));
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\nfour\n"));
        let renamed = file_diff(p, "main", "new-name.txt", &in_first).unwrap();
        assert_eq!(renamed.old_path.as_deref(), Some("old-name.txt"));
        assert!(renamed.original.is_some() && renamed.original == renamed.modified);
        let deleted = file_diff(p, "main", "gone.txt", &in_first).unwrap();
        assert_eq!((deleted.original.as_deref(), deleted.modified), (Some("bye\n"), None));

        let in_second = Range::Commit { sha: second.clone() };
        let set = change_set(p, "main", &in_second).unwrap();
        assert_eq!(paths(&set), vec!["keep.txt"]);
        assert_eq!(set.from, first);
        let d = file_diff(p, "main", "keep.txt", &in_second).unwrap();
        assert_eq!(d.original.as_deref(), Some("one\nTWO\nthree\nfour\n"));
        assert_eq!(d.modified.as_deref(), Some("one\nTWO\nthree\nfour\nfive\n"));
    }

    #[test]
    fn commit_range_takes_only_the_branch_commits() {
        let (repo, first, _) = two_commit_repo();
        let p = repo.path();
        let main_only = git::run(p, &["rev-parse", "main"]).unwrap();
        let merge_base = git::run(p, &["merge-base", "main", "HEAD"]).unwrap();
        let short = first[..8].to_string();
        for sha in [main_only, merge_base, short, "HEAD".into(), "--output=x".into()] {
            let err = change_set(p, "main", &Range::Commit { sha: sha.clone() }).unwrap_err();
            assert!(err.to_string().contains("isn't a commit on the session's branch"), "{sha}: {err}");
        }
    }

    #[test]
    fn ranges_parse_from_the_frontend() {
        let parse = |json: &str| serde_json::from_str::<Range>(json).unwrap();
        assert_eq!(parse(r#"{"kind":"all"}"#), Range::All);
        assert_eq!(parse(r#"{"kind":"uncommitted"}"#), Range::Uncommitted);
        assert_eq!(parse(r#"{"kind":"commit","sha":"abc"}"#), Range::Commit { sha: "abc".into() });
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
