//! Interactive sessions in a pseudoterminal (ConPTY on Windows): the real `claude`
//! interface, shown by the frontend's terminal view. The app is the terminal's only
//! writer: the view's keystrokes come through [`TerminalManager::write`].
//!
//! Output goes to the frontend as `terminal-output` events (`{ sessionId, data }`, text)
//! and the end of the process as `terminal-exited` (`{ sessionId, code }`).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::sessions::{AppEvent, Emitter};

pub struct TerminalManager {
    open: Arc<Mutex<HashMap<String, Terminal>>>,
    next_generation: AtomicU64,
    emit: Emitter,
}

/// An open terminal. `generation` tells a replacement from the one before it, so a
/// late exit from the old process can't remove the new one.
///
/// Dropping one closes its pseudoterminal, which can block until the output is read, so
/// it's never dropped while `open` is locked: the reader thread needs that lock to
/// answer the terminal's queries.
struct Terminal {
    generation: u64,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    /// Ends the process directly, for when closing the terminal doesn't.
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// For a terminal opened with [`TerminalManager::open_in_job`]: the process and
    /// everything it started. Dropping it ends them all.
    #[cfg(windows)]
    job: Option<crate::job::Job>,
    /// The process started in the terminal.
    #[cfg(windows)]
    process_id: Option<u32>,
    /// Set once the process has ended and `on_exit` has run.
    ended: Arc<(Mutex<bool>, Condvar)>,
    /// Set as soon as the process has ended. `ended` waits for the terminal to close
    /// as well, so it can't be awaited while the terminal is held open.
    exited: Arc<(Mutex<bool>, Condvar)>,
}

impl Terminal {
    /// See [`crate::job::only_cmd_left`]; false when the processes can't be listed.
    #[cfg(windows)]
    fn only_cmd_left(&self) -> bool {
        match (&self.job, self.process_id) {
            (Some(job), Some(top)) => job.processes().is_ok_and(|p| crate::job::only_cmd_left(&p, top)),
            _ => false,
        }
    }

    #[cfg(not(windows))]
    fn only_cmd_left(&self) -> bool {
        false
    }
}

impl TerminalManager {
    pub fn new(emit: Emitter) -> TerminalManager {
        TerminalManager {
            open: Arc::new(Mutex::new(HashMap::new())),
            next_generation: AtomicU64::new(0),
            emit,
        }
    }

    pub fn is_open(&self, session_id: &str) -> bool {
        self.open
            .lock()
            .map(|o| o.contains_key(session_id))
            .unwrap_or(false)
    }

    /// Starts `cmd` in a new pseudoterminal of `cols` x `rows` for the session.
    /// `on_exit` runs after the process ends and the terminal is closed.
    pub fn open(
        &self,
        session_id: &str,
        cmd: CommandBuilder,
        cols: u16,
        rows: u16,
        on_exit: impl FnOnce() + Send + 'static,
    ) -> AppResult<()> {
        self.start(session_id, cmd, cols, rows, false, on_exit)
    }

    /// Like [`open`](Self::open), with the process in a Windows Job Object: when the
    /// terminal closes, or its process ends, whatever it started ends too.
    pub fn open_in_job(
        &self,
        id: &str,
        cmd: CommandBuilder,
        cols: u16,
        rows: u16,
        on_exit: impl FnOnce() + Send + 'static,
    ) -> AppResult<()> {
        self.start(id, cmd, cols, rows, true, on_exit)
    }

    fn start(
        &self,
        session_id: &str,
        cmd: CommandBuilder,
        cols: u16,
        rows: u16,
        in_job: bool,
        on_exit: impl FnOnce() + Send + 'static,
    ) -> AppResult<()> {
        let mut open = lock(&self.open)?;
        if open.contains_key(session_id) {
            return Err(AppError::Invalid("this session already has a terminal open".into()));
        }
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(|e| AppError::Invalid(format!("could not open a terminal: {e}")))?;
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| {
                let what = if in_job { "the command" } else { "the agent" };
                AppError::Invalid(format!("could not start {what}: {e}"))
            })?;
        // As soon as it has started: a child it starts before this would be left out.
        // A shell takes far longer than this to start one (job.rs).
        #[cfg(windows)]
        let job = match in_job.then(|| job_for(&*child)).transpose() {
            Ok(job) => job,
            Err(e) => {
                let _ = child.kill();
                return Err(AppError::Invalid(format!("could not start the command: {e}")));
            }
        };
        #[cfg(not(windows))]
        let _ = in_job;
        // The process has its own handle to the terminal; holding this one would keep
        // the output open after the process ends.
        drop(pair.slave);
        let killer = child.clone_killer();
        #[cfg(windows)]
        let process_id = child.process_id();
        let reader = pair.master.try_clone_reader().map_err(pty_error)?;
        let writer = pair.master.take_writer().map_err(pty_error)?;
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        let ended: Arc<(Mutex<bool>, Condvar)> = Arc::default();
        let exited: Arc<(Mutex<bool>, Condvar)> = Arc::default();
        open.insert(
            session_id.to_string(),
            Terminal {
                generation,
                master: pair.master,
                writer,
                killer,
                #[cfg(windows)]
                job,
                #[cfg(windows)]
                process_id,
                ended: ended.clone(),
                exited: exited.clone(),
            },
        );
        drop(open);

        let terminals = self.open.clone();
        let id = session_id.to_string();
        let answer = move || {
            if let Ok(mut open) = terminals.lock()
                && let Some(t) = open.get_mut(&id).filter(|t| t.generation == generation)
            {
                let _ = t.writer.write_all(CURSOR_AT_TOP_LEFT);
                let _ = t.writer.flush();
            }
        };
        let reading = spawn_reader(session_id.to_string(), reader, self.emit.clone(), answer);
        let terminals = self.open.clone();
        let emit = self.emit.clone();
        let id = session_id.to_string();
        std::thread::spawn(move || {
            let code = child.wait().map(|s| s.exit_code()).ok();
            signal(&exited);
            // Closing the terminal ends the output, so the reader finishes.
            let closed = terminals.lock().ok().and_then(|mut open| {
                open.get(&id)
                    .is_some_and(|t| t.generation == generation)
                    .then(|| open.remove(&id))
                    .flatten()
            });
            drop(closed);
            let _ = reading.join();
            on_exit();
            emit(AppEvent {
                name: "terminal-exited",
                payload: json!({ "sessionId": id, "code": code }),
            });
            signal(&ended);
        });
        Ok(())
    }

    /// Sends input (keystrokes, pastes) to the session's terminal.
    pub fn write(&self, session_id: &str, data: &[u8]) -> AppResult<()> {
        self.writer().write(session_id, data)
    }

    /// A handle for writing to the terminals from elsewhere (the outbox).
    pub fn writer(&self) -> TerminalWriter {
        TerminalWriter { open: self.open.clone() }
    }

    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let mut open = lock(&self.open)?;
        get(&mut open, session_id)?
            .master
            .resize(size(cols, rows))
            .map_err(pty_error)
    }

    /// Closes the session's terminal, which ends its process (closing a ConPTY ends the
    /// processes attached to it). `terminal-exited` follows when it has ended. Doesn't
    /// wait: the ending, and the kill if closing doesn't end it, happen in the background.
    pub fn close(&self, session_id: &str) -> AppResult<()> {
        if let Some(closed) = lock(&self.open)?.remove(session_id) {
            std::thread::spawn(move || {
                let _ = end(closed, Duration::from_secs(5));
            });
        }
        Ok(())
    }

    /// Closes the session's terminal, if it has one, and waits for its process to end:
    /// until then its worktree is in use.
    pub fn close_and_wait(&self, session_id: &str, timeout: Duration) -> AppResult<()> {
        // Taken out first: the lock is released before waiting, since the process's exit
        // handler needs it.
        let closed = lock(&self.open)?.remove(session_id);
        match closed {
            Some(closed) => end(closed, timeout),
            None => Ok(()),
        }
    }

    /// Stops a terminal's process the way Ctrl+C would, so a dev server shuts down
    /// cleanly, and closes the terminal if it's still running after `grace` (which, for
    /// one opened in a job, ends everything it started). It doesn't get all of `grace`
    /// when only a batch file's `cmd` is left, asking whether to stop. Waits for it to end.
    pub fn interrupt_and_wait(&self, id: &str, grace: Duration, timeout: Duration) -> AppResult<()> {
        let Some(mut t) = lock(&self.open)?.remove(id) else {
            return Ok(());
        };
        // A process that has already ended (or ignores the input) is closed below.
        let _ = t.writer.write_all(CTRL_C).and_then(|()| t.writer.flush());
        wait_for_interrupted(&t, grace)?;
        end(t, timeout)
    }

    /// Closes every terminal; used when the app exits.
    pub fn close_all(&self) {
        let closed: Vec<Terminal> = match self.open.lock() {
            Ok(mut open) => open.drain().map(|(_, t)| t).collect(),
            Err(_) => return,
        };
        drop(closed);
    }
}

/// Waits up to `grace` for an interrupted terminal's process to end, or until only `cmd`
/// has been left for [`CMD_LEFT`]: nobody answers its question.
fn wait_for_interrupted(t: &Terminal, grace: Duration) -> AppResult<()> {
    let start = Instant::now();
    let mut only_cmd_since: Option<Instant> = None;
    while start.elapsed() < grace && !wait_until_ended(&t.exited, Duration::from_millis(50))? {
        if !t.only_cmd_left() {
            only_cmd_since = None;
        } else if only_cmd_since.get_or_insert_with(Instant::now).elapsed() >= CMD_LEFT {
            break;
        }
    }
    Ok(())
}

/// Closes a terminal and waits for its process to end. A process still running after
/// `timeout` is killed: closing a terminal just after it started can leave it running.
/// Called without the `open` lock held, since closing can wait on the process's output.
fn end(terminal: Terminal, timeout: Duration) -> AppResult<()> {
    #[cfg(windows)]
    let Terminal { master, writer, mut killer, ended, job, .. } = terminal;
    #[cfg(not(windows))]
    let Terminal { master, writer, mut killer, ended, .. } = terminal;
    #[cfg(windows)]
    drop(job);
    drop((master, writer));
    if wait_until_ended(&ended, timeout)? {
        return Ok(());
    }
    let _ = killer.kill();
    if wait_until_ended(&ended, Duration::from_secs(5))? {
        Ok(())
    } else {
        Err(AppError::Invalid("the agent didn't stop".into()))
    }
}

fn signal(flag: &(Mutex<bool>, Condvar)) {
    let (done, signal) = flag;
    if let Ok(mut done) = done.lock() {
        *done = true;
        signal.notify_all();
    }
}

/// Waits up to `timeout` for a terminal's process to end; whether it did.
fn wait_until_ended(ended: &(Mutex<bool>, Condvar), timeout: Duration) -> AppResult<bool> {
    fn unavailable<E>(_: E) -> AppError {
        AppError::Invalid("terminal state is unavailable".into())
    }
    let (done, signal) = ended;
    let done = done.lock().map_err(unavailable)?;
    let (done, _) = signal.wait_timeout_while(done, timeout, |done| !*done).map_err(unavailable)?;
    Ok(*done)
}

/// Writes to open terminals; see [`TerminalManager::writer`].
#[derive(Clone)]
pub struct TerminalWriter {
    open: Arc<Mutex<HashMap<String, Terminal>>>,
}

impl TerminalWriter {
    pub fn write(&self, session_id: &str, data: &[u8]) -> AppResult<()> {
        let mut open = lock(&self.open)?;
        let t = get(&mut open, session_id)?;
        t.writer.write_all(data)?;
        t.writer.flush()?;
        Ok(())
    }
}

/// What the Ctrl+C key sends; ConPTY turns it into a Ctrl+C event for the processes.
const CTRL_C: &[u8] = b"\x03";

/// How long `cmd` must be all that's left of an interrupted command before it's closed:
/// long enough not to mistake a moment between two programs for the end.
const CMD_LEFT: Duration = Duration::from_millis(200);

/// A job holding the process `child`.
#[cfg(windows)]
fn job_for(child: &dyn portable_pty::Child) -> std::io::Result<crate::job::Job> {
    let job = crate::job::Job::new()?;
    let handle = child.as_raw_handle().ok_or_else(|| std::io::Error::other("the process has no handle"))?;
    job.assign(handle)?;
    Ok(job)
}

/// ConPTY asks where the cursor is when it starts (`ESC[6n`) and waits for the answer
/// before the process's output comes through.
const CURSOR_QUERY: &[u8] = b"\x1b[6n";
const CURSOR_AT_TOP_LEFT: &[u8] = b"\x1b[1;1R";

/// Reads the terminal's output until it closes and emits it as text. A character split
/// across two reads is held back until the rest of it arrives. The first cursor query is
/// ConPTY's own: it's answered here and not passed on, so it doesn't depend on the
/// view being ready, and the view doesn't answer it a second time.
fn spawn_reader(
    session_id: String,
    mut reader: Box<dyn Read + Send>,
    emit: Emitter,
    mut answer_startup_query: impl FnMut() + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 64 * 1024];
        let mut pending: Vec<u8> = Vec::new();
        let mut startup_query = true;
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            pending.extend_from_slice(&buf[..n]);
            if startup_query && let Some(at) = find(&pending, CURSOR_QUERY) {
                pending.drain(at..at + CURSOR_QUERY.len());
                startup_query = false;
                answer_startup_query();
            }
            let keep = incomplete_tail(&pending);
            let ready: Vec<u8> = pending.drain(..pending.len() - keep).collect();
            if !ready.is_empty() {
                emit(AppEvent {
                    name: "terminal-output",
                    payload: json!({
                        "sessionId": session_id,
                        "data": String::from_utf8_lossy(&ready),
                    }),
                });
            }
        }
    })
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// How many bytes at the end of `buf` are the start of a UTF-8 character whose
/// remaining bytes haven't arrived yet.
fn incomplete_tail(buf: &[u8]) -> usize {
    for back in 1..=buf.len().min(3) {
        let b = buf[buf.len() - back];
        if b & 0b1100_0000 == 0b1000_0000 {
            continue; // a continuation byte: look further back for the lead byte
        }
        let len = match b {
            0xF0.. => 4,
            0xE0.. => 3,
            0xC0.. => 2,
            _ => 1,
        };
        return if len > back { back } else { 0 };
    }
    0
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn get<'a>(
    open: &'a mut HashMap<String, Terminal>,
    session_id: &str,
) -> AppResult<&'a mut Terminal> {
    open.get_mut(session_id)
        .ok_or_else(|| AppError::Invalid("this session has no open terminal".into()))
}

fn pty_error(e: impl std::fmt::Display) -> AppError {
    AppError::Invalid(format!("terminal error: {e}"))
}

fn lock<T>(m: &Mutex<T>) -> AppResult<std::sync::MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| AppError::Invalid("terminal state is unavailable".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn incomplete_characters_are_held_back() {
        assert_eq!(incomplete_tail(b"plain"), 0);
        assert_eq!(incomplete_tail(b""), 0);
        let check = "a✓"; // ✓ is three bytes
        let bytes = check.as_bytes();
        assert_eq!(incomplete_tail(bytes), 0);
        assert_eq!(incomplete_tail(&bytes[..bytes.len() - 1]), 2);
        assert_eq!(incomplete_tail(&bytes[..bytes.len() - 2]), 1);
        let four = "😀".as_bytes();
        assert_eq!(incomplete_tail(&four[..3]), 3);
        assert_eq!(incomplete_tail(four), 0);
    }

    /// A manager whose events go to a channel.
    fn manager() -> (TerminalManager, mpsc::Receiver<AppEvent>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emitter = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        (TerminalManager::new(emit), rx)
    }

    /// Collects output until the terminal exits; returns the output and exit code.
    fn until_exit(rx: &mpsc::Receiver<AppEvent>) -> (String, serde_json::Value) {
        let mut out = String::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(20)).expect("terminal exit");
            match e.name {
                "terminal-output" => out.push_str(e.payload["data"].as_str().unwrap()),
                "terminal-exited" => return (out, e.payload["code"].clone()),
                _ => {}
            }
        }
    }

    #[cfg(windows)]
    fn shell(args: &[&str]) -> CommandBuilder {
        let mut c = CommandBuilder::new("cmd");
        c.args(args);
        c
    }

    #[cfg(windows)]
    #[test]
    fn output_and_exit_are_reported() {
        let (m, rx) = manager();
        let (done_tx, done_rx) = mpsc::channel();
        m.open("s1", shell(&["/D", "/C", "echo hello-from-pty"]), 80, 24, move || {
            let _ = done_tx.send(());
        })
        .unwrap();
        let (out, code) = until_exit(&rx);
        assert!(out.contains("hello-from-pty"), "{out:?}");
        assert_eq!(code, 0);
        done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!m.is_open("s1"));
        assert!(m.write("s1", b"x").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn input_reaches_the_process() {
        let (m, rx) = manager();
        m.open("s1", shell(&["/D", "/Q", "/K"]), 80, 24, || {}).unwrap();
        assert!(m.is_open("s1"));
        m.resize("s1", 100, 30).unwrap();
        m.write("s1", b"echo typed-%COMPUTERNAME:~0,0%input\r").unwrap();
        m.write("s1", b"exit 3\r").unwrap();
        let (out, code) = until_exit(&rx);
        // The expansion only happens if cmd ran the line, so this isn't just the echo
        // of the typed characters.
        assert!(out.contains("typed-input"), "{out:?}");
        assert_eq!(code, 3);
    }

    #[cfg(windows)]
    #[test]
    fn closing_can_wait_for_the_process_to_end() {
        let (m, _rx) = manager();
        let (tx, done) = mpsc::channel();
        m.open("s1", shell(&["/D", "/Q", "/K"]), 80, 24, move || {
            let _ = tx.send(());
        })
        .unwrap();
        m.close_and_wait("s1", Duration::from_secs(5)).unwrap();
        done.try_recv().expect("on_exit ran before the wait returned");
        m.close_and_wait("s1", Duration::from_secs(1)).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn close_ends_the_process_and_one_terminal_per_session() {
        let (m, rx) = manager();
        m.open("s1", shell(&["/D", "/Q", "/K"]), 80, 24, || {}).unwrap();
        let again = m.open("s1", shell(&["/D", "/C", "echo"]), 80, 24, || {});
        assert!(again.is_err());
        m.close("s1").unwrap();
        until_exit(&rx);
        assert!(!m.is_open("s1"));
    }
}
