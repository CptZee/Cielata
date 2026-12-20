use super::*;
use std::time::Instant;
use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream, UdpSocket},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
const TICK: Duration = Duration::from_millis(250);
type Shared = Arc<Mutex<Room>>;

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Title {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub episode: String,
}
impl Title {
    pub fn from(m: &Value, episode: &str) -> Option<Self> {
        let kind = field(m, "type");
        let id = field(m, "id");
        path(Browse {
            kind: kind.into(),
            id: Some(id.into()),
            q: None,
        })?;
        if kind == "series"
            && (!episode.starts_with(&format!("{id}:"))
                || !episode.split(':').skip(1).all(|p| p.parse::<u32>().is_ok())
                || episode.split(':').count() != 3)
        {
            return None;
        }
        Some(Self {
            id: id.into(),
            kind: kind.into(),
            name: field(m, "name").chars().take(120).collect(),
            episode: if kind == "series" {
                episode.into()
            } else {
                String::new()
            },
        })
    }
    fn valid(&self) -> bool {
        Self::from(
            &serde_json::json!({"id":self.id,"type":self.kind,"name":self.name}),
            &self.episode,
        )
        .is_some()
    }
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
struct Clock {
    pos: f64,
    playing: bool,
    ready: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Snapshot {
    title: Title,
    clock: Clock,
    #[serde(default)]
    buffering: BTreeMap<u64, bool>,
    #[serde(default)]
    waiting: bool,
    #[serde(default)]
    reports: bool,
    people: BTreeMap<u64, String>,
    chat: VecDeque<(String, String)>,
}
#[derive(Default)]
struct Room {
    received: Option<std::time::Instant>,
    view: Snapshot,
    connected: bool,
    error: String,
    outbox: VecDeque<String>,
    player: bool,
    buffering: bool,
    policy: WaitPolicy,
    simulate: Option<Instant>,
    outage: Option<Instant>,
}
#[derive(Default)]
struct WaitPolicy {
    enabled: Option<bool>,
    limit: Option<u64>,
    stalled: BTreeMap<u64, Instant>,
    started: Option<Instant>,
    skipped: bool,
}
impl WaitPolicy {
    fn update(&mut self, view: &Snapshot, now: Instant) -> bool {
        self.stalled
            .retain(|id, _| view.buffering.get(id) == Some(&true));
        for (&id, &stalled) in &view.buffering {
            if stalled && id != 0 {
                self.stalled.entry(id).or_insert(now);
            }
        }
        if self.stalled.is_empty() {
            self.started = None;
            self.skipped = false;
        }
        if !self.enabled.unwrap_or(view.people.len() <= 4)
            || self.skipped
            || !self
                .stalled
                .values()
                .any(|t| now.duration_since(*t) >= Duration::from_secs(5))
        {
            return false;
        }
        let start = *self.started.get_or_insert(now);
        if now.duration_since(start) >= Duration::from_secs(self.limit.unwrap_or(15)) {
            self.skipped = true;
        }
        !self.skipped
    }
}
impl Room {
    fn simulated(&self) -> bool {
        self.simulate.is_some_and(|end| end > Instant::now())
    }
    fn offline(&self) -> bool {
        self.outage.is_some_and(|end| end > Instant::now())
    }
    fn lost(&mut self) -> bool {
        self.connected = false;
        let retry = self
            .received
            .is_some_and(|at| at.elapsed() < Duration::from_secs(90));
        self.error = if retry {
            "Reconnecting..."
        } else {
            "Room unavailable. Check the invite and network."
        }
        .into();
        retry
    }
}
fn clean(s: &str, n: usize) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(n)
        .collect()
}
fn chat(view: &mut Snapshot, who: String, text: &str) {
    let text = clean(text, 300);
    if text.is_empty() {
        return;
    }
    if view.chat.len() >= 40 {
        view.chat.pop_front();
    }
    view.chat.push_back((who, text));
}
fn token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| io::Error::other("randomness unavailable"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn local(ip: Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_loopback()
        || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
}
fn parse(s: &str) -> Option<(SocketAddrV4, String)> {
    let (addr, key) = s
        .trim()
        .strip_prefix("cielata://")
        .or_else(|| s.trim().strip_prefix("lumen://"))?
        .split_once('/')?;
    let addr = addr.parse::<SocketAddrV4>().ok()?;
    if !local(*addr.ip())
        || addr.port() < 1024
        || key.len() != 32
        || !key.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some((addr, key.to_owned()))
}
fn address() -> Ipv4Addr {
    let ip = (|| -> io::Result<_> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.connect("192.0.2.1:9")?;
        Ok(socket.local_addr()?.ip())
    })();
    match ip {
        Ok(std::net::IpAddr::V4(v)) if local(v) => v,
        _ => Ipv4Addr::LOCALHOST,
    }
}
fn config(s: &TcpStream) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(4)))?;
    s.set_write_timeout(Some(Duration::from_secs(4)))
}
fn send(s: &mut TcpStream, data: &impl Serialize) -> io::Result<()> {
    let b = serde_json::to_vec(data)?;
    s.write_all(&(b.len() as u32).to_be_bytes())?;
    s.write_all(&b)
}
fn read<T: serde::de::DeserializeOwned>(s: &mut TcpStream, max: usize) -> io::Result<T> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let len = u32::from_be_bytes(n) as usize;
    if len > max {
        return Err(io::Error::other("oversize frame"));
    }
    let mut b = vec![0; len];
    s.read_exact(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}
#[derive(Serialize, Deserialize)]
struct Hello {
    key: String,
    name: String,
}

struct Session {
    room: Shared,
    alive: Arc<AtomicBool>,
    invite: Option<String>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release)
    }
}
impl Session {
    fn online(auth: String, code: String, name: String, title: Option<Title>) -> Self {
        let mut session = Self::new();
        let host = title.is_some();
        if host {
            session.invite = Some(format!("cielata://online/{code}"));
        }
        let alive = session.alive.clone();
        let room = session.room.clone();
        thread::spawn(move || {
            let mut create = host;
            loop {
                let leaving = !alive.load(Ordering::Acquire);
                let action = if leaving {
                    "leave"
                } else if create {
                    "create"
                } else {
                    "tick"
                };
                let (clock, text, buffering, waiting) = {
                    let mut r = room.lock().unwrap();
                    if !leaving && r.offline() {
                        r.lost();
                        drop(r);
                        thread::sleep(TICK);
                        continue;
                    }
                    (
                        r.view.clock,
                        r.outbox.pop_front(),
                        r.buffering,
                        r.view.waiting,
                    )
                };
                let start = std::time::Instant::now();
                let result = library::Library::room_call(
                    &auth,
                    serde_json::json!({"name":name,"code":code,"title":title,"action":action,"clock":clock,"text":text,"buffering":buffering,"waiting":waiting}),
                );
                if leaving {
                    break;
                }
                match result.and_then(|data| {
                    serde_json::from_value::<Snapshot>(data)
                        .map_err(|_| "Invalid online room".to_string())
                }) {
                    Ok(mut view) if view.title.valid() => {
                        let mut r = room.lock().unwrap();
                        if host {
                            view.clock = r.view.clock;
                            view.waiting = r.view.waiting;
                        } else if view.clock.playing {
                            view.clock.pos += start.elapsed().as_secs_f64() * 0.5;
                        }
                        r.error.clear();
                        r.view = view;
                        r.connected = true;
                        r.received = Some(std::time::Instant::now());
                        create = false;
                    }
                    error => {
                        let mut r = room.lock().unwrap();
                        if r.lost() {
                            drop(r);
                            thread::sleep(Duration::from_secs(2));
                            continue;
                        }
                        r.error = error.err().unwrap_or_else(|| "Invalid title".into());
                        r.connected = false;
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(950));
            }
        });
        session
    }
    fn new() -> Self {
        Self {
            room: Default::default(),
            alive: Arc::new(AtomicBool::new(true)),
            invite: None,
        }
    }
    fn host(ip: Ipv4Addr, title: Title, name: &str) -> io::Result<Self> {
        if !local(ip) {
            return Err(io::Error::other("Use a private IPv4 address"));
        }
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let key = token()?;
        let mut session = Self::new();
        session.invite = Some(format!("cielata://{}/{key}", listener.local_addr()?));
        let room = session.room.clone();
        let alive = session.alive.clone();
        {
            let mut r = room.lock().unwrap();
            r.connected = true;
            r.view.title = title;
            r.view.reports = true;
            r.view
                .people
                .insert(0, format!("{} (host)", clean(name, 24)));
        }
        thread::spawn(move || {
            let mut clients = Vec::new();
            let mut id = 0u64;
            while alive.load(Ordering::Acquire) {
                clients.retain(|h: &thread::JoinHandle<()>| !h.is_finished());
                match listener.accept() {
                    Ok((mut stream, addr))
                        if clients.len() < 7
                            && matches!(addr.ip(),std::net::IpAddr::V4(ip) if local(ip)) =>
                    {
                        id += 1;
                        let room = room.clone();
                        let alive = alive.clone();
                        let key = key.clone();
                        clients.push(thread::spawn(move || {
                            let mut run = || -> io::Result<()> {
                                config(&stream)?;
                                let hello: Hello = read(&mut stream, 512)?;
                                let name = clean(&hello.name, 24);
                                if hello.key != key
                                    || name.is_empty()
                                    || !alive.load(Ordering::Acquire)
                                {
                                    return Ok(());
                                }
                                let who = format!("{name} #{id}");
                                room.lock().unwrap().view.people.insert(id, who.clone());
                                while alive.load(Ordering::Acquire) {
                                    let packet: Value = read(&mut stream, 2048)?;
                                    let msg = packet
                                        .as_str()
                                        .or_else(|| packet["text"].as_str())
                                        .unwrap_or_default();
                                    if !alive.load(Ordering::Acquire) {
                                        break;
                                    }
                                    let snapshot = {
                                        let mut r = room.lock().unwrap();
                                        r.view.buffering.insert(id, packet["buffering"] == true);
                                        chat(&mut r.view, who.clone(), msg);
                                        r.view.clone()
                                    };
                                    send(&mut stream, &snapshot)?;
                                    thread::sleep(Duration::from_millis(100));
                                }
                                Ok(())
                            };

                            let _ = run();
                            let mut r = room.lock().unwrap();
                            r.view.people.remove(&id);
                            r.view.buffering.remove(&id);
                        }));
                    }
                    _ => thread::sleep(Duration::from_millis(100)),
                }
            }
        });
        Ok(session)
    }
    fn join(addr: SocketAddrV4, key: String, name: String) -> Self {
        let session = Self::new();
        let room = session.room.clone();
        let alive = session.alive.clone();
        thread::spawn(move || {
            let run = || -> io::Result<()> {
                let mut stream = TcpStream::connect_timeout(&addr.into(), Duration::from_secs(4))?;
                config(&stream)?;
                send(
                    &mut stream,
                    &Hello {
                        key: key.clone(),
                        name: name.clone(),
                    },
                )?;
                while alive.load(Ordering::Acquire) {
                    let msg = {
                        let mut r = room.lock().unwrap();
                        if r.offline() {
                            return Err(io::Error::other("Simulated outage"));
                        }
                        let text = r.outbox.pop_front().unwrap_or_default();
                        if r.view.reports {
                            serde_json::json!({"text":text,"buffering":r.buffering})
                        } else {
                            Value::String(text)
                        }
                    };
                    send(&mut stream, &msg)?;
                    let view: Snapshot = read(&mut stream, 128 * 1024)?;
                    if !view.title.valid()
                        || !(0.0..=864000.).contains(&view.clock.pos)
                        || view.buffering.len() > 8
                        || view.people.len() > 8
                        || view.chat.len() > 40
                    {
                        return Err(io::Error::other("invalid room"));
                    }
                    {
                        let mut r = room.lock().unwrap();
                        if r.received.is_some()
                            && (view.title.id != r.view.title.id
                                || view.title.episode != r.view.title.episode)
                        {
                            return Err(io::Error::other("Room changed"));
                        }
                        r.connected = true;
                        r.received = Some(Instant::now());
                        r.error.clear();
                        r.view = view;
                    }
                    thread::sleep(TICK);
                }
                Ok(())
            };
            while alive.load(Ordering::Acquire) {
                if room.lock().unwrap().offline() {
                    room.lock().unwrap().lost();
                } else if run().is_ok() || !room.lock().unwrap().lost() {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
        session
    }
}

pub struct Bridge {
    room: Shared,
    alive: Arc<AtomicBool>,
    pub host: bool,
    pub dir: PathBuf,
    worker: Mutex<Option<thread::JoinHandle<()>>>,
}
impl Bridge {
    pub fn start(&self) {
        let room = self.room.clone();
        let alive = self.alive.clone();
        let dir = self.dir.clone();
        let host = self.host;
        let worker = thread::spawn(move || {
            let mut seq = 0u64;
            let mut previous = String::new();
            let mut last = std::time::Instant::now();
            while alive.load(Ordering::Acquire) && room.lock().unwrap().player {
                if let Ok(line) = std::fs::read_to_string(dir.join("position")) {
                    if !line.is_empty() && line != previous {
                        let mut parts = line.split_whitespace();
                        if let (Some(pos), Some(play), Some(_)) = (
                            parts.next().and_then(|v| v.parse::<f64>().ok()),
                            parts.next(),
                            parts.next(),
                        ) {
                            if pos.is_finite() && pos >= 0. {
                                let mut r = room.lock().unwrap();
                                if !host {
                                    r.buffering = parts.next() == Some("1");
                                }
                                last = Instant::now();
                                if host {
                                    r.view.clock = Clock {
                                        pos,
                                        ready: true,
                                        playing: play == "1",
                                    };
                                }
                            }
                        }
                        previous = line;
                    }
                }
                if host {
                    if last.elapsed() > Duration::from_secs(2) {
                        room.lock().unwrap().view.clock.playing = false;
                    }
                } else {
                    let (clock, simulate, stale) = {
                        let mut r = room.lock().unwrap();
                        if last.elapsed() > Duration::from_secs(2) {
                            r.buffering = false;
                        }
                        let mut clock = r.view.clock;
                        let stale = !r.connected
                            || r.received
                                .is_none_or(|at| at.elapsed() > Duration::from_secs(3));
                        if let Some(at) = r.received {
                            if stale {
                                clock.playing = false;
                            }
                            if clock.playing {
                                clock.pos += at.elapsed().as_secs_f64();
                            }
                        }
                        (clock, r.simulated(), stale)
                    };
                    seq += 1;
                    let _ = std::fs::write(
                        dir.join("sync"),
                        format!(
                            "{seq} {:.3} {} {} {}",
                            clock.pos,
                            u8::from(clock.ready && clock.playing),
                            u8::from(simulate),
                            u8::from(stale)
                        ),
                    );
                }
                thread::sleep(Duration::from_millis(150));
            }
            let _ = std::fs::write(dir.join("sync"), "leave");
        });
        *self.worker.lock().unwrap() = Some(worker);
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        let mut r = self.room.lock().unwrap();
        r.player = false;
        r.buffering = false;
        drop(r);
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
        let mut r = self.room.lock().unwrap();
        if self.host {
            r.view.clock.playing = false;
            r.view.clock.ready = false;
        }
        drop(r);
        for name in ["position", "sync"] {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
        let _ = std::fs::remove_dir(&self.dir);
    }
}

pub struct Party {
    pub browse: bool,
    named: bool,
    pub auth: Option<String>,
    online: bool,
    pub open: bool,
    name: String,
    ip: String,
    invite: String,
    draft: String,
    session: Option<Session>,
    error: String,
}
impl Default for Party {
    fn default() -> Self {
        Self {
            auth: None,
            browse: false,
            named: false,
            online: true,
            open: false,
            name: String::new(),
            ip: String::new(),
            invite: String::new(),
            draft: String::new(),
            session: None,
            error: String::new(),
        }
    }
}
impl Party {
    pub fn invite_link(&self) -> Option<String> {
        self.session.as_ref()?.invite.clone()
    }
    pub fn active(&self) -> bool {
        self.session.is_some()
    }
    pub fn bridge(&self, id: &str, episode: &str) -> Result<Option<Bridge>, String> {
        let Some(s) = &self.session else {
            return Ok(None);
        };
        let mut r = s.room.lock().unwrap();
        if !r.connected {
            return Err("Join a room or leave the party before playback.".into());
        }
        if r.view.title.id != id || r.view.title.episode != episode {
            return Err("Open the party title and episode first, or leave the room.".into());
        }
        if r.player {
            return Err("Close the current party player first.".into());
        }
        let dir = crate::storage::scratch()
            .map_err(|_| "Cannot prepare party folder")?
            .join(format!(
                "cielata-party-{}",
                token().map_err(|_| "Cannot create party ID")?
            ));
        let builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut b = builder;
            b.mode(0o700);
            b
        };
        builder
            .create(&dir)
            .map_err(|_| "Cannot prepare party playback")?;
        r.player = true;
        Ok(Some(Bridge {
            room: s.room.clone(),
            alive: s.alive.clone(),
            host: s.invite.is_some(),
            worker: Mutex::new(None),
            dir,
        }))
    }
    pub fn suggest_name(&mut self, name: &str) {
        if !self.named {
            self.name = clean(name, 24);
            self.named = true;
        }
    }
    pub fn hold_host(&self, key: &str, buffering: bool) -> bool {
        let Some(s) = &self.session else { return false };
        if s.invite.is_none() {
            return false;
        }
        let mut r = s.room.lock().unwrap();
        let t = &r.view.title;
        let expected = if t.episode.is_empty() {
            &t.id
        } else {
            &t.episode
        };
        if key != expected {
            return false;
        }
        let simulated = r.simulated();
        r.buffering = buffering || simulated;
        let status = r.buffering;
        r.view.buffering.insert(0, status);
        let Room { policy, view, .. } = &mut *r;
        view.waiting = policy.update(view, Instant::now());
        simulated || view.waiting
    }
    pub fn sync_host(&self, key: &str, position: f64, playing: bool, ready: bool) {
        let Some(s) = &self.session else { return };
        if s.invite.is_none() {
            return;
        }
        let mut r = s.room.lock().unwrap();
        let title = &r.view.title;
        let expected = if title.episode.is_empty() {
            &title.id
        } else {
            &title.episode
        };
        if !r.player && expected == key && r.connected {
            r.view.clock = Clock {
                pos: position.max(0.),
                ready,
                playing: playing && ready,
            };
        }
    }
    pub fn idle(&self) {
        if let Some(s) = &self.session
            && s.invite.is_some()
        {
            let mut r = s.room.lock().unwrap();
            if !r.player {
                r.view.clock.playing = false;
            }
        }
    }
    fn host_card(&mut self, ui: &mut egui::Ui, title: Option<Title>, named: bool) {
        player::panel::card(ui, "Host a party", |ui| {
            let Some(title) = title else {
                ui.label("Open a movie or select an episode, then choose Watch party next to the sources.");
                if ui.button("Browse titles").clicked() {
                    self.browse = true;
                }
                return;
            };
            ui.label(RichText::new(&title.name).size(19.).strong());
            ui.weak(episode_label(&title));
            if !self.online {
                if self.ip.is_empty() {
                    self.ip = address().to_string();
                }
                ui.label("Private IPv4 address");
                ui.add(profiles::field_input(&mut self.ip).desired_width(f32::INFINITY));
            }
            if ui
                .add_enabled(named, controls::action("Start party"))
                .clicked()
            {
                let result = if let Some(auth) = self.auth.clone().filter(|_| self.online) {
                    token()
                        .map(|key| Session::online(auth, key, clean(&self.name, 24), Some(title)))
                } else {
                    self.ip
                        .trim()
                        .parse()
                        .map_err(|_| io::Error::other("Invalid IPv4 address"))
                        .and_then(|ip| Session::host(ip, title, &self.name))
                };
                match result {
                    Ok(session) => {
                        self.session = Some(session);
                        self.error.clear();
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
        });
    }
    fn join_card(&mut self, ui: &mut egui::Ui, named: bool) {
        player::panel::card(ui, "Join a party", |ui| {
            ui.add(
                profiles::field_input(&mut self.invite)
                    .desired_width(f32::INFINITY)
                    .password(true)
                    .hint_text("Paste a private cielata:// invite")
                    .char_limit(256),
            );
            if ui
                .add_enabled(
                    named && !self.invite.trim().is_empty(),
                    controls::action("Join party"),
                )
                .clicked()
            {
                let session = if self.online {
                    self.invite
                        .trim()
                        .strip_prefix("cielata://online/")
                        .filter(|k| k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit()))
                        .and_then(|key| {
                            Some(Session::online(
                                self.auth.clone()?,
                                key.into(),
                                clean(&self.name, 24),
                                None,
                            ))
                        })
                } else {
                    parse(&self.invite)
                        .map(|(addr, key)| Session::join(addr, key, clean(&self.name, 24)))
                };
                if let Some(s) = session {
                    self.session = Some(s);
                    self.error.clear();
                    self.invite.clear();
                } else {
                    self.error = "Check the invite and selected network.".into();
                }
            }
        });
    }
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        title: Option<Title>,
        in_player: bool,
    ) -> Option<Title> {
        let ctx = ui.ctx().clone();
        let mut pick = None;
        let mut leave = false;
        if let Some(s) = &self.session {
            ctx.request_repaint_after(TICK);
            let mut r = s.room.lock().unwrap();
            if !r.error.is_empty() {
                ui.label(&r.error);
                #[cfg(debug_assertions)]
                if r.offline() && ui.button("End simulated disconnect").clicked() {
                    r.outage = None;
                }
            } else if !r.connected {
                crate::skeleton::inline(ui);
                ui.label("Connecting…");
            } else {
                let hosting = s.invite.is_some();
                if hosting {
                    let mut enabled = r.policy.enabled.unwrap_or(r.view.people.len() <= 4);
                    if ui.checkbox(&mut enabled, "Wait for everyone").changed() {
                        r.policy.enabled = Some(enabled);
                    }
                    if enabled {
                        let mut limit = r.policy.limit.unwrap_or(15);
                        if ui
                            .add(egui::Slider::new(&mut limit, 5..=30).text("Max wait (s)"))
                            .changed()
                        {
                            r.policy.limit = Some(limit);
                        }
                    }
                    if r.view.waiting && ui.button("Continue without waiting").clicked() {
                        r.policy.skipped = true;
                    }
                }
                #[cfg(debug_assertions)]
                ui.collapsing("Developer - Network simulation", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for secs in [2, 8, 30] {
                            if ui.button(format!("Buffer {secs}s")).clicked() {
                                r.simulate = Some(Instant::now() + Duration::from_secs(secs));
                            }
                        }
                        if !hosting && ui.button("Disconnect 20s").clicked() {
                            r.outage = Some(Instant::now() + Duration::from_secs(20));
                        }
                        if ui.button("Reset").clicked() {
                            r.simulate = None;
                            r.outage = None;
                        }
                    });
                });
                let v = &r.view;
                ui.heading(&v.title.name);
                if !v.title.episode.is_empty() {
                    ui.label(episode_label(&v.title));
                }
                if let Some(invite) = &s.invite {
                    if ui.add(controls::action("Copy invite")).clicked() {
                        ctx.copy_text(invite.clone());
                    }
                    ui.weak("Keep your invite private. Press Space to pause or play for everyone.");
                    if !in_player && ui.add(controls::action("View sources")).clicked() {
                        pick = Some(v.title.clone());
                    }
                } else if ui.add(controls::action("Open party title")).clicked() {
                    pick = Some(v.title.clone());
                }
                let t = v.clock.pos as u64;
                crate::player::panel::card(ui, "Room activity", |ui| {
                    ui.colored_label(
                        ui.visuals().hyperlink_color,
                        format!(
                            "{}  ·  {:02}:{:02}:{:02}",
                            if v.waiting {
                                "Waiting for everyone"
                            } else if !v.clock.ready {
                                "Waiting for host"
                            } else if v.clock.playing {
                                "Playing"
                            } else {
                                "Paused"
                            },
                            t / 3600,
                            t / 60 % 60,
                            t % 60
                        ),
                    );
                    ui.label(format!(
                        "{} / 8   {}",
                        v.people.len(),
                        v.people
                            .iter()
                            .map(|(id, name)| if v.buffering.get(id) == Some(&true) {
                                format!("{name} (buffering)")
                            } else {
                                name.clone()
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                });
                if !in_player {
                    ui.weak("Choose the same cut of the video as the other viewers.");
                }
                ui.separator();
                ScrollArea::vertical()
                    .id_salt("room-chat")
                    .stick_to_bottom(true)
                    .max_height(220.)
                    .follow(ui, |ui| {
                        for (who, text) in &v.chat {
                            ui.label(format!("{who}   {text}"));
                        }
                    });
                ui.horizontal(|ui| {
                    let input = ui.add(
                        egui::TextEdit::singleline(&mut self.draft)
                            .desired_width((ui.available_width() - 116.).max(80.))
                            .hint_text("Message the room")
                            .char_limit(300),
                    );
                    if (ui.add(controls::action("Send")).clicked()
                        || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        && !self.draft.trim().is_empty()
                    {
                        if s.invite.is_some() && !self.online {
                            let who = r.view.people[&0].clone();
                            chat(&mut r.view, who, &self.draft);
                        } else if r.outbox.len() < 10 {
                            r.outbox.push_back(self.draft.clone());
                        }
                        self.draft.clear();
                        input.request_focus();
                    }
                });
            }
            leave = ui
                .add(controls::action(if s.invite.is_some() {
                    "End party"
                } else {
                    "Leave party"
                }))
                .clicked();
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.online, true, "Internet");
                ui.selectable_value(&mut self.online, false, "Local network");
            });
            ui.label(if self.online{"Invite up to seven friends. Each viewer signs in and chooses their own source. Chat and playback timing sync through Neon."}else{"Use a trusted LAN or private VPN. Chat and playback timing are unencrypted. Each viewer needs their own source."});
            if self.online && self.auth.is_none() {
                ui.strong("Sign in from Profile to host or join online.");
                return None;
            }
            ui.add_space(4.);
            ui.strong("Display name");
            ui.add(
                profiles::field_input(&mut self.name)
                    .desired_width(ui.available_width().min(360.))
                    .hint_text("Name in the room")
                    .char_limit(24),
            );
            let named = !clean(&self.name, 24).is_empty();
            ui.add_space(6.);
            if ui.available_width() >= 670. {
                ui.columns(2, |cols| {
                    self.host_card(&mut cols[0], title, named);
                    self.join_card(&mut cols[1], named);
                });
            } else {
                self.host_card(ui, title, named);
                self.join_card(ui, named);
            }
            if !self.error.is_empty() {
                ui.label(&self.error);
            }
        }
        if leave {
            self.session = None;
            self.draft.clear();
            self.error.clear();
        }
        pick
    }
    pub fn media(&self) -> Option<Title> {
        self.session
            .as_ref()
            .map(|s| s.room.lock().unwrap().view.title.clone())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[track_caller]
    fn wait(mut check: impl FnMut() -> bool) {
        for _ in 0..60 {
            if check() {
                return;
            }
            thread::sleep(Duration::from_millis(80));
        }
        panic!("party state timed out");
    }
    fn pair() -> (Party, Party) {
        let title = Title::from(
            &serde_json::json!({"id":"tt123","type":"series","name":"Demo"}),
            "tt123:1:2",
        )
        .unwrap();
        let host = Session::host(Ipv4Addr::LOCALHOST, title, "Host").unwrap();
        let (addr, key) = parse(host.invite.as_ref().unwrap()).unwrap();
        let guest = Session::join(addr, key, "Guest".into());
        wait(|| guest.room.lock().unwrap().connected);
        (
            Party {
                session: Some(host),
                ..Default::default()
            },
            Party {
                session: Some(guest),
                ..Default::default()
            },
        )
    }
    #[test]
    fn wait_timeout_and_override() {
        let mut policy = WaitPolicy::default();
        let mut view = Snapshot::default();
        let start = Instant::now();
        let at = |sec| start + Duration::from_secs(sec);
        view.buffering.insert(1, true);
        assert!(!policy.update(&view, at(0)));
        assert!(!policy.update(&view, at(4)));
        assert!(policy.update(&view, at(5)));
        assert!(!policy.update(&view, at(20)));
        assert!(!policy.update(&view, at(40)));
        view.buffering.clear();
        assert!(!policy.update(&view, at(41)));
        view.buffering.insert(2, true);
        view.people = (0..5).map(|i| (i, i.to_string())).collect();
        assert!(!policy.update(&view, at(42)));
        assert!(!policy.update(&view, at(48)));
        policy.enabled = Some(true);
        assert!(policy.update(&view, at(49)));
        policy.skipped = true;
        assert!(!policy.update(&view, at(50)));
    }
    #[test]
    fn three_members_reconnect() {
        let (host, guest) = pair();
        let h = host.session.as_ref().unwrap();
        let (addr, key) = parse(h.invite.as_ref().unwrap()).unwrap();
        let other = Session::join(addr, key, "Other".into());
        let g = &guest.session.as_ref().unwrap().room;
        g.lock().unwrap().buffering = true;
        wait(|| {
            let r = other.room.lock().unwrap();
            r.view.people.len() == 3 && r.view.buffering.values().any(|v| *v)
        });
        g.lock().unwrap().outage = Some(Instant::now() + Duration::from_secs(1));
        wait(|| !g.lock().unwrap().connected);
        g.lock().unwrap().buffering = false;
        host.sync_host("tt123:1:2", 75., true, true);
        wait(|| {
            let r = g.lock().unwrap();
            r.connected && r.view.clock.pos == 75. && r.view.people.len() == 3
        });
        assert!(other.room.lock().unwrap().connected);
    }
    #[test]
    fn rejects_invalid_invites() {
        assert!(parse("lumen://127.0.0.1:10000/short").is_none());
        assert!(parse(&format!("lumen://8.8.8.8:1234/{}", token().unwrap())).is_none());
    }
    #[test]
    fn room_roundtrip() {
        let (host, guest) = pair();
        let h = &host.session.as_ref().unwrap().room;
        let g = &guest.session.as_ref().unwrap().room;
        assert!(guest.bridge("tt123", "tt123:1:1").is_err());
        assert_eq!(g.lock().unwrap().view.people.len(), 2);
        let (addr, _) = parse(host.session.as_ref().unwrap().invite.as_ref().unwrap()).unwrap();
        let invalid = Session::join(addr, token().unwrap(), "Wrong".into());
        wait(|| !invalid.room.lock().unwrap().error.is_empty());
        assert!(!invalid.room.lock().unwrap().connected);
        g.lock().unwrap().outbox.push_back("Hello".into());
        wait(|| h.lock().unwrap().view.chat.len() == 1);
        let mut room = h.lock().unwrap();
        assert_eq!(room.view.chat[0].1, "Hello");
        chat(&mut room.view, "Host".into(), "Ready");
        room.view.clock = Clock {
            pos: 73.5,
            playing: true,
            ready: true,
        };
        drop(room);
        wait(|| g.lock().unwrap().view.chat.len() == 2);
        assert_eq!(g.lock().unwrap().view.clock.pos, 73.5);
        drop(host);
        wait(|| !g.lock().unwrap().connected);
    }
    #[test]
    #[ignore = "requires mpv with Lua"]
    fn two_players() {
        use crate::engine::Engine;
        let (host, guest) = pair();
        let a = host.bridge("tt123", "tt123:1:2").unwrap().unwrap();
        let b = guest.bridge("tt123", "tt123:1:2").unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let start = |bridge: &Bridge| {
            let path = dir
                .path()
                .join(if bridge.host { "host.lua" } else { "guest.lua" });
            std::fs::write(
                &path,
                playback::Playback::default().script("", Some(bridge)),
            )
            .unwrap();
            let engine = Engine::new(&path, true).unwrap();
            engine
                .command(&[
                    "loadfile",
                    "av://lavfi:color=c=blue:s=160x90:d=60",
                    "replace",
                ])
                .unwrap();
            bridge.start();
            engine
        };
        let mut p = start(&a);
        let mut q = start(&b);
        let mut loaded = false;
        let mut guest_loaded = false;
        wait(|| {
            p.poll(&mut loaded).unwrap();
            q.poll(&mut guest_loaded).unwrap();
            p.frame([160, 90]);
            q.frame([160, 90]);
            loaded && guest_loaded && q.flag(c"pause")
        });
        p.command(&["set", "pause", "no"]).unwrap();
        wait(|| {
            p.frame([160, 90]);
            q.frame([160, 90]);
            !q.flag(c"pause")
        });
        p.command(&["set", "pause", "yes"]).unwrap();
        p.command(&["seek", "20", "absolute+exact"]).unwrap();
        wait(|| {
            p.frame([160, 90]);
            q.frame([160, 90]);
            q.flag(c"pause") && (q.number(c"time-pos") - 20.).abs() < 0.5
        });
        p.command(&["set", "pause", "no"]).unwrap();
        wait(|| {
            p.frame([160, 90]);
            q.frame([160, 90]);
            !q.flag(c"pause")
        });
        let h = &host.session.as_ref().unwrap().room;
        let g = &guest.session.as_ref().unwrap().room;
        g.lock().unwrap().simulate = Some(Instant::now() + Duration::from_secs(8));
        wait(|| {
            p.frame([160, 90]);
            q.frame([160, 90]);
            q.flag(c"pause") && h.lock().unwrap().view.buffering.values().any(|v| *v)
        });
        assert!(!p.flag(c"pause"));
        thread::sleep(Duration::from_millis(850));
        g.lock().unwrap().simulate = None;
        wait(|| {
            p.frame([160, 90]);
            q.frame([160, 90]);
            !q.flag(c"pause") && q.number(c"speed") > 1.0
        });
        drop(host);
        wait(|| {
            q.frame([160, 90]);
            q.flag(c"pause")
        });
    }
}

use crate::television::FollowFocus;

fn episode_label(title: &Title) -> String {
    match title.episode.split(':').collect::<Vec<_>>().as_slice() {
        [_, season, ep] => format!("Season {season}  ·  Episode {ep}"),
        _ => "Movie".into(),
    }
}

#[test]
fn mid_playback_host_tracks_only_its_episode() {
    let mut s = Session::new();
    s.invite = Some("test".into());
    {
        let mut r = s.room.lock().unwrap();
        r.connected = true;
        r.view.title.episode = "tt123:1:2".into();
    }
    let party = Party {
        session: Some(s),
        ..Default::default()
    };
    let room = &party.session.as_ref().unwrap().room;
    party.sync_host("tt123:1:1", 10., true, true);
    assert!(!room.lock().unwrap().view.clock.ready);
    party.sync_host("tt123:1:2", 37., true, true);
    assert_eq!(room.lock().unwrap().view.clock.pos, 37.);
    assert!(room.lock().unwrap().view.clock.playing);
    party.idle();
    assert!(!room.lock().unwrap().view.clock.playing);
}

#[test]
fn setup_cards_fit_player_and_desktop() {
    for width in [310., 380., 670., 810.] {
        let mut party = Party {
            auth: Some("test".into()),
            ..Default::default()
        };
        party.suggest_name("Viewer");
        let ctx = egui::Context::default();
        ctx.style_mut(design::theme);
        let title = Title::from(
            &serde_json::json!({"id":"tt123","type":"series","name":"A long show name ".repeat(6)}),
            "tt123:4:9",
        )
        .unwrap();
        for _ in 0..2 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            party.panel(ui, Some(title.clone()), width < 400.);
                            assert!(
                                ui.min_rect().right() <= width + 1.,
                                "{width}: {:?}",
                                ui.min_rect()
                            );
                        });
                },
            );
        }
    }
}
