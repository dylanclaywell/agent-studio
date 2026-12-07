//! Submitting a review (design doc §5.5, §7): a session's draft comments, placed on the
//! files as they are now, go to the agent as one message. Each gets a short ID (C1, C2,
//! ...) so the agent's reply can be matched back to it.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use crate::comments::{self, Anchor, ReviewComment, Side};
use crate::error::{AppError, AppResult};
use crate::{git, review};
use crate::store::Store;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: String,
    pub session_id: String,
    /// The overall message, if any.
    pub summary: Option<String>,
    /// In label order (C1 first).
    pub comment_ids: Vec<String>,
    pub submitted_at: String,
}

/// A draft as it's sent: its label and the lines (and anchor) it has now.
#[derive(Debug, Clone, PartialEq)]
pub struct SubmittedComment {
    pub id: String,
    pub label: String,
    pub start_line: u32,
    pub end_line: u32,
    pub anchor: Anchor,
}

/// What was reviewed, for the message's header.
#[derive(Debug, Clone, PartialEq)]
pub struct Reviewed<'a> {
    pub branch: &'a str,
    pub base_branch: &'a str,
    pub merge_base: &'a str,
}

/// A review ready to send: the message, and what to record once it's sent.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub summary: Option<String>,
    pub comments: Vec<SubmittedComment>,
    pub text: String,
}

/// Puts the session's drafts in a review message. Outdated drafts are left out (their
/// code isn't in the file to point at) and stay drafts.
pub fn prepare(
    store: &Store,
    session_id: &str,
    worktree: &Path,
    branch: &str,
    base_branch: &str,
    summary: Option<&str>,
) -> AppResult<Prepared> {
    let summary = summary.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let mut drafts: Vec<ReviewComment> = comments::list(store, session_id, worktree, base_branch)?
        .into_iter()
        .filter(|c| c.status == "draft" && !c.outdated)
        .collect();
    if drafts.is_empty() {
        return Err(AppError::Invalid(
            "there are no draft comments to submit (outdated ones aren't sent)".into(),
        ));
    }
    drafts.sort_by(|a, b| {
        (&a.file_path, a.start_line, a.side.as_str()).cmp(&(&b.file_path, b.start_line, b.side.as_str()))
    });
    let mut diffs: HashMap<String, review::FileDiff> = HashMap::new();
    let mut submitted = Vec::with_capacity(drafts.len());
    for (i, c) in drafts.iter().enumerate() {
        if !diffs.contains_key(&c.file_path) {
            let diff = review::file_diff(worktree, base_branch, &c.file_path)?;
            diffs.insert(c.file_path.clone(), diff);
        }
        let diff = &diffs[&c.file_path];
        let text = match c.side {
            Side::Original => diff.original.as_deref(),
            Side::Modified => diff.modified.as_deref(),
        }
        .unwrap_or_default();
        submitted.push(SubmittedComment {
            id: c.id.clone(),
            label: format!("C{}", i + 1),
            start_line: c.start_line,
            end_line: c.end_line,
            anchor: comments::anchor(text, c.start_line, c.end_line)?,
        });
    }
    let items: Vec<(&ReviewComment, &SubmittedComment)> = drafts.iter().zip(&submitted).collect();
    let merge_base = git::run(worktree, &["merge-base", base_branch, "HEAD"])?;
    let reviewed = Reviewed { branch, base_branch, merge_base: &merge_base };
    let text = prompt(&reviewed, summary.as_deref(), &items);
    Ok(Prepared { summary, comments: submitted, text })
}

/// Marks the block of per-comment replies the agent ends with; only it is parsed.
pub const REPLY_START: &str = "[REVIEW REPLY]";
pub const REPLY_END: &str = "[/REVIEW REPLY]";

const INSTRUCTIONS: &str = "
Address each comment. If a comment asks a question, answer it without changing
code; change code only where a comment asks for a change. If the overall message
conflicts with these instructions, follow the overall message.

End your reply with this block, one line per comment, starting with its ID,
saying what you changed or why you didn't:
";

/// The review message (design doc §7).
pub fn prompt(
    reviewed: &Reviewed,
    summary: Option<&str>,
    comments: &[(&ReviewComment, &SubmittedComment)],
) -> String {
    let short = &reviewed.merge_base[..reviewed.merge_base.len().min(8)];
    let mut out = format!(
        "[CODE REVIEW from Agent Studio]\n\
         Reviewing the working tree of branch {} against {} (merge base {short}).\n",
        reviewed.branch, reviewed.base_branch
    );
    if let Some(s) = summary {
        out.push_str(&format!("Overall: {s}\n"));
    }
    for (c, s) in comments {
        let lines = if s.start_line == s.end_line {
            format!("line {}", s.start_line)
        } else {
            format!("lines {}–{}", s.start_line, s.end_line)
        };
        out.push_str(&format!("\n[{}] {}, {lines} ({})\n", s.label, c.file_path, c.side.as_str()));
        for line in s.anchor.code_snippet.split('\n') {
            out.push_str(format!("    {line}").trim_end());
            out.push('\n');
        }
        out.push_str(&format!("Comment: {}\n", c.body));
    }
    if comments.iter().any(|(c, _)| c.side == Side::Original) {
        out.push_str(
            "\n(original) means the lines are in the base branch's version of the file, \
             before your changes; (modified) means the file as it is now.\n",
        );
    }
    out.push_str(INSTRUCTIONS);
    out.push_str(REPLY_START);
    out.push('\n');
    for (_, s) in comments {
        out.push_str(&format!("{}: ...\n", s.label));
    }
    out.push_str(REPLY_END);
    out.push_str("\nWrite anything else before the block.\n");
    out
}

/// Records a review once its message is sent.
pub fn record(store: &Store, session_id: &str, prepared: &Prepared) -> AppResult<Review> {
    store.insert_review(session_id, prepared.summary.as_deref(), &prepared.comments)
}

/// What `submit_review` returns: the review, and the message as sent (for the chat).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submitted {
    pub review: Review,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments::NewComment;
    use crate::git::{self, test_support::temp_repo};
    use crate::store::NewSession;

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
    fn drafts_become_one_message_and_a_review() {
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(p.join("b.txt"), "keep\n").unwrap();
        git::test_support::commit_all(p, "a");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        std::fs::write(p.join("b.txt"), "keep\nmore\n").unwrap();

        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);
        let add = |file: &str, side, start, end, body: &str| {
            comments::add(
                &store,
                &sid,
                p,
                "main",
                &NewComment { file_path: file.into(), side, start_line: start, end_line: end, body: body.into() },
            )
            .unwrap()
        };
        let b = add("b.txt", Side::Modified, 2, 2, "why?");
        let a = add("a.txt", Side::Modified, 2, 3, "lowercase\nplease");
        let old = add("a.txt", Side::Original, 2, 2, "was fine");
        let gone = add("a.txt", Side::Modified, 4, 4, "drop this");
        // The agent moves a's lines down and removes "four" before the review is sent.
        std::fs::write(p.join("a.txt"), "zero\none\nTWO\nthree\n").unwrap();

        let merge_base = git::run(p, &["merge-base", "main", "HEAD"]).unwrap();
        let prepared = prepare(&store, &sid, p, "feat", "main", Some("  Nearly there.  ")).unwrap();
        assert_eq!(
            prepared.text,
            format!(
                "[CODE REVIEW from Agent Studio]\n\
             Reviewing the working tree of branch feat against main (merge base {}).\n\
             Overall: Nearly there.\n\
             \n\
             [C1] a.txt, line 2 (original)\n    two\nComment: was fine\n\
             \n\
             [C2] a.txt, lines 3–4 (modified)\n    TWO\n    three\nComment: lowercase\nplease\n\
             \n\
             [C3] b.txt, line 2 (modified)\n    more\nComment: why?\n\
             \n\
             (original) means the lines are in the base branch's version of the file, \
             before your changes; (modified) means the file as it is now.\n\
             \n\
             Address each comment. If a comment asks a question, answer it without changing\n\
             code; change code only where a comment asks for a change. If the overall message\n\
             conflicts with these instructions, follow the overall message.\n\
             \n\
             End your reply with this block, one line per comment, starting with its ID,\n\
             saying what you changed or why you didn't:\n\
             [REVIEW REPLY]\n\
             C1: ...\n\
             C2: ...\n\
             C3: ...\n\
             [/REVIEW REPLY]\n\
             Write anything else before the block.\n",
                &merge_base[..8]
            )
        );

        let review = record(&store, &sid, &prepared).unwrap();
        assert_eq!(review.summary.as_deref(), Some("Nearly there."));
        assert_eq!(review.comment_ids, [old.id.clone(), a.id.clone(), b.id.clone()]);
        let stored = |id: &str| store.get_comment(id).unwrap();
        let sent = stored(&a.id);
        assert_eq!(
            (sent.status.as_str(), sent.label.as_deref(), sent.review_id.as_deref()),
            ("submitted", Some("C2"), Some(review.id.as_str()))
        );
        assert_eq!((sent.start_line, sent.end_line), (3, 4), "stored where it was sent");
        assert_eq!(sent.context_before, "zero\none");
        // The outdated draft wasn't sent, and stays a draft that can still be edited.
        assert_eq!((stored(&gone.id).status.as_str(), stored(&gone.id).label), ("draft", None));
        assert!(store.update_draft_comment(&a.id, "x").is_err(), "submitted can't be edited");

        // Nothing left to send.
        assert!(prepare(&store, &sid, p, "feat", "main", None).is_err());
    }

    #[test]
    fn a_review_without_summary_or_original_side_has_neither_line() {
        let c = ReviewComment {
            id: "c".into(),
            session_id: "s".into(),
            review_id: None,
            file_path: "f.rs".into(),
            side: Side::Modified,
            start_line: 1,
            end_line: 1,
            code_snippet: "x".into(),
            context_before: String::new(),
            context_after: String::new(),
            anchor_ref: String::new(),
            body: "b".into(),
            status: "draft".into(),
            created_at: String::new(),
            label: None,
            outdated: false,
        };
        let s = SubmittedComment {
            id: "c".into(),
            label: "C1".into(),
            start_line: 1,
            end_line: 1,
            anchor: comments::anchor("\nfn x() {}\n", 1, 2).unwrap(),
        };
        let reviewed = Reviewed { branch: "b", base_branch: "main", merge_base: "abc" };
        let text = prompt(&reviewed, None, &[(&c, &s)]);
        assert!(text.starts_with(
            "[CODE REVIEW from Agent Studio]\n\
             Reviewing the working tree of branch b against main (merge base abc).\n\
             \n[C1] f.rs, line 1 (modified)\n\n    fn x() {}\nComment: b\n"
        ));
        assert!(text.ends_with("[REVIEW REPLY]\nC1: ...\n[/REVIEW REPLY]\nWrite anything else before the block.\n"));
        assert!(!text.contains("Overall") && !text.contains("(original) means"));
    }
}
