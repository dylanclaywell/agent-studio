//! A repository's dev commands (backlog #22): named commands, each run in a folder of the
//! worktree, started together in Windows Terminal with one tab per command. The app
//! doesn't manage the processes; it only opens the tabs.
//!
//! `wt` is spawned directly, with no shell in between, so the only quoting layers are
//! Rust's argument quoting, `wt`'s own parser and the shell inside each tab. Checked
//! against Windows Terminal 1.25: `wt` splits its command line into tabs at every `;`,
//! including one inside a quoted argument, unless it is written `\;`. PowerShell 5.1 loses
//! embedded double quotes on its way through `wt`, so each command reaches PowerShell as
//! `-EncodedCommand` (base64 of UTF-16LE), which carries no `;` and no quotes at all.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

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
/// required, and the folder must stay inside the worktree.
pub fn validate(commands: &[RunCommand]) -> AppResult<Vec<RunCommand>> {
    commands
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
        .collect()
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
    fn a_missing_folder_is_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        assert_eq!(folder(dir.path(), &rc("Root", "", "x")).unwrap(), dir.path());
        assert_eq!(folder(dir.path(), &rc("S", "src", "x")).unwrap(), dir.path().join("src"));
        let err = folder(dir.path(), &rc("Client", "src/Client", "x")).unwrap_err().to_string();
        assert!(err.starts_with("Client's folder ") && err.ends_with("doesn't exist"), "{err}");
    }
}
