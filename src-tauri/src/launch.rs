//! Finding the `claude` executable and building the command that starts a session.
//! Flags are the ones verified in the design doc (§5.3) against recorded sessions.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::modes;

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
    let exe = if cfg!(windows) { "claude.exe" } else { "claude" };
    let native = home.map(|h| h.join(".local").join("bin").join(exe));
    if let Some(p) = native.filter(|p| p.is_file()) {
        return Ok(Program::Exe(p));
    }
    find_on_path("claude", path_var).ok_or_else(|| {
        AppError::Invalid(
            "could not find the Claude Code CLI (claude) in ~/.local/bin or on PATH. \
             Install it, or check that `claude --version` works in a terminal."
                .into(),
        )
    })
}

/// Looks for a command in each `PATH` directory, preferring an executable over an npm
/// `.cmd` shim within a directory.
pub fn find_on_path(name: &str, path_var: Option<&OsStr>) -> Option<Program> {
    let (exe, shim) = if cfg!(windows) {
        (format!("{name}.exe"), Some(format!("{name}.cmd")))
    } else {
        (name.to_string(), None)
    };
    for dir in path_var.map(std::env::split_paths).into_iter().flatten() {
        if dir.join(&exe).is_file() {
            return Some(Program::Exe(dir.join(&exe)));
        }
        if let Some(shim) = shim.as_ref().map(|s| dir.join(s)).filter(|p| p.is_file()) {
            return Some(Program::CmdShim(shim));
        }
    }
    None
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
    /// A file holding the text appended to the agent's system prompt. A file rather than
    /// the text itself, so it reaches the CLI intact through an npm shim's `cmd /C`.
    pub system_prompt_file: &'a Path,
    /// The app's planning plugin, for feature sessions (`--plugin-dir`).
    pub plugin_dir: Option<&'a Path>,
    /// The config for the tools the app serves this agent (`--mcp-config`), if any. They
    /// add to the user's own MCP servers.
    pub mcp_config: Option<&'a Path>,
    /// The first message, sent as the CLI's startup prompt when the conversation starts
    /// (never on a resume).
    pub first_message: Option<&'a str>,
    /// The Claude config folder chosen in the app's settings, passed as
    /// `CLAUDE_CONFIG_DIR`. `None` leaves the agent the app's own environment.
    pub config_dir: Option<&'a Path>,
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
    let shim = matches!(program, Program::CmdShim(_));
    // `--mcp-config` takes any number of values, so another flag has to follow it: last, it
    // would take the first message for one.
    let mut paths: Vec<_> = spec.mcp_config.map(|file| ("--mcp-config", file)).into_iter().collect();
    paths.extend([("--settings", settings), ("--append-system-prompt-file", spec.system_prompt_file)]);
    paths.extend(spec.plugin_dir.map(|dir| ("--plugin-dir", dir)));
    for (flag, path) in paths {
        let path = path.to_string_lossy().into_owned();
        if shim && path.contains(CMD_SPECIAL) {
            return Err(AppError::Invalid(format!("can't pass {flag} through cmd: {path}")));
        }
        args.extend([flag.to_string(), path]);
    }
    let mut cmd = match program {
        Program::Exe(path) => {
            args.extend(startup_prompt(spec));
            portable_pty::CommandBuilder::new(path)
        }
        Program::CmdShim(path) => {
            // Only flags, mode names, UUIDs and paths without cmd's special characters go
            // through cmd. So no first message: the user pastes it from the session's info.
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
    // need those programs fail. The agent gets the app's environment.
    cmd.env_clear();
    for (key, value) in std::env::vars_os() {
        cmd.env(key, value);
    }
    if let Some(dir) = spec.config_dir {
        cmd.env(CONFIG_DIR_VAR, dir);
    }
    Ok(cmd)
}

/// The variable that points Claude Code at a config folder other than `~/.claude`, which
/// is how one machine keeps separate accounts (personal and work, say).
pub const CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

/// A Claude config folder as typed in the settings: trimmed, blank for the default.
/// It must be absolute, since the agent runs in a worktree and the app elsewhere; it
/// needn't exist yet, as Claude Code creates it at its first login.
pub fn parse_config_dir(input: &str) -> AppResult<Option<String>> {
    let dir = input.trim();
    if dir.is_empty() {
        return Ok(None);
    }
    if !Path::new(dir).is_absolute() {
        return Err(AppError::Invalid(format!(
            "the Claude config folder must be a full path, like C:\\Users\\you\\.claude-work: {dir}"
        )));
    }
    Ok(Some(dir.to_string()))
}

/// The config folder an agent uses: the one chosen in the app's settings, else what the
/// app's environment gives it.
pub fn claude_dir(chosen: Option<&Path>) -> Option<PathBuf> {
    chosen.map(Path::to_path_buf).or_else(claude_dir_from_env)
}

/// The first message as the CLI's positional prompt, for a conversation's first launch.
/// A leading space keeps one that starts with `-` from being read as a flag.
fn startup_prompt(spec: &LaunchSpec) -> Option<String> {
    let message = spec.first_message.map(str::trim).filter(|m| !m.is_empty() && !spec.resume)?;
    Some(if message.starts_with('-') { format!(" {message}") } else { message.to_string() })
}

/// Characters cmd treats specially even inside quotes.
const CMD_SPECIAL: &[char] = &['%', '!', '^', '&', '|', '<', '>', '"'];

/// Claude Code's own folder: `CLAUDE_CONFIG_DIR`, or `.claude` in the home directory.
pub fn claude_dir_from_env() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_VAR).filter(|d| !d.is_empty()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pm, reviews, specs};
    use std::ffi::OsString;

    const ID: &str = "8558244f-2fdd-41a9-a1ef-27fc823b87e6";
    const PROMPT: &str = r"C:\data\hooks\s.prompt.md";

    fn spec(mode: &str, resume: bool) -> LaunchSpec<'_> {
        LaunchSpec {
            claude_session_id: ID,
            permission_mode: mode,
            resume,
            system_prompt_file: Path::new(PROMPT),
            plugin_dir: None,
            mcp_config: None,
            first_message: None,
            config_dir: None,
        }
    }

    #[test]
    fn a_chosen_config_dir_is_the_agents_claude_config_dir() {
        let dir = tempfile::tempdir().unwrap();
        let program = Program::Exe(dir.path().join(exe_name()));
        let settings = dir.path().join("hooks.json");
        let personal = dir.path().join(".claude-personal");
        let with = LaunchSpec { config_dir: Some(&personal), ..spec("auto", false) };
        for program in [program.clone(), Program::CmdShim(dir.path().join("claude.cmd"))] {
            let cmd = interactive_command(&program, &with, dir.path(), &settings).unwrap();
            assert_eq!(cmd.get_env(CONFIG_DIR_VAR), Some(personal.as_os_str()));
        }
        // Unchosen, the app's own environment (with or without the variable) stands.
        let cmd = interactive_command(&program, &spec("auto", false), dir.path(), &settings).unwrap();
        assert_eq!(cmd.get_env(CONFIG_DIR_VAR), std::env::var_os(CONFIG_DIR_VAR).as_deref());
        assert_eq!(claude_dir(Some(&personal)), Some(personal.clone()));
        assert_eq!(claude_dir(None), claude_dir_from_env());
    }

    #[test]
    fn config_dirs_are_trimmed_blank_is_the_default_and_relative_is_refused() {
        assert_eq!(parse_config_dir("  ").unwrap(), None);
        let abs = if cfg!(windows) { r"C:\Users\me\.claude-work" } else { "/home/me/.claude-work" };
        assert_eq!(parse_config_dir(&format!(" {abs} ")).unwrap().as_deref(), Some(abs));
        let err = parse_config_dir(".claude-work").unwrap_err();
        assert!(err.to_string().contains("full path"), "{err}");
    }

    fn flag_value(args: &[String], flag: &str) -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .map(|i| args[i + 1].clone())
    }

    #[test]
    fn a_new_session_gets_its_id_and_a_resumed_one_resumes() {
        let a = interactive_args(&spec("auto", false)).unwrap();
        assert_eq!(flag_value(&a, "--permission-mode").unwrap(), "auto");
        assert_eq!(flag_value(&a, "--session-id").unwrap(), ID);
        assert!(!a.contains(&"--resume".to_string()));
        let a = interactive_args(&spec("acceptEdits", true)).unwrap();
        assert_eq!(flag_value(&a, "--resume").unwrap(), ID);
        assert!(!a.contains(&"--session-id".to_string()));
    }

    #[test]
    fn modes_map_to_cli_flag_values() {
        let mode = |m| flag_value(&interactive_args(&spec(m, false)).unwrap(), "--permission-mode").unwrap();
        assert_eq!(mode("default"), "manual");
        assert_eq!(mode("plan"), "plan");
        assert_eq!(mode("bypassPermissions"), "bypassPermissions");
        assert!(interactive_args(&spec("manual", false)).is_err());
        assert!(interactive_args(&spec("yolo", false)).is_err());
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

        let settings = bin.path().join("hooks.json");
        let cmd = interactive_command(&program, &spec("auto", false), bin.path(), &settings).unwrap();
        let a: Vec<&OsStr> = cmd.get_argv().iter().map(|s| s.as_os_str()).collect();
        assert_eq!(a[..4], [OsStr::new("cmd"), OsStr::new("/D"), OsStr::new("/C"), shim.as_os_str()]);
        assert_eq!(a[4], "--permission-mode");
        // The system prompt goes as a file, whose path is safe through cmd.
        let i = a.iter().position(|s| *s == "--append-system-prompt-file").unwrap();
        assert_eq!(a[i + 1], PROMPT);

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
        assert_eq!(argv[7..], ["--append-system-prompt-file", PROMPT]);
        assert_eq!(cmd.get_cwd().map(Path::new), Some(dir.path()));
    }

    #[test]
    fn the_first_message_is_the_startup_prompt_of_a_new_conversation_only() {
        let dir = tempfile::tempdir().unwrap();
        let exe = Program::Exe(dir.path().join(exe_name()));
        let settings = dir.path().join("hooks.json");
        let argv = |program: &Program, spec: &LaunchSpec| -> Vec<String> {
            interactive_command(program, spec, dir.path(), &settings)
                .unwrap()
                .get_argv()
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect()
        };
        let message = "Backlog task #12: \"Export\"\n\nDo it.";
        let new = LaunchSpec { first_message: Some(message), ..spec("auto", false) };
        let a = argv(&exe, &new);
        assert_eq!(a.last().unwrap(), message);
        assert_eq!(a[a.len() - 3], "--append-system-prompt-file");

        let resumed = LaunchSpec { first_message: Some(message), ..spec("auto", true) };
        assert!(!argv(&exe, &resumed).contains(&message.to_string()));
        let blank = LaunchSpec { first_message: Some("  "), ..spec("auto", false) };
        assert_eq!(argv(&exe, &blank).last().unwrap(), PROMPT);
        let dash = LaunchSpec { first_message: Some("-x"), ..spec("auto", false) };
        assert_eq!(argv(&exe, &dash).last().unwrap(), " -x");

        let shim = Program::CmdShim(dir.path().join("claude.cmd"));
        assert!(!argv(&shim, &new).contains(&message.to_string()));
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

        let ok = Path::new(r"C:\a b\s.json");
        let bad_prompt = LaunchSpec { system_prompt_file: Path::new(r"C:\100%\p.md"), ..spec("auto", false) };
        assert!(interactive_command(&shim, &bad_prompt, dir.path(), ok).is_err());
        let bad_plugin = LaunchSpec { plugin_dir: Some(Path::new(r"C:\a&b\plugin")), ..spec("auto", false) };
        assert!(interactive_command(&shim, &bad_plugin, dir.path(), ok).is_err());
        assert!(interactive_command(&exe, &bad_plugin, dir.path(), ok).is_ok());
    }

    #[test]
    fn the_plugin_dir_is_passed_when_given() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join("plugin").join("agent-studio");
        let with = LaunchSpec { plugin_dir: Some(&plugin), ..spec("auto", false) };
        for program in [Program::Exe(dir.path().join(exe_name())), Program::CmdShim(dir.path().join("claude.cmd"))] {
            let argv: Vec<String> = interactive_command(&program, &with, dir.path(), &dir.path().join("hooks.json"))
                .unwrap()
                .get_argv()
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect();
            assert_eq!(flag_value(&argv, "--plugin-dir").unwrap(), plugin.to_string_lossy());
            let without = interactive_command(&program, &spec("auto", false), dir.path(), &dir.path().join("hooks.json")).unwrap();
            assert!(!without.get_argv().iter().any(|a| a == "--plugin-dir"));
        }
    }

    #[test]
    fn the_mcp_config_is_passed_when_given_and_never_last() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("s.mcp.json");
        let settings = dir.path().join("hooks.json");
        let with = LaunchSpec { mcp_config: Some(&config), first_message: Some("hi"), ..spec("auto", false) };
        for program in [Program::Exe(dir.path().join(exe_name())), Program::CmdShim(dir.path().join("claude.cmd"))] {
            let argv = |spec: &LaunchSpec| -> Vec<String> {
                let cmd = interactive_command(&program, spec, dir.path(), &settings).unwrap();
                cmd.get_argv().iter().map(|s| s.to_string_lossy().into_owned()).collect()
            };
            let a = argv(&with);
            let i = a.iter().position(|s| s == "--mcp-config").unwrap();
            assert_eq!(a[i + 1], config.to_string_lossy());
            assert!(a[i + 2].starts_with("--"), "it takes every value up to the next flag: {a:?}");
            assert!(!argv(&spec("auto", false)).contains(&"--mcp-config".to_string()));
        }
        let shim = Program::CmdShim(dir.path().join("claude.cmd"));
        let bad = LaunchSpec { mcp_config: Some(Path::new(r"C:\100%\s.mcp.json")), ..spec("auto", false) };
        assert!(interactive_command(&shim, &bad, dir.path(), &settings).is_err());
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

    #[test]
    fn system_prompt_texts_are_joined_cleanly() {
        let text = reviews::SYSTEM_PROMPT;
        assert!(text.contains("[CODE REVIEW from Agent Studio]") && text.contains("[REVIEW THREAD from Agent Studio]"));
        assert!(text.contains(reviews::REPLY_START));
        for text in [reviews::SYSTEM_PROMPT, pm::SYSTEM_PROMPT, specs::SYSTEM_PROMPT] {
            assert!(!text.contains(['\n', '\r']), "{text}");
            assert!(!text.contains("  "), "joined lines left a double space: {text}");
        }
    }
}
