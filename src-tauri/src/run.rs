//! A repository's dev commands (backlog #22): named commands, each run in a folder of the
//! worktree. [`RunManager`] runs them inside the app (backlog #27), each in a
//! pseudoterminal and a Job Object, so the app can stop them, with everything they
//! started, and knows when one ends. (#22 opened them in Windows Terminal tabs, whose
//! processes the app never saw.)
//!
//! A command belongs to a run configuration (backlog #45), and a running command is known
//! by its session, its configuration's name and its own name: "API" in two
//! configurations is two runs.
//!
//! Output goes to the frontend as `run-output` (`{ sessionId, configuration, name, data }`)
//! and each change of state as `run-status` (`{ sessionId, configuration, name, status, code }`).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portable_pty::CommandBuilder;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::sessions::{AppEvent, Emitter};
use crate::terminal::TerminalManager;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunCommand {
    /// The tab's title, e.g. `API`.
    pub name: String,
    /// Relative to the worktree root, e.g. `src/Server`; empty for the root itself.
    pub folder: String,
    /// What to run, in PowerShell, e.g. `dotnet watch run`.
    pub command: String,
}

/// A named set of run commands, started together (backlog #45). Each configuration owns
/// its commands; one of the repository's configurations is the default, which Run starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunConfiguration {
    /// Unique within the repository, ignoring case, e.g. `Dev`.
    pub name: String,
    pub is_default: bool,
    /// In the order they start, and their tabs appear.
    pub commands: Vec<RunCommand>,
}

/// Trims each configuration and checks it before it is stored: a name is required and
/// unique within the repository, ignoring case, and each one's commands pass
/// [`validate_commands`]. Exactly one is the default: the first, if none was marked.
pub fn validate(configurations: &[RunConfiguration]) -> AppResult<Vec<RunConfiguration>> {
    let mut configurations = configurations
        .iter()
        .map(|c| {
            let name = c.name.trim().to_string();
            if name.is_empty() {
                return Err(AppError::Invalid("every run configuration needs a name".into()));
            }
            if name.chars().any(char::is_control) {
                return Err(AppError::Invalid(format!("the run configuration {name:?} has a control character in its name")));
            }
            // With several configurations, a command's error says whose it is.
            let commands = validate_commands(&c.commands).map_err(|e| match e {
                AppError::Invalid(message) => AppError::Invalid(format!("{name}: {message}")),
                e => e,
            })?;
            Ok(RunConfiguration { name, is_default: c.is_default, commands })
        })
        .collect::<AppResult<Vec<_>>>()?;
    for (i, c) in configurations.iter().enumerate() {
        if configurations[..i].iter().any(|d| d.name.eq_ignore_ascii_case(&c.name)) {
            return Err(AppError::Invalid(format!("two run configurations are named {}", c.name)));
        }
    }
    if configurations.iter().filter(|c| c.is_default).count() > 1 {
        return Err(AppError::Invalid("only one run configuration can be the default".into()));
    }
    if !configurations.iter().any(|c| c.is_default)
        && let Some(first) = configurations.first_mut()
    {
        first.is_default = true;
    }
    Ok(configurations)
}

/// The configuration named `name`, with commands to start.
pub fn configuration<'a>(configurations: &'a [RunConfiguration], name: &str) -> AppResult<&'a RunConfiguration> {
    let c = configurations
        .iter()
        .find(|c| c.name == name)
        .ok_or_else(|| AppError::Invalid(format!("this repository has no run configuration named {name}")))?;
    if c.commands.is_empty() {
        return Err(AppError::Invalid(format!("the run configuration {name} has no commands yet")));
    }
    Ok(c)
}

/// Trims each command and checks it before it is stored: a name and a command are
/// required, names are unique within the configuration (a running command is known by
/// its configuration and its name), and the folder
/// must stay inside the worktree.
pub fn validate_commands(commands: &[RunCommand]) -> AppResult<Vec<RunCommand>> {
    let commands = commands
        .iter()
        .map(|c| {
            let c = RunCommand {
                name: c.name.trim().to_string(),
                folder: c.folder.trim().trim_matches(['/', '\\']).to_string(),
                command: c.command.trim().to_string(),
            };
            if c.name.is_empty() {
                return Err(AppError::Invalid("every run command needs a name".into()));
            }
            if c.name.chars().any(char::is_control) {
                return Err(AppError::Invalid(format!("the run command {:?} has a control character in its name", c.name)));
            }
            if c.command.is_empty() {
                return Err(AppError::Invalid(format!("{} has no command", c.name)));
            }
            let inside = Path::new(&c.folder).components().all(|p| matches!(p, Component::Normal(_) | Component::CurDir));
            if !inside {
                return Err(AppError::Invalid(format!(
                    "{}'s folder must be relative to the worktree root, without ..",
                    c.name
                )));
            }
            Ok(c)
        })
        .collect::<AppResult<Vec<_>>>()?;
    for (i, c) in commands.iter().enumerate() {
        if commands[..i].iter().any(|d| d.name.eq_ignore_ascii_case(&c.name)) {
            return Err(AppError::Invalid(format!("two run commands are named {}", c.name)));
        }
    }
    Ok(commands)
}

/// The folder a command runs in, if it exists in `worktree`.
pub fn folder(worktree: &Path, c: &RunCommand) -> AppResult<PathBuf> {
    let dir = if c.folder.is_empty() { worktree.to_path_buf() } else { worktree.join(&c.folder) };
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(AppError::Invalid(format!("{}'s folder {} doesn't exist", c.name, dir.display())))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    /// Stopped by the user (Stop, Restart, teardown).
    Stopped,
    /// Ended on its own: finished, crashed or failed to build.
    Exited,
}

/// Where one of a session's run commands stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    /// The name of the run configuration it was started from.
    pub configuration: String,
    pub name: String,
    pub status: RunStatus,
    /// The exit code, once it has exited on its own.
    pub code: Option<u32>,
    /// Being stopped: its end is reported as `Stopped`, not `Exited`.
    #[serde(skip)]
    stopping: bool,
}

/// How long Ctrl+C gets to stop a command cleanly before it's ended.
const GRACE: Duration = Duration::from_secs(5);
/// How long ending it may take once it's closed.
const END_TIMEOUT: Duration = Duration::from_secs(5);

/// Runs the sessions' run commands inside the app: each in a pseudoterminal of its own,
/// keyed by session, configuration and command name, in a Job Object so that stopping it, or the app
/// ending, ends everything it started.
pub struct RunManager {
    terminals: TerminalManager,
    runs: Arc<Mutex<HashMap<String, Vec<RunState>>>>,
    emit: Emitter,
}

type Runs = Arc<Mutex<HashMap<String, Vec<RunState>>>>;

impl RunManager {
    pub fn new(emit: Emitter) -> RunManager {
        #[cfg(windows)]
        crate::job::allow_ctrl_c();
        let runs: Runs = Arc::default();
        // The terminals report by terminal id; these become run events.
        let (states, out) = (runs.clone(), emit.clone());
        let relay: Emitter = Arc::new(move |e: AppEvent| {
            let Some((session_id, configuration, name)) = e.payload["sessionId"].as_str().and_then(split_id) else {
                return;
            };
            match e.name {
                "terminal-output" => out(AppEvent {
                    name: "run-output",
                    payload: json!({
                        "sessionId": session_id,
                        "configuration": configuration,
                        "name": name,
                        "data": e.payload["data"],
                    }),
                }),
                "terminal-exited" => {
                    let code = e.payload["code"].as_u64().map(|c| c as u32);
                    let ended = update(&states, session_id, configuration, name, |s| {
                        s.status = if s.stopping { RunStatus::Stopped } else { RunStatus::Exited };
                        s.code = (s.status == RunStatus::Exited).then_some(code).flatten();
                        s.stopping = false;
                    });
                    if let Some(state) = ended {
                        out(status_event(session_id, &state));
                    }
                }
                _ => {}
            }
        });
        RunManager { terminals: TerminalManager::new(relay), runs, emit }
    }

    /// The session's commands that have been started, in the order they were.
    pub fn states(&self, session_id: &str) -> Vec<RunState> {
        self.runs.lock().ok().and_then(|r| r.get(session_id).cloned()).unwrap_or_default()
    }

    /// Starts `c`, of the run configuration named `configuration`, in `dir` for the
    /// session, in a terminal of `cols` x `rows`, unless it's already running.
    pub fn start(
        &self,
        session_id: &str,
        configuration: &str,
        dir: &Path,
        c: &RunCommand,
        cols: u16,
        rows: u16,
    ) -> AppResult<()> {
        let id = run_id(session_id, configuration, &c.name);
        if self.terminals.is_open(&id) {
            return Ok(());
        }
        // Recorded first: a command that ends at once reports its end to this state.
        let previous = self.states(session_id).into_iter().find(|s| s.is(configuration, &c.name));
        let running = self.set(session_id, RunState {
            configuration: configuration.to_string(),
            name: c.name.clone(),
            status: RunStatus::Running,
            code: None,
            stopping: false,
        });
        if let Err(e) = self.terminals.open_in_job(&id, shell(dir, &c.command), cols, rows, || {}) {
            match previous {
                Some(p) => drop(self.set(session_id, p)),
                None => self.forget(session_id, configuration, &c.name),
            }
            return Err(e);
        }
        (self.emit)(status_event(session_id, &running));
        Ok(())
    }

    /// Stops the command with Ctrl+C, or ends it if that hasn't stopped it after a few
    /// seconds (sooner if only a batch file's prompt is left), and waits until it has ended.
    pub fn stop(&self, session_id: &str, configuration: &str, name: &str) -> AppResult<()> {
        let id = run_id(session_id, configuration, name);
        if !self.terminals.is_open(&id) {
            return Ok(());
        }
        update(&self.runs, session_id, configuration, name, |s| s.stopping = true);
        self.terminals.interrupt_and_wait(&id, GRACE, END_TIMEOUT)
            .map_err(|_| AppError::Invalid(format!("{name} didn't stop")))
    }

    /// Stops all of the session's commands; its worktree is in use until they end.
    pub fn stop_session(&self, session_id: &str) -> AppResult<()> {
        let running: Vec<RunState> =
            self.states(session_id).into_iter().filter(|s| s.status == RunStatus::Running).collect();
        // One at a time: each has a few seconds to stop cleanly.
        for s in running {
            self.stop(session_id, &s.configuration, &s.name)?;
        }
        Ok(())
    }

    /// Forgets the session's commands, once it's gone.
    pub fn forget_session(&self, session_id: &str) {
        if let Ok(mut runs) = self.runs.lock() {
            runs.remove(session_id);
        }
    }

    /// Sends keystrokes to a running command (`dotnet watch` and Vite take some).
    pub fn write(&self, session_id: &str, configuration: &str, name: &str, data: &[u8]) -> AppResult<()> {
        self.terminals.write(&run_id(session_id, configuration, name), data)
    }

    pub fn resize(&self, session_id: &str, configuration: &str, name: &str, cols: u16, rows: u16) -> AppResult<()> {
        self.terminals.resize(&run_id(session_id, configuration, name), cols, rows)
    }

    /// Ends every command at once; used when the app exits.
    pub fn stop_all(&self) {
        self.terminals.close_all();
    }

    /// Records `state` for its command; returns it.
    fn set(&self, session_id: &str, state: RunState) -> RunState {
        if let Ok(mut runs) = self.runs.lock() {
            let states = runs.entry(session_id.to_string()).or_default();
            match states.iter_mut().find(|s| s.is(&state.configuration, &state.name)) {
                Some(s) => *s = state.clone(),
                None => states.push(state.clone()),
            }
        }
        state
    }

    fn forget(&self, session_id: &str, configuration: &str, name: &str) {
        if let Ok(mut runs) = self.runs.lock()
            && let Some(states) = runs.get_mut(session_id)
        {
            states.retain(|s| !s.is(configuration, name));
        }
    }
}

impl RunState {
    /// Whether this is the state of `configuration`'s command `name`.
    fn is(&self, configuration: &str, name: &str) -> bool {
        self.configuration == configuration && self.name == name
    }
}

/// Changes a command's state; returns the changed state, if it has one.
fn update(
    runs: &Runs,
    session_id: &str,
    configuration: &str,
    name: &str,
    change: impl FnOnce(&mut RunState),
) -> Option<RunState> {
    let mut runs = runs.lock().ok()?;
    let state = runs.get_mut(session_id)?.iter_mut().find(|s| s.is(configuration, name))?;
    change(state);
    Some(state.clone())
}

fn status_event(session_id: &str, s: &RunState) -> AppEvent {
    AppEvent {
        name: "run-status",
        payload: json!({
            "sessionId": session_id,
            "configuration": s.configuration,
            "name": s.name,
            "status": s.status,
            "code": s.code,
        }),
    }
}

/// A command's terminal id: the session, the configuration's name and the command's
/// name, none of which can contain the separator (a control character: see [`validate`]).
fn run_id(session_id: &str, configuration: &str, name: &str) -> String {
    format!("{session_id}\u{1f}{configuration}\u{1f}{name}")
}

fn split_id(id: &str) -> Option<(&str, &str, &str)> {
    let mut parts = id.splitn(3, '\u{1f}');
    Some((parts.next()?, parts.next()?, parts.next()?))
}

/// PowerShell running `command` in `dir`, ending with the exit code of the last
/// program it ran. As in #22, the command reaches PowerShell as `-EncodedCommand`, so
/// nothing in between has to quote it.
fn shell(dir: &Path, command: &str) -> CommandBuilder {
    let script = format!("{command}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}");
    let mut cmd = CommandBuilder::new("powershell");
    cmd.args(["-NoLogo", "-EncodedCommand", &encode_command(&script)]);
    cmd.cwd(dir);
    cmd
}

/// PowerShell's `-EncodedCommand`: base64 of the script in UTF-16LE.
fn encode_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn rc(name: &str, folder: &str, command: &str) -> RunCommand {
        RunCommand { name: name.into(), folder: folder.into(), command: command.into() }
    }

    #[test]
    fn base64_matches_the_standard_alphabet_and_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn commands_are_encoded_as_utf16le() {
        // [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('dir'))
        assert_eq!(encode_command("dir"), "ZABpAHIA");
        // Quotes and ; reach PowerShell untouched: nothing in between parses the command.
        let encoded = encode_command("npm i; Set-Content x \"a b\"");
        assert!(!encoded.contains(';') && !encoded.contains('"'));
    }

    fn config(name: &str, is_default: bool, commands: &[RunCommand]) -> RunConfiguration {
        RunConfiguration { name: name.into(), is_default, commands: commands.to_vec() }
    }

    #[test]
    fn configurations_are_trimmed_and_named_uniquely() {
        let ok = validate(&[config(" Dev ", true, &[rc(" API ", "src", " dotnet run ")])]).unwrap();
        assert_eq!(ok, [config("Dev", true, &[rc("API", "src", "dotnet run")])]);

        assert!(validate(&[config("  ", true, &[])]).is_err());
        let err = validate(&[config("Dev", true, &[]), config(" dev ", false, &[])]).unwrap_err().to_string();
        assert!(err.contains("two run configurations are named dev"), "{err}");
        // A configuration's commands are checked as before, and their errors name it.
        assert!(validate(&[config("Dev", true, &[rc("x", "../other", "y")])]).is_err());
        let err = validate(&[config("Dev", true, &[]), config("Install", false, &[rc("API", "", "a"), rc("api", "", "b")])])
            .unwrap_err()
            .to_string();
        assert_eq!(err, "Install: two run commands are named api");
        // An empty configuration can be saved.
        assert_eq!(validate(&[config("Dev", true, &[])]).unwrap(), [config("Dev", true, &[])]);
        assert_eq!(validate(&[]).unwrap(), []);
    }

    #[test]
    fn one_configuration_is_the_default_the_first_unless_another_is_marked() {
        let defaults = |list: &[RunConfiguration]| validate(list).unwrap().iter().map(|c| c.is_default).collect::<Vec<_>>();
        assert_eq!(defaults(&[config("A", false, &[]), config("B", false, &[])]), [true, false]);
        assert_eq!(defaults(&[config("A", false, &[]), config("B", true, &[])]), [false, true]);
        assert!(validate(&[config("A", true, &[]), config("B", true, &[])]).is_err());
    }

    #[test]
    fn only_the_chosen_configurations_commands_are_started() {
        let list = [
            config("Dev", true, &[rc("API", "src", "dotnet run"), rc("Client", "web", "pnpm dev")]),
            config("Tests", false, &[rc("Tests", "web", "pnpm vitest")]),
            config("Empty", false, &[]),
        ];
        assert_eq!(configuration(&list, "Tests").unwrap().commands, [rc("Tests", "web", "pnpm vitest")]);
        assert_eq!(configuration(&list, "Dev").unwrap().commands.len(), 2);
        let err = configuration(&list, "Empty").unwrap_err().to_string();
        assert!(err.contains("Empty has no commands"), "{err}");
        let err = configuration(&list, "Storybook").unwrap_err().to_string();
        assert!(err.contains("no run configuration named Storybook"), "{err}");
    }

    #[test]
    fn validation_trims_and_keeps_folders_inside_the_worktree() {
        let validate = validate_commands;
        let ok = validate(&[rc(" API ", " /src\\Server/ ", " dotnet run "), rc("Root", "", "pnpm dev")]).unwrap();
        assert_eq!(ok[0], rc("API", "src\\Server", "dotnet run"));
        assert_eq!(ok[1], rc("Root", "", "pnpm dev"));

        assert!(validate(&[rc("", "x", "y")]).is_err());
        assert!(validate(&[rc("x", "", "  ")]).is_err());
        assert!(validate(&[rc("x", "../other", "y")]).is_err());
        assert!(validate(&[rc("x", "src/../../other", "y")]).is_err());
        assert!(validate(&[rc("x", "C:/elsewhere", "y")]).is_err());
        assert!(validate(&[rc("x", "./src", "y")]).is_ok());
    }

    #[test]
    fn names_are_unique_because_a_running_command_is_known_by_its_name() {
        let err = validate_commands(&[rc("API", "", "a"), rc(" api ", "", "b")]).unwrap_err().to_string();
        assert!(err.contains("two run commands are named api"), "{err}");
    }

    #[test]
    fn a_run_id_splits_back_into_session_configuration_and_name() {
        assert_eq!(split_id(&run_id("s1", "Dev: all", "API: dotnet")), Some(("s1", "Dev: all", "API: dotnet")));
        assert_eq!(split_id("s1\u{1f}API"), None);
    }

    #[test]
    fn names_have_no_control_characters_as_they_make_up_a_run_id() {
        let err = validate(&[config("Dev\u{1f}x", true, &[])]).unwrap_err().to_string();
        assert!(err.contains("control character"), "{err}");
        let err = validate_commands(&[rc("API\u{1f}x", "", "a")]).unwrap_err().to_string();
        assert!(err.contains("control character"), "{err}");
    }

    /// A manager whose events go to a channel.
    fn manager() -> (RunManager, std::sync::mpsc::Receiver<AppEvent>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emitter = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        (RunManager::new(emit), rx)
    }

    /// Collects a command's output until its status becomes `status`; returns the
    /// output and that status event.
    fn until_status(rx: &std::sync::mpsc::Receiver<AppEvent>, name: &str, status: &str) -> (String, serde_json::Value) {
        let mut out = String::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(30)).unwrap_or_else(|_| panic!("no {status}; output: {out:?}"));
            if e.payload["name"] != name {
                continue;
            }
            match e.name {
                "run-output" => out.push_str(e.payload["data"].as_str().unwrap()),
                "run-status" if e.payload["status"] == status => return (out, e.payload),
                _ => {}
            }
        }
    }

    /// Waits until `output` has collected `text`.
    fn until_output(rx: &std::sync::mpsc::Receiver<AppEvent>, name: &str, text: &str) -> String {
        let mut out = String::new();
        while !out.contains(text) {
            let e = rx.recv_timeout(Duration::from_secs(30)).unwrap_or_else(|_| panic!("no {text:?} in {out:?}"));
            if e.name == "run-output" && e.payload["name"] == name {
                out.push_str(e.payload["data"].as_str().unwrap());
            }
        }
        out
    }

    #[cfg(windows)]
    fn is_running(pid: u32) -> bool {
        let out = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&format!(" {pid} "))
    }

    #[cfg(windows)]
    #[test]
    fn a_command_that_ends_reports_its_output_and_exit_code() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        let c = rc("Build", "", "Write-Output \"hello from $(Split-Path -Leaf (Get-Location))\"; cmd /c exit 3");
        m.start("s1", "Dev", dir.path(), &c, 80, 24).unwrap();
        let (out, ended) = until_status(&rx, "Build", "exited");
        let folder = dir.path().file_name().unwrap().to_string_lossy();
        assert!(out.contains(&format!("hello from {folder}")), "{out:?}");
        assert_eq!(ended["sessionId"], "s1");
        assert_eq!(ended["code"], 3);
        let state = &m.states("s1")[0];
        assert_eq!((state.status, state.code), (RunStatus::Exited, Some(3)));
        assert!(m.states("other").is_empty());
    }

    /// Stop's Ctrl+C stops the command cleanly, well before the grace period, even when
    /// the tests were started from somewhere that ignores Ctrl+C (Git Bash). The command
    /// also starts a process outside its console, which Ctrl+C doesn't reach; Stop ends
    /// it anyway, through the job. It can be started again after.
    #[cfg(windows)]
    #[test]
    fn stop_ends_everything_the_command_started_and_it_can_start_again() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        let c = rc(
            "Server",
            "",
            "$p = Start-Process ping -ArgumentList '-n','60','127.0.0.1' -WindowStyle Hidden -PassThru; \
             Write-Output \"PID=$($p.Id)=END\"; ping -n 60 127.0.0.1",
        );
        m.start("s1", "Dev", dir.path(), &c, 80, 24).unwrap();
        let out = until_output(&rx, "Server", "=END");
        let pid: u32 = out.split("PID=").nth(1).and_then(|s| s.split('=').next()).unwrap().parse().unwrap();
        assert!(is_running(pid));
        // Starting it again while it runs does nothing.
        m.start("s1", "Dev", dir.path(), &c, 80, 24).unwrap();

        let stopping = std::time::Instant::now();
        m.stop("s1", "Dev", "Server").unwrap();
        assert!(stopping.elapsed() < GRACE / 2, "Ctrl+C didn't stop it: {:?}", stopping.elapsed());
        let (_, stopped) = until_status(&rx, "Server", "stopped");
        assert_eq!(stopped["code"], serde_json::Value::Null);
        assert!(!is_running(pid), "the detached ping survived Stop");
        m.stop("s1", "Dev", "Server").unwrap();

        m.start("s1", "Dev", dir.path(), &c, 80, 24).unwrap();
        until_output(&rx, "Server", "=END");
        assert_eq!(m.states("s1").len(), 1);
        assert_eq!(m.states("s1")[0].status, RunStatus::Running);
        m.stop_session("s1").unwrap();
        assert_eq!(m.states("s1")[0].status, RunStatus::Stopped);
        m.forget_session("s1");
        assert!(m.states("s1").is_empty());
    }

    /// Interrupted in a batch file, cmd asks "Terminate batch job (Y/N)?" once the program
    /// it ran has ended (backlog #48). Stop doesn't wait out the grace period for an answer.
    #[cfg(windows)]
    #[test]
    fn stop_does_not_wait_for_an_answer_to_the_batch_file_prompt() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("server.cmd"), "@echo off\r\nping -n 60 127.0.0.1\r\n").unwrap();
        m.start("s1", "Dev", dir.path(), &rc("Server", "", ".\\server.cmd"), 80, 24).unwrap();
        until_output(&rx, "Server", "127.0.0.1");
        let stopping = std::time::Instant::now();
        m.stop("s1", "Dev", "Server").unwrap();
        assert!(stopping.elapsed() < GRACE / 2, "waited at the prompt: {:?}", stopping.elapsed());
        until_status(&rx, "Server", "stopped");
    }

    /// A program run by a batch file still gets its time to shut down, here a PowerShell
    /// script: only the command's own PowerShell is ignored when Stop looks for work left.
    #[cfg(windows)]
    #[test]
    fn stop_lets_a_program_run_by_a_batch_file_shut_down_cleanly() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        let run = "@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File server.ps1\r\n";
        std::fs::write(dir.path().join("server.cmd"), run).unwrap();
        let script = "try { 'READY'; while ($true) { Start-Sleep -Milliseconds 100 } } \
                      finally { Start-Sleep 2; Set-Content cleaned.txt done }";
        std::fs::write(dir.path().join("server.ps1"), script).unwrap();
        m.start("s1", "Dev", dir.path(), &rc("Server", "", ".\\server.cmd"), 80, 24).unwrap();
        until_output(&rx, "Server", "READY");
        m.stop("s1", "Dev", "Server").unwrap();
        assert!(dir.path().join("cleaned.txt").exists(), "the clean shutdown was cut short");
    }

    #[cfg(windows)]
    #[test]
    fn stopping_a_session_stops_each_of_its_commands_and_no_other() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        let wait = |name: &str| rc(name, "", "ping -n 60 127.0.0.1");
        m.start("s1", "Dev", dir.path(), &wait("API"), 80, 24).unwrap();
        m.start("s1", "Dev", dir.path(), &wait("Client"), 80, 24).unwrap();
        m.start("s2", "Dev", dir.path(), &wait("API"), 80, 24).unwrap();
        m.stop_session("s1").unwrap();
        let statuses = |s: &str| m.states(s).iter().map(|r| r.status).collect::<Vec<_>>();
        assert_eq!(statuses("s1"), [RunStatus::Stopped, RunStatus::Stopped]);
        assert_eq!(statuses("s2"), [RunStatus::Running]);
        m.stop_all();
        until_status(&rx, "API", "exited");
    }

    /// "API" in two configurations is two runs: each starts, and stopping one leaves the other.
    #[cfg(windows)]
    #[test]
    fn the_same_name_in_two_configurations_runs_twice() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        let api = rc("API", "", "ping -n 60 127.0.0.1");
        m.start("s1", "Dev", dir.path(), &api, 80, 24).unwrap();
        m.start("s1", "API only", dir.path(), &api, 80, 24).unwrap();
        let running = |c: &str| m.states("s1").iter().find(|s| s.is(c, "API")).map(|s| s.status);
        assert_eq!(m.states("s1").len(), 2);
        assert_eq!((running("Dev"), running("API only")), (Some(RunStatus::Running), Some(RunStatus::Running)));

        m.stop("s1", "Dev", "API").unwrap();
        let (_, stopped) = until_status(&rx, "API", "stopped");
        assert_eq!(stopped["configuration"], "Dev");
        assert_eq!((running("Dev"), running("API only")), (Some(RunStatus::Stopped), Some(RunStatus::Running)));
        m.stop_all();
    }

    #[test]
    fn a_missing_folder_is_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        assert_eq!(folder(dir.path(), &rc("Root", "", "x")).unwrap(), dir.path());
        assert_eq!(folder(dir.path(), &rc("S", "src", "x")).unwrap(), dir.path().join("src"));
        let err = folder(dir.path(), &rc("Client", "src/Client", "x")).unwrap_err().to_string();
        assert!(err.starts_with("Client's folder ") && err.ends_with("doesn't exist"), "{err}");
    }
}

