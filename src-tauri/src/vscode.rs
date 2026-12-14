//! Opening a worktree, or one of its files, in VS Code.
//!
//! `code <folder> --goto <file>[:<line>]`, verified against VS Code 1.150.0: it opens the
//! file in the window that has `<folder>` open even when another window was used more
//! recently, and when no window has the folder open it opens a new window on the folder
//! with the file in it. `code <folder>` alone brings up the folder's window the same way.
//! Returns in about a second, once VS Code has the request.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::error::{AppError, AppResult};
use crate::launch::{find_on_path, Program};

/// The `code` CLI on `PATH`; on Windows, `code.cmd` in VS Code's `bin` folder.
pub fn find_code(path_var: Option<&OsStr>) -> AppResult<Program> {
    find_on_path("code", path_var).ok_or_else(|| {
        AppError::Invalid(
            "could not find VS Code's command line (code) on PATH. Check that `code --version` \
             works in a terminal; VS Code's installer adds it."
                .into(),
        )
    })
}

/// The file at `rel` (a path from the change set, `/`-separated) inside `worktree`, if it
/// is a file there. A path leaving the worktree is refused.
pub fn worktree_file(worktree: &Path, rel: &str) -> AppResult<PathBuf> {
    let rel_path = Path::new(rel);
    if rel.is_empty() || !rel_path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(AppError::Invalid(format!("not a path in the worktree: {rel}")));
    }
    let file = worktree.join(rel_path);
    if !file.is_file() {
        return Err(AppError::Invalid(format!("{} doesn't exist in the worktree", rel)));
    }
    Ok(file)
}

/// The command that opens the VS Code window of `worktree`, with `file` in it (at `line`,
/// if given) when there is one.
/// A `.cmd` shim is started directly: Rust's standard library runs batch files through
/// cmd with arguments quoted for it (spaces in VS Code's own install path included).
pub fn open_command(program: &Program, worktree: &Path, file: Option<&Path>, line: Option<u32>) -> Command {
    let path = match program {
        Program::Exe(p) | Program::CmdShim(p) => p,
    };
    let mut cmd = Command::new(path);
    cmd.arg(worktree);
    if let Some(file) = file {
        let mut target = file.as_os_str().to_owned();
        if let Some(line) = line.filter(|l| *l > 0) {
            target.push(format!(":{line}"));
        }
        cmd.arg("--goto").arg(target);
    }
    crate::git::hide_console_window(&mut cmd);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_code_is_an_error_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        let err = find_code(Some(dir.path().as_os_str())).unwrap_err().to_string();
        assert!(err.contains("(code)"), "{err}");
        assert!(find_code(None).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn the_cmd_shim_in_vs_codes_bin_folder_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let shim = dir.path().join("code.cmd");
        std::fs::write(&shim, "").unwrap();
        assert_eq!(find_code(Some(dir.path().as_os_str())).unwrap(), Program::CmdShim(shim));
    }

    #[test]
    fn only_files_inside_the_worktree_are_opened() {
        let wt = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(wt.path().join("src")).unwrap();
        std::fs::write(wt.path().join("src").join("a.rs"), "").unwrap();
        assert_eq!(worktree_file(wt.path(), "src/a.rs").unwrap(), wt.path().join("src").join("a.rs"));
        for bad in ["", "../x", "src/../../x", "/etc/passwd", "src/missing.rs", "src"] {
            assert!(worktree_file(wt.path(), bad).is_err(), "{bad}");
        }
        #[cfg(windows)]
        assert!(worktree_file(wt.path(), r"C:\Windows\win.ini").is_err());
    }

    #[test]
    fn the_folder_comes_first_then_the_file_and_line() {
        let program = Program::Exe(PathBuf::from("code"));
        let args = |line| -> Vec<String> {
            open_command(&program, Path::new("wt"), Some(Path::new("wt/a.rs")), line)
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(args(Some(12)), ["wt", "--goto", "wt/a.rs:12"]);
        assert_eq!(args(None), ["wt", "--goto", "wt/a.rs"]);
        assert_eq!(args(Some(0)), ["wt", "--goto", "wt/a.rs"]);
    }

    #[test]
    fn without_a_file_only_the_folder_is_opened() {
        let program = Program::Exe(PathBuf::from("code"));
        let cmd = open_command(&program, Path::new("wt"), None, Some(3));
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["wt"]);
    }

    /// A stand-in `code.cmd`, in a folder with a space like VS Code's own, writes the
    /// arguments it got to a file: each arrives whole, spaces and `%` included.
    #[cfg(windows)]
    #[test]
    fn a_cmd_shim_gets_its_arguments_intact() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("Microsoft VS Code").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let out = dir.path().join("args.txt");
        let shim = bin.join("code.cmd");
        std::fs::write(
            &shim,
            format!(
                "@echo off\r\n>\"{out}\" echo [%~1]\r\n>>\"{out}\" echo [%~2]\r\n>>\"{out}\" echo [%~3]\r\n",
                out = out.display()
            ),
        )
        .unwrap();
        let wt = dir.path().join("my worktree 100%");
        let file = wt.join("src").join("a b.rs");
        let status = open_command(&Program::CmdShim(shim), &wt, Some(&file), Some(7)).status().unwrap();
        assert!(status.success());
        let got = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = got.lines().collect();
        assert_eq!(
            lines,
            [
                format!("[{}]", wt.display()),
                "[--goto]".to_string(),
                format!("[{}:7]", file.display()),
            ]
        );
    }
}
