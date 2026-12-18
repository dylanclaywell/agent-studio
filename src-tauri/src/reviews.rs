//! Submitting a review (design doc §5.5, §7): a session's draft comments, placed on the
//! files as they are now, go to the agent as one message. Each gets a short ID (C1, C2,
//! ...) so the agent's reply can be matched back to it. An approval is a review too, with
//! or without comments (which then don't block it).

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Value, json};

use crate::comments::{self, Anchor, ReviewComment, Side};
use crate::error::{AppError, AppResult};
use crate::git;
use crate::mcp::Tool;
use crate::sessions::{AppEvent, Emitter};
use crate::store::{Store, guard};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: String,
    pub session_id: String,
    /// The overall message, if any.
    pub summary: Option<String>,
    /// An approval rather than a review. Reviews submitted before this was recorded
    /// read as reviews.
    pub approval: bool,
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
    pub approve: bool,
    pub comments: Vec<SubmittedComment>,
    pub text: String,
}

/// Puts the session's drafts in a review message, or an approval (`approve`, which
/// needs no drafts). Outdated drafts are left out (their code isn't in the file to point
/// at) and stay drafts.
/// In tests; the commands read the store and run git separately, to let go of the lock.
#[cfg(test)]
pub fn prepare(
    store: &Store,
    session_id: &str,
    worktree: &Path,
    reviewed: (&str, &str),
    summary: Option<&str>,
    approve: bool,
) -> AppResult<Prepared> {
    let stored = store.list_comments(session_id)?;
    let last_label = store.last_label_number(session_id)?;
    prepare_from(stored, last_label, worktree, reviewed, summary, approve)
}

/// `prepare` for the session's comments as stored, and the last label number its
/// reviews used. It only runs git, so the store's lock needn't be held meanwhile.
pub fn prepare_from(
    stored: Vec<ReviewComment>,
    last_label: u32,
    worktree: &Path,
    reviewed: (&str, &str),
    summary: Option<&str>,
    approve: bool,
) -> AppResult<Prepared> {
    let (branch, base_branch) = reviewed;
    let summary = summary.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let mut drafts: Vec<ReviewComment> = comments::place(stored, worktree, base_branch, None)
        .into_iter()
        .filter(|c| c.status == "draft" && !c.outdated)
        .collect();
    if drafts.is_empty() && !approve {
        return Err(AppError::Invalid(
            "there are no draft comments to submit (outdated ones aren't sent)".into(),
        ));
    }
    drafts.sort_by(|a, b| {
        (&a.file_path, a.start_line, a.side.as_str()).cmp(&(&b.file_path, b.start_line, b.side.as_str()))
    });
    // IDs carry on from the session's earlier reviews, so each names one comment.
    let first = last_label + 1;
    let mut submitted = Vec::with_capacity(drafts.len());
    for (i, c) in drafts.iter().enumerate() {
        // Placed on this text by `list`, so it's readable (it isn't outdated).
        let text = comments::own_text(worktree, base_branch, c).unwrap_or_default();
        submitted.push(SubmittedComment {
            id: c.id.clone(),
            label: format!("C{}", first + i as u32),
            start_line: c.start_line,
            end_line: c.end_line,
            anchor: comments::anchor(&text, c.start_line, c.end_line)?,
        });
    }
    let items: Vec<(&ReviewComment, &SubmittedComment)> = drafts.iter().zip(&submitted).collect();
    let merge_base = git::run(worktree, &["merge-base", base_branch, "HEAD"])?;
    let reviewed = Reviewed { branch, base_branch, merge_base: &merge_base };
    let text = prompt(&reviewed, summary.as_deref(), &items, approve);
    Ok(Prepared { summary, approve, comments: submitted, text })
}

/// Marks the block of per-comment replies the agent ends with; only it is parsed.
pub const REPLY_START: &str = "[REVIEW REPLY]";
pub const REPLY_END: &str = "[/REVIEW REPLY]";

/// Added to the agent's system prompt (launch.rs), so it knows the review messages'
/// conventions from the start of a session, not only from each message. One line, with
/// no quotes or percent signs, since it's passed on the command line. The CLI records a
/// conversation's system prompt on its first request, so this reaches conversations
/// started after it was added (or changed), and others once they're compacted.
pub const SYSTEM_PROMPT: &str = "Agent Studio, the app running this session, sends code \
review messages headed [CODE REVIEW from Agent Studio] and follow-ups in a comment's \
thread headed [REVIEW THREAD from Agent Studio]. They come from the user reviewing your \
changes. Answer each in the [REVIEW REPLY] block the message asks for, one line per \
comment ID: the user reads those replies in each comment's thread in the review view, \
not in the chat, so put your whole answer to a comment there. If you need to ask the user \
something about a comment, ask it inside the block on that comment's line. Write anything \
else before the block.";

const INSTRUCTIONS: &str = "
Address each comment. If a comment asks a question, answer it without changing
code; change code only where a comment asks for a change. If the overall message
conflicts with these instructions, follow the overall message.
";

/// What an approval asks of the agent: the next step is its call.
const APPROVED: &str = "
The reviewer approved these changes. Decide what to do next (for example, commit,
or carry on with the next step of your plan), following the user's and the
repository's instructions.
";

/// The comments in an approval are suggestions.
const APPROVED_WITH_COMMENTS: &str = "
The reviewer approved these changes; the comments are suggestions and don't block
the approval. Address them as you see fit: if a comment asks a question, answer it
without changing code. Then decide what to do next (for example, commit, or carry
on with the next step of your plan), following the user's and the repository's
instructions.
";

/// Asks for the reply block, one line per comment.
const REPLY_INSTRUCTIONS: &str = "
End your reply with this block, one line per comment, starting with its ID,
saying what you changed or why you didn't. If you need to ask the reviewer
something about a comment, ask it on that comment's line; they answer in the
comment's thread:
";

/// The review message (design doc §7), or an approval's.
pub fn prompt(
    reviewed: &Reviewed,
    summary: Option<&str>,
    comments: &[(&ReviewComment, &SubmittedComment)],
    approve: bool,
) -> String {
    let short = &reviewed.merge_base[..reviewed.merge_base.len().min(8)];
    let header = if approve { "[REVIEW APPROVED from Agent Studio]" } else { "[CODE REVIEW from Agent Studio]" };
    let mut out = format!(
        "{header}\n\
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
        out.push_str(&format!("\n[{}] {}, {lines} ({})\n", s.label, c.file_path, c.side_label()));
        for line in s.anchor.code_snippet.split('\n') {
            out.push_str(format!("    {line}").trim_end());
            out.push('\n');
        }
        out.push_str(&format!("Comment: {}\n", c.body));
    }
    if comments.iter().any(|(c, _)| c.side == Side::Original && c.text_ref.is_none()) {
        out.push_str(
            "\n(original) means the lines are in the base branch's version of the file, \
             before your changes; (modified) means the file as it is now.\n",
        );
    }
    out.push_str(&pinned_note(comments.iter().map(|(c, _)| *c)));
    out.push_str(match (approve, comments.is_empty()) {
        (true, true) => return out + APPROVED,
        (true, false) => APPROVED_WITH_COMMENTS,
        (false, _) => INSTRUCTIONS,
    });
    out.push_str(REPLY_INSTRUCTIONS);
    out.push_str(REPLY_START);
    out.push('\n');
    for (_, s) in comments {
        out.push_str(&format!("{}: ...\n", s.label));
    }
    out.push_str(REPLY_END);
    out.push_str("\nWrite anything else before the block.\n");
    out
}

/// Explains "as of commit" (`ReviewComment::side_label`), if any comment has it.
fn pinned_note<'a>(comments: impl IntoIterator<Item = &'a ReviewComment>) -> String {
    if comments.into_iter().any(|c| c.text_ref.is_some()) {
        "\n\"as of commit X\" means the line numbers are in that commit's version of the \
         file (git show X:<path>); the code may have changed since.\n"
            .to_string()
    } else {
        String::new()
    }
}

/// Notes which message carries the review's comments, before it's sent: its turn may
/// start before `send` returns.
pub fn mark_sent(store: &Store, prepared: &Prepared) -> AppResult<()> {
    let ids: Vec<String> = prepared.comments.iter().map(|c| c.id.clone()).collect();
    store.mark_sent(&ids, &message_ref(&prepared.text))
}

/// Records a review once its message is sent.
pub fn record(store: &Store, session_id: &str, prepared: &Prepared) -> AppResult<Review> {
    store.insert_review(session_id, prepared.summary.as_deref(), prepared.approve, &prepared.comments)
}

/// A reply in a submitted comment's thread, ready to send on its own.
#[derive(Debug, Clone)]
pub struct ThreadReply {
    pub comment_id: String,
    pub body: String,
    pub text: String,
}

/// Puts the user's reply in a comment's thread in a message of its own: the comment,
/// the thread so far, the reply, and the block to answer in.
/// In tests; the commands read the store and run git separately, to let go of the lock.
#[cfg(test)]
pub fn prepare_thread_reply(
    store: &Store,
    session_id: &str,
    worktree: &Path,
    base_branch: &str,
    comment_id: &str,
    body: &str,
) -> AppResult<ThreadReply> {
    thread_reply_from(store.list_comments(session_id)?, worktree, base_branch, comment_id, body)
}

/// `prepare_thread_reply` for the session's comments as stored. It only runs git, so the
/// store's lock needn't be held meanwhile.
pub fn thread_reply_from(
    stored: Vec<ReviewComment>,
    worktree: &Path,
    base_branch: &str,
    comment_id: &str,
    body: &str,
) -> AppResult<ThreadReply> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::Invalid("a reply needs some text".into()));
    }
    let comment = comments::place(stored, worktree, base_branch, None)
        .into_iter()
        .find(|c| c.id == comment_id)
        .ok_or_else(|| AppError::Invalid(format!("no comment with id {comment_id} in this session")))?;
    if !matches!(comment.status.as_str(), "submitted" | "addressed") || comment.label.is_none() {
        return Err(AppError::Invalid(
            "only a comment that has been sent, and isn't resolved, can be replied to".into(),
        ));
    }
    Ok(ThreadReply {
        comment_id: comment.id.clone(),
        body: body.to_string(),
        text: thread_prompt(&comment, body),
    })
}

/// The message for a reply in a thread (design doc §7).
pub fn thread_prompt(c: &ReviewComment, body: &str) -> String {
    let label = c.label.as_deref().unwrap_or("C?");
    let lines = if c.start_line == c.end_line {
        format!("line {}", c.start_line)
    } else {
        format!("lines {}–{}", c.start_line, c.end_line)
    };
    let changed = if c.outdated { "; this code has since changed" } else { "" };
    let mut out = format!(
        "[REVIEW THREAD from Agent Studio]\n\
         More on review comment {label}: {}, {lines} ({}{changed})\n",
        c.file_path,
        c.side_label()
    );
    for line in c.code_snippet.split('\n') {
        out.push_str(format!("    {line}").trim_end());
        out.push('\n');
    }
    out.push_str(&format!("Comment: {}\n", c.body));
    out.push_str(pinned_note([c]).trim_start());
    for m in &c.thread {
        let who = if m.author == "agent" { "You" } else { "Reviewer" };
        out.push_str(&format!("{who}: {}\n", m.body));
    }
    out.push_str(&format!("Reviewer, now: {body}\n"));
    out.push_str(&format!(
        "\nAnswer in the review thread, not the chat: put your whole answer in this block,\n\
         even if it's a question back to the reviewer, who reads and answers it in the\n\
         thread. Change code only if the reviewer asks for a change.\n\
         {REPLY_START}\n{label}: ...\n{REPLY_END}\n"
    ));
    out
}

/// Notes the thread reply's message before it's sent (see `mark_sent`).
pub fn mark_thread_reply_sent(store: &Store, reply: &ThreadReply) -> AppResult<()> {
    store.mark_sent(std::slice::from_ref(&reply.comment_id), &message_ref(&reply.text))
}

/// Records a thread reply once its message is sent: it joins the thread, and the
/// comment waits for the agent again.
pub fn record_thread_reply(store: &Store, reply: &ThreadReply) -> AppResult<ReviewComment> {
    store.add_thread_message(&reply.comment_id, "user", &reply.body)?;
    store.get_comment(&reply.comment_id)
}

/// The per-comment replies in the last `[REVIEW REPLY]` block of `text`, as (label,
/// reply) pairs. Only the block is read, so the agent can write anything before it.
/// Lenient about what models tend to add: list markers, bold or code around the label,
/// a missing end marker, and replies that run onto further lines. A label left as the
/// template's "..." or empty is skipped. A repeated label keeps its last reply.
pub fn parse_reply(text: &str) -> Vec<(String, String)> {
    let Some(start) = text.rfind(REPLY_START) else {
        return Vec::new();
    };
    let block = &text[start + REPLY_START.len()..];
    let block = block.find(REPLY_END).map_or(block, |end| &block[..end]);

    let mut replies: Vec<(String, String)> = Vec::new();
    for line in block.lines() {
        match reply_line(line) {
            Some((label, reply)) => {
                replies.retain(|(l, _)| *l != label);
                replies.push((label, reply.to_string()));
            }
            // A line that doesn't start a reply continues the one before it.
            None if !line.trim().is_empty() => {
                if let Some((_, reply)) = replies.last_mut() {
                    reply.push('\n');
                    reply.push_str(line.trim());
                }
            }
            None => {}
        }
    }
    replies
        .into_iter()
        .map(|(l, r)| (l, r.trim().to_string()))
        .filter(|(_, r)| !r.is_empty() && r != "..." && r != "…")
        .collect()
}

/// "C3: text", optionally as "- **C3:** text", "`C3`: text" and the like.
fn reply_line(line: &str) -> Option<(String, &str)> {
    let mut rest = line.trim_start();
    for marker in ["- ", "* ", "• "] {
        rest = rest.strip_prefix(marker).unwrap_or(rest);
    }
    let rest = rest.trim_start_matches(['*', '`', '_']);
    let digits = rest.strip_prefix('C')?;
    let n = digits.chars().take_while(char::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    let after = digits[n..].trim_start_matches(['*', '`', '_']);
    let reply = after.strip_prefix(':')?;
    let reply = reply.trim_start_matches(['*', '`', '_']);
    Some((format!("C{}", &digits[..n]), reply.trim()))
}

/// Saves the agent's replies in `text` (a turn's final response) to their comments'
/// threads (see `Store::reply_target` for which comment a label means). Returns how
/// many comments got a reply.
pub fn apply_reply(store: &Store, session_id: &str, text: &str) -> AppResult<usize> {
    let mut updated = 0;
    for (label, reply) in parse_reply(text) {
        if let Some(id) = store.reply_target(session_id, &label)? {
            store.add_thread_message(&id, "agent", &reply)?;
            updated += 1;
        }
    }
    Ok(updated)
}

/// A turn began with `text`: if it carries review comments, they're what it should answer.
pub fn turn_started(store: &Store, session_id: &str, text: &str) -> AppResult<()> {
    store.mark_in_turn(session_id, &message_ref(text))?;
    Ok(())
}

/// Identifies a message's text when its turn starts. Trimmed, because a terminal
/// reports a pasted message without its trailing newline.
pub fn message_ref(text: &str) -> String {
    comments::content_ref(text.trim())
}

/// A turn ended with `text` as its final response (none if it was interrupted): replies
/// are saved, and comments it was asked about and didn't answer are marked missed.
pub fn turn_ended(store: &Store, session_id: &str, text: Option<&str>) -> AppResult<()> {
    if let Some(text) = text {
        apply_reply(store, session_id, text)?;
    }
    store.finish_turn(session_id)?;
    Ok(())
}

/// The reply tool's name in the CLI's permission rules: `mcp__<server>__<tool>`.
pub const REPLY_PERMISSION_NAME: &str = "mcp__agent-studio__reply_to_review";

/// The tool a feature session's agent answers review comments with. Its description has
/// to be enough to use it well: a resumed conversation keeps the system prompt it started
/// with.
pub fn reply_tool(store: Arc<Mutex<Store>>, emit: Emitter, session_id: &str) -> Tool {
    let session_id = session_id.to_string();
    Tool {
        name: "reply_to_review",
        description: "Answer review comments that Agent Studio sent you (in messages headed [CODE REVIEW], \
            [REVIEW APPROVED] or [REVIEW THREAD] from Agent Studio), by their IDs: C1, C2, and so on. Each \
            reply goes into that comment's thread in the review view, where the user reads it, not in the \
            chat: put your whole answer to a comment in its reply, a question back to the reviewer included. \
            Answer several comments in one call, one reply per comment. Markdown is fine. If an ID isn't a \
            comment waiting for an answer, or a reply is empty, the call is rejected and nothing is saved.",
        input_schema: json!({
            "type": "object",
            "properties": {
                "replies": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string", "description": "The comment's ID, such as C3." },
                            "body": {
                                "type": "string",
                                "description": "Your answer: what you changed and why, or why you didn't, or your answer to the question."
                            }
                        },
                        "required": ["id", "body"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["replies"],
            "additionalProperties": false
        }),
        call: Box::new(move |args| {
            let saved = guard(&store)
                .map_err(|e| e.to_string())
                .and_then(|store| save_replies(&store, &session_id, args))
                .map_err(|e| format!("Nothing was saved. Fix this and call again with every reply:\n{e}"))?;
            emit(AppEvent { name: "review-reply", payload: json!({ "sessionId": session_id }) });
            Ok(format!("Saved your replies to {}. The user reads them in the comments' threads.", saved.join(", ")))
        }),
    }
}

/// Checks every reply in the tool's `args`, then saves them all, or none if any is wrong.
/// Returns the IDs answered, or every problem found, one per line.
fn save_replies(store: &Store, session_id: &str, args: &Value) -> Result<Vec<String>, String> {
    let Some(entries) = args.get("replies").and_then(Value::as_array).filter(|r| !r.is_empty()) else {
        return Err("replies must be a list with at least one reply".into());
    };
    let mut problems = Vec::new();
    let (mut labels, mut replies) = (Vec::new(), Vec::new());
    for (i, entry) in entries.iter().enumerate() {
        let id = entry.get("id").and_then(Value::as_str).map(|id| id.trim().trim_matches(['[', ']']).to_uppercase());
        let Some(label) = id.filter(|id| !id.is_empty()) else {
            problems.push(format!("reply {} has no id", i + 1));
            continue;
        };
        let body = entry.get("body").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if body.is_empty() {
            problems.push(format!("{label}: the reply is empty"));
        }
        if labels.contains(&label) {
            problems.push(format!("{label} appears more than once: put your whole answer in one reply"));
            continue;
        }
        match store.reply_target(session_id, &label) {
            Ok(Some(comment_id)) => replies.push((comment_id, body.to_string())),
            Ok(None) => problems.push(format!(
                "{label} isn't a review comment waiting for an answer in this session (no such ID, or it's resolved)"
            )),
            Err(e) => problems.push(format!("{label}: {e}")),
        }
        labels.push(label);
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    store.add_agent_replies(&replies).map_err(|e| e.to_string())?;
    Ok(labels)
}

/// What `reply_to_comment` returns: the comment with its thread, and the message as
/// sent.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadReplySent {
    pub comment: ReviewComment,
    pub text: String,
}

/// What `submit_review` returns: the review, and the message as sent.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submitted {
    pub review: Review,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_known_by_its_text_without_surrounding_whitespace() {
        assert_eq!(message_ref("review
C1: x
"), message_ref("

review
C1: x"));
        assert_ne!(message_ref("review
C1: x"), message_ref("review
C1: y"));
    }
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
                &crate::review::Range::All,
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
        let prepared = prepare(&store, &sid, p, ("feat", "main"), Some("  Nearly there.  "), false).unwrap();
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
             saying what you changed or why you didn't. If you need to ask the reviewer\n\
             something about a comment, ask it on that comment's line; they answer in the\n\
             comment's thread:\n\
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
        assert!(!review.approval);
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
        assert!(prepare(&store, &sid, p, ("feat", "main"), None, false).is_err());
    }

    #[test]
    fn replies_are_read_from_the_last_block_only() {
        let text = "I looked at C1: it was fine.\n\
                    [REVIEW REPLY]\nC1: an earlier draft\n[/REVIEW REPLY]\n\
                    Then:\n\
                    [REVIEW REPLY]\n\
                    C1: Renamed it.\n\
                    - **C2:** Kept it; the caller\n  needs the old name.\n\
                    `C3`: ...\n\
                    C4:\n\
                    * C10**:** Done.\n\
                    C2: Kept it, see above.\n\
                    [/REVIEW REPLY]\n\
                    C5: after the block, so ignored";
        assert_eq!(
            parse_reply(text),
            [
                ("C1".to_string(), "Renamed it.".to_string()),
                ("C10".into(), "Done.".into()),
                ("C2".into(), "Kept it, see above.".into()),
            ]
        );
        // A continued line, and no end marker.
        assert_eq!(
            parse_reply("[REVIEW REPLY]\nC2: Kept it; the caller\n  needs the old name.\n"),
            [("C2".to_string(), "Kept it; the caller\nneeds the old name.".to_string())]
        );
        assert!(parse_reply("C1: no block at all").is_empty());
        assert!(parse_reply("[REVIEW REPLY]\nChanges: none\n[/REVIEW REPLY]").is_empty());
    }

    #[test]
    fn replies_land_in_threads_and_unanswered_comments_are_flagged() {
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join("a.txt"), "one\n").unwrap();
        git::test_support::commit_all(p, "a");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);
        let add = |line, body: &str| {
            comments::add(
                &store,
                &sid,
                p,
                "main",
                &NewComment {
                    file_path: "a.txt".into(),
                    side: Side::Modified,
                    start_line: line,
                    end_line: line,
                    body: body.into(),
                },
                &crate::review::Range::All,
            )
            .unwrap()
        };
        // As the commands do: the message is noted before it's sent, recorded after.
        let submit = || {
            let prepared = prepare(&store, &sid, p, ("feat", "main"), None, false).unwrap();
            mark_sent(&store, &prepared).unwrap();
            record(&store, &sid, &prepared).unwrap();
            prepared.text
        };
        let reply_in_thread = |id: &str, body: &str| {
            let reply = prepare_thread_reply(&store, &sid, p, "main", id, body).unwrap();
            mark_thread_reply_sent(&store, &reply).unwrap();
            record_thread_reply(&store, &reply).unwrap();
            reply.text
        };
        let get = |id: &str| store.get_comment(id).unwrap();
        let thread = |id: &str| {
            get(id).thread.into_iter().map(|m| (m.author, m.body)).collect::<Vec<_>>()
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());

        assert_eq!(apply_reply(&store, &sid, "[REVIEW REPLY]\nC1: x").unwrap(), 0, "no review yet");
        let first = add(2, "two?");
        let first_review = submit(); // first is C1
        let (second, third) = (add(1, "one?"), add(3, "three?"));
        let second_review = submit();
        // IDs carry on across the session's reviews, so each names one comment.
        let label = |id: &str| get(id).label.unwrap();
        assert_eq!([label(&first.id), label(&second.id), label(&third.id)], ["C1", "C2", "C3"]);
        assert!(second_review.contains("[C2] a.txt, line 1") && !second_review.contains("[C1]"));

        // The second review's turn answers C2 only; C3 is left unanswered and flagged.
        turn_started(&store, &sid, &second_review).unwrap();
        let text = "Done.\n[REVIEW REPLY]\nC2: Kept.\nC9: no such comment\n[/REVIEW REPLY]";
        turn_ended(&store, &sid, Some(text)).unwrap();
        assert_eq!(thread(&second.id), [pair("agent", "Kept.")]);
        assert_eq!((get(&second.id).status.as_str(), get(&second.id).missed_reply), ("addressed", false));
        assert_eq!((get(&third.id).status.as_str(), get(&third.id).missed_reply), ("submitted", true));
        assert!(thread(&first.id).is_empty() && !get(&first.id).missed_reply, "not in that turn");

        // A reply in the unanswered thread goes on its own, and the comment waits again.
        let text = reply_in_thread(&third.id, "  Why three?  ");
        assert!(text.starts_with(
            "[REVIEW THREAD from Agent Studio]\nMore on review comment C3: a.txt, line 3 (modified)\n    three\n\
             Comment: three?\nReviewer, now: Why three?\n"
        ));
        assert!(text.ends_with("[REVIEW REPLY]\nC3: ...\n[/REVIEW REPLY]\n"));
        assert_eq!((get(&third.id).status.as_str(), get(&third.id).missed_reply), ("submitted", false));
        turn_started(&store, &sid, &text).unwrap();
        turn_ended(&store, &sid, Some("[REVIEW REPLY]\nC3: Because\nit counts.\n[/REVIEW REPLY]")).unwrap();
        assert_eq!(thread(&third.id), [pair("user", "Why three?"), pair("agent", "Because\nit counts.")]);
        assert_eq!(get(&third.id).status, "addressed");

        // The next message shows the whole thread so far.
        let text = reply_in_thread(&third.id, "OK, and four?");
        assert!(text.contains("Comment: three?\nReviewer: Why three?\nYou: Because\nit counts.\nReviewer, now: OK, and four?\n"));
        // A turn cut short (interrupted: no final text) leaves it flagged, not waiting.
        turn_started(&store, &sid, &text).unwrap();
        turn_ended(&store, &sid, None).unwrap();
        assert!(get(&third.id).missed_reply);

        // A reply outside any turn about it still finds its comment by ID.
        turn_ended(&store, &sid, Some("[REVIEW REPLY]\nC1: late answer")).unwrap();
        assert_eq!(thread(&first.id), [pair("agent", "late answer")]);
        assert_eq!(thread(&second.id).len(), 1);
        let _ = first_review;

        // Only sent, unresolved comments can be replied to, with some text.
        let draft = add(2, "draft");
        assert!(prepare_thread_reply(&store, &sid, p, "main", &draft.id, "x").is_err());
        assert!(prepare_thread_reply(&store, &sid, p, "main", &second.id, "  ").is_err());
        assert!(store.resolve_comment(&draft.id).is_err());
        assert_eq!(store.resolve_comment(&second.id).unwrap().status, "resolved");
        assert!(prepare_thread_reply(&store, &sid, p, "main", &second.id, "x").is_err());
        // A resolved comment keeps its thread and takes no more replies.
        turn_ended(&store, &sid, Some("[REVIEW REPLY]\nC2: again")).unwrap();
        assert_eq!(thread(&second.id), [pair("agent", "Kept.")]);

        // Reopened, it goes back to addressed (the agent has replied) and takes replies.
        assert!(store.reopen_comment(&third.id).is_err(), "only a resolved comment reopens");
        assert_eq!(store.reopen_comment(&second.id).unwrap().status, "addressed");
        assert!(prepare_thread_reply(&store, &sid, p, "main", &second.id, "x").is_ok());
        // With no reply from the agent, it goes back to waiting for one.
        let _ = submit(); // the draft above becomes C4
        store.resolve_comment(&draft.id).unwrap();
        assert_eq!(store.reopen_comment(&draft.id).unwrap().status, "submitted");

        // The session's reviews, oldest first.
        let reviews = store.list_reviews(&sid).unwrap();
        let ids: Vec<_> = reviews.iter().map(|r| r.comment_ids.clone()).collect();
        assert_eq!(ids, [vec![first.id.clone()], vec![second.id.clone(), third.id.clone()], vec![draft.id.clone()]]);
        assert!(store.list_reviews("other").unwrap().is_empty());
    }

    #[test]
    fn an_approval_needs_no_drafts_and_leaves_the_next_step_to_the_agent() {
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join("a.txt"), "one\n").unwrap();
        git::test_support::commit_all(p, "a");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\ntwo\n").unwrap();
        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);

        assert!(prepare(&store, &sid, p, ("feat", "main"), None, false).is_err(), "a review needs drafts");
        let merge_base = git::run(p, &["merge-base", "main", "HEAD"]).unwrap();
        let prepared = prepare(&store, &sid, p, ("feat", "main"), Some(" Ship it. "), true).unwrap();
        assert!(prepared.comments.is_empty());
        assert_eq!(
            prepared.text,
            format!(
                "[REVIEW APPROVED from Agent Studio]\n\
                 Reviewing the working tree of branch feat against main (merge base {}).\n\
                 Overall: Ship it.\n\
                 \n\
                 The reviewer approved these changes. Decide what to do next (for example, commit,\n\
                 or carry on with the next step of your plan), following the user's and the\n\
                 repository's instructions.\n",
                &merge_base[..8]
            )
        );
        mark_sent(&store, &prepared).unwrap();
        let review = record(&store, &sid, &prepared).unwrap();
        assert!(review.comment_ids.is_empty());
        assert!(review.approval, "recorded as an approval");
    }

    #[test]
    fn comments_in_an_approval_are_suggestions_with_a_reply_block() {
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
            body: "nit: rename".into(),
            status: "draft".into(),
            created_at: String::new(),
            label: None,
            thread: Vec::new(),
            missed_reply: false,
            outdated: false,
            text_ref: None,
            view_lines: None,
        };
        let s = SubmittedComment {
            id: "c".into(),
            label: "C4".into(),
            start_line: 1,
            end_line: 1,
            anchor: comments::anchor("fn x() {}\n", 1, 1).unwrap(),
        };
        let reviewed = Reviewed { branch: "b", base_branch: "main", merge_base: "abc" };
        let text = prompt(&reviewed, None, &[(&c, &s)], true);
        assert!(text.starts_with("[REVIEW APPROVED from Agent Studio]\n"));
        assert!(text.contains("[C4] f.rs, line 1 (modified)\n    fn x() {}\nComment: nit: rename\n"));
        assert!(text.contains("the comments are suggestions and don't block\nthe approval."));
        assert!(!text.contains("Address each comment."));
        assert!(text.ends_with("[REVIEW REPLY]\nC4: ...\n[/REVIEW REPLY]\nWrite anything else before the block.\n"));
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
            thread: Vec::new(),
            missed_reply: false,
            outdated: false,
            text_ref: None,
            view_lines: None,
        };
        let s = SubmittedComment {
            id: "c".into(),
            label: "C1".into(),
            start_line: 1,
            end_line: 1,
            anchor: comments::anchor("\nfn x() {}\n", 1, 2).unwrap(),
        };
        let reviewed = Reviewed { branch: "b", base_branch: "main", merge_base: "abc" };
        let text = prompt(&reviewed, None, &[(&c, &s)], false);
        assert!(text.starts_with(
            "[CODE REVIEW from Agent Studio]\n\
             Reviewing the working tree of branch b against main (merge base abc).\n\
             \n[C1] f.rs, line 1 (modified)\n\n    fn x() {}\nComment: b\n"
        ));
        assert!(text.ends_with("[REVIEW REPLY]\nC1: ...\n[/REVIEW REPLY]\nWrite anything else before the block.\n"));
        assert!(!text.contains("Overall") && !text.contains("(original) means"));
    }

    #[test]
    fn a_comment_written_on_a_commit_names_it() {
        let c = ReviewComment {
            id: "c".into(),
            session_id: "s".into(),
            review_id: None,
            file_path: "f.rs".into(),
            side: Side::Original,
            start_line: 2,
            end_line: 2,
            code_snippet: "old()".into(),
            context_before: String::new(),
            context_after: String::new(),
            anchor_ref: String::new(),
            body: "why remove this?".into(),
            status: "submitted".into(),
            created_at: String::new(),
            label: Some("C3".into()),
            thread: Vec::new(),
            missed_reply: false,
            outdated: false,
            text_ref: Some(comments::TextRef { commit: "1234567890abcdef".into(), path: "f.rs".into() }),
            view_lines: None,
        };
        let s = SubmittedComment {
            id: "c".into(),
            label: "C3".into(),
            start_line: 2,
            end_line: 2,
            anchor: comments::anchor("a\nold()\n", 2, 2).unwrap(),
        };
        let reviewed = Reviewed { branch: "b", base_branch: "main", merge_base: "abc" };
        let text = prompt(&reviewed, None, &[(&c, &s)], false);
        assert!(text.contains("[C3] f.rs, line 2 (original, as of commit 12345678)\n    old()\n"));
        assert!(text.contains("\"as of commit X\" means the line numbers are in that commit's version"));
        // Its lines aren't the base branch's, so that explanation is left out.
        assert!(!text.contains("(original) means"));

        let thread = thread_prompt(&c, "still curious");
        assert!(thread.contains("More on review comment C3: f.rs, line 2 (original, as of commit 12345678)\n"));
        assert!(thread.contains("Comment: why remove this?\n\"as of commit X\" means"));
    }

    /// A session with comments C1–C3 sent in one review, whose turn has started; and the
    /// reply tool for it, with the events it sends.
    fn replying() -> (tempfile::TempDir, Arc<Mutex<Store>>, String, Vec<String>, Tool, Arc<Mutex<Vec<AppEvent>>>) {
        let repo = temp_repo("main");
        let p = repo.path();
        std::fs::write(p.join("a.txt"), "one\n").unwrap();
        git::test_support::commit_all(p, "a");
        git::run(p, &["checkout", "-q", "-b", "feat"]).unwrap();
        std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        let store = Store::open_in_memory().unwrap();
        let sid = session(&store, p);
        let ids: Vec<String> = (1..=3)
            .map(|line| {
                let new = NewComment { file_path: "a.txt".into(), side: Side::Modified, start_line: line, end_line: line, body: "why?".into() };
                comments::add(&store, &sid, p, "main", &new, &crate::review::Range::All).unwrap().id
            })
            .collect();
        let prepared = prepare(&store, &sid, p, ("feat", "main"), None, false).unwrap();
        mark_sent(&store, &prepared).unwrap();
        record(&store, &sid, &prepared).unwrap();
        turn_started(&store, &sid, &prepared.text).unwrap();
        let store = Arc::new(Mutex::new(store));
        let events: Arc<Mutex<Vec<AppEvent>>> = Arc::default();
        let sink = events.clone();
        let tool = reply_tool(store.clone(), Arc::new(move |e| sink.lock().unwrap().push(e)), &sid);
        (repo, store, sid, ids, tool, events)
    }

    #[test]
    fn the_reply_permission_name_matches_the_served_tool() {
        let (_repo, _store, _sid, _ids, tool, _events) = replying();
        assert_eq!(REPLY_PERMISSION_NAME, format!("mcp__{}__{}", crate::mcp::SERVER_NAME, tool.name));
    }

    #[test]
    fn tool_replies_show_at_once_and_address_their_comments_when_the_turn_ends() {
        let (_repo, store, sid, ids, tool, events) = replying();
        let get = |id: &str| store.lock().unwrap().get_comment(id).unwrap();
        let body = "Kept it.\n\n```rust\nlet x = 1;\n```";
        let said = (tool.call)(&json!({ "replies": [{ "id": "C1", "body": body }, { "id": " c2 ", "body": "Done." }] }));
        assert_eq!(said.unwrap(), "Saved your replies to C1, C2. The user reads them in the comments' threads.");
        // In the thread as written, but the comment isn't addressed until the turn ends.
        assert_eq!(get(&ids[0]).thread.iter().map(|m| (m.author.as_str(), m.body.as_str())).collect::<Vec<_>>(), [("agent", body)]);
        assert_eq!(get(&ids[0]).status, "submitted");
        let names: Vec<_> = events.lock().unwrap().iter().map(|e| (e.name, e.payload.clone())).collect();
        assert_eq!(names, [("review-reply", json!({ "sessionId": sid }))]);

        turn_ended(&store.lock().unwrap(), &sid, None).unwrap();
        let state = |id: &str| (get(id).status, get(id).missed_reply);
        assert_eq!(state(&ids[0]), ("addressed".to_string(), false));
        assert_eq!(state(&ids[1]), ("addressed".to_string(), false));
        assert_eq!(state(&ids[2]), ("submitted".to_string(), true), "asked about and not answered");

        // A later reply clears the mark, and the next turn's end addresses it.
        (tool.call)(&json!({ "replies": [{ "id": "C3", "body": "Late." }] })).unwrap();
        assert_eq!(state(&ids[2]), ("submitted".to_string(), false));
        turn_ended(&store.lock().unwrap(), &sid, Some("no block")).unwrap();
        assert_eq!(state(&ids[2]), ("addressed".to_string(), false));
        // A second reply is added to the thread.
        (tool.call)(&json!({ "replies": [{ "id": "C1", "body": "And more." }] })).unwrap();
        assert_eq!(get(&ids[0]).thread.len(), 2);
    }

    #[test]
    fn a_user_message_after_the_agents_reply_waits_for_a_new_one() {
        let (_repo, store, sid, ids, tool, _events) = replying();
        (tool.call)(&json!({ "replies": [{ "id": "C1", "body": "Done." }] })).unwrap();
        store.lock().unwrap().add_thread_message(&ids[0], "user", "Not quite.").unwrap();
        turn_ended(&store.lock().unwrap(), &sid, None).unwrap();
        assert_eq!(store.lock().unwrap().get_comment(&ids[0]).unwrap().status, "submitted");
    }

    #[test]
    fn a_bad_reply_call_saves_nothing_and_says_what_to_fix() {
        let (_repo, store, _sid, ids, tool, events) = replying();
        store.lock().unwrap().resolve_comment(&ids[2]).unwrap();
        let problem = |args: Value| (tool.call)(&args).unwrap_err();
        let said = problem(json!({ "replies": [
            { "id": "C1", "body": "Fine." },
            { "id": "C2", "body": "  " },
            { "id": "C3", "body": "Resolved already." },
            { "id": "C9", "body": "No such comment." },
            { "id": "C1", "body": "Twice." },
            { "body": "No ID." }
        ] }));
        assert_eq!(
            said,
            "Nothing was saved. Fix this and call again with every reply:\n\
             C2: the reply is empty\n\
             C3 isn't a review comment waiting for an answer in this session (no such ID, or it's resolved)\n\
             C9 isn't a review comment waiting for an answer in this session (no such ID, or it's resolved)\n\
             C1 appears more than once: put your whole answer in one reply\n\
             reply 6 has no id"
        );
        assert!(problem(json!({ "replies": [] })).ends_with("replies must be a list with at least one reply"));
        assert!(problem(json!({})).ends_with("replies must be a list with at least one reply"));
        assert!(ids.iter().all(|id| store.lock().unwrap().get_comment(id).unwrap().thread.is_empty()));
        assert!(events.lock().unwrap().is_empty());
    }
}
