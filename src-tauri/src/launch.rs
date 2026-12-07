//! Finding the `claude` executable and building the command that starts a session.
//! Flags are the ones verified in the design doc (§5.3) against recorded sessions.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{AppError, AppResult};
use crate::{modes, reviews};

/// How to start the CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// A real executable, started directly.
    Exe(PathBuf),
    /// An npm `.cmd` shim, which Windows can only start through `cmd /C`.
    CmdShim(PathBuf),
}

/// Looks for the CLI: the native install (`~/.local/bin`) first, then each `PATH`
/// directory, preferring an executable over a `.cmd` shim within a directory.
/// Takes the home directory and `PATH` value as arguments so tests can supply them.
pub fn find_claude(home: Option<&Path>, path_var: Option<&OsStr>) -> AppResult<Program> {
    let (exe, shim) = if cfg!(windows) {
        ("claude.exe", Some("claude.cmd"))
    } else {
        ("claude", None)
    };
    let native = home.map(|h| h.join(".local").join("bin").join(exe));
    if let Some(p) = native.filter(|p| p.is_file()) {
        return Ok(Program::Exe(p));
    }
    for dir in path_var.map(std::env::split_paths).into_iter().flatten() {
        if dir.join(exe).is_file() {
            return Ok(Program::Exe(dir.join(exe)));
        }
        if let Some(shim) = shim.map(|s| dir.join(s)).filter(|p| p.is_file()) {
            return Ok(Program::CmdShim(shim));
        }
    }
    Err(AppError::Invalid(
        "could not find the Claude Code CLI (claude) in ~/.local/bin or on PATH. \
         Install it, or check that `claude --version` works in a terminal."
            .into(),
    ))
}

/// [`find_claude`] with this process's home directory and `PATH`.
pub fn find_claude_from_env() -> AppResult<Program> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    find_claude(
        home.as_deref().map(Path::new),
        std::env::var_os("PATH").as_deref(),
    )
}

/// What a session's process is started with.
#[derive(Debug, Clone)]
pub struct LaunchSpec<'a> {
    pub claude_session_id: &'a str,
    /// A working mode (`auto`, `default`, ...) or `plan`.
    pub permission_mode: &'a str,
    /// Continue an existing conversation (`--resume`) rather than start one.
    pub resume: bool,
}

/// The CLI arguments for a session.
pub fn args(spec: &LaunchSpec) -> AppResult<Vec<String>> {
    let mode = match spec.permission_mode {
        "plan" => "plan".to_string(),
        // The CLI reports this mode as "default" but only accepts "manual" as a flag.
        "default" => "manual".to_string(),
        m => modes::validate(m)?,
    };
    let session_flag = if spec.resume {
        "--resume"
    } else {
        "--session-id"
    };
    Ok([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // Not in `claude --help`, but required for permission requests to reach the app.
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
        &mode,
        session_flag,
        spec.claude_session_id,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect())
}

/// The command to start a session in `cwd`, with stdin, stdout and stderr piped and
/// (on Windows) no console window.
pub fn command(program: &Program, spec: &LaunchSpec, cwd: &Path) -> AppResult<Command> {
    let mut args = args(spec)?;
    let mut cmd = match program {
        Program::Exe(path) => {
            // Text with spaces is quoted safely for an executable, so the review
            // conventions go in the system prompt.
            args.extend(["--append-system-prompt".to_string(), reviews::SYSTEM_PROMPT.to_string()]);
            Command::new(path)
        }
        Program::CmdShim(path) => {
            // Safe without extra quoting only because every argument is a flag, a mode
            // name or a UUID: none contain spaces or characters cmd treats specially.
            // So the system prompt text is left out; each review message carries its
            // own instructions.
            let mut c = Command::new("cmd");
            c.arg("/D").arg("/C").arg(path);
            c
        }
    };
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    const ID: &str = "8558244f-2fdd-41a9-a1ef-27fc823b87e6";

    fn spec(mode: &str, resume: bool) -> LaunchSpec<'_> {
        LaunchSpec {
            claude_session_id: ID,
            permission_mode: mode,
            resume,
        }
    }

    fn flag_value(args: &[String], flag: &str) -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .map(|i| args[i + 1].clone())
    }

    #[test]
    fn new_session_args() {
        let a = args(&spec("auto", false)).unwrap();
        assert_eq!(a[0], "-p");
        assert_eq!(flag_value(&a, "--input-format").unwrap(), "stream-json");
        assert_eq!(flag_value(&a, "--output-format").unwrap(), "stream-json");
        assert!(a.contains(&"--verbose".to_string()));
        assert!(a.contains(&"--include-partial-messages".to_string()));
        assert_eq!(flag_value(&a, "--permission-prompt-tool").unwrap(), "stdio");
        assert_eq!(flag_value(&a, "--permission-mode").unwrap(), "auto");
        assert_eq!(flag_value(&a, "--session-id").unwrap(), ID);
        assert!(!a.contains(&"--resume".to_string()));
    }

    #[test]
    fn resume_uses_resume_instead_of_session_id() {
        let a = args(&spec("acceptEdits", true)).unwrap();
        assert_eq!(flag_value(&a, "--resume").unwrap(), ID);
        assert!(!a.contains(&"--session-id".to_string()));
    }

    #[test]
    fn modes_map_to_cli_flag_values() {
        let mode = |m| flag_value(&args(&spec(m, false)).unwrap(), "--permission-mode").unwrap();
        assert_eq!(mode("default"), "manual");
        assert_eq!(mode("plan"), "plan");
        assert_eq!(mode("bypassPermissions"), "bypassPermissions");
        assert!(args(&spec("manual", false)).is_err());
        assert!(args(&spec("yolo", false)).is_err());
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    fn exe_name() -> &'static str {
        if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        }
    }

    #[test]
    fn native_install_wins_over_path() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let native = home.path().join(".local").join("bin").join(exe_name());
        touch(&native);
        touch(&bin.path().join(exe_name()));
        let path = OsString::from(bin.path());
        assert_eq!(
            find_claude(Some(home.path()), Some(&path)).unwrap(),
            Program::Exe(native)
        );
    }

    #[test]
    fn path_is_searched_in_order() {
        let empty_home = tempfile::tempdir().unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        touch(&second.path().join(exe_name()));
        let path = std::env::join_paths([first.path(), second.path()]).unwrap();
        assert_eq!(
            find_claude(Some(empty_home.path()), Some(&path)).unwrap(),
            Program::Exe(second.path().join(exe_name()))
        );
    }

    #[cfg(windows)]
    #[test]
    fn npm_shim_is_found_and_run_through_cmd() {
        let bin = tempfile::tempdir().unwrap();
        let shim = bin.path().join("claude.cmd");
        touch(&shim);
        let path = OsString::from(bin.path());
        let program = find_claude(None, Some(&path)).unwrap();
        assert_eq!(program, Program::CmdShim(shim.clone()));

        let cmd = command(&program, &spec("auto", false), bin.path()).unwrap();
        assert_eq!(cmd.get_program(), "cmd");
        let a: Vec<&OsStr> = cmd.get_args().collect();
        assert_eq!(
            a[..3],
            [OsStr::new("/D"), OsStr::new("/C"), shim.as_os_str()]
        );
        assert_eq!(a[3], "-p");
        // Text with spaces isn't safe through cmd, so the system prompt is left out.
        assert!(!a.contains(&OsStr::new("--append-system-prompt")));

        // In the same directory, a real executable is preferred over the shim.
        touch(&bin.path().join("claude.exe"));
        assert!(matches!(
            find_claude(None, Some(&path)).unwrap(),
            Program::Exe(_)
        ));
    }

    #[test]
    fn missing_cli_is_a_clear_error() {
        let home = tempfile::tempdir().unwrap();
        let err = find_claude(Some(home.path()), Some(OsStr::new(""))).unwrap_err();
        assert!(
            err.to_string()
                .contains("could not find the Claude Code CLI")
        );
        assert!(find_claude(None, None).is_err());
    }

    #[test]
    fn exe_command_runs_in_the_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let program = Program::Exe(dir.path().join(exe_name()));
        let cmd = command(&program, &spec("default", true), dir.path()).unwrap();
        assert_eq!(cmd.get_program(), dir.path().join(exe_name()).as_os_str());
        assert_eq!(cmd.get_current_dir(), Some(dir.path()));
        let a: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        // The review conventions go in the system prompt, on new sessions and resumes.
        let mut expected = args(&spec("default", true)).unwrap();
        expected.extend(["--append-system-prompt".to_string(), reviews::SYSTEM_PROMPT.to_string()]);
        assert_eq!(a, expected);
    }

    /// The text goes on the command line as one argument: no line breaks, quotes or
    /// percent signs, which could break it or be expanded.
    #[test]
    fn system_prompt_text_is_safe_on_a_command_line() {
        let text = reviews::SYSTEM_PROMPT;
        assert!(!text.contains(['\n', '\r', '"', '%']), "{text}");
        assert!(text.contains("[CODE REVIEW from Agent Studio]") && text.contains("[REVIEW THREAD from Agent Studio]"));
        assert!(text.contains(reviews::REPLY_START));
        assert!(!text.contains("  "), "joined lines left a double space");
    }
}
