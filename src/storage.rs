use std::{
    io,
    path::{Path, PathBuf},
};

fn beside(executable: &Path) -> io::Result<PathBuf> {
    let parent = executable
        .parent()
        .ok_or_else(|| io::Error::other("Missing executable folder"))?;
    Ok(parent.join("Data"))
}

pub fn root() -> io::Result<PathBuf> {
    beside(&std::env::current_exe()?)
}

fn prepare(dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let settings = dir.join("app.ron");
    tempfile::NamedTempFile::new_in(dir)?.close()?;
    if settings.try_exists()? {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&settings)?;
    }
    Ok(settings)
}

pub fn settings() -> io::Result<PathBuf> {
    prepare(&root()?)
}

pub fn scratch() -> io::Result<PathBuf> {
    let path = root()?.join("temp");
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

pub fn temporary() -> io::Result<tempfile::TempDir> {
    tempfile::tempdir_in(scratch()?)
}

#[test]
fn portable_installations_are_independent() {
    let base = tempfile::tempdir().unwrap();
    let a = beside(&base.path().join("First copy/cielata.exe")).unwrap();
    let b = beside(&base.path().join("Second copy/cielata.exe")).unwrap();
    let first = prepare(&a).unwrap();
    std::fs::write(&first, "first profile").unwrap();
    let second = prepare(&b).unwrap();
    assert!(!second.exists());
    std::fs::write(&second, "second profile").unwrap();
    assert_eq!(
        std::fs::read_to_string(prepare(&a).unwrap()).unwrap(),
        "first profile"
    );
    assert_eq!(
        std::fs::read_to_string(prepare(&b).unwrap()).unwrap(),
        "second profile"
    );
    assert!(prepare(&first).is_err());
}

static RETRIES: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

pub struct PlaybackDir(PathBuf);
impl PlaybackDir {
    pub fn new() -> io::Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("playback-")
            .tempdir_in(scratch()?)?;
        Ok(Self(dir.keep()))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for PlaybackDir {
    fn drop(&mut self) {
        remove_or_retry(self.0.clone());
    }
}

fn remove_or_retry(path: PathBuf) {
    let result = std::fs::symlink_metadata(&path).and_then(|meta| {
        if meta.file_type().is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            Ok(())
        }
    });
    if result.is_err_and(|e| e.kind() != io::ErrorKind::NotFound) {
        RETRIES.lock().unwrap().push(path);
    }
}

pub fn retry_cleanup() {
    let pending = std::mem::take(&mut *RETRIES.lock().unwrap());
    for path in pending {
        remove_or_retry(path);
    }
}

// Called once under the Windows instance lock, before starting any players.
#[cfg(windows)]
pub fn collect_abandoned(root: &Path) {
    if !std::fs::symlink_metadata(root).is_ok_and(|m| m.file_type().is_dir()) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let generated =
            |suffix: &str| suffix.len() == 6 && suffix.bytes().all(|b| b.is_ascii_alphanumeric());
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if name.strip_prefix("playback-").is_some_and(generated)
            || (name.strip_prefix(".tmp").is_some_and(generated)
                && entry.path().join("playback.lua").is_file()
                && entry.path().join("video").is_dir())
        {
            RETRIES.lock().unwrap().push(entry.path());
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn cleanup_only_old_playback() {
    let root = tempfile::tempdir().unwrap();
    let old = root.path().join(".tmp123abc");
    std::fs::create_dir_all(old.join("video")).unwrap();
    std::fs::write(old.join("playback.lua"), "").unwrap();
    let unrelated = root.path().join(".tmp123def");
    std::fs::create_dir(&unrelated).unwrap();
    collect_abandoned(root.path());
    let active = root.path().join("playback-abcdef");
    std::fs::create_dir(&active).unwrap();
    retry_cleanup();
    assert!(!old.exists() && active.exists() && unrelated.exists());
}
