use super::*;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    done: AtomicU64,
    total: AtomicU64,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    profile: usize,
    key: String,
    name: String,
    #[serde(skip)]
    job: Option<Job>,
    #[serde(skip)]
    progress: Arc<Progress>,
    #[serde(skip)]
    error: String,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Downloads {
    items: Vec<Entry>,
    #[serde(skip)]
    pub open: bool,
    #[serde(skip)]
    message: String,
}
fn root() -> Result<PathBuf, String> {
    crate::storage::root()
        .map(|p| p.join("downloads"))
        .map_err(|_| "Storage unavailable".into())
}
fn file(dir: &Path, key: &str) -> Result<PathBuf, String> {
    if key.len() != 32 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid file key".into());
    }
    Ok(dir.join(format!("{key}.video")))
}
fn transfer(url: &str, dir: &Path, key: &str, progress: &Progress) -> Result<u64, String> {
    let target = file(dir, key)?;
    let response = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(45))
        .build()
        .get(url)
        .call()
        .map_err(|_| "Cannot open download")?;
    let mime = response
        .header("Content-Type")
        .unwrap_or("")
        .to_ascii_lowercase();
    if mime.contains("mpegurl")
        || mime.contains("dash+xml")
        || mime.contains("html")
        || mime.contains("json")
    {
        return Err("Select a direct video file or torrent.".into());
    }
    let size = response
        .header("Content-Length")
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0);
    progress.total.store(size, Ordering::Release);
    let mut reader = response.into_reader();
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "Cannot create download")?;
    let mut buf = vec![0; 128 * 1024];
    let mut done = 0;
    loop {
        if progress.cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let n = reader.read(&mut buf).map_err(|_| "Download interrupted")?;
        if n == 0 {
            break;
        }
        if done == 0 && buf[..n].starts_with(b"#EXTM3U") {
            return Err("Choose a direct video file.".into());
        }
        temp.write_all(&buf[..n])
            .map_err(|_| "Storage full or unavailable")?;
        done += n as u64;
        progress.done.store(done, Ordering::Release);
    }
    if done == 0 || size != 0 && size != done {
        return Err("Incomplete file".into());
    }
    temp.persist_noclobber(target)
        .map_err(|_| "Cannot finish download")?;
    Ok(done)
}
fn download(url: &str, dir: &Path, key: &str, progress: &Progress) -> Result<u64, String> {
    std::fs::create_dir_all(dir).map_err(|_| "Cannot open downloads folder")?;
    if !player::is_torrent(url) {
        return transfer(url, dir, key, progress);
    }
    let cache = tempfile::tempdir_in(dir).map_err(|_| "Cannot create torrent cache")?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()
        .map_err(|_| "Cannot start torrent")?;
    let stream=rt.block_on(async{
 tokio::select!{
 result=torrent::open(url,cache.path(),None)=>result,
 _=tokio::time::sleep(Duration::from_secs(90))=>Err("Torrent timeout".into()),
 _=async{while !progress.cancel.load(Ordering::Acquire){tokio::time::sleep(Duration::from_millis(200)).await}}=>Err("Cancelled".into())
 }
 })?;
    let result = transfer(&stream.address, dir, key, progress);
    rt.block_on(stream.stop());
    result
}
impl Downloads {
    pub fn start(&mut self, ctx: &egui::Context, profile: usize, name: String, url: String) {
        self.open = true;
        self.message.clear();
        if self.items.iter().filter(|v| v.job.is_some()).count() >= 3 {
            self.message = "Three downloads are already running.".into();
            return;
        }
        let mut bytes = [0; 16];
        if getrandom::getrandom(&mut bytes).is_err() {
            self.message = "Cannot allocate file".into();
            return;
        }
        let key: String = bytes.iter().map(|v| format!("{v:02x}")).collect();
        let progress = Arc::new(Progress::default());
        let worker = progress.clone();
        let k = key.clone();
        let job = Job::run(ctx, move || {
            download(&url, &root()?, &k, &worker).map(Value::from)
        });
        self.items.push(Entry {
            profile,
            key,
            name,
            progress,
            job: Some(job),
            error: String::new(),
        });
    }
    pub fn poll(&mut self) {
        for item in &mut self.items {
            if let Some(result) = item.job.as_mut().and_then(Job::poll).cloned() {
                item.job = None;
                if let Err(e) = result {
                    item.error = e
                }
            }
        }
    }
    pub fn page(&mut self, ui: &mut egui::Ui, profile: usize) -> Option<(String, String)> {
        let ctx = ui.ctx().clone();
        let mut play = None;
        ui.scope(|ui|{
 let Ok(dir)=root()else{crate::presentation::state(ui,"Storage unavailable","Check that Cielata can write to its installation folder, then reopen Downloads.");return};
 let used:u64=self.items.iter().filter(|e|e.profile==profile).filter_map(|e|std::fs::metadata(file(&dir,&e.key).ok()?).ok()).map(|m|m.len()).sum();
 ui.strong(format!("{:.1} MB stored on this device",used as f64/1048576.));
 ui.weak("Keep Cielata open until transfers finish. Only save media you have permission to download. Torrent peers can see your IP.");
 if !self.items.iter().any(|e|e.profile==profile){crate::presentation::state(ui,"No offline titles yet","Choose Download beside a movie or episode source. Completed downloads will appear here.");}
 ui.label(&self.message);
 self.items.retain_mut(|e|{
 if e.profile!=profile{return true}
 ui.separator();ui.strong(&e.name);
 if e.job.is_some(){
 let done=e.progress.done.load(Ordering::Acquire);let total=e.progress.total.load(Ordering::Acquire);
 ui.add(egui::ProgressBar::new(done as f32/total.max(done).max(1)as f32).text(format!("{:.1} MB  /  {}",done as f64/1048576.,if total>0{format!("{:.1} MB",total as f64/1048576.)}else{"unknown size".into()})));
 if ui.button("Cancel download").clicked(){e.progress.cancel.store(true,Ordering::Release);}
 ctx.request_repaint_after(Duration::from_millis(400));return true
 }
 let Ok(path)=file(&dir,&e.key)else{return false};
 if !path.is_file(){ui.label(if e.error.is_empty(){"Missing or interrupted download"}else{&e.error});return !ui.button("Dismiss").clicked()}
 let mut keep=true;
 ui.horizontal_wrapped(|ui|{
 if ui.button("Play offline").clicked(){play=Some((path.to_string_lossy().into_owned(),e.name.clone()));}
 let delete=ui.button("Delete file").clicked();
 if crate::presentation::confirm(ui,("delete-download",&e.key),delete,"Delete offline copy?",&format!("Remove {} from this device? Your watch history will stay in your profile.",e.name),"Delete file"){
 match std::fs::remove_file(&path){Ok(())=>{keep=false;crate::presentation::notify(&ctx,"Offline copy deleted.");},Err(_)=>e.error="Could not delete file. Close any player using it and try again.".into()}
 }
 });
 if !e.error.is_empty(){ui.label(&e.error);}
 keep
 });
 });
        play
    }
    pub fn hide(&mut self) {
        self.open = false;
        self.message.clear();
    }
}
#[test]
#[ignore = "requires generated video"]
fn save_loopback_media() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.mp4");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=320x180:d=3",
                "-c:v",
                "mpeg4"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let bytes = std::fs::read(&path).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let sender = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0; 4096];
        let _ = s.read(&mut buf);
        write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        )
        .unwrap();
        s.write_all(&bytes).unwrap();
    });
    let key = "b".repeat(32);
    download(&url, dir.path(), &key, &Progress::default()).unwrap();
    sender.join().unwrap();
    let saved = file(dir.path(), &key).unwrap();
    let script = dir.path().join("test.lua");
    std::fs::write(&script, "").unwrap();
    let mut engine = crate::engine::Engine::new(&script, true).unwrap();
    engine
        .command(&["loadfile", saved.to_str().unwrap()])
        .unwrap();
    let mut loaded = false;
    for _ in 0..200 {
        engine.poll(&mut loaded).unwrap();
        if let Some(img) = engine.frame([320, 180])
            && loaded
            && img.pixels[2000].r() > 190
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("Offline video never rendered");
}
#[test]
fn offline_transfer() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let service = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut b = [0; 1024];
        let _ = socket.read(&mut b);
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nContent-Type: video/mp4\r\n\r\ndata",
            )
            .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let key = "a".repeat(32);
    assert_eq!(
        download(&url, dir.path(), &key, &Progress::default()).unwrap(),
        4
    );
    assert_eq!(
        std::fs::read(file(dir.path(), &key).unwrap()).unwrap(),
        b"data"
    );
    assert!(file(dir.path(), "../escape").is_err());
    service.join().unwrap();
}
