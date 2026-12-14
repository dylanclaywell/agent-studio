//! Spec files: the markdown plans a planning skill writes into a session's worktree, in
//! `.claude/specs/`. Often gitignored, so a spec lives and dies with its worktree, but
//! that's up to the repository and the user; the app doesn't change it. The Plan view
//! lists and reads them. Only files directly in that folder can be read.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Where specs live, relative to the worktree.
pub const SPECS_DIR: &str = ".claude/specs";

/// The system prompt's sentences for feature sessions: where plans go, and to plan with
/// the app's plugin first. Firm, because a gentler "use the skill unless…" let the model
/// skip planning for a change it judged small (#23).
pub const SYSTEM_PROMPT: &str = "Plans go in .claude/specs/<task#>-<slug>.md (or <slug>.md \
without a task number), not in the scratchpad: Agent Studio's Plan panel shows them from \
there. Before changing code for a feature, task or bug fix, run the agent-studio:plan skill \
first, even for a small change. Skip it only if the user says so, or if this repository \
defines its own planning flow (in its CLAUDE.md or .claude/commands), and then follow that \
flow instead.";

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

/// How far the agent has got through its spec's slices, for the dashboard card.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceProgress {
    /// Slice headings with a checkbox, checked or not.
    pub total: usize,
    /// The checked ones, wherever they are.
    pub done: usize,
    /// The first unchecked slice; none when every slice is checked.
    pub current: Option<CurrentSlice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentSlice {
    /// Its place among the checkbox slice headings, from 1, whatever the heading numbers it.
    pub number: usize,
    pub title: String,
}

/// The progress through the newest spec in the worktree (the one the Plan panel opens
/// on). No spec, no slices, or a spec that can't be read all mean no progress, never an
/// error: this only decorates the card.
pub fn progress(worktree: &Path) -> Option<SliceProgress> {
    let newest = list_specs(worktree).ok()?.into_iter().next()?;
    parse_progress(&read_spec(worktree, &newest.name).ok()?)
}

/// Each `### [ ] Slice …` or `### [x] Slice …` heading is one slice: checked ones are
/// done, and the first unchecked one is current. Headings without a checkbox (a "Slice 4
/// background" section) and headings inside code blocks don't count.
pub fn parse_progress(text: &str) -> Option<SliceProgress> {
    let mut total = 0;
    let mut done = 0;
    let mut current = None;
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(marker) = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m)) {
            match fence {
                None => fence = Some(marker),
                Some(open) if open == marker => fence = None,
                Some(_) => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        let Some((checked, title)) = slice_heading(line) else { continue };
        total += 1;
        if checked {
            done += 1;
        } else if current.is_none() {
            current = Some(CurrentSlice { number: total, title });
        }
    }
    (total > 0).then_some(SliceProgress { total, done, current })
}

/// `### [x] Slice 4a — Title` → `(true, "Title")`. Any heading level; `[x]` or `[X]`.
fn slice_heading(line: &str) -> Option<(bool, String)> {
    let rest = line.strip_prefix('#')?.trim_start_matches('#');
    let rest = rest.strip_prefix([' ', '\t'])?.trim_start();
    let checked = match rest.get(..3)? {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    let rest = rest[3..].trim_start();
    let word = rest.get(..5)?;
    if !word.eq_ignore_ascii_case("slice") {
        return None;
    }
    // Past "Slice" and its label ("4a"), then the separator before the title.
    let after_word = &rest[5..];
    if !after_word.starts_with(char::is_whitespace) {
        return None;
    }
    let after_label = after_word.trim_start().trim_start_matches(|c: char| !c.is_whitespace() && !":.".contains(c));
    let title = after_label
        .trim_start_matches(|c: char| c.is_whitespace() || ":.-–—·".contains(c))
        .trim_end_matches(|c: char| c.is_whitespace() || c == '#')
        .to_string();
    Some((checked, title))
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

    fn current(number: usize, title: &str) -> Option<CurrentSlice> {
        Some(CurrentSlice { number, title: title.into() })
    }

    #[test]
    fn progress_through_lettered_slices_skips_background_and_code_blocks() {
        let text = include_str!("../tests/fixtures/specs/lettered-slices-with-background.md");
        assert_eq!(
            parse_progress(text),
            Some(SliceProgress {
                total: 5,
                done: 4,
                current: current(5, "Lexical search on the same filter; delete the old copies"),
            })
        );
    }

    #[test]
    fn current_is_the_first_unchecked_slice() {
        let text = "## Slices\n\n### [x] Slice 1: Done\n### [ ] Slice 2. Skipped for now\n### [X] Slice 3 - Done out of order\n### [ ] Slice 4 — Later\n";
        assert_eq!(parse_progress(text), Some(SliceProgress { total: 4, done: 2, current: current(2, "Skipped for now") }));
    }

    #[test]
    fn every_slice_checked_has_no_current() {
        let text = "### [x] Slice 1 — One\n\n#### [X] slice 2 — Two ##\n";
        assert_eq!(parse_progress(text), Some(SliceProgress { total: 2, done: 2, current: None }));
    }

    #[test]
    fn no_checkbox_slices_means_no_progress() {
        for text in [
            "",
            "# Plan\n\n## Slices\n\n### Slice 1 — No checkbox\n### Slice 2 — Nor here\n",
            "- [ ] Slice 1 — a list item, not a heading\n",
            "### [ ] 1. Numbered without the word\n",
            "### [ ] Slicer — not the word\n",
            "### [x]\n###[ ] Slice 1 — no space after the hashes\n",
            "```\n### [ ] Slice 1 — only in a code block\n```\n",
        ] {
            assert_eq!(parse_progress(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_slice_without_a_title_has_an_empty_one() {
        assert_eq!(parse_progress("### [ ] Slice 3\n").unwrap().current, current(1, ""));
    }

    #[test]
    fn progress_reads_the_newest_spec() {
        let w = worktree();
        write(w.path(), ".claude/specs/old.md", "### [ ] Slice 1 — Old plan\n", 100);
        write(w.path(), ".claude/specs/new.md", "### [x] Slice 1 — A\n### [ ] Slice 2 — B\n", 1);
        assert_eq!(progress(w.path()), Some(SliceProgress { total: 2, done: 1, current: current(2, "B") }));
    }

    #[test]
    fn progress_is_none_without_a_readable_spec() {
        assert_eq!(progress(tempfile::tempdir().unwrap().path()), None);
        let w = worktree();
        let big = format!("### [ ] Slice 1 — Big\n{}", "x".repeat(MAX_SPEC_BYTES as usize));
        write(w.path(), ".claude/specs/big.md", &big, 0);
        assert_eq!(progress(w.path()), None);
    }

    #[test]
    fn refuses_huge_files() {
        let w = worktree();
        let big = "x".repeat(MAX_SPEC_BYTES as usize + 1);
        write(w.path(), ".claude/specs/big.md", &big, 0);
        assert!(read_spec(w.path(), "big.md").unwrap_err().to_string().contains("too large"));
    }
}
