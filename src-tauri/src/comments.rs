//! Review comments (design doc §5.5): drafts on a line range of one side of a file's
//! diff. Each stores the lines it was written on, a few lines around them, and a hash of
//! the text it was written against, so it can be found again after the file changes.
//! The text comes from `review::file_diff`, the same text the diff view shows.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::review;
use crate::store::Store;

/// Lines of context kept on each side of a comment's lines.
const CONTEXT_LINES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// Saves a draft comment on a changed file of the session's worktree.
pub fn add(
    store: &Store,
    session_id: &str,
    worktree: &Path,
    base_branch: &str,
    new: &NewComment,
) -> AppResult<ReviewComment> {
    let body = check_body(&new.body)?;
    let diff = review::file_diff(worktree, base_branch, &new.file_path)?;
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
    store.insert_comment(session_id, new, &anchor, &body)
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
        let c = add(&store, &sid, p, "main", &new(Side::Modified, 2, "  why caps?  ")).unwrap();
        assert_eq!((c.code_snippet.as_str(), c.body.as_str()), ("TWO", "why caps?"));
        assert_eq!((c.context_before.as_str(), c.context_after.as_str()), ("one", "three\n"));
        assert_eq!(c.status, "draft");
        let old = add(&store, &sid, p, "main", &new(Side::Original, 2, "was fine")).unwrap();
        assert_eq!(old.code_snippet, "two");
        assert_eq!(store.list_comments(&sid).unwrap(), [c.clone(), old.clone()]);

        assert!(add(&store, &sid, p, "main", &new(Side::Modified, 2, "  ")).is_err());
        assert!(add(&store, &sid, p, "main", &new(Side::Modified, 9, "x")).is_err());
        let unchanged = NewComment { file_path: "README.md".into(), ..new(Side::Modified, 1, "x") };
        assert!(add(&store, &sid, p, "main", &unchanged).is_err());

        let edited = edit(&store, &c.id, "why uppercase?").unwrap();
        assert_eq!(edited.body, "why uppercase?");
        assert!(edit(&store, &c.id, "").is_err());

        store.delete_draft_comment(&c.id).unwrap();
        assert_eq!(store.list_comments(&sid).unwrap(), [old]);
        assert!(store.delete_draft_comment(&c.id).is_err(), "already gone");
    }
}
