use super::*;
use serde_json::json;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
const APP_ID: &str = match option_env!("CIELATA_DISCORD_APP_ID") { Some(s)=>s,None=>"" };

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sharing {
    friends: Option<u64>,
    approved: Option<u64>,
    discord: bool,
    discord_ok: bool,
    #[serde(skip)]
    pending: [bool; 2],
}
#[derive(Default)]
pub struct Presence {
    friends: Option<tokio::sync::watch::Sender<Option<(String, String)>>>,
    discord: Option<tokio::sync::watch::Sender<Option<Value>>>,
    status: std::sync::Arc<std::sync::Mutex<[String; 2]>>,
}
impl library::Library {
    pub fn presence_ui(&mut self, ui: &mut egui::Ui, p: &Presence) {
        let account = self.account_key();
        let s = &mut self.sharing;
        title::section(ui, "Rich presence", |ui| {
            ui.label("Choose who can see your activity. Private mode pauses both audiences.");
            if let Some(id) = account {
                let mut on = s.friends == Some(id);
                let mut approved = s.approved == Some(id);
                privacy::consent(
                    ui,
                    "Cielata friends",
                    "Show online status, the movie or series name, episode number and pause state to mutual followers through Neon. Requires a community handle. Status expires after 75 seconds without a refresh.",
                    &mut on,
                    &mut s.pending[0],
                    &mut approved,
                );
                s.friends = on.then_some(id);
                s.approved = approved.then_some(id);
                if on {
                    ui.weak(p.status.lock().unwrap()[0].as_str());
                }
            } else {
                ui.weak("Sign in and register a Community handle to share with friends.");
            }
            ui.separator();
            privacy::consent(
                ui,
                "Discord",
                "Send browsing or playback status, title, episode details, public artwork, playback timing and pause state to the Discord desktop app. Visibility follows your Discord activity settings.",
                &mut s.discord,
                &mut s.pending[1],
                &mut s.discord_ok,
            );
            if s.discord {
                ui.weak(p.status.lock().unwrap()[1].as_str());
            }
        });
    }
}
fn describe(m: Option<&Value>, active: Option<(&str, f64, bool)>) -> String {
    let fallback = "Browsing Cielata".to_string();
    let (Some(m), Some((key, _, paused))) = (m, active) else {
        return fallback;
    };
    let mut ids = key.split(':');
    let id = field(m, "id");
    if id.is_empty() || ids.next() != Some(id) || field(m, "name").is_empty() {
        return fallback;
    }
    let suffix = match (ids.next(), ids.next()) {
        (Some(s), Some(e)) if s.parse::<u16>().is_ok() && e.parse::<u16>().is_ok() => {
            format!(" · S{s} E{e}")
        }
        _ => String::new(),
    };
    let verb = if paused { "Paused" } else { "Watching" };
    let mut name = String::new();
    for c in field(m, "name").chars().filter(|c| !c.is_control()) {
        if name.len() + c.len_utf8() > 96 {
            break;
        }
        name.push(c);
    }
    format!("{verb} · {name}{suffix}")
}
fn short_label(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > 128 {
            break;
        }
        out.push(c);
    }
    out.trim().to_owned()
}

fn discord_activity(
    m: Option<&Value>,
    active: Option<(&str, f64, bool)>,
    progress: Option<(f64, f64, bool)>,
    now: i64,
) -> Value {
    let mut card = json!({"type":3,"details":"Browsing Cielata","assets":{"large_image":"cielata","large_text":"Cielata"}});
    let (Some(m), Some((key, _, paused))) = (m, active) else {
        return card;
    };
    let mut parts = key.split(':');
    let id = field(m, "id");
    let title = short_label(field(m, "name"));
    if id.is_empty() || parts.next() != Some(id) || title.is_empty() {
        return card;
    }
    card["details"] = json!(if title.chars().count() == 1 {
        format!("Watching {title}")
    } else {
        title
    });
    let mut state = Vec::new();
    if paused {
        state.push("Paused".to_owned());
    }
    if let (Some(s), Some(e)) = (parts.next(), parts.next())
        && let (Ok(s), Ok(e)) = (s.parse::<u16>(), e.parse::<u16>())
    {
        state.push(format!("Season {s} • Episode {e}"));
        if let Some(v) = m["videos"]
            .as_array()
            .and_then(|rows| rows.iter().find(|v| v["id"] == key))
        {
            let name = field(v, "name");
            let name = if name.is_empty() {
                field(v, "title")
            } else {
                name
            };
            if !name.trim().is_empty() {
                state.push(name.to_owned());
            }
        }
    }
    if !state.is_empty() {
        card["state"] = json!(short_label(&state.join(" • ")));
    }
    // Never forward arbitrary add-on URLs or signed query strings.
    let poster = field(m, "poster");
    let art = if let Some(digits) = id
        .strip_prefix("tt")
        .filter(|d| !d.is_empty() && d.len() <= 12 && d.bytes().all(|b| b.is_ascii_digit()))
    {
        Some(format!(
            "https://images.metahub.space/poster/medium/tt{digits}/img"
        ))
    } else if poster.starts_with("https://image.tmdb.org/t/p/")
        && poster.len() < 256
        && !poster.contains(['?', '#', '\\'])
    {
        Some(poster.to_owned())
    } else {
        None
    };
    if let Some(url) = art {
        card["assets"] = json!({"large_image":url,"large_text":card["details"],"small_image":"cielata","small_text":"Cielata"});
    }
    if !paused
        && let Some((pos, duration, false)) = progress
        && (0.0..duration).contains(&pos)
        && duration.is_finite()
        && duration < 1e9
    {
        let start = now - pos.floor() as i64;
        card["timestamps"] = json!({"start":start,"end":start+duration.ceil() as i64});
    }
    card
}

#[test]
fn discord_playback_card() {
    let m = json!({"name":"Dexter","id":"tt123","videos":[{"id":"tt123:7:3","title":"Example"}],"poster":"https://private/token"});
    let build = |paused| {
        discord_activity(
            Some(&m),
            Some(("tt123:7:3", 0., paused)),
            Some((496., 3240., false)),
            1000,
        )
    };
    let card = build(false);
    assert_eq!(card["details"], "Dexter");
    assert_eq!(card["state"], "Season 7 • Episode 3 • Example");
    assert_eq!(card["timestamps"], json!({"start":504,"end":3744}));
    assert!(!card.to_string().contains("private"));
    assert!(build(true)["timestamps"].is_null());
    assert_eq!(
        discord_activity(Some(&m), Some(("other", 0., false)), None, 0)["details"],
        "Browsing Cielata"
    );
}

impl Presence {
    pub fn tick(
        &mut self,
        lib: &library::Library,
        hidden: bool,
        m: Option<&Value>,
        active: Option<(&str, f64, bool)>,
        progress: Option<(f64, f64, bool)>,
    ) {
        let allowed = !hidden && !lib.private;
        let friends =
            allowed && lib.sharing.friends.is_some() && lib.sharing.friends == lib.account_key();
        let discord = allowed && lib.sharing.discord;
        let text = (friends || discord).then(|| describe(m, active));
        if friends && self.friends.is_none() {
            let (tx, mut rx) = tokio::sync::watch::channel::<Option<(String, String)>>(None);
            self.friends = Some(tx);
            let status = self.status.clone();
            std::thread::spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                else {
                    return;
                };
                let mut last: Option<String> = None;
                loop {
                    let update = rx.borrow_and_update().clone();
                    let token = update.as_ref().map(|v| &v.0);
                    if last.as_ref() != token
                        && let Some(old) = last.take()
                    {
                        let _: Reply = library::Library::presence_call(&old, None);
                    }
                    if let Some((token, activity)) = update {
                        let result = library::Library::presence_call(&token, Some(activity));
                        status.lock().unwrap()[0] = match result {
                            Ok(v) if v["presence"] == true => "Sharing with mutual followers",
                            Ok(v) if v["handle"].is_null() => "Register a handle in Community",
                            _ => "Presence unavailable · Retrying",
                        }
                        .into();
                        last = Some(token);
                    } else {
                        status.lock().unwrap()[0].clear();
                    }
                    if rt
                        .block_on(async {
                            tokio::time::timeout(Duration::from_secs(30), rx.changed()).await
                        })
                        .is_ok_and(|v| v.is_err())
                    {
                        if let Some(old) = last {
                            let _ = library::Library::presence_call(&old, None);
                        }
                        break;
                    }
                }
            });
        }
        if let Some(tx) = &self.friends {
            if friends {
                if !tx.borrow().as_ref().is_some_and(|(token, s)| {
                    Some(s) == text.as_ref() && lib.room_token().as_ref() == Some(token)
                }) {
                    let _ = tx.send(lib.room_token().zip(text.clone()));
                }
            } else if tx.borrow().is_some() {
                let _ = tx.send(None);
            }
        }
        if discord && self.discord.is_none() {
            let (tx, mut rx) = tokio::sync::watch::channel::<Option<Value>>(None);
            self.discord = Some(tx);
            let status = self.status.clone();
            std::thread::spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async {
                    loop {
                        if rx.borrow().is_none() {
                            status.lock().unwrap()[1].clear();
                            if rx.changed().await.is_err() {
                                break;
                            }
                            continue;
                        }
                        if run_discord(&mut rx, &status).await.is_err() {
                            status.lock().unwrap()[1] =
                                "Discord unavailable · Open the desktop app to reconnect".into();
                            if tokio::time::timeout(Duration::from_secs(15), rx.changed())
                                .await
                                .is_ok_and(|r| r.is_err())
                            {
                                break;
                            }
                        }
                        if rx.has_changed().is_err() {
                            break;
                        }
                    }
                });
            });
        }
        if let Some(tx) = &self.discord {
            let mut desired = discord.then(|| {
                discord_activity(
                    m,
                    active,
                    progress,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64,
                )
            });
            // Ignore clock rounding while still updating after seeks.
            if let (Some(old), Some(new)) = (tx.borrow().as_ref(), desired.as_mut())
                && let (Some(a), Some(b)) = (
                    old["timestamps"]["start"].as_i64(),
                    new["timestamps"]["start"].as_i64(),
                )
                && a.abs_diff(b) <= 1
                && old["timestamps"]["end"]
                    .as_i64()
                    .zip(new["timestamps"]["end"].as_i64())
                    .is_some_and(|(x, y)| x.abs_diff(y) <= 1)
            {
                new["timestamps"] = old["timestamps"].clone();
            }
            if *tx.borrow() != desired {
                let _ = tx.send(desired);
            }
        }
    }
}
#[cfg(windows)]
async fn connect() -> io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    for i in 0..10 {
        if let Ok(pipe) = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(format!(r"\\?\pipe\discord-ipc-{i}"))
        {
            return Ok(pipe);
        }
    }
    Err(io::ErrorKind::NotConnected.into())
}
#[cfg(unix)]
async fn connect() -> io::Result<tokio::net::UnixStream> {
    for dir in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(std::path::PathBuf::from)
        .chain(std::iter::once("/tmp".into()))
    {
        for i in 0..10 {
            if let Ok(s) =
                tokio::net::UnixStream::connect(dir.join(format!("discord-ipc-{i}"))).await
            {
                return Ok(s);
            }
        }
    }
    Err(io::ErrorKind::NotConnected.into())
}
async fn frame(pipe: &mut (impl AsyncWrite + Unpin), op: u32, v: Value) -> io::Result<()> {
    let data = serde_json::to_vec(&v)?;
    let mut bytes = op.to_le_bytes().to_vec();
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    pipe.write_all(&bytes).await
}
async fn receive(pipe: &mut (impl AsyncRead + Unpin)) -> io::Result<(u32, Value)> {
    let op = pipe.read_u32_le().await?;
    let len = pipe.read_u32_le().await?;
    if len > 65536 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len as usize];
    pipe.read_exact(&mut data).await?;
    Ok((op, serde_json::from_slice(&data)?))
}
async fn run_discord(
    rx: &mut tokio::sync::watch::Receiver<Option<Value>>,
    status: &std::sync::Mutex<[String; 2]>,
) -> io::Result<()> {
    if APP_ID.is_empty() { return Err(io::Error::other("Discord application ID is not configured")); }
    discord_session(connect().await?, rx, status).await
}
async fn discord_session(
    mut pipe: impl AsyncRead + AsyncWrite + Unpin,
    rx: &mut tokio::sync::watch::Receiver<Option<Value>>,
    status: &std::sync::Mutex<[String; 2]>,
) -> io::Result<()> {
    frame(&mut pipe, 0, json!({"v":1,"client_id":APP_ID})).await?;
    let (op, v) = tokio::time::timeout(Duration::from_secs(5), receive(&mut pipe)).await??;
    if op != 1 || v["evt"] != "READY" {
        return Err(io::ErrorKind::NotConnected.into());
    }
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let mut nonce = 0u64;
    loop {
        let current = rx.borrow_and_update().clone();
        nonce += 1;
        let activity = current.as_ref();
        frame(&mut writer,1,json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":activity},"nonce":nonce.to_string()})).await?;
        if current.is_none() {
            return Ok(());
        }
        {
            {
                let result =
                    tokio::time::timeout(Duration::from_secs(8), receive(&mut reader)).await;
                let (op, msg) = result??;
                if op != 1 || msg["evt"] == "ERROR" {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                status.lock().unwrap()[1] = "Connected to Discord".into();
                loop {
                    tokio::select! {
                    changed=rx.changed()=>{if changed.is_err(){return Ok(());}break;}
                    result=receive(&mut reader)=>{let (op,msg)=result?;match op{3=>frame(&mut writer,4,msg).await?,2=>return Err(io::ErrorKind::BrokenPipe.into()),_=>{}}}
                    }
                }
            }
        }
    }
}
#[test]
fn only_catalog_identity_is_shared() {
    let m = json!({"name":"Test","id":"tt1","url":"secret"});
    assert_eq!(
        describe(Some(&m), Some(("tt1:2:4", 40., true))),
        "Paused · Test · S2 E4"
    );
    assert_eq!(
        describe(None, Some(("C:/private.mov", 0., false))),
        "Browsing Cielata"
    );
    assert_eq!(
        describe(Some(&m), Some(("tt2", 0., false))),
        "Browsing Cielata"
    );
}

#[tokio::test]
async fn desktop_shares_and_clears_activity() {
    let (client, mut server) = tokio::io::duplex(4096);
    let (tx, mut rx) =
        tokio::sync::watch::channel(Some(json!({"details":"Watching · Example","type":3})));
    let status = std::sync::Mutex::new(Default::default());
    let peer = async {
        let (op, hello) = receive(&mut server).await.unwrap();
        assert_eq!(op, 0);
        assert_eq!(hello["client_id"], APP_ID);
        frame(&mut server, 1, json!({"evt":"READY"})).await.unwrap();
        let (_, set) = receive(&mut server).await.unwrap();
        assert_eq!(set["cmd"], "SET_ACTIVITY");
        assert_eq!(set["args"]["activity"]["details"], "Watching · Example");
        frame(&mut server, 1, json!({"nonce":"1"})).await.unwrap();
        tx.send(None).unwrap();
        let (_, clear) = receive(&mut server).await.unwrap();
        assert!(clear["args"]["activity"].is_null());
    };
    tokio::time::timeout(Duration::from_secs(2), async {
        let (ok, _) = tokio::join!(discord_session(client, &mut rx, &status), peer);
        ok.unwrap();
    })
    .await
    .unwrap();
}
