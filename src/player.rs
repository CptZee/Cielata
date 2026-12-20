use super::*;
use engine::Engine;
mod hud;
pub(crate) mod panel;
pub(crate) use panel::side_panel;
mod skip;
mod tracks;
mod yts;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};
pub(crate) use tracks::source_languages;
use tracks::{Kind, Picker};

#[derive(Default)]
pub struct Player {
    advanced: advanced::Session,
    quality: advanced::Quality,
    preparing: bool,
    boost: bool,
    tap: Option<f64>,
    pub browse: bool,
    pub profile: Option<usize>,
    skip: skip::Skip,
    pub subtitles: Vec<(String, String)>,
    pub start_at: u64,
    pub key: String,
    pub provider: String,
    pub advance: bool,
    pub loading: bool,
    pub next_label: Option<String>,
    countdown: Option<f64>,
    cancelled: bool,
    party_paused: bool,
    options: bool,
    settings_tab: usize,
    stats: bool,
    repeats: u8,
    prefs: playback::Playback,
    pub kids: bool,
    pub language: String,
    pub chat: bool,
    pub drawer: bool,
    pub season: Option<u64>,
    pub explorer: bool,
    pub catalog: bool,
    next: Option<mpsc::Sender<(Work, String)>>,
    current: String,
    tried: Vec<u64>,
    retried: bool,
    stalled: Option<Instant>,
    pub details: Option<(String, String, String)>,
    live: Option<Live>,
    fullscreen: bool,
    before_fullscreen: Option<WindowState>,
    mini: Option<WindowState>,
    pub shutdown_guard: Option<mpsc::Sender<()>>,
}
#[derive(Default)]
struct State {
    // The timestamp distinguishes re-entry into the same interval after cancellation.
    hover_slot: Option<(u64, Instant)>,
    previews: std::collections::BTreeMap<u64, egui::TextureHandle>,
    chapters: [Option<[u32; 2]>; 2],
    recap: Option<[u32; 2]>,
    stats: String,
    subtitle_lift: u8,
    subtitle_start: Option<f64>,
    subtitle_text: String,
    overlay_italic: Option<bool>,
    subtitle_delay: f64,
    tracks: Vec<tracks::Track>,
    track_error: bool,
    image: Option<egui::ColorImage>,
    paused: bool,
    muted: bool,
    position: f64,
    duration: f64,
    buffering: bool,
    buffered: Option<f64>,
    status: String,
    network: String,
    error: Option<String>,
    ended: bool,
}
enum Cmd {
    PartyPause(bool),
    Speed(f64),
    Activate(f32, bool, Option<crate::quick::Lease>),
    Park(bool),
    Skip(f64),
    Settings(playback::Playback),
    Toggle,
    Jump(f64),
    Seek(f64),
    Volume(f32),
    SubtitlePosition(u8),
    SubtitleDelay(f64),
    SubtitleScale(f64),
    SubtitleStep(i32),
    Select(Kind, String),
    Add(Kind, String),
    Mute,
    Resize([usize; 2]),
}
struct Live {
    picker: Picker,
    tx: mpsc::Sender<Cmd>,
    shared: Arc<Mutex<State>>,
    cancel: Arc<AtomicBool>,
    texture: Option<egui::TextureHandle>,
    name: String,
    volume: f32,
    seek: Option<f64>,
    visible_until: f64,
    guest: bool,
    size: [usize; 2],
}
impl Drop for Live {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}
pub(super) fn is_torrent(url: &str) -> bool {
    url.starts_with("magnet:?")
        || url
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .ends_with(".torrent")
}
struct Work {
    preparing: bool,
    lease: Option<crate::quick::Lease>,
    prefs: playback::Playback,
    language: String,
    resume: Option<Resume>,
    rx: mpsc::Receiver<Cmd>,
    shared: Arc<Mutex<State>>,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}
#[derive(Clone, Copy)]
struct Resume {
    at: f64,
    paused: bool,
    volume: f32,
    muted: bool,
}
fn audio_filter(e: &crate::extras::Extras) -> String {
    let mut chain = Vec::new();
    if e.equalizer {
        for (hz, gain) in [60, 250, 1000, 4000, 12000].into_iter().zip(e.bands) {
            if gain != 0 {
                chain.push(format!(
                    "equalizer=f={hz}:t=o:w=1:g={}",
                    gain.clamp(-10, 10)
                ));
            }
        }
    }
    if e.dialogue {
        chain.push("equalizer=f=2200:t=o:w=2:g=5".into());
    }
    if !chain.is_empty() {
        chain.push("alimiter=limit=0.95:level=0:latency=1".into());
    }
    if e.normalize {
        chain.push("dynaudnorm=f=150:g=9".into());
    }
    if chain.is_empty() {
        String::new()
    } else {
        format!("lavfi=[{}]", chain.join(","))
    }
}
impl Work {
    fn configure(engine: &Engine, p: &playback::Playback, party: bool) -> Result<(), String> {
        for (name, value) in [
            (
                "speed",
                if party {
                    "1".into()
                } else {
                    p.speed.clamp(0.25, 3.).to_string()
                },
            ),
            (
                "panscan",
                if p.extras.crop {
                    "1".into()
                } else {
                    "0".into()
                },
            ),
            ("sub-scale", p.sub_size.clamp(0.5, 2.5).to_string()),
            ("sub-color", p.sub_color.clone()),
            ("sub-border-size", p.sub_border.to_string()),
            ("demuxer-readahead-secs", p.buffer.to_string()),
            ("hls-bitrate", if p.low_data { "min" } else { "max" }.into()),
        ] {
            engine.command(&["set", name, &value])?
        }
        Ok(())
    }
    fn run(&self, url: String, lua: &str, party: bool) -> Result<(), String> {
        let dir = crate::storage::PlaybackDir::new().map_err(|_| "Cannot create media cache")?;
        let script = dir.path().join("playback.lua");
        std::fs::write(&script, lua).map_err(|_| "Cannot configure playback")?;
        let mut engine = Engine::new(&script, party || self.resume.is_some())?;
        Self::configure(&engine, &self.prefs, party)?;
        let preferred = tracks::preferences(&self.language);
        engine.command(&["set", "sid", "no"])?;
        let audio = if preferred.is_empty() {
            "eng".to_owned()
        } else {
            preferred.join(",")
        };
        engine.command(&["set", "alang", &audio])?;
        let torrent = is_torrent(&url);
        let runtime = if torrent {
            Some(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(3)
                    .enable_all()
                    .build()
                    .map_err(|_| "Cannot start torrent worker")?,
            )
        } else {
            None
        };
        let stream = if let Some(rt) = &runtime {
            self.shared.lock().unwrap().status =
                "Finding peers and reading torrent metadata…".into();
            let cache = dir.path().join("video");
            std::fs::create_dir(&cache).map_err(|_| "Cannot prepare media folder")?;
            let result=rt.block_on(async{
 tokio::select!{
 value=torrent::open_cached(&url,&cache,None,self.lease.as_ref())=>value.map(Some),
 _=async{while !self.cancel.load(Ordering::Acquire){tokio::time::sleep(Duration::from_millis(100)).await}}=>Ok(None),
 _=tokio::time::sleep(Duration::from_secs(90))=>Err("Torrent timed out. Try another source with active peers.".into())
 }
 })?;
            if result.is_none() {
                return Ok(());
            }
            result
        } else {
            None
        };
        let source = stream.as_ref().map_or(url.as_str(), |s| s.address.as_str());
        self.shared.lock().unwrap().status = if torrent {
            "Buffering video from peers…"
        } else {
            "Opening video…"
        }
        .into();
        let mut promoted_lease = None;
        let result = self.play(
            &mut engine,
            source,
            stream.as_ref(),
            runtime.as_ref(),
            &mut promoted_lease,
        );
        drop(engine);
        if let (Some(rt), Some(stream)) = (&runtime, &stream) {
            rt.block_on(stream.stop());
        }
        let key = stream.as_ref().map(|s| s.cache_key.clone());
        drop(stream);
        drop(runtime);
        if let (Some(lease), Some(key)) = (self.lease.as_ref().or(promoted_lease.as_ref()), key)
            && result.is_ok()
            && self
                .shared
                .lock()
                .is_ok_and(|s| !s.ended && s.position > 0.)
        {
            lease.keep(&key, &dir.path().join("video"));
        }
        result
    }
    fn play(
        &self,
        engine: &mut Engine,
        source: &str,
        stream: Option<&torrent::Stream>,
        runtime: Option<&tokio::runtime::Runtime>,
        promoted_lease: &mut Option<crate::quick::Lease>,
    ) -> Result<(), String> {
        if let Some(r) = self.resume {
            engine.command(&["set", "volume", &r.volume.to_string()])?;
            engine.command(&["set", "mute", if r.muted { "yes" } else { "no" }])?;
            engine.command(&["set", "start", &r.at.to_string()])?;
            engine.command(&["set", "pause", if r.paused { "yes" } else { "no" }])?;
        }
        engine.command(&["loadfile", source, "replace"])?;
        let opened = Instant::now();
        let mut loaded = false;
        let mut size = [960, 540];
        let mut last = None;
        let mut sample = None;
        let mut probe: Option<std::thread::JoinHandle<()>> = None;
        let mut last_probe = None;
        let mut network = None;
        let mut refreshed = None;
        let audio = tracks::audio_preferences(&self.language);
        let mut auto_audio = true;
        let mut auto_sub = !self.prefs.sub_language.is_empty();
        let mut chapter_count = None;
        let mut idle = false;
        let mut sharp = self.prefs.sharp_subtitles || self.prefs.extras.styled;
        let mut filters = audio_filter(&self.prefs.extras);
        if !filters.is_empty() {
            engine.command(&["af", "set", &filters])?;
        }
        let mut adaptive = self.prefs.adaptive && !self.prefs.low_data;
        let mut baseline = self.prefs.buffer.clamp(2, 90);
        let mut target = baseline;
        let mut last_stall = None;
        let mut was_buffering = false;
        let mut overlay = false;
        let mut parked = false;
        let mut warm = self.resume.is_some_and(|r| r.paused && r.muted) && self.preparing;
        let mut limited = false;
        let mut thumbnails = self.prefs.thumbnails;
        while !self.cancel.load(Ordering::Acquire) {
            for action in self.rx.try_iter() {
                match action {
                    Cmd::PartyPause(on) => {
                        engine.command(&["set", "pause", if on { "yes" } else { "no" }])?;
                    }
                    Cmd::Speed(speed) => engine.command(&["set", "speed", &speed.to_string()])?,
                    Cmd::Activate(vol, mute, lease) => {
                        *promoted_lease = lease;
                        warm = false;
                        if limited && let (Some(rt), Some(stream)) = (runtime, stream) {
                            rt.block_on(stream.park(false));
                            limited = false;
                        }
                        engine.command(&["set", "volume", &vol.to_string()])?;
                        engine.command(&["set", "mute", if mute { "yes" } else { "no" }])?;
                        engine.command(&["set", "pause", "no"])?;
                    }
                    Cmd::Park(on) => {
                        engine.command(&["set", "pause", if on { "yes" } else { "no" }])?;
                        if let (Some(rt), Some(stream)) = (runtime, stream) {
                            rt.block_on(stream.park(on));
                        }
                        parked = on;
                    }
                    Cmd::Settings(p) => {
                        sharp = p.sharp_subtitles || p.extras.styled;
                        let updated = audio_filter(&p.extras);
                        if updated != filters {
                            engine.command(&["af", "set", &updated])?;
                            filters = updated;
                        }
                        thumbnails = p.thumbnails;
                        let base = p.buffer.clamp(2, 90);
                        adaptive = p.adaptive && !p.low_data;
                        if !adaptive || base != baseline {
                            target = base;
                            last_stall = None;
                            was_buffering = false;
                        }
                        baseline = base;
                        let mut settings = p;
                        settings.buffer = target;
                        Self::configure(engine, &settings, false)?;
                    }
                    Cmd::Toggle => {
                        if engine.flag(c"eof-reached") {
                            engine.command(&["seek", "0", "absolute"])?;
                            engine.command(&["set", "pause", "no"])?
                        } else {
                            engine.command(&["cycle", "pause"])?
                        }
                    }
                    Cmd::Jump(delta) => {
                        engine.command(&["seek", &delta.to_string(), "relative"])?
                    }
                    Cmd::Skip(pos) => {
                        engine.command(&["seek", &pos.to_string(), "absolute+exact"])?
                    }
                    Cmd::Seek(pos) => engine.command(&["seek", &pos.to_string(), "absolute"])?,
                    Cmd::Volume(vol) => engine.command(&["set", "volume", &vol.to_string()])?,
                    Cmd::SubtitleScale(scale) => {
                        engine.command(&["set", "sub-speed", &scale.to_string()])?
                    }
                    Cmd::SubtitleDelay(delay) => {
                        engine.command(&["set", "sub-delay", &delay.to_string()])?
                    }
                    Cmd::SubtitlePosition(pos) => {
                        engine.command(&["set", "sub-pos", &pos.to_string()])?
                    }
                    Cmd::SubtitleStep(n) => engine.command(&["sub-step", &n.to_string()])?,
                    Cmd::Mute => engine.command(&["cycle", "mute"])?,
                    Cmd::Select(kind, id) => {
                        if kind == Kind::Audio {
                            auto_audio = false;
                        } else {
                            auto_sub = false;
                        }
                        engine.track_command(&["set", kind.property(), &id]);
                        refreshed = None;
                    }
                    Cmd::Add(kind, path) => {
                        if kind == Kind::Audio {
                            auto_audio = false;
                        } else {
                            auto_sub = false;
                        }
                        engine.track_command(&[kind.command(), &path, "select"]);
                        refreshed = None;
                    }
                    Cmd::Resize(new) => size = new,
                }
            }
            if parked {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            engine.poll(&mut loaded)?;
            if loaded && refreshed.is_none_or(|t: Instant| t.elapsed() > Duration::from_millis(600))
            {
                let tracks = tracks::read(engine);
                if auto_sub
                    && let Some(id) = tracks::choose_subtitle(&tracks, &self.prefs.sub_language)
                {
                    engine.track_command(&["set", "sid", id]);
                    auto_sub = false;
                }
                if auto_audio && let Some(id) = tracks::choose_audio(&tracks, &audio) {
                    engine.track_command(&["set", "aid", id]);
                    auto_audio = false;
                }
                let info = format!(
                    "{} × {}   {}   {:.1} fps   ·   {:.2} Mbps\nAudio {}   ·   Cache {:.1} / {} s   ·   {:.0} dropped frames",
                    engine.number(c"width"),
                    engine.number(c"height"),
                    engine.string("video-codec"),
                    engine.number(c"container-fps"),
                    engine.number(c"video-bitrate") / 1_000_000.,
                    engine.string("audio-codec-name"),
                    engine.number(c"demuxer-cache-duration"),
                    target,
                    engine.number(c"frame-drop-count")
                );
                let mut state = self.shared.lock().unwrap();
                state.stats = info;
                state.tracks = tracks;
                state.track_error = engine.track_error;
                refreshed = Some(Instant::now());
            }
            if !loaded && opened.elapsed() > Duration::from_secs(100) {
                return Err("Video timed out. Check the link or choose another source.".into());
            }
            if network.is_none_or(|t: Instant| t.elapsed() > Duration::from_secs(1)) {
                if let Some(s) = stream {
                    self.shared.lock().unwrap().network = s.status()
                }
                network = Some(Instant::now());
            }
            if loaded && last.is_none_or(|t: Instant| t.elapsed() > Duration::from_millis(140)) {
                let paused = engine.flag(c"pause");
                idle = paused;
                let muted = engine.flag(c"mute");
                let position = engine.number(c"time-pos");
                if thumbnails && position.is_finite() && position >= 0. {
                    let slot = position as u64 / 10;
                    if !self.shared.lock().unwrap().previews.contains_key(&slot) {
                        sample = Some(slot);
                    }
                }
                let duration = engine.number(c"duration");
                let count = (engine.number(c"chapters") as u32).min(1000);
                if duration > 0. && chapter_count != Some((count, duration.round() as u32)) {
                    let markers = skip::chapters(engine, count, duration.round() as u32);
                    let mut state = self.shared.lock().unwrap();
                    state.chapters = [markers[0], markers[1]];
                    state.recap = markers[2];
                    chapter_count = Some((count, duration.round() as u32));
                }
                let buffering = engine.flag(c"paused-for-cache");
                let buffered = buffer_ahead(
                    position,
                    duration,
                    engine.optional_number(c"demuxer-cache-duration"),
                );
                if warm
                    && !limited
                    && let (Some(rt), Some(stream)) = (runtime, stream)
                    && (buffered.is_some_and(|b| b >= 5.) || stream.received() >= 32 * 1024 * 1024)
                {
                    rt.block_on(stream.park(true));
                    limited = true;
                }
                if adaptive && !paused {
                    let old = target;
                    target = buffer_target(
                        baseline,
                        target,
                        buffering,
                        was_buffering,
                        last_stall.map(|t: Instant| t.elapsed()),
                    );
                    if target != old || buffering {
                        last_stall = Some(Instant::now());
                    }
                    if target != old {
                        engine.command(&["set", "demuxer-readahead-secs", &target.to_string()])?;
                    }
                }
                was_buffering = adaptive && !paused && buffering;
                let ended = engine.flag(c"eof-reached");
                let subtitle_start = engine.string("sub-start").parse().ok();
                let subtitle_text = engine.string("sub-text");
                let draw = sharp
                    && tracks::simple_caption(
                        &engine.string("current-tracks/sub/codec"),
                        &subtitle_text,
                    );
                if draw != overlay {
                    engine.command(&["set", "sub-visibility", if draw { "no" } else { "yes" }])?;
                    overlay = draw;
                }
                let italic = (overlay && !subtitle_text.is_empty())
                    .then(|| engine.string("sub-text/ass").starts_with(r"{\i1}"));
                let subtitle_delay = engine.number(c"sub-delay");
                let mut state = self.shared.lock().unwrap();
                state.subtitle_text = subtitle_text;
                state.overlay_italic = italic;
                state.subtitle_delay = subtitle_delay;
                state.subtitle_start = subtitle_start;
                state.status.clear();
                state.paused = paused;
                state.muted = muted;
                state.position = position;
                state.duration = duration;
                state.buffering = buffering;
                state.buffered = buffered;
                state.ended = ended;
                drop(state);
                last = Some(Instant::now());
                self.ctx.request_repaint();
            }
            if loaded
                && thumbnails
                && !self.prefs.low_data
                && probe.as_ref().is_none_or(|p| p.is_finished())
            {
                let requested = {
                    let state = self.shared.lock().unwrap();
                    state.hover_slot.filter(|request| {
                        !state.buffering
                            && !state.previews.contains_key(&request.0)
                            && last_probe != Some(*request)
                    })
                };
                if let Some((slot, _)) = requested {
                    last_probe = requested;
                    let source = source.to_owned();
                    let ctx = self.ctx.clone();
                    let cancel = self.cancel.clone();
                    let shared = self.shared.clone();
                    probe = Some(std::thread::spawn(move || {
                        let cancelled = || {
                            cancel.load(Ordering::Acquire) || {
                                let state = shared.lock().unwrap();
                                state.buffering || state.hover_slot != requested
                            }
                        };
                        if let Ok(frame) = preview_frame(&source, slot, cancelled)
                            && !cancelled()
                        {
                            store_preview(&ctx, &shared, slot, frame);
                            ctx.request_repaint();
                        }
                    }));
                }
            }
            if self.shared.lock().unwrap().image.is_none() {
                if let Some(frame) = engine.frame(size) {
                    // Reuse decoded frames without seeking or opening a second stream.
                    if let Some(slot) = sample.take() {
                        let [w, h] = frame.size;
                        let height = (144 * h / w).clamp(1, 120);
                        let mut thumb = egui::ColorImage::new([144, height], Color32::BLACK);
                        for y in 0..height {
                            for x in 0..144 {
                                thumb[(x, y)] = frame[(x * w / 144, y * h / height)];
                            }
                        }
                        store_preview(&self.ctx, &self.shared, slot, thumb);
                    }
                    self.shared.lock().unwrap().image = Some(frame);
                    self.ctx.request_repaint();
                }
            }
            std::thread::sleep(Duration::from_millis(if idle { 20 } else { 6 }));
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
struct WindowState {
    size: egui::Vec2,
    origin: Option<egui::Pos2>,
    maximized: bool,
    fullscreen: bool,
}
impl Player {
    fn window_state(&self, ctx: &egui::Context) -> WindowState {
        ctx.input(|i| WindowState {
            origin: i.viewport().outer_rect.map(|r| r.min),
            size: i.screen_rect().size(),
            maximized: i.viewport().maximized.unwrap_or(false),
            fullscreen: false,
        })
    }
    fn set_fullscreen(&mut self, ctx: &egui::Context, enabled: bool) {
        use egui::ViewportCommand as Cmd;
        if enabled == self.fullscreen {
            return;
        }
        if enabled {
            let old = self.window_state(ctx);
            self.before_fullscreen = Some(old);
            // On Windows a maximized, undecorated window is clamped to the taskbar work area.
            ctx.send_viewport_cmd(Cmd::Maximized(false));
            ctx.send_viewport_cmd(Cmd::Fullscreen(true));
        } else {
            ctx.send_viewport_cmd(Cmd::Fullscreen(false));
            if self
                .before_fullscreen
                .take()
                .is_some_and(|old| old.maximized)
            {
                ctx.send_viewport_cmd(Cmd::Maximized(true));
            }
        }
        self.fullscreen = enabled;
        ctx.request_repaint();
    }
    pub fn fullscreen(&self) -> bool {
        self.fullscreen
    }
    pub fn mini(&self) -> bool {
        self.mini.is_some()
    }
    fn toggle_mini(&mut self, ctx: &egui::Context) {
        use egui::{ViewportCommand as Cmd, WindowLevel, vec2};
        let send = |cmd| ctx.send_viewport_cmd(cmd);
        if let Some(old) = self.mini.take() {
            send(Cmd::WindowLevel(WindowLevel::Normal));
            send(Cmd::Maximized(false));
            send(Cmd::MinInnerSize(vec2(540., 420.)));
            if !old.maximized {
                send(Cmd::InnerSize(old.size));
                if let Some(origin) = old.origin {
                    send(Cmd::OuterPosition(origin));
                }
            }
            if old.fullscreen {
                self.fullscreen = true;
                send(Cmd::Fullscreen(true));
            } else if old.maximized {
                send(Cmd::Maximized(true));
            }
        } else {
            let current = self.window_state(ctx);
            let mut old = self.before_fullscreen.unwrap_or(current);
            old.fullscreen = self.fullscreen;
            if self.fullscreen {
                send(Cmd::Fullscreen(false));
                self.fullscreen = false;
            }
            send(Cmd::Maximized(false));
            send(Cmd::MinInnerSize(vec2(360., 224.)));
            send(Cmd::Resizable(true));
            if self.prefs.extras.remember_window
                && let Some([x, y, w, h]) = self.prefs.extras.window
            {
                send(Cmd::InnerSize(vec2(w, h)));
                send(Cmd::OuterPosition(egui::pos2(x, y)));
            } else {
                send(Cmd::InnerSize(vec2(512., 288.)));
                if let Some(origin) = current.origin {
                    send(Cmd::OuterPosition(
                        origin
                            + vec2(
                                (current.size.x - 536.).max(0.),
                                (current.size.y - 348.).max(0.),
                            ),
                    ));
                }
            }
            send(Cmd::WindowLevel(WindowLevel::AlwaysOnTop));
            self.mini = Some(old);
        }
        ctx.request_repaint();
    }
    pub fn cancel_next(&mut self) {
        self.cancelled = true;
    }
    pub fn close(&mut self, ctx: &egui::Context) {
        if self.mini() {
            self.toggle_mini(ctx);
        }
        self.set_fullscreen(ctx, false);
        self.next = None;
        self.live = None;
        self.fullscreen = false;
        self.drawer = false;
        self.chat = false;
        self.current.clear();
        self.explorer = false;
    }
    pub fn progress(&self) -> Option<(f64, f64, bool)> {
        let s = self.live.as_ref()?.shared.lock().ok()?;
        (s.status.is_empty() && s.error.is_none() && s.duration > 0.)
            .then_some((s.position, s.duration, s.ended))
    }
    pub fn activity(&self) -> Option<(&str, f64, bool)> {
        let s = self.live.as_ref()?.shared.lock().ok()?;
        (s.duration > 0. && s.status.is_empty() && s.error.is_none() && !s.ended)
            .then(|| (self.key.as_str(), 100. * s.position / s.duration, s.paused))
    }
    pub fn torrent(&self) -> bool {
        is_torrent(&self.current)
    }
    pub fn retry_candidates(&mut self, ctx: &egui::Context) -> Option<&[u64]> {
        let can_retry = self.prefs.extras.retry_once
            && !self.retried
            && (self.current.starts_with("https://")
                || self.current.starts_with("http://")
                || self.current.starts_with("magnet:?"));
        let failover = self.prefs.failover && self.tried.len() < 3;
        if !self.catalog || (!failover && !can_retry) || self.explorer {
            self.stalled = None;
            return None;
        }
        let s = self.live.as_ref()?.shared.lock().ok()?;
        if s.error.is_none() {
            if s.ended
                || s.paused
                || (self.prefs.extras.adjust_quality && self.quality.offered && s.buffering)
                || (!s.buffering && s.status.is_empty())
            {
                self.stalled = None;
                return None;
            }
            let limit = Duration::from_secs(if s.status.is_empty() { 15 } else { 35 });
            let elapsed = self.stalled.get_or_insert_with(Instant::now).elapsed();
            if elapsed < limit {
                ctx.request_repaint_after(limit - elapsed);
                return None;
            }
        }
        let transient = s.error.as_deref().is_none_or(|err| {
            err.starts_with("Cannot play this source")
                || err.starts_with("Cannot fetch torrent metadata")
                || err.starts_with("Could not resolve torrent metadata")
                || err.starts_with("Torrent request interrupted")
        });
        drop(s);
        if can_retry && transient {
            self.retried = true;
            self.switch(ctx, self.current.clone());
            return None;
        }
        failover.then_some(self.tried.as_slice())
    }
    pub fn manual_switch(&mut self, ctx: &egui::Context, url: String) {
        self.tried.clear();
        self.retried = false;
        self.switch(ctx, url);
    }
    pub fn remember_source(&mut self, p: crate::sources::Preference) {
        self.prefs.extras.learned = Some(p);
    }
    pub fn sleep_due(&mut self) -> bool {
        let Some((_, _, ended)) = self.progress() else {
            return false;
        };
        self.prefs.extras.due(ended)
    }
    pub fn can_prepare(&self) -> bool {
        self.live.as_ref().is_some_and(|v| {
            v.shared.lock().is_ok_and(|s| {
                !s.paused
                    && !s.buffering
                    && !s.ended
                    && s.error.is_none()
                    && s.status.is_empty()
                    && s.buffered
                        .is_none_or(|b| b >= 4. || b + s.position >= s.duration - 1.)
            })
        })
    }
    pub fn prepare(&self) -> Self {
        Self {
            preparing: true,
            shutdown_guard: self.shutdown_guard.clone(),
            language: self.language.clone(),
            subtitles: self.subtitles.clone(),
            provider: self.provider.clone(),
            ..Default::default()
        }
    }
    pub fn ready(&self) -> bool {
        self.can_park()
            && self.live.as_ref().is_some_and(|l| {
                l.shared
                    .lock()
                    .is_ok_and(|s| s.paused && !s.buffering && s.duration > 0.)
            })
    }
    pub fn promote(&mut self, mut prepared: Self, ctx: &egui::Context) -> String {
        let muted = self
            .live
            .as_ref()
            .is_some_and(|l| l.shared.lock().is_ok_and(|s| s.muted));
        let vol = self.live.as_ref().map_or(100., |l| l.volume);
        prepared.profile = self.profile;
        prepared.fullscreen = self.fullscreen;
        prepared.before_fullscreen = self.before_fullscreen;
        prepared.mini = self.mini;
        prepared.preparing = false;
        prepared.prefs = self.prefs.clone();
        let lease = prepared.lease(&prepared.current, &prepared.prefs, false);
        if let Some(live) = prepared.live.as_mut() {
            live.volume = vol;
            live.visible_until = ctx.input(|i| i.time) + 2.8;
            let _ = live.tx.send(Cmd::Settings(self.prefs.clone()));
            let _ = live.tx.send(Cmd::Activate(vol, muted, lease));
        }
        *self = prepared;
        self.current.clone()
    }
    pub fn disable_low_data(&mut self) {
        self.prefs.low_data = false;
        if let Some(live) = &self.live {
            let _ = live.tx.send(Cmd::Settings(self.prefs.clone()));
        }
    }
    pub fn preferences(&self) -> &playback::Playback {
        &self.prefs
    }
    pub fn chat_toggle(&mut self, ui: &mut egui::Ui) {
        panel::switch(ui, "Floating comments", &mut self.prefs.floating_chat);
    }
    pub fn direct_input(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.picker.open.is_none())
            && !self.options
            && !self.drawer
            && !self.explorer
            && !self.chat
            && !self.loading
    }
    pub fn active(&self) -> bool {
        self.live.is_some()
    }
    pub fn time(&self) -> Option<u64> {
        let state = self.live.as_ref()?.shared.lock().unwrap();
        (state.status.is_empty() && state.error.is_none()).then_some(state.position as u64)
    }
    pub fn jump_to(&self, t: u64) {
        if let Some(live) = &self.live
            && !live.guest
        {
            let _ = live.tx.send(Cmd::Seek(t as f64));
        }
    }
    pub fn can_seek(&self) -> bool {
        self.live.as_ref().is_some_and(|l| !l.guest)
    }
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        url: String,
        name: String,
        (id, episode): (&str, &str),
        settings: &playback::Playback,
        bridge: Option<party::Bridge>,
    ) {
        let (tx, rx) = mpsc::channel();
        self.advanced = Default::default();
        self.tap = None;
        self.boost = false;
        self.quality = Default::default();
        self.stalled = None;
        self.retried = false;
        self.tried = vec![crate::sources::fingerprint(&url)];
        let shared = Arc::new(Mutex::new(State {
            status: "Starting player…".into(),
            position: self.start_at as f64,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        self.key = if episode.is_empty() { id } else { episode }.into();
        self.skip = Default::default();
        self.countdown = None;
        self.party_paused = false;
        self.cancelled = false;
        self.advance = false;
        self.next_label = None;
        self.prefs = settings.clone();
        let at = std::mem::take(&mut self.start_at);
        let work = Work {
            preparing: self.preparing,
            lease: self.lease(&url, settings, bridge.is_some()),
            prefs: settings.clone(),
            language: self.language.clone(),
            resume: ((at > 0 || self.preparing) && bridge.is_none()).then_some(Resume {
                at: at as f64,
                volume: 100.,
                paused: self.preparing,
                muted: self.preparing,
            }),
            ctx: ctx.clone(),
            shared: shared.clone(),
            rx,
            cancel: cancel.clone(),
        };
        let guest = bridge.as_ref().is_some_and(|b| !b.host);
        let lua = settings.script(id, bridge.as_ref());
        self.live = Some(Live {
            picker: {
                let mut picker = Picker::new(if episode.is_empty() { id } else { episode });
                picker.providers = self.subtitles.clone();
                picker.restore(settings);
                picker
            },
            tx,
            shared,
            cancel,
            texture: None,
            name: match episode.split(':').collect::<Vec<_>>().as_slice() {
                [_, season, number] => format!("{name}  ({season}×{number})"),
                _ => name,
            },
            volume: 100.,
            seek: None,
            visible_until: ctx.input(|i| i.time) + 2.8,
            guest,
            size: [960, 540],
        });
        self.drawer = false;
        self.season = None;
        self.explorer = false;
        self.catalog = !self.kids && !id.is_empty();
        self.current = url.clone();
        let (next, requests) = mpsc::channel::<(Work, String)>();
        self.next = Some(next);
        self.details = None;
        let guard = self.shutdown_guard.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            if let Some(b) = &bridge {
                b.start()
            }
            for (work, url) in std::iter::once((work, url)).chain(requests) {
                if work.cancel.load(Ordering::Acquire) {
                    continue;
                }
                if let Err(err) = work.run(url, &lua, bridge.is_some()) {
                    work.shared.lock().unwrap().error = Some(err);
                    work.ctx.request_repaint();
                }
            }
            drop(bridge);
        });
    }
    pub fn playing(&self, url: &str) -> bool {
        self.current == url
            && self
                .live
                .as_ref()
                .is_some_and(|l| l.shared.lock().unwrap().error.is_none())
    }
    pub fn switch(&mut self, ctx: &egui::Context, url: String) {
        let lease = self.lease(&url, &self.prefs, false);
        let (Some(live), Some(next)) = (&mut self.live, &self.next) else {
            return;
        };
        let resume = {
            let s = live.shared.lock().unwrap();
            Resume {
                at: if s.ended { 0. } else { s.position.max(0.) },
                paused: live.guest || s.paused && !s.ended,
                volume: live.volume,
                muted: s.muted,
            }
        };
        let reconnect = self.retried && url == self.current;
        let shared = Arc::new(Mutex::new(State {
            status: if reconnect {
                "Reconnecting to source…"
            } else {
                "Switching source…"
            }
            .into(),
            position: resume.at,
            paused: resume.paused,
            muted: resume.muted,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let work = Work {
            preparing: false,
            lease,
            prefs: self.prefs.clone(),
            language: self.language.clone(),
            ctx: ctx.clone(),
            cancel: cancel.clone(),
            shared: shared.clone(),
            rx,
            resume: Some(resume),
        };
        if next.send((work, url.clone())).is_err() {
            live.shared.lock().unwrap().error =
                Some("Playback worker stopped. Reopen the player.".into());
            return;
        }
        live.cancel.store(true, Ordering::Release);
        self.quality = Default::default();
        self.stalled = None;
        if !reconnect {
            self.retried = false;
            self.tried.push(crate::sources::fingerprint(&url));
        }
        live.tx = tx;
        live.shared = shared;
        live.cancel = cancel;
        live.texture = None;
        live.seek = None;
        live.picker.restore(&self.prefs);
        live.picker.delay = 0.;
        live.picker.clear_sync();
        live.size = [960, 540];
        self.current = url;
        self.explorer = false;
        ctx.request_repaint();
    }
    pub fn input(
        &mut self,
        ctx: &egui::Context,
        party: &party::Party,
        settings: &playback::Playback,
    ) -> Option<String> {
        if self.active() {
            return None;
        }
        let file = ctx.input(|i| i.raw.dropped_files.first()?.path.clone())?;
        if !file.is_file()
            || !(torrent::video(&file)
                || file
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("torrent")))
        {
            return Some("Drop a local video or .torrent file.".into());
        }
        let title = party.media().unwrap_or_default();
        let bridge = match party.bridge(&title.id, &title.episode) {
            Ok(b) => b,
            Err(e) => return Some(e),
        };
        let name = if title.name.is_empty() {
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            title.name
        };
        self.start(
            ctx,
            file.to_string_lossy().into_owned(),
            name,
            (&title.id, &title.episode),
            settings,
            bridge,
        );
        self.catalog = false;
        None
    }
    pub fn show(&mut self, ctx: &egui::Context, party: &mut party::Party) {
        if !self.prefs.extras.translate || self.profile.is_none() || party.active() {
            self.advanced.stop();
        }
        let mini = self.mini();
        let mut resize = false;
        if mini && self.prefs.extras.remember_window {
            let win = self.window_state(ctx);
            if let Some(p) = win.origin
                && !win.maximized
                && p.x > -30000.
                && p.y > -30000.
                && win.size.x >= 360.
                && win.size.y >= 224.
            {
                self.prefs.extras.window = Some([p.x, p.y, win.size.x, win.size.y]);
            }
        }
        if mini && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            resize = true;
        }
        let Some(live) = &mut self.live else { return };
        let mut exit = false;
        let mut full = false;
        let send = |c| {
            hud::action(ctx, &c);
            let _ = live.tx.send(c);
        };
        #[derive(Clone, Copy, PartialEq)]
        enum Panel {
            Details,
            Settings,
            Sources,
            Chat,
            Track(Kind),
            Party,
        }
        let active = if self.drawer {
            Some(Panel::Details)
        } else if self.options {
            Some(Panel::Settings)
        } else if self.explorer {
            Some(Panel::Sources)
        } else if self.chat {
            Some(Panel::Chat)
        } else if party.open {
            Some(Panel::Party)
        } else {
            live.picker.open.map(Panel::Track)
        };
        let mut request = None;
        let keys = active.is_none() && !self.loading && !ctx.wants_keyboard_input();
        if active.is_none() && !self.loading && !mini {
            use egui::Key;
            for (key, panel) in [
                (Key::G, Panel::Settings),
                (Key::S, Panel::Track(Kind::Sub)),
                (Key::A, Panel::Track(Kind::Audio)),
                (Key::E, Panel::Details),
                (Key::V, Panel::Sources),
                (Key::C, Panel::Chat),
            ] {
                if (self.catalog || matches!(panel, Panel::Track(_) | Panel::Settings))
                    && ctx.input(|i| i.key_pressed(key))
                {
                    request = Some(panel);
                }
            }
        }
        if keys && ctx.input(|i| i.key_pressed(egui::Key::P)) {
            resize = true;
        }
        let boost = self.prefs.extras.gestures
            && keys
            && !party.active()
            && !mini
            && ctx.input(|i| i.focused && i.modifiers.shift);
        if boost != self.boost {
            self.boost = boost;
            send(Cmd::Speed(if boost {
                2.
            } else if party.active() {
                1.
            } else {
                self.prefs.speed
            }));
        }
        if !keys {
            self.tap = None;
        }
        let mut s = live.shared.lock().unwrap();
        let hold = party.hold_host(&self.key, s.buffering);
        if hold && !s.paused && !self.party_paused && !s.ended {
            send(Cmd::PartyPause(true));
            self.party_paused = true;
        } else if !hold && self.party_paused {
            send(Cmd::PartyPause(false));
            self.party_paused = false;
        }
        party.sync_host(
            &self.key,
            s.position,
            !s.paused && !s.buffering && !s.ended,
            s.duration > 0. && s.status.is_empty() && s.error.is_none(),
        );
        let previous_hover = s.hover_slot.take();
        let next_visible =
            s.ended && !self.cancelled && self.next_label.is_some() && !party.active();
        if active.is_none()
            && !self.loading
            && !next_visible
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            if mini {
                resize = true;
            } else if self.fullscreen {
                full = true
            } else {
                exit = true
            }
        }
        if keys && ctx.input(|i| i.key_pressed(egui::Key::F)) {
            full = true;
        }
        if keys && !live.guest {
            if !ctx.input(|i| i.key_down(egui::Key::ArrowLeft) || i.key_down(egui::Key::ArrowRight))
            {
                self.repeats = 0;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                send(Cmd::Toggle)
            }
            for (key, delta) in [(egui::Key::ArrowLeft, -10.), (egui::Key::ArrowRight, 10.)] {
                if ctx.input(|i| i.key_pressed(key)) {
                    self.repeats = self.repeats.saturating_add(1);
                    send(Cmd::Jump(delta * (1. + (self.repeats / 5).min(5) as f64)))
                }
            }
        }
        if (keys || self.options && !ctx.wants_keyboard_input())
            && ctx.input(|i| i.key_pressed(egui::Key::D))
        {
            self.stats = !self.options || !self.stats;
            if !self.options {
                request = Some(Panel::Settings);
            }
        }
        if !s.ended {
            self.countdown = None;
            self.cancelled = false;
        }
        if let Some(frame) = s.image.take() {
            if let Some(t) = &mut live.texture {
                t.set(frame, egui::TextureOptions::LINEAR)
            } else {
                live.texture =
                    Some(ctx.load_texture("playback", frame, egui::TextureOptions::LINEAR))
            }
        }
        if keys && ctx.input(|i| i.key_pressed(egui::Key::M)) {
            send(Cmd::Mute)
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| {
                let size = ui.available_size();
                let native = tracks::native_subtitles(
                    &s.tracks,
                    self.prefs.sharp_subtitles || self.prefs.extras.styled,
                );
                let dims = render_dimensions(size, ctx.pixels_per_point(), native);
                if live.size != dims {
                    send(Cmd::Resize(dims));
                    live.size = dims;
                }
                let (rect, r) = ui.allocate_exact_size(
                    size,
                    if mini {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::click()
                    },
                );
                if mini
                    && r.drag_started_by(egui::PointerButton::Primary)
                    && ctx.input(|i| {
                        i.pointer
                            .press_origin()
                            .is_some_and(|p| rect.shrink(5.).contains(p))
                    })
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if let Some(tex) = &live.texture {
                    egui::Image::new(tex).paint_at(ui, rect);
                }
                if active.is_none() && !self.loading && !next_visible {
                    if self.prefs.extras.gestures && !mini && !party.active() && !live.guest {
                        let now = ctx.input(|i| i.time);
                        if r.double_clicked() {
                            self.tap = None;
                            let fraction = r
                                .interact_pointer_pos()
                                .map_or(0.5, |p| (p.x - rect.left()) / rect.width());
                            if fraction < 0.33 {
                                send(Cmd::Jump(-10.));
                            } else if fraction > 0.67 {
                                send(Cmd::Jump(10.));
                            } else {
                                full = true;
                            }
                        } else if r.clicked() {
                            self.tap = Some(now + 0.32);
                            ctx.request_repaint_after(Duration::from_millis(325));
                        }
                        if self.tap.is_some_and(|t| t <= now) {
                            self.tap = None;
                            send(Cmd::Toggle);
                        }
                        if r.hovered()
                            && ctx
                                .pointer_hover_pos()
                                .is_some_and(|pt| pt.y < rect.bottom() - 104.)
                        {
                            let delta = ctx.input(|i| i.raw_scroll_delta.y);
                            if delta != 0. {
                                live.volume = (live.volume + delta.signum() * 5.).clamp(0., 100.);
                                send(Cmd::Volume(live.volume));
                                if s.muted && live.volume > 0. {
                                    send(Cmd::Mute);
                                }
                            }
                        }
                    } else if r.double_clicked() {
                        full = true
                    } else if r.clicked() && !live.guest {
                        send(Cmd::Toggle)
                    }
                }
                if let Some(err) = &s.error {
                    ui.painter().rect_filled(rect, 0., Color32::BLACK);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        err,
                        egui::FontId::proportional(15.),
                        Color32::WHITE,
                    );
                } else if !s.status.is_empty() || s.buffering {
                    let msg = if s.buffering {
                        "Buffering…"
                    } else {
                        &s.status
                    };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        msg,
                        egui::FontId::proportional(19.),
                        Color32::WHITE,
                    );
                    ctx.request_repaint_after(Duration::from_millis(200));
                }
                let busy = !s.status.is_empty() || s.buffering || s.error.is_some();
                let now = ctx.input(|i| i.time);
                if ctx.input(|i| {
                    i.pointer.delta() != egui::Vec2::ZERO
                        || i.pointer.any_down()
                        || !i.keys_down.is_empty()
                        || i.events
                            .iter()
                            .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
                }) || s.paused
                    || s.ended
                    || busy
                    || party.open
                    || live.picker.open.is_some()
                    || self.drawer
                    || self.explorer
                    || self.chat
                    || self.options
                    || live.seek.is_some()
                {
                    live.visible_until = now + 2.8;
                }
                let visible = now < live.visible_until || ctx.wants_keyboard_input();
                let alpha =
                    if crate::presentation::reduced(ctx) { u8::from(visible) as f32 } else {
                        ctx.animate_bool_with_time(ui.id().with("player_overlay"), visible, 0.2)
                    };
                hud::feedback(ui, rect, s.paused, s.muted, !busy && !mini && active.is_none() && !self.loading);
                let (inset, lift) = caption_spacing(size.y, !mini && (visible || alpha > 0.));
                if lift != s.subtitle_lift && !s.tracks.is_empty() {
                    s.subtitle_lift = lift;
                    send(Cmd::SubtitlePosition(100 - lift));
                }
                if live.texture.is_some()
                    && let Some(italic) = s.overlay_italic
                {
                    let line = self.advanced.line(
                        ctx,
                        &self.prefs.extras,
                        &s.subtitle_text,
                        self.profile.is_some() && !party.active(),
                    );
                    tracks::caption(ui, rect, inset, line, italic, &self.prefs);
                }
                if !visible && r.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::None);
                }
                if !live.guest
                    && !busy
                    && !s.ended
                    && !mini
                    && !self.drawer
                    && !self.options
                    && !self.explorer
                    && !self.chat
                    && live.picker.open.is_none()
                {
                    self.skip.overlay(ui, rect, &s, &self.prefs, &send);
                }
                if alpha > 0.0 {
                    use egui::{Align, Layout, Rect, UiBuilder, pos2, vec2};
                    let mut hud = ui.new_child(UiBuilder::new().max_rect(rect));
                    hud.set_opacity(alpha);
                    let accent = hud.visuals().hyperlink_color;
                    if mini {
                        if active.is_none() && !self.loading {
                            match mini_controls(
                                &mut hud, rect, &live.tx, live.guest, &live.name, &s, false,
                            ) {
                                MiniControl::Restore => resize = true,
                                MiniControl::Subtitles => request = Some(Panel::Track(Kind::Sub)),
                                _ => {}
                            }
                        }
                        return;
                    }
                    let pad = (size.x * 0.032).clamp(14., 48.);
                    let x = rect.left() + pad;
                    let right = rect.right() - pad;
                    let bar_y = rect.bottom() - 80.;
                    let row = |y| Rect::from_min_max(pos2(x, y), pos2(right, y + 44.));
                    shade(hud.painter(), rect, rect.top(), 110.);
                    shade(hud.painter(), rect, rect.bottom(), -168.);
                    let mut toggle = false;
                    if self.catalog && active.is_none() && !self.loading {
                        let c = rect.right_center() - vec2(21., 0.);
                        let h = (size.y * 0.24).clamp(76., 162.);
                        let grip = hud
                            .interact(
                                Rect::from_center_size(c, vec2(42., h)),
                                hud.id().with("drawer_handle"),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        hud.painter().add(egui::epaint::EllipseShape::filled(
                            rect.right_center(),
                            vec2(42., h / 2.),
                            hud.visuals().window_fill,
                        ));
                        hud.painter().add(egui::Shape::line(
                            vec![c + vec2(4., -9.), c - vec2(5., 0.), c + vec2(4., 9.)],
                            (
                                3.,
                                if grip.hovered() {
                                    accent
                                } else {
                                    Color32::WHITE
                                },
                            ),
                        ));
                        toggle = grip.on_hover_text("Title details and episodes").clicked();
                    }
                    let mut top = hud.new_child(
                        UiBuilder::new()
                            .max_rect(row(rect.top() + 14.))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    if tool(&mut top, "Back", "Back to title  (Esc)") {
                        exit = true
                    }
                    if !self.kids
                        && (self.catalog || party.active())
                        && tool(&mut top, "Party", "Watch party")
                    {
                        request = Some(Panel::Party);
                    }
                    {
                        let mut corner = hud.new_child(
                            UiBuilder::new()
                                .max_rect(row(rect.top() + 14.))
                                .layout(Layout::right_to_left(Align::Center)),
                        );
                        if self.catalog
                            && tool(
                                &mut corner,
                                if self.fullscreen {
                                    "Windowed"
                                } else {
                                    "Fullscreen"
                                },
                                "Fullscreen (F)",
                            )
                        {
                            full = true;
                        }
                        if tool(
                            &mut corner,
                            "Mini player",
                            "Mini player · Always on top (P)",
                        ) {
                            resize = true;
                        }
                    }
                    if !self.catalog && tool(&mut top, "More options", "Playback settings (G)") {
                        request = Some(Panel::Settings);
                    }
                    let left = top.cursor().left().max(x + 52.) + 8.;
                    let mut caption = hud.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_max(
                                pos2(left, rect.top() + 14.),
                                pos2((right - 110.).max(left), rect.top() + 58.),
                            ))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    caption.add(
                        egui::Label::new(
                            RichText::new(&live.name)
                                .size(20.)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .truncate(),
                    );
                    if s.paused && active.is_none() && !self.loading && size.y > 310. {
                        let bounds = Rect::from_min_max(
                            pos2(x, rect.top() + 84.),
                            pos2(
                                (right - 48.).min(x + 640.),
                                if !s.subtitle_text.is_empty() {
                                    (rect.bottom() - inset - size.y * 0.15).max(rect.top() + 84.)
                                } else {
                                    bar_y - 60.
                                },
                            ),
                        );
                        let mut summary = hud.new_child(
                            UiBuilder::new()
                                .max_rect(bounds)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        summary.set_clip_rect(bounds);
                        egui::Frame::NONE
                            .fill(Color32::from_black_alpha(185))
                            .inner_margin(20)
                            .corner_radius(12.)
                            .show(&mut summary, |ui| {
                                ui.colored_label(accent, "PAUSED");
                                let (name, subtitle, description) = self
                                    .details
                                    .as_ref()
                                    .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
                                    .unwrap_or((&live.name, "", ""));
                                ui.label(
                                    RichText::new(name).size(28.).strong().color(Color32::WHITE),
                                );
                                if !subtitle.is_empty() {
                                    ui.label(
                                        RichText::new(subtitle)
                                            .size(18.)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                }
                                if !description.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(description)
                                                .size(16.)
                                                .color(Color32::WHITE),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                    }
                    if self.prefs.buffer_network_text
                        && let Some(ahead) = s.buffered
                        && !s.ended
                        && (s.network.is_empty() || right - x > 315.)
                    {
                        let label = if ahead < 1. && ahead > 0. {
                            "<1 s".into()
                        } else {
                            format!("{} s", ahead.floor() as u64)
                        };
                        hud.painter().text(
                            pos2(x, bar_y - 21.),
                            egui::Align2::LEFT_CENTER,
                            format!("{label} buffered"),
                            egui::FontId::proportional(13.),
                            Color32::WHITE,
                        );
                    }
                    if self.prefs.buffer_network_text && !s.network.is_empty() {
                        hud.painter().text(
                            pos2(right, bar_y - 21.),
                            egui::Align2::RIGHT_CENTER,
                            &s.network,
                            egui::FontId::proportional(13.),
                            Color32::WHITE,
                        );
                    }
                    let (x, right) = (x + 83., right - 83.);
                    let track = Rect::from_min_max(pos2(x, bar_y - 12.), pos2(right, bar_y + 12.));
                    let seekable = !live.guest && s.duration > 0. && !busy;
                    let seek = hud.interact(
                        track,
                        hud.id().with("seek"),
                        if seekable {
                            egui::Sense::click_and_drag()
                        } else {
                            egui::Sense::hover()
                        },
                    );
                    if seekable {
                        if let Some(pt) = seek.interact_pointer_pos() {
                            let t = seek_time(pt.x, track, s.duration);
                            if seek.dragged() {
                                live.seek = Some(t)
                            }
                            if seek.clicked() || seek.drag_stopped() {
                                send(Cmd::Seek(t));
                                live.seek = None;
                            }
                        }
                        if seek.drag_stopped() {
                            if let Some(t) = live.seek.take() {
                                send(Cmd::Seek(t))
                            }
                        }
                        if seek.hovered() || seek.dragged() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            if let Some(pt) = ctx.pointer_latest_pos() {
                                let t = seek_time(pt.x, track, s.duration);
                                let slot = t as u64 / 10;
                                if right - x >= 156.
                                    && self.prefs.thumbnails
                                    && !self.prefs.low_data
                                    && !s.previews.contains_key(&slot)
                                {
                                    s.hover_slot = Some(
                                        previous_hover
                                            .filter(|(key, _)| *key == slot)
                                            .unwrap_or_else(|| (slot, Instant::now())),
                                    );
                                }
                                if right - x >= 156.
                                    && self.prefs.thumbnails
                                    && let Some(image) = s.previews.get(&(t as u64 / 10))
                                {
                                    let size = image.size_vec2();
                                    let area = Rect::from_center_size(
                                        pos2(
                                            pt.x.clamp(x + 72., right - 72.),
                                            bar_y - 50. - size.y / 2.,
                                        ),
                                        size,
                                    );
                                    egui::Image::new(image)
                                        .corner_radius(5.)
                                        .paint_at(&hud, area);
                                }
                                let tip = Rect::from_center_size(
                                    pos2(pt.x.clamp(x + 44., (right - 44.).max(x + 44.)), bar_y - 30.),
                                    vec2(88., 28.),
                                );
                                crate::motion::time_bubble(&hud, tip, clock(t), seek.dragged());
                            }
                        }
                    }
                    let pos = live.seek.unwrap_or(s.position);
                    for (at, label) in [
                        (x - 43., clock(pos)),
                        (
                            right + 43.,
                            hud::duration(&hud, pos2(right + 43., bar_y), s.duration, pos),
                        ),
                    ] {
                        hud.painter().text(
                            pos2(at, bar_y),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::proportional(15.),
                            Color32::WHITE,
                        );
                    }
                    let progress = if s.duration > 0. {
                        (pos / s.duration).clamp(0., 1.) as f32
                    } else {
                        0.
                    };
                    let knob = pos2(x + track.width() * progress, bar_y);
                    let highlight = seekable && (seek.hovered() || seek.dragged() || seek.has_focus());
                    let emphasis = if crate::presentation::reduced(ctx) {
                        u8::from(highlight) as f32
                    } else {
                        ctx.animate_bool_with_time(seek.id.with("expand"), highlight, 0.12)
                    };
                    let width = 4. + 3. * emphasis;
                    hud.painter().line_segment(
                        [track.left_center(), track.right_center()],
                        (width, Color32::from_white_alpha(85)),
                    );
                    paint_buffer(hud.painter(), track, width, &s);
                    hud.painter()
                        .line_segment([track.left_center(), knob], (width, accent));
                    if seekable {
                        if emphasis > 0. {
                            hud.painter().circle_filled(knob, 8. + emphasis * 7., accent.gamma_multiply(0.23 * emphasis));
                        }
                        hud.painter().circle_filled(knob, width + 2., accent);
                        if emphasis > 0. {
                            hud.painter().circle_filled(knob, 4. * emphasis, Color32::WHITE);
                        }
                    }
                    let bottom = row(bar_y + 12.);
                    let mut left = hud.new_child(
                        UiBuilder::new()
                            .max_rect(bottom)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    left.spacing_mut().item_spacing.x = 2.;
                    if live.guest {
                        left.label("Following host");
                    } else {
                        if tool(
                            &mut left,
                            if s.ended {
                                "Replay"
                            } else if s.paused {
                                "Play"
                            } else {
                                "Pause"
                            },
                            "Play / pause  (Space)",
                        ) && !busy
                        {
                            send(Cmd::Toggle)
                        }
                        if self.next_label.is_some()
                            && !party.active()
                            && tool(&mut left, "Next episode", "Next episode")
                        {
                            self.advance = true;
                        }
                        if size.x >= 650. || !self.catalog {
                            if tool(&mut left, "−10 s", "Back 10 seconds  (←)") && seekable {
                                send(Cmd::Jump(-10.))
                            }
                            if tool(&mut left, "+10 s", "Forward 10 seconds  (→)") && seekable {
                                send(Cmd::Jump(10.))
                            }
                        }
                    }
                    tracks::volume(&mut left, &mut live.volume, s.muted, &send);
                    if size.x > 780. {
                        left.spacing_mut().slider_width = 140.;
                        if left
                            .add(egui::Slider::new(&mut live.volume, 0.0..=100.).show_value(false))
                            .changed()
                        {
                            send(Cmd::Volume(live.volume));
                            if s.muted && live.volume > 0. {
                                send(Cmd::Mute);
                            }
                        }
                    }
                    let mut end = hud.new_child(
                        UiBuilder::new()
                            .max_rect(bottom)
                            .layout(Layout::right_to_left(Align::Center)),
                    );
                    end.spacing_mut().item_spacing.x = 4.;
                    if self.catalog {
                        if tool(&mut end, "More options", "Playback settings (G)") {
                            request = Some(Panel::Settings);
                        }
                        if tool(&mut end, "View sources", "Switch source") {
                            request = Some(Panel::Sources);
                        }
                        toggle |= tool(&mut end, "Episode drawer", "Title details and episodes");
                        if toggle {
                            request = Some(Panel::Details);
                        }
                        if tool(&mut end, "Chat", "Timeline chat") {
                            request = Some(Panel::Chat);
                        }
                    } else if tool(
                        &mut end,
                        if self.fullscreen {
                            "Windowed"
                        } else {
                            "Fullscreen"
                        },
                        "Fullscreen (F)",
                    ) {
                        full = true;
                    }
                    if tool(&mut end, "Subtitles", "Choose subtitles (S)") {
                        request = Some(Panel::Track(Kind::Sub));
                    }
                    if tool(&mut end, "Audio", "Choose audio track (A)") {
                        request = Some(Panel::Track(Kind::Audio));
                    }
                }
            });
        if request.is_some() || self.loading {
            let next = request.filter(|p| !self.loading && Some(*p) != active);
            self.drawer = next == Some(Panel::Details);
            self.season = None;
            self.chat = next == Some(Panel::Chat);
            self.options = next == Some(Panel::Settings);
            self.explorer = next == Some(Panel::Sources);
            party.open = next == Some(Panel::Party);
            live.picker.open = if let Some(Panel::Track(kind)) = next {
                Some(kind)
            } else {
                None
            };
        }
        live.picker.kids = self.kids;
        live.picker
            .show(ctx, &s, &send, !live.guest && s.duration > 0.);
        if let Some((lang, service)) = live.picker.remember.take() {
            self.prefs.sub_language = lang;
            self.prefs.sub_service = service;
        }
        if self.options {
            let close = side_panel(ctx, "settings", "Playback settings", |ui| {
                if panel::settings(
                    ui,
                    &mut self.settings_tab,
                    &mut self.prefs,
                    &mut self.stats,
                    &s,
                    &mut self.skip,
                    live.guest,
                    self.catalog,
                    party.active(),
                    |ui, e| {
                        self.advanced.controls(
                            ui,
                            e,
                            &self.key,
                            &s,
                            self.profile.is_some() && !party.active(),
                            &send,
                        )
                    },
                ) {
                    let mut prefs = self.prefs.clone();
                    if party.active() {
                        prefs.speed = 1.;
                    }
                    send(Cmd::Settings(prefs));
                }
            });
            if close {
                self.options = false;
            }
        }
        if let Some(label) = &self.next_label
            && s.ended
            && !self.loading
            && active.is_none()
            && request.is_none()
            && !party.active()
            && !self.cancelled
        {
            if self.prefs.extras.seamless && self.prefs.autoplay {
                self.advance = true;
                ctx.request_repaint();
            } else {
                let now = ctx.input(|i| i.time);
                let remaining = (*self.countdown.get_or_insert(now + 10.) - now).ceil() as u32;
                let close = side_panel(ctx, "up_next", "Next episode", |ui| {
                    ui.label(label);
                    if self.prefs.autoplay {
                        ui.label(format!("Starting in {remaining} seconds"));
                        if remaining == 0 {
                            self.advance = true;
                        }
                    }
                    if ui.button("Play next").clicked() {
                        self.advance = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.cancelled = true;
                        self.advance = false;
                    }
                });
                if close {
                    self.cancelled = true;
                    self.advance = false;
                }
            }
        }
        drop(s);
        if resize || (mini && (full || exit)) {
            self.toggle_mini(ctx);
            full = false;
        }
        if (full && !exit) || (exit && self.fullscreen) {
            self.set_fullscreen(ctx, !self.fullscreen);
        }
        if exit
            && (self.prefs.browse_mini || self.prefs.quick_resume && self.catalog)
            && !party.active()
            && !self.kids
            && !self.loading
            && self.live.as_ref().is_some_and(|live| {
                live.shared
                    .lock()
                    .is_ok_and(|s| !s.ended && s.error.is_none())
            })
        {
            self.browse = true;
            if let Some(live) = &mut self.live {
                live.visible_until = ctx.input(|i| i.time) + 2.8;
            }
            self.drawer = false;
            self.chat = false;
            self.options = false;
            self.explorer = false;
            return;
        }
        if exit {
            self.drawer = false;
            self.advance = false;
            self.options = false;
            self.stats = false;
            self.chat = false;
            self.next = None;
            self.current.clear();
            self.explorer = false;
            self.live = None
        }
    }
}
impl Player {
    fn lease(&self, url: &str, p: &playback::Playback, party: bool) -> Option<crate::quick::Lease> {
        let profile = self.profile?;
        if p.quick_resume
            && p.disk_resume
            && !self.kids
            && !party
            && is_torrent(url)
            && !self.key.is_empty()
        {
            crate::quick::Lease::new(profile)
        } else {
            crate::quick::clear();
            None
        }
    }
    pub fn can_park(&self) -> bool {
        self.catalog
            && self.live.as_ref().is_some_and(|live| {
                live.shared
                    .lock()
                    .is_ok_and(|s| s.error.is_none() && !s.ended && s.status.is_empty())
            })
    }
    pub fn park(&self, on: bool) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| live.tx.send(Cmd::Park(on)).is_ok())
    }
    pub fn stop_for_shutdown(&mut self) {
        self.next = None;
        self.live = None;
    }
}
fn seek_time(x: f32, track: egui::Rect, duration: f64) -> f64 {
    ((x - track.left()) / track.width()).clamp(0., 1.) as f64 * duration
}
enum MiniControl {
    None,
    Restore,
    Stop,
    Subtitles,
}
fn mini_controls(
    hud: &mut egui::Ui,
    rect: egui::Rect,
    tx: &mpsc::Sender<Cmd>,
    guest: bool,
    name: &str,
    s: &State,
    browsing: bool,
) -> MiniControl {
    use egui::{Align, Layout, Rect, UiBuilder, vec2};
    shade(hud.painter(), rect, rect.top(), 76.);
    if s.duration > 0. && s.buffered.is_some() {
        let track =
            egui::Rect::from_min_max(rect.left_bottom() - vec2(0., 4.), rect.right_bottom());
        hud.painter()
            .rect_filled(track, 0., Color32::from_black_alpha(120));
        paint_buffer(hud.painter(), track, 3., s);
        let end = track.left_center()
            + vec2(
                track.width() * (s.position / s.duration).clamp(0., 1.) as f32,
                0.,
            );
        hud.painter().line_segment(
            [track.left_center(), end],
            (3., hud.visuals().hyperlink_color),
        );
    }
    let mut corner = hud.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                rect.right_top() + vec2(-48., 8.),
                vec2(40., 40.),
            ))
            .layout(Layout::right_to_left(Align::Center)),
    );
    if tool(
        &mut corner,
        "Close mini player",
        if browsing {
            "Stop playback"
        } else {
            "Return to full player (P)"
        },
    ) {
        return if browsing {
            MiniControl::Stop
        } else {
            MiniControl::Restore
        };
    }
    let mut bar = hud.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                rect.min + vec2(8., 6.),
                vec2(rect.width() - 64., 44.),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    bar.spacing_mut().item_spacing.x = 3.;
    if !guest
        && tool(
            &mut bar,
            if s.paused { "Play" } else { "Pause" },
            "Play / pause",
        )
        && s.status.is_empty()
        && !s.buffering
        && s.error.is_none()
    {
        let _ = tx.send(Cmd::Toggle);
    }
    if bar.available_width() >= if browsing { 126. } else { 40. }
        && tool(
            &mut bar,
            if s.muted { "Unmute" } else { "Mute" },
            "Mute / unmute",
        )
    {
        let _ = tx.send(Cmd::Mute);
    }
    if bar.available_width() >= if browsing { 83. } else { 40. }
        && tool(&mut bar, "Subtitles", "Choose subtitles")
    {
        return MiniControl::Subtitles;
    }
    if browsing && tool(&mut bar, "Fullscreen", "Return to full player") {
        return MiniControl::Restore;
    }
    if bar.available_width() > 70. {
        bar.add(
            egui::Label::new(RichText::new(name).color(Color32::WHITE))
                .selectable(false)
                .truncate(),
        );
    }
    MiniControl::None
}
fn tool(ui: &mut egui::Ui, label: &str, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(40., 40.), egui::Sense::click());
    let rect = controls::feedback(ui, &response, rect, 22.);
    let active = response.hovered() || response.has_focus();
    if active {
        ui.painter().circle_filled(
            rect.center(),
            rect.width() / 2.,
            Color32::from_white_alpha(38),
        );
    }
    controls::icon(
        ui.painter(),
        rect.center(),
        label,
        if active {
            ui.visuals().hyperlink_color
        } else {
            Color32::WHITE
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint)
        .clicked()
}
fn shade(p: &egui::Painter, r: egui::Rect, y: f32, height: f32) {
    let mut mesh = egui::Mesh::default();
    for (dy, opacity) in [(0., 215), (0.48, 105), (1., 0)] {
        for x in [r.left(), r.right()] {
            mesh.colored_vertex(
                egui::pos2(x, y + height * dy),
                Color32::from_black_alpha(opacity),
            );
        }
    }
    for i in [0, 2] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 2, i + 3);
    }
    p.add(mesh);
}
#[test]
#[ignore = "requires ffmpeg and libmpv"]
fn switch_resumes_playback() {
    let dir = tempfile::tempdir().unwrap();
    let mut files = vec![];
    for color in ["blue", "red"] {
        let path = dir.path().join(format!("{color}.mkv"));
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("color=c={color}:s=320x180:r=24:d=30"),
                    "-c:v",
                    "mpeg4"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        files.push(path.to_string_lossy().into_owned());
    }
    // Exercise the normal HTTP failure and selection path without depending on an add-on.
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    let bad = format!("{base}/missing.mkv");
    let good = format!("{base}/movie.mkv");
    let body = std::fs::read(&files[0]).unwrap();
    server.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let quit = stop.clone();
    let server_thread = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let deadline = Instant::now() + Duration::from_secs(30);
        while !quit.load(Ordering::Relaxed) && Instant::now() < deadline {
            let Ok((mut client, _)) = server.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            // Accepted Windows sockets can inherit the listener's nonblocking mode.
            client.set_nonblocking(false).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut req = [0u8; 4096];
            let mut n = 0;
            while n < req.len() && !req[..n].windows(4).any(|s| s == b"\r\n\r\n") {
                let Ok(read) = client.read(&mut req[n..]) else {
                    break;
                };
                if read == 0 {
                    break;
                }
                n += read;
            }
            let request = String::from_utf8_lossy(&req[..n]);
            if request.starts_with("GET /movie.mkv ") {
                let from = request
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("Range: bytes=")?
                            .split('-')
                            .next()?
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap_or(0)
                    .min(body.len());
                let _ = write!(
                    client,
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: video/x-matroska\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    from,
                    body.len() - 1,
                    body.len(),
                    body.len() - from
                );
                let _ = client.write_all(&body[from..]);
            } else {
                let _ = client.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });
    let frame = preview_frame(&files[0], 2, || false).unwrap();
    assert!(frame.pixels[41 * 144 + 72].b() > 160);
    let ctx = egui::Context::default();
    let mut player = Player::default();
    player.start(
        &ctx,
        bad.clone(),
        "test".into(),
        ("tt12", ""),
        &{
            let mut p = playback::Playback::default();
            p.extras.retry_once = true;
            p
        },
        None,
    );
    let wait = |player: &Player, ready: fn(&State) -> bool| {
        let live = player.live.as_ref().unwrap();
        for _ in 0..300 {
            {
                let mut s = live.shared.lock().unwrap();
                assert!(s.error.is_none(), "{:?}", s.error);
                if s.status.is_empty() && ready(&s) {
                    return;
                }
                s.image.take();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let s = live.shared.lock().unwrap();
        panic!("time {} paused {} muted {}", s.position, s.paused, s.muted);
    };
    for _ in 0..300 {
        if player.retry_candidates(&ctx).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(player.retry_candidates(&ctx).is_some());
    assert!(player.retried);
    assert_eq!(player.tried.len(), 1);
    let mut jobs = [(
        "Loopback".to_string(),
        Job {
            _interest: None,
            rx: mpsc::channel().1,
            result: Some(Ok(
                serde_json::json!({"streams":[{"url":bad},{"url":good}]}),
            )),
        },
    )];
    let choice = crate::sources::Filter::default()
        .best(
            &mut jobs,
            false,
            "",
            None,
            Some(false),
            player.retry_candidates(&ctx).unwrap(),
        )
        .unwrap();
    assert_eq!(choice.url, good);
    player.switch(&ctx, choice.url);
    assert!(!player.retried);
    wait(&player, |s| s.duration > 0.);
    let tx = &player.live.as_ref().unwrap().tx;
    for cmd in [Cmd::Toggle, Cmd::Mute, Cmd::Seek(8.)] {
        tx.send(cmd).unwrap();
    }
    wait(&player, |s| {
        s.paused && s.muted && (s.position - 8.).abs() < 0.3
    });
    player.switch(&ctx, files[1].clone());
    wait(&player, |s| {
        s.paused
            && s.muted
            && (s.position - 8.).abs() < 0.3
            && s.image
                .as_ref()
                .is_some_and(|i| i.pixels[270 * 960 + 480].r() > 170)
    });
    stop.store(true, Ordering::Relaxed);
    server_thread.join().unwrap();
}
#[test]
fn fullscreen_from_maximized_survives_mini() {
    use egui::ViewportCommand as Command;
    let ctx = egui::Context::default();
    let mut player = Player::default();
    let mut transition = |mode| {
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .maximized = Some(mode == 0);
        let out = ctx.run(input, |ctx| match mode {
            0 => player.set_fullscreen(ctx, true),
            1 | 2 => player.toggle_mini(ctx),
            _ => player.set_fullscreen(ctx, false),
        });
        out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone()
    };
    let enter = transition(0);
    assert!(
        enter
            .windows(2)
            .any(|w| w == [Command::Maximized(false), Command::Fullscreen(true)])
    );
    assert!(transition(1).contains(&Command::Fullscreen(false)));
    let restore = transition(2);
    assert!(restore.contains(&Command::Fullscreen(true)));
    assert!(!restore.contains(&Command::Maximized(true)));
    assert!(transition(3).contains(&Command::Maximized(true)));
}
#[test]
fn mini_window_restores_geometry_and_level() {
    use egui::{ViewportCommand as Command, WindowLevel, vec2};
    let ctx = egui::Context::default();
    let mut player = Player::default();
    let mut toggle = |size| {
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| player.toggle_mini(ctx),
        );
        out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone()
    };
    let original = vec2(1280., 800.);
    let enter = toggle(original);
    assert!(
        enter
            .iter()
            .any(|c| matches!(c, Command::WindowLevel(WindowLevel::AlwaysOnTop)))
    );
    assert!(enter.iter().any(|c| matches!(c, Command::Resizable(true))));
    let leave = toggle(vec2(400., 300.));
    assert!(
        leave
            .iter()
            .any(|c| matches!(c, Command::WindowLevel(WindowLevel::Normal)))
    );
    assert!(
        leave
            .iter()
            .any(|c| matches!(c,Command::InnerSize(s) if *s==original))
    );
    assert!(!player.mini());
}
#[test]
fn failover_stops_when_paused_or_out_of_attempts() {
    let ctx = egui::Context::default();
    let mut player = Player::default();
    player.catalog = true;
    player.tried.push(1);
    let shared = Arc::new(Mutex::new(State {
        buffering: true,
        ..Default::default()
    }));
    player.live = Some(Live {
        picker: Default::default(),
        tx: mpsc::channel().0,
        shared: shared.clone(),
        cancel: Arc::default(),
        texture: None,
        name: "Test".into(),
        volume: 100.,
        seek: None,
        guest: false,
        size: [640, 360],
        visible_until: 0.,
    });
    assert!(player.retry_candidates(&ctx).is_none());
    player.stalled = Some(Instant::now() - Duration::from_secs(16));
    assert_eq!(player.retry_candidates(&ctx), Some([1].as_slice()));
    shared.lock().unwrap().paused = true;
    assert!(player.retry_candidates(&ctx).is_none());
    shared.lock().unwrap().error = Some("Source failed".into());
    assert!(player.retry_candidates(&ctx).is_some());
    player.prefs.failover = false;
    assert!(player.retry_candidates(&ctx).is_none());
    player.prefs.failover = true;
    player.tried.extend([2, 3]);
    assert!(player.retry_candidates(&ctx).is_none());
}
#[test]
fn compact_overlay_routes_clicks() {
    use egui::{Event, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    let (tx, rx) = mpsc::channel();
    let mut player = Player::default();
    player.live = Some(Live {
        picker: Default::default(),
        tx,
        shared: Arc::new(Mutex::new(State {
            duration: 120.,
            paused: true,
            ..Default::default()
        })),
        cancel: Arc::default(),
        texture: None,
        name: "Long movie title ".repeat(20),
        volume: 100.,
        seek: None,
        guest: false,
        size: [536, 420],
        visible_until: 3.,
    });
    let mut party = party::Party::default();
    let _ = ctx.run(Default::default(), |ctx| player.toggle_mini(ctx));
    let pos = pos2(512., 28.);
    for events in [
        vec![],
        vec![Event::PointerMoved(pos)],
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    ] {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_max(pos2(0., 0.), pos2(540., 420.))),
                events,
                ..Default::default()
            },
            |ctx| player.show(ctx, &mut party),
        );
        assert!(
            !out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
        );
    }
    assert!(!player.mini() && player.active());
    assert!(rx.try_recv().is_err());
    player.details = Some((
        "Test series".into(),
        "S1 E1 · Pilot".into(),
        "The episode synopsis".into(),
    ));
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_max(pos2(0., 0.), pos2(540., 420.))),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| player.show(ctx, &mut party))
    };
    let output = frame(vec![]);
    let labels = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.text(), t.pos.x)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        labels
            .iter()
            .any(|(name, x)| name.starts_with("Long movie") && *x >= 68.),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|(name, _)| *name == "The episode synopsis"),
        "{labels:?}"
    );
    let mut click = |pos| {
        frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
    };
    click(pos2(270., 340.));
    assert!(matches!(rx.try_recv(),Ok(Cmd::Seek(x)) if (x-60.).abs()<0.1));
    click(pos2(38., 374.));
    assert!(matches!(rx.try_recv(), Ok(Cmd::Toggle)));
    click(pos2(164., 374.));
    assert!(matches!(rx.try_recv(), Ok(Cmd::Mute)));
    click(pos2(459., 374.));
    assert!(player.live.as_ref().unwrap().picker.open == Some(Kind::Sub));
    assert!(rx.try_recv().is_err());
    player.live.as_mut().unwrap().picker.open = None;
    player.catalog = true;
    player.key = "tt1234567:1:1".into();
    let meta = serde_json::json!({"id":"tt1234567","type":"series","name":"Test","videos":[
        {"id":"tt1234567:1:1","season":1,"episode":1,"name":"First"},
        {"id":"tt1234567:1:2","season":1,"episode":2,"name":"Second"}
    ]});
    let mut art = crate::posters::Posters::default();
    let library = crate::library::Library::default();
    let mut pick = None;
    let mut click_drawer = |pos| {
        for events in [
            vec![],
            vec![Event::PointerMoved(pos)],
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        ] {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_max(pos2(0., 0.), pos2(540., 420.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    player.show(ctx, &mut party);
                    if player.drawer {
                        pick = library.drawer(ctx, &mut art, &meta, &mut player, true);
                    }
                },
            );
        }
        player.drawer
    };
    assert!(click_drawer(pos2(519., 210.)));
    assert!(!click_drawer(pos2(415., 374.)));
    assert!(click_drawer(pos2(415., 374.)));
    assert!(click_drawer(pos2(165., 244.)));
    assert_eq!(pick.as_deref(), Some("tt1234567:1:2"));
    assert!(rx.try_recv().is_err());
    player.drawer = false;
    let back = || RawInput {
        events: vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let _ = ctx.run(back(), |ctx| player.show(ctx, &mut party));
    assert!(player.browse && player.active());
    player.browse = false;
    {
        let mut s = player.live.as_ref().unwrap().shared.lock().unwrap();
        s.overlay_italic = Some(false);
        s.subtitle_text = "Test caption".into();
    }
    for _ in 0..2 {
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(matches!(player.browse_view(ctx), BrowseAction::Stay));
        });
    }
    assert_eq!(player.live.as_ref().unwrap().size, [640, 360]);
    player.prefs.browse_mini = false;
    player.catalog = true;
    assert!(player.can_park());
    assert!(player.park(true));
    assert!(rx.try_iter().any(|cmd| matches!(cmd, Cmd::Park(true))));
    assert!(player.park(false));
    assert!(matches!(rx.try_recv(), Ok(Cmd::Park(false))));
    player.prefs.quick_resume = false;
    let _ = ctx.run(back(), |ctx| player.show(ctx, &mut party));
    assert!(!player.active() && !player.browse);
}
#[test]
fn timeline_clamps_drag() {
    let rect = egui::Rect::from_min_size(egui::pos2(20., 50.), egui::vec2(400., 24.));
    assert_eq!(seek_time(-5., rect, 90.), 0.);
    assert_eq!(seek_time(220., rect, 90.), 45.);
    assert_eq!(seek_time(500., rect, 90.), 90.);
}
pub fn clock(t: f64) -> String {
    let n = t as u64;
    format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
}

fn store_preview(ctx: &egui::Context, shared: &Mutex<State>, slot: u64, image: egui::ColorImage) {
    let texture = ctx.load_texture("seek preview", image, egui::TextureOptions::LINEAR);
    let mut state = shared.lock().unwrap();
    if state.previews.len() >= 180 && !state.previews.contains_key(&slot) {
        let first = *state.previews.first_key_value().unwrap().0;
        let last = *state.previews.last_key_value().unwrap().0;
        if slot.abs_diff(first) > slot.abs_diff(last) {
            state.previews.pop_first();
        } else {
            state.previews.pop_last();
        }
    }
    state.previews.insert(slot, texture);
}

// A separate, paused decoder keeps probe seeks off the playback engine.
pub(crate) fn preview_frame(
    source: &str,
    slot: u64,
    cancelled: impl Fn() -> bool,
) -> Result<egui::ColorImage, String> {
    let dir = crate::storage::temporary().map_err(|_| "Cannot create preview directory")?;
    let script = dir.path().join("preview.lua");
    std::fs::write(&script, "").map_err(|_| "Cannot create preview script")?;
    let mut engine = Engine::new(&script, true)?;
    let at = (slot * 10) as f64;
    for (key, value) in [
        ("aid", "no"),
        ("sid", "no"),
        ("network-timeout", "4"),
        ("demuxer-readahead-secs", "0"),
        ("cache", "no"),
        ("start", &at.to_string()),
    ] {
        engine.command(&["set", key, value])?;
    }
    engine.command(&["loadfile", source, "replace"])?;
    let start = Instant::now();
    let mut loaded = false;
    while !cancelled() && start.elapsed() < Duration::from_secs(6) {
        engine.poll(&mut loaded)?;
        if loaded
            && !engine.flag(c"seeking")
            && (engine.number(c"time-pos") - at).abs() < 2.
            && engine.string("video-params/w").parse::<u32>().unwrap_or(0) > 0
        {
            if let Some(frame) = engine.frame([144, 82]) {
                return Ok(frame);
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    Err("Preview unavailable".into())
}

fn buffer_ahead(position: f64, duration: f64, cache: Option<f64>) -> Option<f64> {
    let seconds = cache.filter(|v| v.is_finite() && *v >= 0.)?;
    if !position.is_finite() || position < 0. {
        return None;
    }
    Some(if duration.is_finite() && duration > 0. {
        seconds.min((duration - position).max(0.))
    } else {
        seconds
    })
}
fn paint_buffer(p: &egui::Painter, track: egui::Rect, width: f32, s: &State) {
    if let Some(ahead) = s.buffered
        && ahead > 0.
        && s.duration > 0.
        && !s.ended
    {
        let point = |time: f64| {
            track.left_center()
                + egui::vec2(track.width() * (time / s.duration).clamp(0., 1.) as f32, 0.)
        };
        p.line_segment(
            [point(s.position), point(s.position + ahead)],
            (width, Color32::from_white_alpha(205)),
        );
    }
}
#[test]
fn buffer_only_counts_available_time_ahead() {
    assert_eq!(buffer_ahead(20., 90., Some(12.)), Some(12.));
    assert_eq!(buffer_ahead(87., 90., Some(12.)), Some(3.));
    assert_eq!(buffer_ahead(90., 90., Some(12.)), Some(0.));
    assert_eq!(buffer_ahead(10., 0., Some(2.)), Some(2.));
    for value in [None, Some(-1.), Some(f64::NAN)] {
        assert_eq!(buffer_ahead(10., 90., value), None);
    }
}
fn buffer_target(
    base: u32,
    current: u32,
    stalled: bool,
    previous: bool,
    stable: Option<Duration>,
) -> u32 {
    if stalled && !previous {
        (current + 10).min(90)
    } else if !stalled && stable.is_some_and(|d| d.as_secs() >= 60) {
        current.saturating_sub(5).max(base)
    } else {
        current
    }
}
#[test]
fn buffer_recovers_after_stable_playback() {
    let mut seconds = 20;
    for _ in 0..10 {
        seconds = buffer_target(20, seconds, true, false, None);
        assert_eq!(buffer_target(20, seconds, true, true, None), seconds);
    }
    assert_eq!(seconds, 90);
    assert_eq!(
        buffer_target(20, seconds, false, false, Some(Duration::from_secs(59))),
        90
    );
    for _ in 0..20 {
        seconds = buffer_target(20, seconds, false, false, Some(Duration::from_secs(60)));
    }
    assert_eq!(seconds, 20);
}

fn caption_spacing(height: f32, controls: bool) -> (f32, u8) {
    let normal = height * 0.06;
    if !controls {
        return (normal, 0);
    }
    let inset = normal.max(124_f32.min(height * 0.5));
    (
        inset,
        ((inset - normal * 0.5) * 100. / height.max(1.))
            .ceil()
            .clamp(0., 50.) as u8,
    )
}
#[test]
fn caption_clears_player_bar() {
    for h in [320., 480., 720., 1080., 1440.] {
        let (bottom, lift) = caption_spacing(h, true);
        assert!(bottom >= 120. && lift > 0);
        assert_eq!(caption_spacing(h, false), (h * 0.06, 0));
    }
}

pub enum BrowseAction {
    Stay,
    Restore,
    Stop,
}
impl Player {
    pub fn apply_browse_preferences(
        &mut self,
        p: &playback::Playback,
        providers: &[(String, String)],
    ) {
        if let Some(live) = &mut self.live
            && live.picker.providers != providers
        {
            self.subtitles = providers.to_vec();
            live.picker.replace_services(providers, p);
        }
        if let Some(live) = &self.live {
            let _ = live.tx.send(Cmd::Settings(p.clone()));
        }
        self.prefs = p.clone();
    }
    pub fn browse_view(&mut self, ctx: &egui::Context) -> BrowseAction {
        let Some(live) = self.live.as_mut() else {
            return BrowseAction::Stop;
        };
        let image = {
            let mut s = live.shared.lock().unwrap();
            if s.ended {
                return BrowseAction::Stop;
            }
            if s.subtitle_lift != 0 {
                s.subtitle_lift = 0;
                let _ = live.tx.send(Cmd::SubtitlePosition(100));
            }
            s.image.take()
        };
        if let Some(frame) = image {
            if let Some(t) = &mut live.texture {
                t.set(frame, egui::TextureOptions::LINEAR)
            } else {
                live.texture = Some(ctx.load_texture("mini", frame, egui::TextureOptions::LINEAR));
            }
        }
        if live.size != [640, 360] {
            live.size = [640, 360];
            let _ = live.tx.send(Cmd::Resize(live.size));
        }
        let bounds = ctx.screen_rect();
        let w = (bounds.width() - 40.)
            .min((bounds.height() - 100.) * 16. / 9.)
            .clamp(160., 352.);
        let mut action = BrowseAction::Stay;
        egui::Area::new(egui::Id::new("browse_video"))
            .order(egui::Order::Foreground)
            .movable(true)
            .default_pos(bounds.right_bottom() - egui::vec2(w + 36., w * 9. / 16. + 120.))
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(egui::Color32::BLACK).show(ui, |ui| {
                    ui.set_width(w);
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(w, w * 9. / 16.), egui::Sense::click());
                    if let Some(tex) = &live.texture {
                        egui::Image::new(tex).paint_at(ui, rect);
                    }
                    let s = live.shared.lock().unwrap();
                    if let Some(italic) = s.overlay_italic {
                        tracks::caption(
                            ui,
                            rect,
                            rect.height() * 0.06,
                            &s.subtitle_text,
                            italic,
                            &self.prefs,
                        );
                    }
                    if response.double_clicked() {
                        action = BrowseAction::Restore;
                    }
                    let visible = ui.rect_contains_pointer(rect)
                        || s.paused
                        || s.error.is_some()
                        || ctx.input(|i| i.time) < live.visible_until;
                    let alpha = ctx.animate_bool_with_time(ui.id().with("mini_bar"), visible, 0.18);
                    if alpha > 0. && live.picker.open.is_none() {
                        let mut hud = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        hud.set_opacity(alpha);
                        match mini_controls(
                            &mut hud, rect, &live.tx, live.guest, &live.name, &s, true,
                        ) {
                            MiniControl::Stop => action = BrowseAction::Stop,
                            MiniControl::Restore => action = BrowseAction::Restore,
                            MiniControl::Subtitles => live.picker.open = Some(Kind::Sub),
                            MiniControl::None => {}
                        }
                    }
                });
            });
        let s = live.shared.lock().unwrap();
        live.picker.show(
            ctx,
            &s,
            &|cmd| {
                let _ = live.tx.send(cmd);
            },
            s.duration > 0.,
        );
        if let Some((lang, service)) = live.picker.remember.take() {
            self.prefs.sub_language = lang;
            self.prefs.sub_service = service;
        }
        action
    }
}

#[test]
#[ignore = "requires libmpv"]
fn prepared_episode_handoff() {
    let path = std::env::temp_dir().join(format!("cielata-preview-{}.y4m", std::process::id()));
    let mut data = b"YUV4MPEG2 W64 H48 F24:1 Ip A1:1 C420jpeg\n".to_vec();
    for _ in 0..96 {
        data.extend_from_slice(b"FRAME\n");
        data.extend_from_slice(&[128; 4608]);
    }
    std::fs::write(&path, data).unwrap();
    let ctx = egui::Context::default();
    let mut player = Player::default();
    let mut next = player.prepare();
    next.start(
        &ctx,
        path.to_string_lossy().into_owned(),
        "Next".into(),
        ("tt1234567", "tt1234567:1:2"),
        &Default::default(),
        None,
    );
    for _ in 0..100 {
        if next.ready() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let ready = next.ready() && next.live.as_ref().unwrap().shared.lock().unwrap().muted;
    {
        let s = next.live.as_ref().unwrap().shared.lock().unwrap();
        eprintln!(
            "ready {ready}, status {} error {:?} paused {} muted {}",
            s.status, s.error, s.paused, s.muted
        );
    }
    player.promote(next, &ctx);
    for _ in 0..100 {
        if player.progress().is_some_and(|p| p.0 > 0.1) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let advanced = player.progress().is_some_and(|p| p.0 > 0.1);
    player.stop_for_shutdown();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let _ = std::fs::remove_file(path);
    assert!(ready && advanced);
}

// mpv composites bitmap and styled subtitles into the frame before texture scaling.
fn render_dimensions(size: egui::Vec2, density: f32, native: bool) -> [usize; 2] {
    let (physical, limit) = if native {
        (size * density, 1080.)
    } else {
        (size, 720.)
    };
    let factor = (limit * 16. / 9. / physical.x)
        .min(limit / physical.y)
        .min(1.);
    [
        ((physical.x * factor).round() as usize / 8 * 8).max(8),
        ((physical.y * factor).round() as usize / 2 * 2).max(2),
    ]
}

#[test]
fn native_caption_resolution() {
    let hd = egui::vec2(1280., 720.);
    assert_eq!(render_dimensions(hd, 1.5, true), [1920, 1080]);
    assert_eq!(render_dimensions(hd, 3., true), [1920, 1080]);
    assert_eq!(render_dimensions(hd, 1.5, false), [1280, 720]);
    assert_eq!(render_dimensions(hd / 4., 1., true), [320, 180]);
}

mod advanced;

#[test]
fn saved_mini_geometry_and_bookmarks() {
    let mut p = Player::default();
    let e = &mut p.prefs.extras;
    e.remember_window = true;
    e.window = Some([32., 48., 640., 360.]);
    e.bookmarks = true;
    e.marks
        .insert("tt42:1:2".into(), vec![(23, "Scene".into())]);
    p.prefs = serde_json::from_str(&serde_json::to_string(&p.prefs).unwrap()).unwrap();
    assert_eq!(p.prefs.extras.marks["tt42:1:2"][0].0, 23);
    assert!(Player::default().prefs.extras.marks.is_empty());
    let ctx = egui::Context::default();
    let out = ctx.run(Default::default(), |ctx| p.toggle_mini(ctx));
    let cmds = &out.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(cmds.contains(&egui::ViewportCommand::InnerSize(egui::vec2(640., 360.))));
    assert!(cmds.contains(&egui::ViewportCommand::OuterPosition(egui::pos2(32., 48.))));
}
