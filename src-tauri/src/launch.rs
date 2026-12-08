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

/// The `--permission-mode` value for a working mode or `plan`.
fn cli_mode(mode: &str) -> AppResult<String> {
    Ok(match mode {
        "plan" => "plan".to_string(),
        // The CLI reports this mode as "default" but only accepts "manual" as a flag.
        "default" => "manual".to_string(),
        m => modes::validate(m)?,
    })
}

fn session_flag(spec: &LaunchSpec) -> &'static str {
    if spec.resume { "--resume" } else { "--session-id" }
}

/// The CLI arguments for an interactive session in a terminal: the mode and the
/// conversation. Verified with CLI 2.1.339 (design doc, "Terminal spike").
pub fn interactive_args(spec: &LaunchSpec) -> AppResult<Vec<String>> {
    Ok(vec![
        "--permission-mode".to_string(),
        cli_mode(spec.permission_mode)?,
        session_flag(spec).to_string(),
        spec.claude_session_id.to_string(),
    ])
}

/// The command to run an interactive session in `cwd`, for a pseudoterminal, with the
/// app's hooks from the `settings` file.
pub fn interactive_command(
    program: &Program,
    spec: &LaunchSpec,
    cwd: &Path,
    settings: &Path,
) -> AppResult<portable_pty::CommandBuilder> {
    let mut args = interactive_args(spec)?;
    let settings = settings.to_string_lossy().into_owned();
    if matches!(program, Program::CmdShim(_)) && settings.contains(CMD_SPECIAL) {
        return Err(AppError::Invalid(format!(
            "can't pass the settings file through cmd: {settings}"
        )));
    }
    args.extend(["--settings".to_string(), settings]);
    let mut cmd = match program {
        Program::Exe(path) => {
            args.extend(["--append-system-prompt".to_string(), reviews::SYSTEM_PROMPT.to_string()]);
            portable_pty::CommandBuilder::new(path)
        }
        Program::CmdShim(path) => {
            // As in `command`: only flags, mode names, UUIDs and paths without cmd's
            // special characters go through cmd.
            let mut c = portable_pty::CommandBuilder::new("cmd");
            c.args(["/D", "/C"]);
            c.arg(path);
            c
        }
    };
    cmd.args(args);
    cmd.cwd(cwd);
    // On Windows the builder starts from the registry's environment, whose PATH lacks
    // what the app's own PATH has (a node set up per shell, for example), and hooks that
    // need those programs fail. The agent gets the app's environment, as headless.
    cmd.env_clear();
    for (key, value) in std::env::vars_os() {
        cmd.env(key, value);
    }
    Ok(cmd)
}

/// Characters cmd treats specially even inside quotes.
const CMD_SPECIAL: &[char] = &['%', '!', '^', '&', '|', '<', '>', '"'];

/// Claude Code's own folder: `CLAUDE_CONFIG_DIR`, or `.claude` in the home directory.
pub fn claude_dir_from_env() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(Path::new(&home).join(".claude"))
}

/// Whether the CLI has a conversation for this session ID: a transcript named after it
/// in any project folder. A session used only in a terminal starts its conversation
/// without the app seeing it, so the next launch checks here before choosing between
/// `--session-id` and `--resume`.
pub fn conversation_exists(claude_dir: &Path, claude_session_id: &str) -> bool {
    let name = format!("{claude_session_id}.jsonl");
    std::fs::read_dir(claude_dir.join("projects"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.path().join(&name).is_file())
}

/// The CLI arguments for a session.
pub fn args(spec: &LaunchSpec) -> AppResult<Vec<String>> {
    let mode = cli_mode(spec.permission_mode)?;
    let session_flag = session_flag(spec);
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

    #[test]
    fn interactive_args_have_no_stream_flags() {
        let a = interactive_args(&spec("default", false)).unwrap();
        assert_eq!(a, ["--permission-mode", "manual", "--session-id", ID]);
        let a = interactive_args(&spec("auto", true)).unwrap();
        assert_eq!(a, ["--permission-mode", "auto", "--resume", ID]);
        assert!(interactive_args(&spec("yolo", false)).is_err());
    }

    #[test]
    fn interactive_command_runs_in_the_worktree_with_the_system_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let program = Program::Exe(dir.path().join(exe_name()));
        let cmd = interactive_command(&program, &spec("auto", false), dir.path(), &dir.path().join("hooks.json")).unwrap();
        let argv: Vec<String> = cmd
            .get_argv()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(argv[0], dir.path().join(exe_name()).to_string_lossy());
        assert_eq!(argv[1..5], ["--permission-mode", "auto", "--session-id", ID]);
        let settings = dir.path().join("hooks.json").to_string_lossy().into_owned();
        assert_eq!(argv[5..7], ["--settings", settings.as_str()]);
        assert_eq!(argv[7..], ["--append-system-prompt", reviews::SYSTEM_PROMPT]);
        assert_eq!(cmd.get_cwd().map(Path::new), Some(dir.path()));
    }

    #[test]
    fn a_settings_path_cmd_would_misread_is_refused_for_a_shim() {
        let dir = tempfile::tempdir().unwrap();
        let shim = Program::CmdShim(dir.path().join("claude.cmd"));
        let ok = interactive_command(&shim, &spec("auto", false), dir.path(), Path::new(r"C:\a b\s.json"));
        assert!(ok.is_ok());
        let bad = Path::new(r"C:\100%\s.json");
        assert!(interactive_command(&shim, &spec("auto", false), dir.path(), bad).is_err());
        let exe = Program::Exe(dir.path().join(exe_name()));
        assert!(interactive_command(&exe, &spec("auto", false), dir.path(), bad).is_ok());
    }

    /// Hooks run programs found on the app's PATH (a per-shell node, for example), so the
    /// agent's terminal mustn't swap it for the registry's.
    #[test]
    fn interactive_command_keeps_the_apps_environment() {
        let dir = tempfile::tempdir().unwrap();
        let program = Program::Exe(dir.path().join(exe_name()));
        let cmd = interactive_command(&program, &spec("auto", false), dir.path(), &dir.path().join("hooks.json")).unwrap();
        assert_eq!(cmd.get_env("PATH"), std::env::var_os("PATH").as_deref());
        let ours: Vec<_> = std::env::vars_os().map(|(k, _)| k.to_ascii_uppercase()).collect();
        assert!(cmd
            .iter_full_env_as_str()
            .all(|(k, _)| ours.contains(&k.to_ascii_uppercase().into())));
    }

    #[test]
    fn conversation_is_found_in_any_project_folder() {
        let claude = tempfile::tempdir().unwrap();
        assert!(!conversation_exists(claude.path(), ID));
        touch(&claude.path().join("projects").join("C--other").join("x.jsonl"));
        assert!(!conversation_exists(claude.path(), ID));
        touch(&claude.path().join("projects").join("C--work-repo").join(format!("{ID}.jsonl")));
        assert!(conversation_exists(claude.path(), ID));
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
