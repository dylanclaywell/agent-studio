//! A Windows Job Object that ends every process in it when it is closed (backlog #27).
//! A run command's process is put in one just after it starts; the processes it starts
//! join the job too, so closing the job ends the whole tree (`dotnet watch` → `dotnet`
//! → the app), and the app quitting or crashing takes them with it.
//!
//! The process can only be assigned once it is running (`portable-pty` doesn't expose
//! its creation flags), so a child it starts before that escapes. A shell takes far
//! longer than that to start its first child; `run_spike` checks it with
//! `dotnet watch run`.

use std::io;
use std::os::windows::io::RawHandle;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
#[cfg(test)]
use windows::Win32::System::JobObjects::{
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation, TerminateJobObject,
};
use windows::core::{PCWSTR, PWSTR};

pub struct Job(HANDLE);

// A job handle can be used from any thread.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    /// An unnamed job whose processes all end when its last handle closes.
    pub fn new() -> io::Result<Job> {
        let handle = unsafe { CreateJobObjectW(None, PCWSTR::null()) }.map_err(os_error)?;
        let job = Job(handle);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        }
        .map_err(os_error)?;
        Ok(job)
    }

    /// Puts a running process in the job. Processes it starts from then on join too.
    pub fn assign(&self, process: RawHandle) -> io::Result<()> {
        unsafe { AssignProcessToJobObject(self.0, HANDLE(process)) }.map_err(os_error)
    }

    /// The processes in the job that are still running.
    pub fn processes(&self) -> io::Result<Vec<JobProcess>> {
        // JOBOBJECT_BASIC_PROCESS_ID_LIST, with room for more than its one id. A job with
        // more processes than this is an error.
        #[repr(C)]
        struct Ids {
            assigned: u32,
            listed: u32,
            ids: [usize; 256],
        }
        let mut list = Ids { assigned: 0, listed: 0, ids: [0; 256] };
        unsafe {
            QueryInformationJobObject(
                Some(self.0),
                JobObjectBasicProcessIdList,
                &mut list as *mut _ as *mut _,
                size_of::<Ids>() as u32,
                None,
            )
        }
        .map_err(os_error)?;
        Ok(list.ids.iter().take(list.listed as usize).map(|&id| JobProcess::new(id as u32)).collect())
    }

    /// How many processes in the job are still running.
    #[cfg(test)]
    pub fn active_processes(&self) -> io::Result<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe {
            QueryInformationJobObject(
                Some(self.0),
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut _,
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                None,
            )
        }
        .map_err(os_error)?;
        Ok(info.ActiveProcesses)
    }

    /// Ends every process in the job now.
    #[cfg(test)]
    pub fn terminate(&self) -> io::Result<()> {
        unsafe { TerminateJobObject(self.0, 1) }.map_err(os_error)
    }
}

impl Drop for Job {
    /// Closing the last handle ends whatever is still in the job.
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct JobProcess {
    id: u32,
    /// The executable's file name; `None` when it can't be read, as for a process that
    /// is just ending.
    name: Option<String>,
}

impl JobProcess {
    fn new(id: u32) -> JobProcess {
        JobProcess { id, name: executable_name(id) }
    }
}

fn executable_name(process_id: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    path.rsplit('\\').next().map(String::from)
}

/// Whether `cmd` is all that's left of a command that was sent Ctrl+C, besides the shell
/// the command was started in (`top`). It's then almost always a batch file's `cmd` asking
/// "Terminate batch job (Y/N)?" (backlog #48). That's inferred, not read from the output:
/// Windows translates the question, and it can appear before the server has shut down. If
/// it's wrong, the command is only ended a few seconds early. `top` left alone doesn't
/// count, since it may be running the command's own cleanup.
pub fn only_cmd_left(processes: &[JobProcess], top: u32) -> bool {
    let is = |p: &JobProcess, name: &str| p.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name));
    let rest = || processes.iter().filter(|p| p.id != top);
    rest().any(|p| is(p, "cmd.exe")) && rest().all(|p| is(p, "cmd.exe") || is(p, "conhost.exe"))
}

/// Lets the processes this app starts from now on stop on Ctrl+C. Whether a process
/// ignores Ctrl+C is inherited, through a pseudoterminal too: an app started by a parent
/// that ignores it (Git Bash does) would start run commands that Stop's Ctrl+C can't
/// stop cleanly. It only changes this process's own flag; this app has no console of its
/// own to receive a Ctrl+C from, except in a dev build, where Ctrl+C ends it as usual.
pub fn allow_ctrl_c() {
    if let Err(e) = unsafe { windows::Win32::System::Console::SetConsoleCtrlHandler(None, false) } {
        eprintln!("could not allow Ctrl+C for run commands: {e}");
    }
}

fn os_error(e: windows::core::Error) -> io::Error {
    io::Error::other(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn wait_for(mut done: impl FnMut() -> bool, timeout: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        done()
    }

    #[test]
    fn only_cmd_is_left_once_everything_it_ran_has_ended() {
        let left = |names: &[&str]| {
            let top = JobProcess { id: 1, name: Some("powershell.exe".into()) };
            let rest = names.iter().zip(2..).map(|(n, id)| JobProcess {
                id,
                name: (!n.is_empty()).then(|| n.to_string()),
            });
            only_cmd_left(&std::iter::once(top).chain(rest).collect::<Vec<_>>(), 1)
        };
        assert!(left(&["cmd.exe"]));
        assert!(left(&["CMD.EXE", "conhost.exe", "cmd.exe"]));
        // A server still shutting down, a PowerShell the batch file runs, and a process
        // whose name can't be read.
        assert!(!left(&["cmd.exe", "node.exe"]));
        assert!(!left(&["cmd.exe", "powershell.exe"]));
        assert!(!left(&["cmd.exe", ""]));
        // No cmd: the command's own shell may be cleaning up.
        assert!(!left(&[]));
        assert!(!left(&["conhost.exe"]));
        assert!(!only_cmd_left(&[], 1));
    }

    /// `cmd` starts a `ping` that outlives it unless the job ends it: the grandchild
    /// joins the job without being assigned.
    #[test]
    fn dropping_the_job_ends_children_started_after_assignment() {
        let job = Job::new().unwrap();
        let mut parent = Command::new("cmd")
            .args(["/D", "/C", "ping -n 60 127.0.0.1 > NUL"])
            .spawn()
            .unwrap();
        job.assign(parent.as_raw_handle()).unwrap();
        // cmd, then ping once cmd has started it.
        assert!(wait_for(|| job.active_processes().unwrap() >= 2, Duration::from_secs(10)));
        let names: Vec<_> = job.processes().unwrap().into_iter().filter_map(|p| p.name).collect();
        assert!(names.iter().any(|n| n.eq_ignore_ascii_case("ping.exe")), "{names:?}");
        drop(job);
        assert!(wait_for(|| parent.try_wait().unwrap().is_some(), Duration::from_secs(5)));
    }

    #[test]
    fn terminate_ends_the_processes_and_the_count_drops_to_zero() {
        let job = Job::new().unwrap();
        let mut child = Command::new("cmd").args(["/D", "/C", "ping -n 60 127.0.0.1 > NUL"]).spawn().unwrap();
        job.assign(child.as_raw_handle()).unwrap();
        job.terminate().unwrap();
        assert!(wait_for(|| job.active_processes().unwrap() == 0, Duration::from_secs(5)));
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }

    /// The check #27 asked for before relying on assigning after the start: `dotnet watch
    /// run` in a worktree, started in PowerShell under a pseudoterminal and put in a job
    /// just after it starts. After Stop no process from the worktree is left and the
    /// worktree can be removed. Ignored: it needs the .NET SDK and takes a minute.
    /// `cargo test --lib job::tests::dotnet_watch -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn dotnet_watch_leaves_nothing_behind_after_stop() {
        for ctrl_c_first in [true, false] {
            dotnet_watch_case(ctrl_c_first);
        }
    }

    fn dotnet_watch_case(ctrl_c_first: bool) {
        use crate::git::test_support::temp_repo;
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};

        let repo = temp_repo("main");
        let wt = repo.path().parent().unwrap().join(format!(
            "{}-wt",
            repo.path().file_name().unwrap().to_string_lossy()
        ));
        crate::git::run(repo.path(), &["worktree", "add", "-q", "-b", "run", &wt.to_string_lossy()]).unwrap();
        let created = Command::new("dotnet")
            .args(["new", "web", "-o", "app", "-n", "app"])
            .current_dir(&wt)
            .output()
            .unwrap();
        assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));
        let app = wt.join("app");
        let before = from_worktree_or_dotnet(&wt);

        let pair = native_pty_system()
            .openpty(PtySize { rows: 30, cols: 120, pixel_width: 0, pixel_height: 0 })
            .unwrap();
        let mut cmd = CommandBuilder::new("powershell");
        cmd.args([
            "-NoLogo",
            "-NoProfile",
            "-Command",
            "dotnet watch run --non-interactive -- --urls http://127.0.0.1:0",
        ]);
        cmd.cwd(&app);
        cmd.env("DOTNET_WATCH_SUPPRESS_LAUNCH_BROWSER", "1");
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        let job = Job::new().unwrap();
        job.assign(child.as_raw_handle().unwrap()).unwrap();
        drop(pair.slave);

        let output = Arc::new(Mutex::new(String::new()));
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let sink = output.clone();
        let answer = writer.clone();
        let reading = std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut answered = false;
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&buf[..n]);
                // ConPTY waits for an answer to its cursor query before passing output on.
                if !answered && text.contains("\x1b[6n") {
                    answered = true;
                    let _ = answer.lock().unwrap().write_all(b"\x1b[1;1R");
                }
                sink.lock().unwrap().push_str(&text);
            }
        });

        let listening = wait_for(|| output.lock().unwrap().contains("Now listening on"), Duration::from_secs(180));
        assert!(listening, "never listened:\n{}", output.lock().unwrap());
        let running = from_worktree_or_dotnet(&wt);
        let started: Vec<_> = running.iter().filter(|p| !before.contains(p)).collect();
        eprintln!(
            "ctrl_c_first={ctrl_c_first}: {} processes in the job; new processes:\n{}",
            job.active_processes().unwrap(),
            started.iter().map(|p| format!("  {p}")).collect::<Vec<_>>().join("\n")
        );

        let stopped = Instant::now();
        if ctrl_c_first {
            let mut w = writer.lock().unwrap();
            w.write_all(b"\x03").unwrap();
            let _ = w.flush();
            drop(w);
            let clean = wait_for(|| job.active_processes().unwrap() == 0, Duration::from_secs(5));
            eprintln!(
                "  Ctrl+C: job empty={clean} after {:?}, {} left",
                stopped.elapsed(),
                job.active_processes().unwrap()
            );
        }
        drop(job);
        drop(writer);
        drop(pair.master);
        let exited = wait_for(|| child.try_wait().unwrap().is_some(), Duration::from_secs(10));
        assert!(exited, "the shell didn't end");
        let _ = reading.join();

        // Some processes take a moment to go after their job is closed.
        let mut left = Vec::new();
        wait_for(
            || {
                left = from_worktree_or_dotnet(&wt).into_iter().filter(|p| !before.contains(p)).collect();
                left.is_empty()
            },
            Duration::from_secs(5),
        );
        assert!(left.is_empty(), "left running after Stop:\n{}", left.join("\n"));
        crate::worktree::remove(repo.path(), &wt, "run", true, true).expect("teardown");
        assert!(!wt.exists());
        eprintln!("  stopped and torn down in {:?}", stopped.elapsed());
    }

    /// `pid name command-line` of every `dotnet` process and of any process whose
    /// executable or command line is in `dir`.
    fn from_worktree_or_dotnet(dir: &std::path::Path) -> Vec<String> {
        let script = format!(
            "$d = '{}'; Get-CimInstance Win32_Process | Where-Object {{ $_.Name -eq 'dotnet.exe' -or \
             ($_.ExecutablePath -and $_.ExecutablePath.StartsWith($d, 'OrdinalIgnoreCase')) -or \
             ($_.CommandLine -and $_.CommandLine.IndexOf($d, [StringComparison]::OrdinalIgnoreCase) -ge 0) }} | \
             ForEach-Object {{ \"$($_.ProcessId) $($_.Name) $($_.CommandLine)\" }}",
            dir.to_string_lossy().replace('\'', "''")
        );
        let out = Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.contains("Get-CimInstance"))
            .map(String::from)
            .collect()
    }
}
