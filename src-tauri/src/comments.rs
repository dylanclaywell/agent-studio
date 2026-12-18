//! Review comments (design doc §5.5): drafts on a line range of one side of a file's
//! diff. Each stores the lines it was written on, a few lines around them, and a hash of
//! the text it was written against, so it can be found again after the file changes.
//! The text comes from `review::file_diff`, the same text the diff view shows.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::review::{self, Range};
use crate::store::Store;

/// Lines of context kept on each side of a comment's lines.
const CONTEXT_LINES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    /// The merge base.
    Original,
    /// The worktree.
    Modified,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Original => "original",
            Side::Modified => "modified",
        }
    }

    pub fn parse(s: &str) -> Side {
        if s == "original" {
            Side::Original
        } else {
            Side::Modified
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewComment {
    pub id: String,
    pub session_id: String,
    pub review_id: Option<String>,
    pub file_path: String,
    pub side: Side,
    /// 1-based and inclusive, as the diff view numbers lines.
    pub start_line: u32,
    pub end_line: u32,
    pub code_snippet: String,
    pub context_before: String,
    pub context_after: String,
    /// A hash of the side's text when the comment was written.
    pub anchor_ref: String,
    pub body: String,
    /// `draft` until its review is submitted.
    pub status: String,
    pub created_at: String,
    /// Its ID in the submitted review's message (C1, C2, ...); unset for drafts.
    pub label: Option<String>,
    /// The conversation after the comment: the agent's replies and the user's answers,
    /// oldest first.
    pub thread: Vec<ThreadMessage>,
    /// A turn that was asked about it ended without replying in its thread.
    pub missed_reply: bool,
    /// Its lines can't be found in the file as it is now (not stored; see `list`).
    pub outdated: bool,
    /// The commit whose text it was written on, when that isn't the default: the worktree
    /// for the modified side, the merge base for the original side. Set by a comment
    /// written while viewing a range (design doc §5.5); its text never changes.
    pub text_ref: Option<TextRef>,
    /// Where its lines are in the diff of the range being viewed, or None if they aren't
    /// in it (not stored; see `list`).
    pub view_lines: Option<(u32, u32)>,
}

/// A file at a commit.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRef {
    pub commit: String,
    /// The file's path at that commit (its old path, for a rename's original side).
    pub path: String,
}

impl ReviewComment {
    /// Where its lines are, for the agent: the side, and the commit when it isn't the
    /// default (see `text_ref`).
    pub fn side_label(&self) -> String {
        match &self.text_ref {
            Some(r) => format!("{}, as of commit {}", self.side.as_str(), &r.commit[..r.commit.len().min(8)]),
            None => self.side.as_str().to_string(),
        }
    }
}

/// One message in a comment's thread.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadMessage {
    /// `user` or `agent`.
    pub author: String,
    pub body: String,
    pub created_at: String,
}

/// What `add` stores besides the caller's input.
#[derive(Debug, Clone, PartialEq)]
pub struct Anchor {
    pub code_snippet: String,
    pub context_before: String,
    pub context_after: String,
    pub anchor_ref: String,
}

/// The lines `start..=end` of `text` (1-based), with context, as the diff view numbers
/// them: a trailing newline makes a last, empty line.
pub fn anchor(text: &str, start: u32, end: u32) -> AppResult<Anchor> {
    let lines: Vec<&str> = text.split('\n').collect();
    let (s, e) = (start as usize, end as usize);
    if s == 0 || e < s || e > lines.len() {
        return Err(AppError::Invalid(format!(
            "lines {start}-{end} aren't in the file (it has {} lines)",
            lines.len()
        )));
    }
    let before_from = (s - 1).saturating_sub(CONTEXT_LINES);
    let after_to = (e + CONTEXT_LINES).min(lines.len());
    Ok(Anchor {
        code_snippet: lines[s - 1..e].join("\n"),
        context_before: lines[before_from..s - 1].join("\n"),
        context_after: lines[e..after_to].join("\n"),
        anchor_ref: content_ref(text),
    })
}

/// FNV-1a over the text: stable across builds, unlike std's hasher. Only compared for
/// equality ("has this side changed since the comment was written").
pub fn content_ref(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv1a64:{hash:016x}")
}

/// What the frontend sends to create a draft.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewComment {
    pub file_path: String,
    pub side: Side,
    pub start_line: u32,
    pub end_line: u32,
    pub body: String,
}

fn check_body(body: &str) -> AppResult<String> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::Invalid("a comment needs some text".into()));
    }
    Ok(body.to_string())
}

/// Saves a draft comment on a changed file, on the lines the diff of `range` shows.
/// In tests; the commands read the store and run git separately, to let go of the lock.
#[cfg(test)]
pub fn add(
    store: &Store,
    session_id: &str,
    worktree: &Path,
    base_branch: &str,
    new: &NewComment,
    range: &Range,
) -> AppResult<ReviewComment> {
    let d = draft(worktree, base_branch, new, range)?;
    store.insert_comment(session_id, new, &d.anchor, d.text_ref.as_ref(), &d.body)
}

/// What a new draft is saved with: its checked text, and where its lines are.
pub struct Draft {
    pub body: String,
    pub anchor: Anchor,
    pub text_ref: Option<TextRef>,
}

/// The part of `add` that reads the file (it runs git, so it needs no store).
pub fn draft(worktree: &Path, base_branch: &str, new: &NewComment, range: &Range) -> AppResult<Draft> {
    let body = check_body(&new.body)?;
    let diff = review::file_diff(worktree, base_branch, &new.file_path, range)?;
    // Pinned to a commit unless the side shows the same text as all the changes do.
    let text_ref = match (range, new.side) {
        (Range::All, _) | (Range::Uncommitted, Side::Modified) => None,
        (_, Side::Original) => Some(TextRef {
            commit: diff.from.clone(),
            path: diff.old_path.clone().unwrap_or_else(|| diff.path.clone()),
        }),
        (_, Side::Modified) => diff.to.clone().map(|commit| TextRef { commit, path: diff.path.clone() }),
    };
    let text = match new.side {
        Side::Original => diff.original,
        Side::Modified => diff.modified,
    }
    .ok_or_else(|| {
        AppError::Invalid(format!(
            "{} has no text on the {} side to comment on",
            new.file_path,
            new.side.as_str()
        ))
    })?;
    let anchor = anchor(&text, new.start_line, new.end_line)?;
    Ok(Draft { body, anchor, text_ref })
}

/// The text a comment is placed on to tell whether it's outdated, and whose line numbers
/// the agent is given: its commit's, or the side's in all the changes. None if that
/// can't be read (the file left the changes, or the commit is gone).
pub fn own_text(worktree: &Path, base_branch: &str, c: &ReviewComment) -> Option<String> {
    Texts::new(worktree, base_branch).own(c).map(str::to_owned)
}

/// Reads the texts comments are placed on, each change set, file and pinned text once
/// however many comments need it. Every read runs git, and on Windows each run costs
/// tens of milliseconds. A read that fails is remembered as None.
struct Texts<'a> {
    worktree: &'a Path,
    base_branch: &'a str,
    sets: HashMap<Range, Option<review::ChangeSet>>,
    diffs: HashMap<(Range, String), Option<review::FileDiff>>,
    pinned: HashMap<(String, String), Option<String>>,
}

impl<'a> Texts<'a> {
    fn new(worktree: &'a Path, base_branch: &'a str) -> Self {
        Texts { worktree, base_branch, sets: HashMap::new(), diffs: HashMap::new(), pinned: HashMap::new() }
    }

    /// One side of a file in `range`'s diff.
    fn side(&mut self, range: &Range, path: &str, side: Side) -> Option<&str> {
        let (worktree, base_branch) = (self.worktree, self.base_branch);
        let sets = &mut self.sets;
        let diff = self.diffs.entry((range.clone(), path.to_string())).or_insert_with(|| {
            let set = sets
                .entry(range.clone())
                .or_insert_with(|| review::change_set(worktree, base_branch, range).ok())
                .as_ref()?;
            review::file_diff_in(worktree, set, path).ok()
        });
        let diff = diff.as_ref()?;
        match side {
            Side::Original => diff.original.as_deref(),
            Side::Modified => diff.modified.as_deref(),
        }
    }

    /// See `own_text`.
    fn own(&mut self, c: &ReviewComment) -> Option<&str> {
        match &c.text_ref {
            Some(r) => self
                .pinned
                .entry((r.commit.clone(), r.path.clone()))
                .or_insert_with(|| review::text_at(self.worktree, &r.commit, &r.path).ok().flatten())
                .as_deref(),
            None => self.side(&Range::All, &c.file_path, c.side),
        }
    }
}

/// Splits stored context: empty means no lines (the comment was at the file's edge).
fn context_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split('\n').collect()
    }
}

/// Where a comment's lines are in `text` now, 1-based and inclusive, or `None` if its
/// code isn't there any more. Unchanged text keeps the comment's lines. Otherwise every
/// place the code appears is scored by how many lines of its context still sit next to
/// it, and the best wins, then the one nearest where it was. Trailing whitespace is
/// ignored. Code that's only blank lines needs some context to match, since blank lines
/// are everywhere.
pub fn relocate(text: &str, c: &ReviewComment) -> Option<(u32, u32)> {
    if c.anchor_ref == content_ref(text) {
        return Some((c.start_line, c.end_line));
    }
    let same = |a: &str, b: &str| a.trim_end() == b.trim_end();
    let lines: Vec<&str> = text.split('\n').collect();
    let code: Vec<&str> = c.code_snippet.split('\n').collect();
    let before = context_lines(&c.context_before);
    let after = context_lines(&c.context_after);
    let n = code.len();
    if n > lines.len() {
        return None;
    }
    let was = c.start_line as usize - 1;
    // (context lines matched, distance from where it was, index)
    let mut best: Option<(usize, usize, usize)> = None;
    for i in 0..=lines.len() - n {
        if !lines[i..i + n].iter().zip(&code).all(|(a, b)| same(a, b)) {
            continue;
        }
        let above = before
            .iter()
            .rev()
            .zip(lines[..i].iter().rev())
            .take_while(|(a, b)| same(a, b))
            .count();
        let below = after.iter().zip(&lines[i + n..]).take_while(|(a, b)| same(a, b)).count();
        let score = above + below;
        let distance = i.abs_diff(was);
        let better = match best {
            None => true,
            Some((s, d, _)) => score > s || (score == s && distance < d),
        };
        if better {
            best = Some((score, distance, i));
        }
    }
    let (score, _, i) = best?;
    if score == 0 && code.iter().all(|l| l.trim().is_empty()) {
        return None;
    }
    Some((i as u32 + 1, (i + n) as u32))
}

/// A session's comments, each placed on its lines in its own text (see `own_text`), or
/// marked outdated. With a `view`, each is also placed on the diff of that range
/// (`view_lines`), if its code is there. Each text is read once. A file that can't be
/// read (it's no longer in the change set, say) leaves its comments outdated.
/// In tests; the commands read the store and run git separately, to let go of the lock.
#[cfg(test)]
pub fn list(
    store: &Store,
    session_id: &str,
    worktree: &Path,
    base_branch: &str,
    view: Option<&Range>,
) -> AppResult<Vec<ReviewComment>> {
    Ok(place(store.list_comments(session_id)?, worktree, base_branch, view))
}

/// `list` for comments already read from the store. It only runs git, so the caller
/// needn't hold the store's lock meanwhile: with many comments that takes seconds.
pub fn place(
    comments: Vec<ReviewComment>,
    worktree: &Path,
    base_branch: &str,
    view: Option<&Range>,
) -> Vec<ReviewComment> {
    place_in(comments, worktree, base_branch, view, [])
}

/// `place` with change sets already read (a review opening reads them anyway), so they
/// aren't read again: each costs several git runs (task 52). A range not among them is
/// read as `place` reads it.
pub fn place_in(
    mut comments: Vec<ReviewComment>,
    worktree: &Path,
    base_branch: &str,
    view: Option<&Range>,
    known: impl IntoIterator<Item = (Range, review::ChangeSet)>,
) -> Vec<ReviewComment> {
    let mut texts = Texts::new(worktree, base_branch);
    texts.sets.extend(known.into_iter().map(|(range, set)| (range, Some(set))));
    for c in &mut comments {
        let stored = c.clone();
        if let Some(range) = view {
            c.view_lines = texts.side(range, &c.file_path, c.side).and_then(|t| relocate(t, &stored));
        }
        match texts.own(&stored).and_then(|t| relocate(t, &stored)) {
            Some((start, end)) => (c.start_line, c.end_line) = (start, end),
            None => c.outdated = true,
        }
    }
    comments
}

/// Changes a draft's text.
pub fn edit(store: &Store, id: &str, body: &str) -> AppResult<ReviewComment> {
    let body = check_body(body)?;
    store.update_draft_comment(id, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{self, test_support::temp_repo};
    use crate::store::NewSession;

    #[test]
    fn anchors_lines_with_context() {
        let text = "1\n2\n3\n4\n5\n6\n7\n8\n";
        let a = anchor(text, 5, 6).unwrap();
        assert_eq!(a.code_snippet, "5\n6");
        assert_eq!(a.context_before, "2\n3\n4");
        assert_eq!(a.context_after, "7\n8\n");
        assert_eq!(a.anchor_ref, content_ref(text));

        let first = anchor(text, 1, 1).unwrap();
        assert_eq!((first.context_before.as_str(), first.context_after.as_str()), ("", "2\n3\n4"));
        // The empty line after the trailing newline is line 9.
        assert_eq!(anchor(text, 9, 9).unwrap().code_snippet, "");
        for (s, e) in [(0, 1), (3, 2), (1, 10)] {
            assert!(anchor(text, s, e).is_err(), "{s}-{e}");
        }
    }

    #[test]
    fn content_refs_are_stable_and_differ_by_content() {
        assert_eq!(content_ref(""), "fnv1a64:cbf29ce484222325");
        assert_eq!(content_ref("a"), "fnv1a64:af63dc4c8601ec8c");
        assert_ne!(content_ref("a\n"), content_ref("a"));
    }

    /// A comment written on `start..=end` of `text`, as `add` would store it.
    fn written(text: &str, start: u32, end: u32) -> ReviewComment {
        let a = anchor(text, start, end).unwrap();
        ReviewComment {
            id: "c".into(),
            session_id: "s".into(),
            review_id: None,
            file_path: "f".into(),
            side: Side::Modified,
            start_line: start,
            end_line: end,
            code_snippet: a.code_snippet,
            context_before: a.context_before,
            context_after: a.context_after,
            anchor_ref: a.anchor_ref,
            body: "b".into(),
            status: "draft".into(),
            created_at: String::new(),
            label: None,
            thread: Vec::new(),
            missed_reply: false,
            outdated: false,
            text_ref: None,
            view_lines: None,
        }
    }

    #[test]
    fn relocates_moved_code_and_misses_removed_code() {
        let text = "a\nb\nfn x() {\n  todo\n}\nc\n";
        let c = written(text, 3, 5);
        assert_eq!(relocate(text, &c), Some((3, 5)), "unchanged");
        // Lines added above move it down; trailing whitespace doesn't matter.
        assert_eq!(relocate("new\nnew\na\nb\nfn x() {  \n  todo\n}\nc\n", &c), Some((5, 7)));
        // Its context changed entirely, but the code is still there once.
        assert_eq!(relocate("zz\nfn x() {\n  todo\n}\n", &c), Some((2, 4)));
        // The code itself changed.
        assert_eq!(relocate("a\nb\nfn x() {\n  done\n}\nc\n", &c), None);
        assert_eq!(relocate("", &c), None);
    }

    #[test]
    fn picks_the_copy_with_the_most_context_then_the_nearest() {
        let text = "one\ntwo\nx = 1\nthree\nfour\n";
        let c = written(text, 3, 3);
        // Two copies of the line: the one still between "two" and "three" wins, even
        // though the other is nearer where it was.
        let moved = "x = 1\nfiller\nfiller\nfiller\none\ntwo\nx = 1\nthree\n";
        assert_eq!(relocate(moved, &c), Some((7, 7)));
        // No context left at either: the nearer one.
        let bare = "q\nx = 1\nq\nq\nq\nq\nq\nx = 1\n";
        assert_eq!(relocate(bare, &c), Some((2, 2)));
    }

    #[test]
    fn blank_lines_need_context() {
        let text = "a\nb\n\nc\nd\n";
        let c = written(text, 3, 3);
        assert_eq!(relocate("z\na\nb\n\nc\nd\n", &c), Some((4, 4)));
        assert_eq!(relocate("p\n\nq\n", &c), None);
    }

    fn session(store: &Store, worktree: &Path) -> String {
        let repo = store.insert_repository("C:\\r", "r", "main").unwrap();
        store
            .insert_session(&NewSession {
                repo_id: &repo.id,
                title: "t",
                branch_name: "feat",
                base_branch: "main",
                worktree_path: &worktree.to_string_lossy(),
                status: "IDLE",
                working_mode: "auto",
                copied_files: &[],
            })
            .unwrap()
            .id
    }

    #[test]
    fn drafts_are_added_edited_and_deleted() {
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        crate::git::test_support::commit_all(p, "a");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\nTWO\nthree\n").unwrap();

        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);
        let new = |side, line, body: &str| NewComment {
            file_path: "a.txt".into(),
            side,
            start_line: line,
            end_line: line,
            body: body.into(),
        };
        let c = add(&store, &sid, p, "main", &new(Side::Modified, 2, "  why caps?  "), &Range::All).unwrap();
        assert_eq!((c.code_snippet.as_str(), c.body.as_str()), ("TWO", "why caps?"));
        assert_eq!((c.context_before.as_str(), c.context_after.as_str()), ("one", "three\n"));
        assert_eq!(c.status, "draft");
        let old = add(&store, &sid, p, "main", &new(Side::Original, 2, "was fine"), &Range::All).unwrap();
        assert_eq!(old.code_snippet, "two");
        assert_eq!(store.list_comments(&sid).unwrap(), [c.clone(), old.clone()]);

        assert!(add(&store, &sid, p, "main", &new(Side::Modified, 2, "  "), &Range::All).is_err());
        assert!(add(&store, &sid, p, "main", &new(Side::Modified, 9, "x"), &Range::All).is_err());
        let unchanged = NewComment { file_path: "README.md".into(), ..new(Side::Modified, 1, "x") };
        assert!(add(&store, &sid, p, "main", &unchanged, &Range::All).is_err());

        let edited = edit(&store, &c.id, "why uppercase?").unwrap();
        assert_eq!(edited.body, "why uppercase?");
        assert!(edit(&store, &c.id, "").is_err());

        // Listing places them on the files as they are now.
        std::fs::write(p.join("a.txt"), "zero\none\nTWO\nthree\n").unwrap();
        let listed = list(&store, &sid, p, "main", None).unwrap();
        let lines = |l: &[ReviewComment]| {
            l.iter().map(|c| (c.side, c.start_line, c.outdated)).collect::<Vec<_>>()
        };
        assert_eq!(lines(&listed), [(Side::Modified, 3, false), (Side::Original, 2, false)]);
        std::fs::write(p.join("a.txt"), "one\nTOO\nthree\n").unwrap();
        assert_eq!(
            lines(&list(&store, &sid, p, "main", None).unwrap()),
            [(Side::Modified, 2, true), (Side::Original, 2, false)]
        );
        // Back as it was at the merge base, the file isn't in the change set at all.
        std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        assert!(list(&store, &sid, p, "main", None).unwrap().iter().all(|c| c.outdated));
        assert_eq!(store.list_comments(&sid).unwrap()[0].start_line, 2, "nothing is written back");

        store.delete_draft_comment(&c.id).unwrap();
        assert_eq!(store.list_comments(&sid).unwrap(), [old]);
        assert!(store.delete_draft_comment(&c.id).is_err(), "already gone");
    }

    /// Listing runs on every reload, so each change set and file is read once, however
    /// many comments sit on it and on whichever side.
    #[test]
    fn listing_reads_each_file_once() {
        use crate::git::test_support::git_runs;
        let repo = temp_repo("main");
        let p = repo.path();
        let files = ["a.txt", "b.txt"];
        for f in files {
            std::fs::write(p.join(f), "one\ntwo\nthree\n").unwrap();
        }
        crate::git::test_support::commit_all(p, "files");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        for f in files {
            std::fs::write(p.join(f), "one\nTWO\nthree\n").unwrap();
        }
        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);
        for f in files {
            for side in [Side::Original, Side::Modified] {
                for line in [1, 3] {
                    let new = NewComment { file_path: f.into(), side, start_line: line, end_line: line, body: "x".into() };
                    add(&store, &sid, p, "main", &new, &Range::All).unwrap();
                }
            }
        }

        // What reading each range's change set and its files once takes.
        let once = |range: &Range| {
            let (set, runs) = git_runs(|| review::change_set(p, "main", range).unwrap());
            runs + files.iter().map(|f| git_runs(|| review::file_diff_in(p, &set, f).unwrap()).1).sum::<usize>()
        };
        let (listed, runs) = git_runs(|| list(&store, &sid, p, "main", Some(&Range::All)).unwrap());
        assert_eq!(listed.len(), 8);
        assert!(listed.iter().all(|c| !c.outdated && c.view_lines.is_some()));
        assert_eq!(runs, once(&Range::All));
        // Another view's diff is read as well; each comment's own text is still all the changes'.
        let (_, runs) = git_runs(|| list(&store, &sid, p, "main", Some(&Range::Uncommitted)).unwrap());
        assert_eq!(runs, once(&Range::All) + once(&Range::Uncommitted));
    }

    /// A branch with two commits and uncommitted work, for comments written while viewing
    /// part of the changes. Returns the commits, oldest first, and the merge base.
    fn ranged_repo() -> (tempfile::TempDir, String, String, String) {
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(p.join("r.txt"), "r1\nr2\nr3\nr4\n").unwrap();
        crate::git::test_support::commit_all(p, "base");
        let merge_base = git::run(p, &["rev-parse", "HEAD"]).unwrap();
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\nTWO\nthree\n").unwrap();
        git::run(p, &["mv", "r.txt", "s.txt"]).unwrap();
        crate::git::test_support::commit_all(p, "first");
        let first = git::run(p, &["rev-parse", "HEAD"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        crate::git::test_support::commit_all(p, "second");
        let second = git::run(p, &["rev-parse", "HEAD"]).unwrap();
        // Uncommitted: TWO is gone from the file.
        std::fs::write(p.join("a.txt"), "zero\none\nTOO\nthree\nfour\n").unwrap();
        (repo, first, second, merge_base)
    }

    #[test]
    fn comments_in_a_range_keep_the_text_they_were_written_on() {
        let (repo, first, second, merge_base) = ranged_repo();
        let p = repo.path();
        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);
        let add = |file: &str, side, line, range: &Range| {
            let new = NewComment { file_path: file.into(), side, start_line: line, end_line: line, body: "b".into() };
            add(&store, &sid, p, "main", &new, range).unwrap()
        };
        let pin = |commit: &str, path: &str| Some(TextRef { commit: commit.into(), path: path.into() });
        let in_first = Range::Commit { sha: first.clone() };

        // A commit's sides are its parent and itself; a rename's original side is its old path.
        let right = add("a.txt", Side::Modified, 2, &in_first);
        assert_eq!((right.code_snippet.as_str(), &right.text_ref), ("TWO", &pin(&first, "a.txt")));
        let left = add("a.txt", Side::Original, 2, &Range::Commit { sha: second.clone() });
        assert_eq!((left.code_snippet.as_str(), &left.text_ref), ("TWO", &pin(&first, "a.txt")));
        let renamed = add("s.txt", Side::Original, 1, &in_first);
        assert_eq!((renamed.code_snippet.as_str(), &renamed.text_ref), ("r1", &pin(&merge_base, "r.txt")));
        // The uncommitted view's right side is the worktree, as in all the changes; its left is HEAD.
        let now = add("a.txt", Side::Modified, 3, &Range::Uncommitted);
        assert_eq!((now.code_snippet.as_str(), &now.text_ref), ("TOO", &None));
        let head = add("a.txt", Side::Original, 2, &Range::Uncommitted);
        assert_eq!((head.code_snippet.as_str(), &head.text_ref), ("TWO", &pin(&second, "a.txt")));

        let short = &first[..8];
        assert_eq!(right.side_label(), format!("modified, as of commit {short}"));
        assert_eq!(now.side_label(), "modified");

        // Pinned comments aren't outdated by later changes: TWO is gone from the worktree.
        let listed = list(&store, &sid, p, "main", None).unwrap();
        let by_id = |id: &str| listed.iter().find(|c| c.id == id).unwrap().clone();
        for c in [&right, &left, &renamed, &head] {
            let l = by_id(&c.id);
            assert_eq!((l.start_line, l.outdated, l.view_lines), (c.start_line, false, None), "{}", c.code_snippet);
        }
        assert!(!by_id(&now.id).outdated);

        // Each is placed on the diff being viewed, where its code is.
        let view = |range: &Range| {
            let listed = list(&store, &sid, p, "main", Some(range)).unwrap();
            let at = |id: &str| listed.iter().find(|c| c.id == id).unwrap().view_lines;
            (at(&right.id), at(&left.id), at(&renamed.id), at(&now.id), at(&head.id))
        };
        assert_eq!(view(&in_first), (Some((2, 2)), None, Some((1, 1)), None, None));
        let in_second = Range::Commit { sha: second.clone() };
        assert_eq!(view(&in_second), (Some((2, 2)), Some((2, 2)), None, None, Some((2, 2))));
        assert_eq!(view(&Range::Uncommitted), (None, Some((2, 2)), None, Some((3, 3)), Some((2, 2))));
        assert_eq!(view(&Range::All), (None, None, Some((1, 1)), Some((3, 3)), None));
    }
}
