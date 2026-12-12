//! Unpublished replacements. Only the writer holding the corresponding
//! lock may discard stages. Generic temporary names have no known owner.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{Error, Paths, files, io_at};

const DAEMON: &str = ".airc-daemon-";
pub(crate) const DESKTOP: &str = ".airc-desktop-";
pub(crate) const RANDOM: usize = 6;

/// An upgrade also stages the original before publishing its versioned backup.
pub(crate) fn prefix(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?;
    let original = name
        .rsplit_once(".v")
        .filter(|(_, version)| version.parse::<u32>().is_ok())
        .map_or(name, |(base, _)| base);
    match original {
        "state.json" | "signing.json" | "subs.json" => Some(DAEMON),
        "gui.yaml" => Some(DESKTOP),
        _ => None,
    }
}

pub(crate) fn pending(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>, Error> {
    let mut stages = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(stages),
        Err(e) => return Err(io_at(dir)(e)),
    };
    for entry in entries {
        let entry = entry.map_err(io_at(dir))?;
        let name = entry.file_name();
        if let Some(suffix) = name.to_str().and_then(|s| s.strip_prefix(prefix))
            && suffix.len() == RANDOM
            && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
            && entry.file_type().map_err(io_at(&entry.path()))?.is_file()
        {
            stages.push(entry.path());
        }
    }
    Ok(stages)
}

pub(crate) fn discard(dir: &Path, prefix: &str) -> Result<(), Error> {
    let stages = pending(dir, prefix)?;
    for stage in &stages {
        fs::remove_file(stage).map_err(io_at(stage))?;
    }
    if let Some(stage) = stages.first() {
        files::sync_parent(stage).map_err(io_at(dir))?;
    }
    Ok(())
}

impl Paths {
    /// Under the daemon writer lock, discard unpublished daemon state files.
    pub fn discard_daemon_stages(&self) -> Result<(), Error> {
        discard(&self.dir, DAEMON)
    }

    /// Whether an interrupted daemon state update still awaits reclamation.
    pub fn has_daemon_stages(&self) -> Result<bool, Error> {
        Ok(!pending(&self.dir, DAEMON)?.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_replacements_are_scoped_to_the_writer() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let abandon = |path: &Path| {
            crate::stage(path, b"partial")
                .unwrap()
                .into_temp_path()
                .keep()
                .unwrap()
        };
        let files = [
            paths.saved(),
            paths.signing(),
            paths.subs(),
            paths.dir.join("state.json.v7"),
        ]
        .map(|path| abandon(&path));
        let desktop = abandon(&paths.gui_settings());
        let unrelated = abandon(&paths.keys());
        let nested = paths.dir.join(".airc-daemon-aBc123");
        fs::create_dir(&nested).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&unrelated, paths.dir.join(".airc-daemon-xyz123")).unwrap();
        assert!(paths.has_daemon_stages().unwrap());
        paths.discard_daemon_stages().unwrap();
        assert!(files.iter().all(|path| !path.exists()));
        assert!(!paths.has_daemon_stages().unwrap());
        assert!(desktop.exists());
        assert!(nested.is_dir());
        #[cfg(unix)]
        assert!(paths.dir.join(".airc-daemon-xyz123").is_symlink());
        discard(&paths.dir, DESKTOP).unwrap();
        assert!(!desktop.exists());
        assert!(unrelated.exists());
    }
}
