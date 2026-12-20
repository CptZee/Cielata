//! One verified torrent working set per installation. Never store source URLs.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
const TTL: Duration = Duration::from_secs(1800);
const LIMIT: u64 = 2 * 1024 * 1024 * 1024;
static GENERATION: AtomicU64 = AtomicU64::new(0);
static LOCK: Mutex<()> = Mutex::new(());
fn slot() -> io::Result<PathBuf> {
    Ok(crate::storage::root()?.join("quick-resume"))
}
fn fresh(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir())
        && fs::metadata(dir.join("key"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < TTL)
}
fn discard(dir: &Path) {
    if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir()) {
        let _ = fs::remove_dir_all(dir);
    }
}
pub fn start_cleanup() {
    std::thread::spawn(|| {
        loop {
            crate::storage::retry_cleanup();
            cleanup();
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}
fn cleanup() {
    let _lock = LOCK.lock().unwrap();
    if let Ok(dir) = slot()
        && (!fresh(&dir) || fits(&dir.join("video"), &mut { LIMIT }, 0).is_err())
    {
        discard(&dir);
    }
}
pub fn invalidate() -> u64 {
    GENERATION.fetch_add(1, Ordering::SeqCst) + 1
}
pub fn clear() {
    let generation = invalidate();
    std::thread::spawn(move || {
        let _lock = LOCK.lock().unwrap();
        if GENERATION.load(Ordering::SeqCst) == generation
            && let Ok(dir) = slot()
        {
            discard(&dir);
        }
    });
}
fn fits(dir: &Path, remaining: &mut u64, depth: usize) -> io::Result<()> {
    if depth > 32 || !fs::symlink_metadata(dir)?.file_type().is_dir() {
        return Err(io::Error::other("Invalid cache"));
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            fits(&entry.path(), remaining, depth + 1)?;
        } else if kind.is_file() {
            *remaining = remaining
                .checked_sub(entry.metadata()?.len())
                .ok_or_else(|| io::Error::other("Cache too large"))?;
        } else {
            return Err(io::Error::other("Unsupported cache entry"));
        }
    }
    Ok(())
}
pub struct Lease {
    generation: u64,
    profile: usize,
    dir: PathBuf,
}
impl Lease {
    pub fn new(profile: usize) -> Option<Self> {
        Some(Self {
            generation: invalidate(),
            profile,
            dir: slot().ok()?,
        })
    }
    pub fn take(&self, key: &str, video: &Path) -> bool {
        let _lock = LOCK.lock().unwrap();
        if self.generation != GENERATION.load(Ordering::SeqCst) {
            return false;
        }
        let dir = &self.dir;
        let reused = restore(&dir, &format!("{}-{key}", self.profile), video);
        discard(&dir);
        reused
    }
    pub fn keep(&self, key: &str, video: &Path) {
        if fits(video, &mut { LIMIT }, 0).is_err() {
            return;
        }
        let _lock = LOCK.lock().unwrap();
        if self.generation != GENERATION.load(Ordering::SeqCst) {
            return;
        }
        let dir = &self.dir;
        discard(&dir);
        if fs::create_dir(&dir).is_err() {
            return;
        }
        if fs::rename(video, dir.join("video")).is_err()
            || fs::write(dir.join("key"), format!("{}-{key}", self.profile)).is_err()
        {
            discard(&dir);
            return;
        }
    }
}
fn restore(dir: &Path, key: &str, video: &Path) -> bool {
    fresh(dir)
        && fs::read_to_string(dir.join("key")).is_ok_and(|v| v == key)
        && fits(&dir.join("video"), &mut { LIMIT }, 0).is_ok()
        && fs::remove_dir(video).is_ok()
        && fs::rename(dir.join("video"), video).is_ok()
}
#[test]
fn matches_profile_hash_and_file() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let video = dir.join("new");
    fs::create_dir(&video).unwrap();
    fs::create_dir(dir.join("video")).unwrap();
    fs::write(dir.join("video/test"), b"data").unwrap();
    fs::write(dir.join("key"), "1-hash-3").unwrap();
    assert!(!restore(dir, "2-hash-3", &video));
    assert!(!restore(dir, "1-hash-4", &video));
    assert!(fits(&dir.join("video"), &mut 3, 0).is_err());
    assert!(restore(dir, "1-hash-3", &video));
    assert_eq!(fs::read(video.join("test")).unwrap(), b"data");
}

#[test]
fn verified_cache_without_peers() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let video = root.join("video");
    fs::create_dir(&video).unwrap();
    let file = video.join("sample.mkv");
    let data = vec![42u8; 128 * 1024];
    fs::write(&file, &data).unwrap();
    let lease = Lease {
        generation: invalidate(),
        profile: 2,
        dir: root.join("saved"),
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let torrent = librqbit::create_torrent(
            &file,
            Default::default(),
            &librqbit::spawn_utils::BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let path = root.join("sample.torrent");
        fs::write(&path, torrent.as_bytes().unwrap()).unwrap();
        lease.keep(&format!("{}-0", torrent.info_hash().as_string()), &video);
        assert!(!video.exists());
        fs::create_dir(&video).unwrap();
        let stream = tokio::time::timeout(
            Duration::from_secs(10),
            crate::torrent::open_cached(
                path.to_str().unwrap(),
                &video,
                Some("127.0.0.1:1".parse().unwrap()),
                Some(&lease),
            ),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(stream.complete_for_test());
        stream.stop().await;
    });
}
