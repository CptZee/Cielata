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
