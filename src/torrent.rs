//! One private, read-only loopback endpoint per playback. No torrent control API.
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, SessionOptions,
};
use std::{io, path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
pub fn video(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp4" | "mkv" | "mov" | "m4v" | "avi" | "webm" | "ts" | "m2ts" | "mpg" | "mpeg" | "ogv"
    )
}
fn range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (first, last) = spec.split_once('-')?;
    let start = if first.is_empty() {
        len.saturating_sub(last.parse().ok()?)
    } else {
        first.parse().ok()?
    };
    let end = if first.is_empty() || last.is_empty() {
        len.checked_sub(1)?
    } else {
        last.parse::<u64>().ok()?.min(len.checked_sub(1)?)
    };
    (start <= end).then_some((start, end))
}
async fn serve(
    mut sock: TcpStream,
    path: Arc<String>,
    torrent: Arc<ManagedTorrent>,
    index: usize,
    len: u64,
) -> io::Result<()> {
    let mut buf = [0u8; 8192];
    let mut used = 0;
    loop {
        let n = sock.read(&mut buf[used..]).await?;
        if n == 0 {
            return Ok(());
        }
        used += n;
        if buf[..used].windows(4).any(|s| s == b"\r\n\r\n") {
            break;
        }
    }
    let Ok(head) = std::str::from_utf8(&buf[..used]) else {
        return Ok(());
    };
    let mut request = head.lines().next().unwrap_or("").split_whitespace();
    let method = request.next().unwrap_or("");
    if !matches!(method, "GET" | "HEAD") || request.next() != Some(path.as_str()) {
        return Ok(());
    }
    let requested = head.lines().find_map(|s| {
        s.split_once(':')
            .filter(|(k, _)| k.eq_ignore_ascii_case("Range"))
            .map(|(_, v)| v)
    });
    let (status, extra, start, count) = if let Some(spec) = requested {
        let Some((a, b)) = range(spec, len) else {
            return sock.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nConnection: close\r\n\r\n").as_bytes()).await;
        };
        (
            "206 Partial Content",
            format!("Content-Range: bytes {a}-{b}/{len}\r\n"),
            a,
            b - a + 1,
        )
    } else {
        ("200 OK", String::new(), 0, len)
    };
    sock.write_all(format!("HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\n{extra}Content-Type: application/octet-stream\r\nContent-Length: {count}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    if method == "HEAD" {
        return Ok(());
    }
    let mut reader = torrent.stream(index).await.map_err(io::Error::other)?;
    reader.seek(io::SeekFrom::Start(start)).await?;
    let mut limited = reader.take(count);
    // Stop a pending piece request if the player seeks and closes its old connection.
    let mut eof = [0; 1];
    let (mut inbound, mut outbound) = sock.split();
    tokio::select! {result=tokio::io::copy(&mut limited,&mut outbound)=>{result?;},_=inbound.read(&mut eof)=>{}}
    Ok(())
}

pub struct Stream {
    pub address: String,
    pub cache_key: String,
    index: usize,
    length: u64,
    handle: Arc<ManagedTorrent>,
    session: Arc<Session>,
}
impl Stream {
    #[cfg(test)]
    pub(crate) fn complete_for_test(&self) -> bool {
        self.received() == self.length
    }
    pub fn received(&self) -> u64 {
        self.handle
            .stats()
            .file_progress
            .get(self.index)
            .copied()
            .unwrap_or(0)
    }
    pub fn status(&self) -> String {
        let stats = self.handle.stats();
        if stats.error.is_some() {
            return "Torrent download failed".into();
        }
        format!(
            "P2P   {:.1}%   {:.1} MB/s",
            100. * stats.file_progress.get(self.index).copied().unwrap_or(0) as f64
                / self.length as f64,
            stats.live.map_or(0., |v| v.download_speed.mbps)
        )
    }
    pub async fn park(&self, paused: bool) {
        if paused {
            let _ = self.session.pause(&self.handle).await;
        } else {
            let _ = self.session.unpause(&self.handle).await;
        }
    }
    pub async fn stop(&self) {
        self.session.stop().await;
    }
}
pub async fn open(
    source: &str,
    dir: &Path,
    seed: Option<std::net::SocketAddr>,
) -> Result<Stream, String> {
    open_cached(source, dir, seed, None).await
}
pub async fn open_cached(
    source: &str,
    dir: &Path,
    seed: Option<std::net::SocketAddr>,
    lease: Option<&crate::quick::Lease>,
) -> Result<Stream, String> {
    let mut opts = SessionOptions {
        disable_upload: true,
        disable_trackers: seed.is_some(),
        disable_local_service_discovery: true,
        ..Default::default()
    };
    if seed.is_some() {
        opts.dht = None;
    } else if let Some(dht) = opts.dht.as_mut() {
        dht.persistence = None;
    }
    let session = Session::new_with_opts(dir.to_owned(), opts)
        .await
        .map_err(|_| "Cannot start torrent engine")?;
    let mut wanted = None;
    let mut trackers = vec![];
    let input = if source.starts_with("magnet:?") {
        let magnet = url::Url::parse(source).map_err(|_| "Invalid magnet link")?;
        for (key, value) in magnet.query_pairs() {
            match key.as_ref() {
                "so" => {
                    wanted = Some(
                        value
                            .parse::<usize>()
                            .map_err(|_| "Expected a single video file index")?,
                    )
                }
                "tr" => trackers.push(value.into_owned()),
                _ => {}
            }
        }
        AddTorrent::from_url(source.to_owned())
    } else {
        let bytes = if source.starts_with("https://") || source.starts_with("http://") {
            let url = source.to_owned();
            tokio::task::spawn_blocking(move || {
                use std::io::Read;
                let mut bytes = vec![];
                let response = ureq::get(&url)
                    .timeout(Duration::from_secs(15))
                    .call()
                    .map_err(|_| "Cannot fetch torrent metadata")?;
                response
                    .into_reader()
                    .take(8_388_609)
                    .read_to_end(&mut bytes)
                    .map_err(|_| "Cannot read torrent metadata")?;
                Ok::<_, &str>(bytes)
            })
            .await
            .map_err(|_| "Torrent request interrupted")??
        } else {
            let f = tokio::fs::File::open(source)
                .await
                .map_err(|_| "Cannot open torrent file")?;
            let mut b = vec![];
            f.take(8_388_609)
                .read_to_end(&mut b)
                .await
                .map_err(|_| "Cannot read torrent file")?;
            b
        };
        if bytes.len() > 8_388_608 {
            return Err("Torrent metadata exceeds 8 MiB".into());
        }
        AddTorrent::from_bytes(bytes)
    };
    let listing = session
        .add_torrent(
            input,
            Some(AddTorrentOptions {
                list_only: true,
                initial_peers: seed.map(|s| vec![s]),
                ..Default::default()
            }),
        )
        .await
        .map_err(|_| "Could not resolve torrent metadata. Check the magnet and peers.")?;
    let AddTorrentResponse::ListOnly(meta) = listing else {
        return Err("Unexpected torrent response".into());
    };
    let (idx, len) = meta
        .info
        .iter_file_details()
        .enumerate()
        .filter(|(i, f)| {
            wanted.is_none_or(|n| *i == n) && f.len > 0 && video(&f.filename.to_pathbuf())
        })
        .map(|(i, f)| (i, f.len))
        .max_by_key(|(_, n)| *n)
        .ok_or("No matching video file in this torrent")?;
    let cache_key = format!("{}-{idx}", meta.info_hash.as_string());
    let reused = lease.is_some_and(|l| l.take(&cache_key, dir));
    if !reused {
        std::fs::create_dir_all(dir).map_err(|_| "Cannot prepare video folder")?;
    }
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(meta.torrent_bytes),
            Some(AddTorrentOptions {
                // Leave the background queue empty. Active file streams request their own lookahead pieces.
                only_files: Some(vec![]),
                initial_peers: Some(meta.seen_peers.into_iter().chain(seed).collect()),
                trackers: Some(trackers),
                overwrite: reused,
                output_folder: Some(dir.to_string_lossy().into_owned()),
                ..Default::default()
            }),
        )
        .await
        .map_err(|_| "Could not start selected torrent file")?
        .into_handle()
        .ok_or("No torrent handle")?;
    handle
        .wait_until_initialized()
        .await
        .map_err(|_| "Could not prepare torrent cache")?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|_| "Cannot create local media stream")?;
    let mut random = [0; 16];
    getrandom::getrandom(&mut random).map_err(|_| "Randomness unavailable")?;
    let path = Arc::new(format!("/video/{:032x}", u128::from_le_bytes(random)));
    let address = format!(
        "http://{}{path}",
        listener
            .local_addr()
            .map_err(|_| "Local stream unavailable")?
    );
    let torrent = handle.clone();
    tokio::spawn(async move {
        let slots = Arc::new(tokio::sync::Semaphore::new(12));
        while let Ok((socket, _)) = listener.accept().await {
            let Ok(permit) = slots.clone().try_acquire_owned() else {
                continue;
            };
            let job = serve(socket, path.clone(), torrent.clone(), idx, len);
            tokio::spawn(async move {
                let _permit = permit;
                let _ = job.await;
            });
        }
    });
    Ok(Stream {
        index: idx,
        length: len,
        cache_key,
        address,
        handle,
        session,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(range("bytes=5-", 100), Some((5, 99)));
        assert_eq!(range("bytes=-8", 100), Some((92, 99)));
        assert_eq!(range("bytes=90-200", 100), Some((90, 99)));
        assert_eq!(range("bytes=100-", 100), None);
    }
}

#[cfg(test)]
mod media_test {
    use super::*;
    use std::time::Instant;
    #[test]
    #[ignore = "Requires libmpv and ffmpeg. Only uses loopback connections."]
    fn loopback_video() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("blue.mkv");
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=blue:s=320x180:r=24:d=12",
                    "-c:v",
                    "mpeg4",
                    "-g",
                    "12"
                ])
                .arg(&file)
                .status()
                .unwrap()
                .success()
        );
        let (_cache, server, media) = local_stream(&rt, &dir, &file);
        let mut bytes = vec![];
        let response = ureq::get(&media.address)
            .set("Range", "bytes=4-18")
            .timeout(Duration::from_secs(10))
            .call()
            .unwrap();
        assert_eq!(response.status(), 206);
        std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
        assert_eq!(bytes, std::fs::read(&file).unwrap()[4..19]);
        let lua = dir.path().join("verify.lua");
        let mut code = crate::playback::Playback::default().script("", None);
        code.push_str("\nmp.register_event('file-loaded',function() mp.set_property_number('volume',37) end)\n");
        std::fs::write(&lua, code).unwrap();
        let mut engine = crate::engine::Engine::new(&lua, true).unwrap();
        engine
            .command(&["loadfile", &media.address, "replace"])
            .unwrap();
        let mut loaded = false;
        let mut blue = false;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            engine.poll(&mut loaded).unwrap();
            if let Some(img) = engine.frame([320, 180]) {
                blue = img.pixels[25000].b() > 190;
            }
            if loaded && blue && engine.number(c"volume") == 37.0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(loaded);
        assert!(blue);
        assert_eq!(engine.number(c"volume"), 37.);
        let before = engine.number(c"time-pos");
        let thumb = crate::player::preview_frame(&media.address, 1, || false).unwrap();
        assert!(thumb.pixels[41 * 144 + 72].b() > 190);
        assert!((engine.number(c"time-pos") - before).abs() < 0.1);
        engine.command(&["seek", "6", "absolute+exact"]).unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) && engine.number(c"time-pos") < 5.8 {
            engine.frame([320, 180]);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!((engine.number(c"time-pos") - 6.).abs() < 0.25);
        drop(engine);
        rt.block_on(media.stop());
        rt.block_on(server.stop());
    }
    fn local_stream(
        rt: &tokio::runtime::Runtime,
        dir: &tempfile::TempDir,
        file: &Path,
    ) -> (tempfile::TempDir, Arc<Session>, Stream) {
        let cache = tempfile::tempdir().unwrap();
        let (server, media) = rt.block_on(async {
            let torrent = librqbit::create_torrent(
                &file,
                Default::default(),
                &librqbit::spawn_utils::BlockingSpawner::new(2),
            )
            .await
            .unwrap();
            let seeder = Session::new_with_opts(
                dir.path().into(),
                SessionOptions {
                    dht: None,
                    disable_trackers: true,
                    disable_local_service_discovery: true,
                    ipv4_only: true,
                    listen: Some(librqbit::ListenerOptions {
                        listen_addr: "127.0.0.1:0".parse().unwrap(),
                        ipv4_only: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let handle = seeder
                .add_torrent(
                    AddTorrent::from_bytes(torrent.as_bytes().unwrap()),
                    Some(AddTorrentOptions {
                        overwrite: true,
                        ..Default::default()
                    }),
                )
                .await
                .unwrap()
                .into_handle()
                .unwrap();
            handle.wait_until_initialized().await.unwrap();
            assert!(handle.stats().finished);
            let mag = format!(
                "magnet:?xt=urn:btih:{}&so=0",
                torrent.info_hash().as_string()
            );
            let stream = tokio::time::timeout(
                Duration::from_secs(30),
                open(&mag, cache.path(), seeder.listen_addr()),
            )
            .await
            .unwrap()
            .unwrap();
            (seeder, stream)
        });
        (cache, server, media)
    }

    #[test]
    #[ignore = "Loopback torrent with a 96 MiB file"]
    fn range_only_download() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("large.mkv");
        std::fs::write(&file, vec![73u8; 96 * 1024 * 1024]).unwrap();
        let (_cache, server, media) = local_stream(&rt, &dir, &file);
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(media.received(), 0);
        for start in [0, 90 * 1024 * 1024, 40 * 1024 * 1024] {
            let response = ureq::get(&media.address)
                .set("Range", &format!("bytes={start}-{}", start + 15))
                .timeout(Duration::from_secs(15))
                .call()
                .unwrap();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
            assert_eq!(bytes, vec![73u8; 16]);
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(media.received() > 0 && media.received() < media.length);
        rt.block_on(media.stop());
        rt.block_on(server.stop());
    }
}
