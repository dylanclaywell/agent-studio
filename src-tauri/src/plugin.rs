//! The app's Claude Code plugin (`agent-studio`): the planning skills feature sessions
//! load with `--plugin-dir`. The defaults are compiled in from `src-tauri/plugin/` and
//! installed into app data, where the user can edit them.
//!
//! A manifest beside the plugin folder records a hash of each default file as it was
//! installed. That is how an app update tells an untouched file (replaced with the new
//! default) from one the user edited (kept, with the newer default offered in Settings).
//! A file the user deleted stays deleted until it's reset.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

/// The plugin's name, which prefixes its skills (`agent-studio:plan`).
pub const NAME: &str = "agent-studio";

/// The default files, by path within the plugin folder.
pub const DEFAULTS: &[(&str, &str)] = &[
    (".claude-plugin/plugin.json", include_str!("../plugin/agent-studio/.claude-plugin/plugin.json")),
    ("skills/plan/SKILL.md", include_str!("../plugin/agent-studio/skills/plan/SKILL.md")),
    ("skills/build-slice/SKILL.md", include_str!("../plugin/agent-studio/skills/build-slice/SKILL.md")),
    ("skills/review-slice/SKILL.md", include_str!("../plugin/agent-studio/skills/review-slice/SKILL.md")),
    ("skills/ship-slice/SKILL.md", include_str!("../plugin/agent-studio/skills/ship-slice/SKILL.md")),
];

/// The installed plugin and its manifest, under the app's data folder.
#[derive(Debug, Clone)]
pub struct Install {
    /// The plugin folder, what `--plugin-dir` gets.
    pub dir: PathBuf,
    manifest: PathBuf,
}

/// A default file's state on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileState {
    /// The same as the current default.
    Default,
    /// Edited by the user; the current default is the one it was edited from.
    Edited,
    /// Edited by the user, and the app has since shipped a different default.
    EditedNewerDefault,
    /// Deleted by the user.
    Deleted,
}

/// One of the plugin's skills, as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    /// The file's path in the plugin folder, what the other calls take.
    pub path: String,
    /// The skill's name, as in `agent-studio:<name>`.
    pub name: String,
    pub state: FileState,
}

/// What the manifest records: each file's hash as last installed from the defaults.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Manifest {
    files: BTreeMap<String, String>,
}

impl Install {
    /// The plugin in `app_data`: `plugin/agent-studio/`, with the manifest
    /// `plugin-defaults.json` beside it, outside the folder the CLI reads.
    pub fn in_app_data(app_data: &Path) -> Self {
        Install {
            dir: app_data.join("plugin").join(NAME),
            manifest: app_data.join("plugin-defaults.json"),
        }
    }

    /// Installs or updates the defaults. A file is written when it's new to the app, or
    /// when it still matches the default it was installed from. Edited files are kept,
    /// and deleted ones stay deleted. A file the app no longer ships is removed if
    /// untouched. A missing or unreadable manifest is treated as empty, so files already
    /// on disk that differ from the defaults are kept as edits.
    pub fn install(&self, defaults: &[(&str, &str)]) -> AppResult<()> {
        let mut manifest = self.read_manifest();
        for &(rel, content) in defaults {
            let path = self.path(rel)?;
            let recorded = manifest.files.get(rel).cloned();
            match (read(&path)?, recorded) {
                // New to the app: install it.
                (None, None) => self.write_default(&mut manifest, rel, content)?,
                // Deleted by the user: leave it deleted.
                (None, Some(_)) => {}
                // Untouched since installed: bring it up to date, if the default changed.
                (Some(text), Some(hash)) if hash_of(&text) == hash => {
                    if hash != hash_of(content) {
                        self.write_default(&mut manifest, rel, content)?
                    }
                }
                // Edited: keep it, and keep the hash of the default it came from.
                (Some(_), Some(_)) => {}
                // On disk but not recorded (the manifest was lost): record it only if
                // it's the default; anything else is an edit.
                (Some(text), None) => {
                    if hash_of(&text) == hash_of(content) {
                        manifest.files.insert(rel.to_string(), hash_of(content));
                    }
                }
            }
        }
        let shipped: Vec<&str> = defaults.iter().map(|&(rel, _)| rel).collect();
        let dropped: Vec<String> =
            manifest.files.keys().filter(|rel| !shipped.contains(&rel.as_str())).cloned().collect();
        for rel in dropped {
            let hash = manifest.files.remove(&rel).unwrap_or_default();
            let path = self.path(&rel)?;
            if read(&path)?.is_some_and(|text| hash_of(&text) == hash) {
                std::fs::remove_file(&path)?;
            }
        }
        self.write_manifest(&manifest)
    }

    /// Each default file's state, in the order the app ships them.
    pub fn states(&self, defaults: &[(&str, &str)]) -> AppResult<Vec<(String, FileState)>> {
        let manifest = self.read_manifest();
        defaults
            .iter()
            .map(|&(rel, content)| {
                let current = hash_of(content);
                let state = match read(&self.path(rel)?)? {
                    None => FileState::Deleted,
                    Some(text) if hash_of(&text) == current => FileState::Default,
                    Some(_) => match manifest.files.get(rel) {
                        Some(hash) if *hash == current => FileState::Edited,
                        _ => FileState::EditedNewerDefault,
                    },
                };
                Ok((rel.to_string(), state))
            })
            .collect()
    }

    /// The skills (`skills/<name>/SKILL.md`) with their states, in the order shipped.
    pub fn skills(&self, defaults: &[(&str, &str)]) -> AppResult<Vec<Skill>> {
        Ok(self
            .states(defaults)?
            .into_iter()
            .filter_map(|(path, state)| {
                let name = path.strip_prefix("skills/")?.strip_suffix("/SKILL.md")?.to_string();
                Some(Skill { path, name, state })
            })
            .collect())
    }

    /// A shipped file's text on disk (`None` if the user deleted it) and its default.
    pub fn read_file(&self, defaults: &[(&str, &str)], rel: &str) -> AppResult<(Option<String>, String)> {
        let (rel, content) = shipped(defaults, rel)?;
        Ok((read(&self.path(rel)?)?, content.to_string()))
    }

    /// Saves the user's text for a shipped file. The manifest keeps the default the edit
    /// came from, so an update still knows not to overwrite it.
    pub fn save(&self, defaults: &[(&str, &str)], rel: &str, text: &str) -> AppResult<()> {
        let path = self.file_path(defaults, rel)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, text)?;
        Ok(())
    }

    /// A shipped file's path on disk, whether or not it exists.
    pub fn file_path(&self, defaults: &[(&str, &str)], rel: &str) -> AppResult<PathBuf> {
        let (rel, _) = shipped(defaults, rel)?;
        self.path(rel)
    }

    /// Puts one file back to its shipped default.
    pub fn reset(&self, defaults: &[(&str, &str)], rel: &str) -> AppResult<()> {
        let (rel, content) = shipped(defaults, rel)?;
        let mut manifest = self.read_manifest();
        self.write_default(&mut manifest, rel, content)?;
        self.write_manifest(&manifest)
    }

    /// Puts every file back to its shipped default.
    pub fn reset_all(&self, defaults: &[(&str, &str)]) -> AppResult<()> {
        let mut manifest = self.read_manifest();
        for &(rel, content) in defaults {
            self.write_default(&mut manifest, rel, content)?;
        }
        self.write_manifest(&manifest)
    }

    /// A file's path in the plugin folder. Only the plain relative paths the app ships.
    fn path(&self, rel: &str) -> AppResult<PathBuf> {
        let plain = !rel.is_empty()
            && !rel.contains(['\\', ':'])
            && rel.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
        if !plain {
            return Err(AppError::Invalid(format!("\"{rel}\" isn't a plugin file path")));
        }
        Ok(rel.split('/').fold(self.dir.clone(), |path, part| path.join(part)))
    }

    fn write_default(&self, manifest: &mut Manifest, rel: &str, content: &str) -> AppResult<()> {
        let path = self.path(rel)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)?;
        manifest.files.insert(rel.to_string(), hash_of(content));
        Ok(())
    }

    fn read_manifest(&self) -> Manifest {
        std::fs::read_to_string(&self.manifest)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write_manifest(&self, manifest: &Manifest) -> AppResult<()> {
        if let Some(parent) = self.manifest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(manifest)
            .map_err(|e| AppError::Invalid(format!("could not save the plugin manifest: {e}")))?;
        std::fs::write(&self.manifest, text)?;
        Ok(())
    }
}

/// One of the files the app ships, by its path in the plugin folder.
fn shipped<'a>(defaults: &[(&'a str, &'a str)], rel: &str) -> AppResult<(&'a str, &'a str)> {
    defaults
        .iter()
        .copied()
        .find(|&(r, _)| r == rel)
        .ok_or_else(|| AppError::Invalid(format!("\"{rel}\" isn't one of the plugin's files")))
}

/// A file's text, or `None` when it doesn't exist.
fn read(path: &Path) -> AppResult<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// SHA-256 of the text with CRLF line endings as LF, so an editor or a checkout that
/// only changes line endings doesn't count as an edit.
fn hash_of(text: &str) -> String {
    let digest = Sha256::digest(text.replace("\r\n", "\n").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &[(&str, &str)] = &[("skills/plan/SKILL.md", "plan v1"), ("skills/ship/SKILL.md", "ship v1")];
    const V2: &[(&str, &str)] = &[("skills/plan/SKILL.md", "plan v2"), ("skills/ship/SKILL.md", "ship v2")];

    fn setup() -> (tempfile::TempDir, Install) {
        let data = tempfile::tempdir().unwrap();
        let install = Install::in_app_data(data.path());
        (data, install)
    }

    fn text(install: &Install, rel: &str) -> Option<String> {
        read(&install.path(rel).unwrap()).unwrap()
    }

    fn state(install: &Install, defaults: &[(&str, &str)], rel: &str) -> FileState {
        install.states(defaults).unwrap().into_iter().find(|(r, _)| r == rel).unwrap().1
    }

    #[test]
    fn first_run_installs_every_default_outside_the_manifest_folder() {
        let (data, install) = setup();
        install.install(V1).unwrap();
        assert_eq!(install.dir, data.path().join("plugin").join("agent-studio"));
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v1"));
        assert_eq!(text(&install, "skills/ship/SKILL.md").as_deref(), Some("ship v1"));
        assert!(data.path().join("plugin-defaults.json").is_file());
        assert!(install.states(V1).unwrap().iter().all(|(_, s)| *s == FileState::Default));
    }

    #[test]
    fn an_update_replaces_untouched_files_and_keeps_edited_ones() {
        let (_data, install) = setup();
        install.install(V1).unwrap();
        std::fs::write(install.path("skills/ship/SKILL.md").unwrap(), "ship, my way").unwrap();
        assert_eq!(state(&install, V1, "skills/ship/SKILL.md"), FileState::Edited);

        install.install(V2).unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v2"));
        assert_eq!(text(&install, "skills/ship/SKILL.md").as_deref(), Some("ship, my way"));
        assert_eq!(state(&install, V2, "skills/plan/SKILL.md"), FileState::Default);
        assert_eq!(state(&install, V2, "skills/ship/SKILL.md"), FileState::EditedNewerDefault);

        // Installing the same version again changes nothing.
        install.install(V2).unwrap();
        assert_eq!(text(&install, "skills/ship/SKILL.md").as_deref(), Some("ship, my way"));
        assert_eq!(state(&install, V2, "skills/ship/SKILL.md"), FileState::EditedNewerDefault);
    }

    #[test]
    fn a_deleted_file_stays_deleted_until_reset() {
        let (_data, install) = setup();
        install.install(V1).unwrap();
        std::fs::remove_file(install.path("skills/ship/SKILL.md").unwrap()).unwrap();
        install.install(V2).unwrap();
        assert_eq!(text(&install, "skills/ship/SKILL.md"), None);
        assert_eq!(state(&install, V2, "skills/ship/SKILL.md"), FileState::Deleted);

        install.reset(V2, "skills/ship/SKILL.md").unwrap();
        assert_eq!(text(&install, "skills/ship/SKILL.md").as_deref(), Some("ship v2"));
        assert_eq!(state(&install, V2, "skills/ship/SKILL.md"), FileState::Default);
    }

    #[test]
    fn reset_restores_the_current_default_and_updates_follow_it_again() {
        let (_data, install) = setup();
        install.install(V1).unwrap();
        std::fs::write(install.path("skills/plan/SKILL.md").unwrap(), "edited").unwrap();
        install.install(V2).unwrap();

        install.reset(V2, "skills/plan/SKILL.md").unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v2"));
        // Untouched again, so the next version replaces it.
        let v3 = &[("skills/plan/SKILL.md", "plan v3"), ("skills/ship/SKILL.md", "ship v2")];
        install.install(v3).unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v3"));
    }

    #[test]
    fn reset_all_restores_edited_and_deleted_files() {
        let (_data, install) = setup();
        install.install(V1).unwrap();
        std::fs::write(install.path("skills/plan/SKILL.md").unwrap(), "edited").unwrap();
        std::fs::remove_file(install.path("skills/ship/SKILL.md").unwrap()).unwrap();
        install.reset_all(V1).unwrap();
        assert!(install.states(V1).unwrap().iter().all(|(_, s)| *s == FileState::Default));
    }

    #[test]
    fn files_the_app_does_not_ship_are_refused() {
        let (_data, install) = setup();
        install.install(V1).unwrap();
        for rel in ["skills/other/SKILL.md", "../outside.md", "skills/plan/../../x.md"] {
            assert!(install.reset(V1, rel).is_err(), "{rel}");
            assert!(install.read_file(V1, rel).is_err(), "{rel}");
            assert!(install.save(V1, rel, "x").is_err(), "{rel}");
            assert!(install.file_path(V1, rel).is_err(), "{rel}");
        }
    }

    #[test]
    fn skills_are_listed_by_name_without_the_manifest_file() {
        let (_data, install) = setup();
        let defaults = &[(".claude-plugin/plugin.json", "{}"), ("skills/plan/SKILL.md", "plan"), ("skills/ship-slice/SKILL.md", "ship")];
        install.install(defaults).unwrap();
        let skills = install.skills(defaults).unwrap();
        let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["plan", "ship-slice"]);
        assert_eq!(skills[1].path, "skills/ship-slice/SKILL.md");
        assert!(skills.iter().all(|s| s.state == FileState::Default));
    }

    #[test]
    fn a_saved_edit_is_kept_by_the_next_update() {
        let (_data, install) = setup();
        install.install(V1).unwrap();
        install.save(V1, "skills/plan/SKILL.md", "my plan").unwrap();
        assert_eq!(install.read_file(V1, "skills/plan/SKILL.md").unwrap(), (Some("my plan".to_string()), "plan v1".to_string()));
        assert_eq!(state(&install, V1, "skills/plan/SKILL.md"), FileState::Edited);

        install.install(V2).unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("my plan"));
        assert_eq!(state(&install, V2, "skills/plan/SKILL.md"), FileState::EditedNewerDefault);

        // Saving a deleted file brings it back.
        std::fs::remove_file(install.path("skills/ship/SKILL.md").unwrap()).unwrap();
        assert_eq!(install.read_file(V2, "skills/ship/SKILL.md").unwrap().0, None);
        install.save(V2, "skills/ship/SKILL.md", "ship again").unwrap();
        assert_eq!(text(&install, "skills/ship/SKILL.md").as_deref(), Some("ship again"));
    }

    #[test]
    fn a_lost_manifest_keeps_differing_files_as_edits() {
        let (data, install) = setup();
        install.install(V1).unwrap();
        std::fs::write(install.path("skills/ship/SKILL.md").unwrap(), "edited").unwrap();
        std::fs::write(data.path().join("plugin-defaults.json"), "not json").unwrap();

        install.install(V2).unwrap();
        // Not recorded and not the default: kept as an edit.
        assert_eq!(text(&install, "skills/ship/SKILL.md").as_deref(), Some("edited"));
        assert_eq!(state(&install, V2, "skills/ship/SKILL.md"), FileState::EditedNewerDefault);
        // The untouched v1 file can't be told from an edit either, so it's kept too.
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v1"));

        // A missing manifest with files matching the defaults just records them.
        std::fs::remove_file(data.path().join("plugin-defaults.json")).unwrap();
        install.reset_all(V2).unwrap();
        std::fs::remove_file(data.path().join("plugin-defaults.json")).unwrap();
        install.install(V2).unwrap();
        let v3 = &[("skills/plan/SKILL.md", "plan v3"), ("skills/ship/SKILL.md", "ship v2")];
        install.install(v3).unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v3"));
    }

    #[test]
    fn a_file_no_longer_shipped_is_removed_only_if_untouched() {
        let (_data, install) = setup();
        let with_extra = &[("skills/plan/SKILL.md", "plan v1"), ("skills/old/SKILL.md", "old"), ("skills/kept/SKILL.md", "kept")];
        install.install(with_extra).unwrap();
        std::fs::write(install.path("skills/kept/SKILL.md").unwrap(), "edited").unwrap();

        install.install(&[("skills/plan/SKILL.md", "plan v1")]).unwrap();
        assert_eq!(text(&install, "skills/old/SKILL.md"), None);
        assert_eq!(text(&install, "skills/kept/SKILL.md").as_deref(), Some("edited"));
    }

    #[test]
    fn an_unchanged_default_is_not_rewritten() {
        let (_data, install) = setup();
        let lf = &[("skills/plan/SKILL.md", "plan v1\n")];
        install.install(lf).unwrap();
        // Only the line endings changed, so the file counts as untouched; installing the
        // same default again would undo that change if it rewrote the file.
        std::fs::write(install.path("skills/plan/SKILL.md").unwrap(), "plan v1\r\n").unwrap();
        install.install(lf).unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("plan v1\r\n"));
    }

    #[test]
    fn line_ending_changes_alone_are_not_edits() {
        let (_data, install) = setup();
        let lf = &[("skills/plan/SKILL.md", "a\nb\n")];
        install.install(lf).unwrap();
        std::fs::write(install.path("skills/plan/SKILL.md").unwrap(), "a\r\nb\r\n").unwrap();
        assert_eq!(state(&install, lf, "skills/plan/SKILL.md"), FileState::Default);
        install.install(&[("skills/plan/SKILL.md", "a\nc\n")]).unwrap();
        assert_eq!(text(&install, "skills/plan/SKILL.md").as_deref(), Some("a\nc\n"));
    }

    #[test]
    fn the_shipped_defaults_are_the_plugin_folder() {
        let names: Vec<&str> = DEFAULTS.iter().map(|&(rel, _)| rel).collect();
        assert!(names.contains(&".claude-plugin/plugin.json"));
        for skill in ["plan", "build-slice", "review-slice", "ship-slice"] {
            let rel = format!("skills/{skill}/SKILL.md");
            let (_, text) = DEFAULTS.iter().find(|&&(r, _)| r == rel).unwrap();
            assert!(text.contains(&format!("name: {skill}")), "{rel}");
        }
        let manifest: serde_json::Value = serde_json::from_str(DEFAULTS[0].1).unwrap();
        assert_eq!(manifest["name"], NAME);
    }
}
