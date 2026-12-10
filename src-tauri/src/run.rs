//! A repository's dev commands (backlog #22): named commands, each run in a folder of the
//! worktree. [`RunManager`] runs them inside the app (backlog #27), each in a
//! pseudoterminal and a Job Object, so the app can stop them, with everything they
//! started, and knows when one ends. [`tabs_command`] is #22's way, still used by the
//! Run button until the panel replaces it: Windows Terminal with one tab per command,
//! whose processes the app doesn't see.
//!
//! Output goes to the frontend as `run-output` (`{ sessionId, name, data }`) and each
//! change of state as `run-status` (`{ sessionId, name, status, code }`).
//!
//! `wt` is spawned directly, with no shell in between, so the only quoting layers are
//! Rust's argument quoting, `wt`'s own parser and the shell inside each tab. Checked
//! against Windows Terminal 1.25: `wt` splits its command line into tabs at every `;`,
//! including one inside a quoted argument, unless it is written `\;`. PowerShell 5.1 loses
//! embedded double quotes on its way through `wt`, so each command reaches PowerShell as
//! `-EncodedCommand` (base64 of UTF-16LE), which carries no `;` and no quotes at all.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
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

/// Trims each command and checks it before it is stored: a name and a command are
/// required, names are unique (a running command is known by its name), and the folder
/// must stay inside the worktree.
pub fn validate(commands: &[RunCommand]) -> AppResult<Vec<RunCommand>> {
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

/// `wt` with one tab per command, each running it in PowerShell in its folder and staying
/// open after it exits, so a crash stays readable.
pub fn tabs_command(tabs: &[(PathBuf, &RunCommand)]) -> Command {
    let mut cmd = Command::new("wt");
    for (i, (dir, c)) in tabs.iter().enumerate() {
        if i > 0 {
            cmd.arg(";");
        }
        cmd.arg("new-tab")
            .arg("--title")
            .arg(escape(&c.name))
            .arg("--suppressApplicationTitle")
            .arg("-d")
            .arg(escape(&dir.to_string_lossy()))
            .args(["powershell", "-NoExit", "-EncodedCommand"])
            .arg(encode_command(&c.command));
    }
    cmd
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
/// keyed by session and command name, in a Job Object so that stopping it, or the app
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
            let Some((session_id, name)) = e.payload["sessionId"].as_str().and_then(split_id) else {
                return;
            };
            match e.name {
                "terminal-output" => out(AppEvent {
                    name: "run-output",
                    payload: json!({ "sessionId": session_id, "name": name, "data": e.payload["data"] }),
                }),
                "terminal-exited" => {
                    let code = e.payload["code"].as_u64().map(|c| c as u32);
                    let ended = update(&states, session_id, name, |s| {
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

    /// Starts `c` in `dir` for the session, in a terminal of `cols` x `rows`, unless
    /// it's already running.
    pub fn start(&self, session_id: &str, dir: &Path, c: &RunCommand, cols: u16, rows: u16) -> AppResult<()> {
        let id = run_id(session_id, &c.name);
        if self.terminals.is_open(&id) {
            return Ok(());
        }
        // Recorded first: a command that ends at once reports its end to this state.
        let previous = self.states(session_id).into_iter().find(|s| s.name == c.name);
        let running = self.set(session_id, RunState {
            name: c.name.clone(),
            status: RunStatus::Running,
            code: None,
            stopping: false,
        });
        if let Err(e) = self.terminals.open_in_job(&id, shell(dir, &c.command), cols, rows, || {}) {
            match previous {
                Some(p) => drop(self.set(session_id, p)),
                None => self.forget(session_id, &c.name),
            }
            return Err(e);
        }
        (self.emit)(status_event(session_id, &running));
        Ok(())
    }

    /// Stops the command with Ctrl+C, or ends it if that hasn't stopped it after a few
    /// seconds, and waits until it has ended.
    pub fn stop(&self, session_id: &str, name: &str) -> AppResult<()> {
        let id = run_id(session_id, name);
        if !self.terminals.is_open(&id) {
            return Ok(());
        }
        update(&self.runs, session_id, name, |s| s.stopping = true);
        self.terminals.interrupt_and_wait(&id, GRACE, END_TIMEOUT)
            .map_err(|_| AppError::Invalid(format!("{name} didn't stop")))
    }

    /// Stops all of the session's commands; its worktree is in use until they end.
    pub fn stop_session(&self, session_id: &str) -> AppResult<()> {
        let running: Vec<String> = self
            .states(session_id)
            .into_iter()
            .filter(|s| s.status == RunStatus::Running)
            .map(|s| s.name)
            .collect();
        // One at a time: each has a few seconds to stop cleanly.
        for name in running {
            self.stop(session_id, &name)?;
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
    pub fn write(&self, session_id: &str, name: &str, data: &[u8]) -> AppResult<()> {
        self.terminals.write(&run_id(session_id, name), data)
    }

    pub fn resize(&self, session_id: &str, name: &str, cols: u16, rows: u16) -> AppResult<()> {
        self.terminals.resize(&run_id(session_id, name), cols, rows)
    }

    /// Ends every command at once; used when the app exits.
    pub fn stop_all(&self) {
        self.terminals.close_all();
    }

    /// Records `state` for its command; returns it.
    fn set(&self, session_id: &str, state: RunState) -> RunState {
        if let Ok(mut runs) = self.runs.lock() {
            let states = runs.entry(session_id.to_string()).or_default();
            match states.iter_mut().find(|s| s.name == state.name) {
                Some(s) => *s = state.clone(),
                None => states.push(state.clone()),
            }
        }
        state
    }

    fn forget(&self, session_id: &str, name: &str) {
        if let Ok(mut runs) = self.runs.lock()
            && let Some(states) = runs.get_mut(session_id)
        {
            states.retain(|s| s.name != name);
        }
    }
}

/// Changes a command's state; returns the changed state, if it has one.
fn update(runs: &Runs, session_id: &str, name: &str, change: impl FnOnce(&mut RunState)) -> Option<RunState> {
    let mut runs = runs.lock().ok()?;
    let state = runs.get_mut(session_id)?.iter_mut().find(|s| s.name == name)?;
    change(state);
    Some(state.clone())
}

fn status_event(session_id: &str, s: &RunState) -> AppEvent {
    AppEvent {
        name: "run-status",
        payload: json!({ "sessionId": session_id, "name": s.name, "status": s.status, "code": s.code }),
    }
}

/// A command's terminal id: the session and the command's name, which can't contain
/// the separator (a control character).
fn run_id(session_id: &str, name: &str) -> String {
    format!("{session_id}\u{1f}{name}")
}

fn split_id(id: &str) -> Option<(&str, &str)> {
    id.split_once('\u{1f}')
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

/// `wt` reads a bare `;` as the start of the next tab.
fn escape(s: &str) -> String {
    s.replace(';', "\\;")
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
        // Quotes and ; reach PowerShell untouched, because wt never sees them.
        let encoded = encode_command("npm i; Set-Content x \"a b\"");
        assert!(!encoded.contains(';') && !encoded.contains('"'));
    }

    #[test]
    fn one_tab_per_command_separated_by_semicolons() {
        let api = rc("API", "src/Server", "dotnet watch run");
        let client = rc("Client", "src/Client", "pnpm dev");
        let tabs = [
            (PathBuf::from("C:/wt/src/Server"), &api),
            (PathBuf::from("C:/wt/src/Client"), &client),
        ];
        let cmd = tabs_command(&tabs);
        assert_eq!(cmd.get_program(), "wt");
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        let tab = |title: &str, dir: &str, script: &str| {
            vec![
                "new-tab".to_string(),
                "--title".into(),
                title.into(),
                "--suppressApplicationTitle".into(),
                "-d".into(),
                dir.into(),
                "powershell".into(),
                "-NoExit".into(),
                "-EncodedCommand".into(),
                encode_command(script),
            ]
        };
        let mut expected = tab("API", "C:/wt/src/Server", "dotnet watch run");
        expected.push(";".into());
        expected.extend(tab("Client", "C:/wt/src/Client", "pnpm dev"));
        assert_eq!(args, expected);
    }

    #[test]
    fn semicolons_in_titles_and_folders_are_escaped_for_wt() {
        let c = rc("a;b", "x", "y");
        let tabs = [(PathBuf::from("C:/w;t/x"), &c)];
        let args: Vec<_> = tabs_command(&tabs).get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args[2], "a\\;b");
        assert_eq!(args[5], "C:/w\\;t/x");
    }

    #[test]
    fn validation_trims_and_keeps_folders_inside_the_worktree() {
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
        let err = validate(&[rc("API", "", "a"), rc(" api ", "", "b")]).unwrap_err().to_string();
        assert!(err.contains("two run commands are named api"), "{err}");
    }

    #[test]
    fn a_run_id_splits_back_into_session_and_name() {
        assert_eq!(split_id(&run_id("s1", "API: dotnet")), Some(("s1", "API: dotnet")));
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
        m.start("s1", dir.path(), &c, 80, 24).unwrap();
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
        m.start("s1", dir.path(), &c, 80, 24).unwrap();
        let out = until_output(&rx, "Server", "=END");
        let pid: u32 = out.split("PID=").nth(1).and_then(|s| s.split('=').next()).unwrap().parse().unwrap();
        assert!(is_running(pid));
        // Starting it again while it runs does nothing.
        m.start("s1", dir.path(), &c, 80, 24).unwrap();

        let stopping = std::time::Instant::now();
        m.stop("s1", "Server").unwrap();
        assert!(stopping.elapsed() < GRACE / 2, "Ctrl+C didn't stop it: {:?}", stopping.elapsed());
        let (_, stopped) = until_status(&rx, "Server", "stopped");
        assert_eq!(stopped["code"], serde_json::Value::Null);
        assert!(!is_running(pid), "the detached ping survived Stop");
        m.stop("s1", "Server").unwrap();

        m.start("s1", dir.path(), &c, 80, 24).unwrap();
        until_output(&rx, "Server", "=END");
        assert_eq!(m.states("s1").len(), 1);
        assert_eq!(m.states("s1")[0].status, RunStatus::Running);
        m.stop_session("s1").unwrap();
        assert_eq!(m.states("s1")[0].status, RunStatus::Stopped);
        m.forget_session("s1");
        assert!(m.states("s1").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn stopping_a_session_stops_each_of_its_commands_and_no_other() {
        let (m, rx) = manager();
        let dir = tempfile::tempdir().unwrap();
        let wait = |name: &str| rc(name, "", "ping -n 60 127.0.0.1");
        m.start("s1", dir.path(), &wait("API"), 80, 24).unwrap();
        m.start("s1", dir.path(), &wait("Client"), 80, 24).unwrap();
        m.start("s2", dir.path(), &wait("API"), 80, 24).unwrap();
        m.stop_session("s1").unwrap();
        let statuses = |s: &str| m.states(s).iter().map(|r| r.status).collect::<Vec<_>>();
        assert_eq!(statuses("s1"), [RunStatus::Stopped, RunStatus::Stopped]);
        assert_eq!(statuses("s2"), [RunStatus::Running]);
        m.stop_all();
        until_status(&rx, "API", "exited");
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

