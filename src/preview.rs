use super::{Value, engine::Engine, field};
use eframe::egui::*;
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

pub fn description(m: &Value) -> &str {
    ["description", "overview", "synopsis", "plot"]
        .into_iter()
        .map(|key| field(m, key).trim())
        .find(|s| !s.is_empty())
        .unwrap_or("")
}

fn remember_summary(ctx: &Context, kind: &str, id: &str, summary: &str) {
    let key = Id::new(("preview_summary", kind, id));
    let text = if summary.is_empty() {
        "Synopsis unavailable."
    } else {
        summary
    };
    ctx.data_mut(|d| d.insert_temp(key, (Instant::now(), text.to_owned())));
    ctx.request_repaint();
}

pub fn summary(ctx: &Context, m: &Value, hover: bool) -> String {
    let text = description(m);
    if !text.is_empty() {
        return text.into();
    }
    let id = field(m, "id");
    if !id
        .strip_prefix("tt")
        .is_some_and(|n| !n.is_empty() && n.len() <= 12 && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return "Synopsis unavailable.".into();
    }
    let kind = if m["type"] == "series" {
        "series"
    } else {
        "movie"
    };
    let key = Id::new(("preview_summary", kind, id));
    if let Some((time, text)) = ctx.data(|d| d.get_temp::<(Instant, String)>(key))
        && time.elapsed() < Duration::from_secs(300)
    {
        return text;
    }
    if !crate::cinemeta(ctx) {
        return "Synopsis unavailable.".into();
    }
    let loading = "Loading synopsis…";
    let mut sources = Sources::default();
    sources.read(m, Quality::Poster);
    // The hover player already requests full metadata when it needs trailer URLs.
    if !hover || !sources.direct.is_empty() || !sources.youtube.is_empty() {
        ctx.data_mut(|d| d.insert_temp(key, (Instant::now(), loading.to_owned())));
        let ctx = ctx.clone();
        let id = id.to_owned();
        std::thread::spawn(move || {
            let meta = Sources::lookup(&id, kind, Quality::Poster);
            remember_summary(&ctx, kind, &id, &meta.description);
        });
    }
    loading.into()
}

#[test]
fn series_preview_synopsis() {
    let ctx = Context::default();
    let mut m = serde_json::json!({"type":"series","id":"tt42","description":" ","overview":"Series overview"});
    assert_eq!(summary(&ctx, &m, true), "Series overview");
    m["overview"] = Value::Null;
    remember_summary(&ctx, "series", "tt42", "Full show description");
    assert_eq!(summary(&ctx, &m, true), "Full show description");
}

#[derive(Default)]
pub struct Preview {
    pub disabled: bool,
    id: String,
    quality: Quality,
    seen: bool,
    frames: Option<Receiver<Event>>,
    texture: Option<TextureHandle>,
    stop: Option<mpsc::Sender<()>>,
    embed: Option<Vec<String>>,
    positioned: Option<(Rect, f32)>,
    previous: bool,
    notices: Option<Receiver<String>>,
    ready: bool,
    child_hover: bool,
    paused: std::sync::Arc<std::sync::atomic::AtomicBool>,
    applied_pause: Option<bool>,
    bounds: Option<Rect>,
    view: Option<wry::WebView>,
    page_loaded: bool,
    generation: u64,
    started: bool,
    pub revealing: bool,
    failed: bool,
}
enum Event {
    Frame(ColorImage),
    Embed(Vec<String>),
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Quality {
    #[default]
    Poster,
    Banner,
}
impl Quality {
    fn size(self) -> [usize; 2] {
        match self {
            Self::Poster => [320, 180],
            Self::Banner => [960, 540],
        }
    }
}
#[derive(Default, Clone)]
struct Sources {
    description: String,
    direct: Vec<String>,
    youtube: Vec<String>,
}
impl Sources {
    fn lookup(id: &str, kind: &str, quality: Quality) -> Self {
        use std::sync::{Mutex, OnceLock};
        type Cache = Vec<(String, Instant, Sources)>;
        static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        let key = format!("{kind}/{id}/{}", quality.size()[0]);
        if let Some((_, _, data)) = cache
            .lock()
            .unwrap()
            .iter()
            .find(|(k, t, _)| k == &key && t.elapsed() < Duration::from_secs(300))
        {
            return data.clone();
        }
        let mut sources = Self::default();
        if let Ok(data) = super::fetch(&format!(
            "https://v3-cinemeta.strem.io/meta/{kind}/{id}.json"
        )) {
            sources.read(&data["meta"], quality);
            let mut entries = cache.lock().unwrap();
            entries.retain(|(_, t, _)| t.elapsed() < Duration::from_secs(300));
            if entries.len() >= 32 {
                entries.remove(0);
            }
            entries.push((key, Instant::now(), sources.clone()));
        }
        sources
    }
    fn read(&mut self, m: &Value, quality: Quality) {
        self.description = description(m).to_owned();
        for key in ["trailerStreams", "trailers"] {
            for t in m[key].as_array().into_iter().flatten() {
                for value in [
                    field(t, "url"),
                    field(t, "source"),
                    field(t, "ytId"),
                    t.as_str().unwrap_or(""),
                ] {
                    if value.is_empty() {
                        continue;
                    }
                    if value.len() == 11
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    {
                        if !self.youtube.iter().any(|s| s == value) {
                            self.youtube.push(value.into());
                        }
                    } else if let Ok(u) = url::Url::parse(value)
                        && u.scheme() == "https"
                        && u.username().is_empty()
                        && u.password().is_none()
                    {
                        let path = u.path().to_ascii_lowercase();
                        if [".mp4", ".m3u8", ".webm"]
                            .iter()
                            .any(|ext| path.ends_with(ext))
                            && !self.direct.iter().any(|s| s == value)
                        {
                            self.direct.push(value.into());
                        }
                    }
                }
            }
        }
        self.direct.sort_by_key(|link| {
            let target = if quality == Quality::Poster { 240 } else { 720 };
            [144i32, 240, 360, 480, 720, 1080, 2160]
                .into_iter()
                .find(|h| link.contains(&format!("{h}p")))
                .map_or(600, |h| (h - target).abs())
        });
    }
}
impl Preview {
    pub fn is_paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::Relaxed)
    }
    // Retain the empty native host between cards, never the previous media.
    fn release_clip(&mut self) {
        if self.started
            && let Some(view) = &self.view
        {
            let _ = view.set_visible(false);
            let _ = view.evaluate_script("change([],0)");
        }
        *self = Self {
            view: self.view.take(),
            notices: self.notices.take(),
            page_loaded: self.page_loaded,
            generation: self.generation.wrapping_add(1),
            ..Default::default()
        };
    }
    pub fn tick(&mut self) {
        self.revealing = false;
        self.previous = self.seen;
        self.seen = false;
    }
    #[cfg(test)]
    pub fn active_last_frame(&self) -> bool {
        self.previous || self.seen
    }
    pub fn over_child(&self, ui: &Ui, rect: Rect) -> bool {
        if !self.ready
            || !self.bounds.is_some_and(|bounds| bounds.intersects(rect))
            || ui.input(|i| i.pointer.hover_pos().is_some())
        {
            return false;
        }
        // Native child windows receive mouse events instead of the parent.
        #[cfg(windows)]
        {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn GetCursorPos(point: *mut [i32; 2]) -> i32;
            }
            let mut point = [0i32; 2];
            // SAFETY: POINT is two consecutive LONGs and the buffer lives through the call.
            if unsafe { GetCursorPos(&mut point) } == 0 {
                return false;
            }
            let scale = ui.ctx().pixels_per_point();
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            return ui.input(|i| {
                i.viewport().inner_rect.is_some_and(|window| {
                    let local = pos2(point[0] as f32 / scale, point[1] as f32 / scale)
                        - window.min.to_vec2();
                    rect.contains(local)
                })
            });
        }
        #[cfg(not(windows))]
        {
            self.child_hover && ui.input(|i| i.focused)
        }
    }
    pub fn show(&mut self, ui: &Ui, rect: Rect, m: &Value, quality: Quality) {
        if self.disabled {
            return;
        }
        let id = field(m, "id");
        if id.is_empty() {
            return;
        }
        if self.id != id || self.quality != quality {
            self.release_clip();
            self.id = id.into();
            self.quality = quality;
            let (tx, rx) = mpsc::sync_channel(1);
            let (stop, cancel) = mpsc::channel();
            self.stop = Some(stop);
            self.frames = Some(rx);
            let ctx = ui.ctx().clone();
            let paused = self.paused.clone();
            let mut sources = Sources::default();
            sources.read(m, quality);
            let kind = if m["type"] == "series" {
                "series"
            } else {
                "movie"
            };
            let id = id.to_owned();
            std::thread::spawn(move || {
                let stopped = || cancel.try_recv() != Err(mpsc::TryRecvError::Empty);
                if crate::cinemeta(&ctx)
                    && sources.direct.is_empty()
                    && sources.youtube.is_empty()
                    && id.strip_prefix("tt").is_some_and(|n| {
                        !n.is_empty() && n.len() <= 12 && n.bytes().all(|b| b.is_ascii_digit())
                    })
                {
                    sources = Sources::lookup(&id, kind, quality);
                    if quality == Quality::Poster {
                        remember_summary(&ctx, kind, &id, &sources.description);
                    }
                }
                for url in sources.direct.iter().take(2) {
                    if stopped() {
                        return;
                    }
                    let shown = std::cell::Cell::new(false);
                    let _ = render(url, quality, &paused, &stopped, &|img| {
                        shown.set(true);
                        if tx.try_send(Event::Frame(img)).is_ok() {
                            ctx.request_repaint();
                        }
                        !stopped()
                    });
                    if shown.get() {
                        drop(tx);
                        ctx.request_repaint();
                        return;
                    }
                }
                if !stopped() && !sources.youtube.is_empty() {
                    sources.youtube.truncate(4);
                    let _ = tx.send(Event::Embed(sources.youtube));
                }
                drop(tx);
                ctx.request_repaint();
            });
        }
        self.seen = true;
        if let Some(rx) = &self.frames {
            match rx.try_recv() {
                Ok(Event::Frame(img)) => {
                    if let Some(t) = &mut self.texture {
                        t.set(img, TextureOptions::LINEAR)
                    } else {
                        self.texture = Some(ui.ctx().load_texture(
                            "trailer",
                            img,
                            TextureOptions::LINEAR,
                        ))
                    }
                }
                Ok(Event::Embed(id)) => {
                    self.embed = Some(id);
                    self.frames = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.frames = None;
                    self.failed = true;
                }
                _ => {}
            }
        }
        if let Some(tex) = &self.texture {
            if quality == Quality::Banner || rect.aspect_ratio() > 1.78 {
                let ratio = rect.aspect_ratio() / (16. / 9.);
                let uv = Rect::from_center_size(
                    pos2(0.5, 0.5),
                    vec2(ratio.min(1.), (1. / ratio).min(1.)),
                );
                Image::new(tex).uv(uv).corner_radius(5.).paint_at(ui, rect);
                return;
            }
            let w = rect.width().min(rect.height() * 16. / 9.);
            ui.painter().rect_filled(rect, 5., Color32::BLACK);
            Image::new(tex).corner_radius(5.).paint_at(
                ui,
                Rect::from_center_size(rect.center(), vec2(w, w * 9. / 16.)),
            );
        } else if self.embed.is_some() {
            self.bounds = placement(rect, ui.clip_rect());
        }
    }
    // WebView operations must stay on the window thread. Keep the current
    // instance intact through wheel events instead of rebuilding it per frame.
    pub fn suspend(&mut self) {
        if let Some(view) = &self.view
            && self.applied_pause != Some(true)
        {
            let _ = view.set_visible(false);
            let _ =
                view.evaluate_script("if(typeof player !== 'undefined') player?.pauseVideo?.()");
            self.applied_pause = Some(true);
        }
        if self.view.is_none() && !self.id.is_empty() {
            *self = Self::default();
        }
    }
    pub fn finish(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if !self.seen {
            if self.previous {
                ctx.request_repaint();
            }
            if !self.id.is_empty() {
                self.release_clip();
            }
            return;
        }
        if self.revealing {
            ctx.request_repaint();
            return;
        }
        let (Some(video), Some(rect)) = (&self.embed, self.bounds) else {
            if self.started {
                self.suspend();
            }
            self.ready = false;
            self.positioned = None;
            return;
        };
        if self.failed {
            return;
        }
        let scale = ctx.pixels_per_point();
        let bounds = wry::Rect {
            position: wry::dpi::PhysicalPosition::new(
                (rect.left() * scale).round() as i32,
                (rect.top() * scale).round() as i32,
            )
            .into(),
            size: wry::dpi::PhysicalSize::new(
                (rect.width() * scale).round() as u32,
                (rect.height() * scale).round() as u32,
            )
            .into(),
        };
        #[cfg(target_os = "linux")]
        {
            if gtk::init().is_err() {
                self.failed = true;
                return;
            }
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if let Some(view) = &self.view {
            if let Some(rx) = &self.notices {
                while let Ok(msg) = rx.try_recv() {
                    if msg == "loaded" {
                        self.page_loaded = true;
                        continue;
                    }
                    let Some((token, msg)) = msg.split_once(':') else {
                        continue;
                    };
                    if token.parse::<u64>().ok() != Some(self.generation) {
                        continue;
                    }
                    if msg == "enter" || msg == "leave" {
                        self.child_hover = msg == "enter";
                        continue;
                    }
                    self.ready = msg == "ready";
                    self.applied_pause = None;
                    if !self.ready {
                        let _ = view.set_visible(false);
                    }
                    ctx.request_repaint();
                }
            }
            if self.page_loaded && !self.started {
                let ids = serde_json::to_string(video).unwrap_or_else(|_| "[]".into());
                self.started = view
                    .evaluate_script(&format!("change({ids},{})", self.generation))
                    .is_ok();
                self.failed = !self.started;
            }
            let paused = self.is_paused();
            if self.ready && self.applied_pause != Some(paused) {
                if paused {
                    let _ = view.evaluate_script("player.pauseVideo()");
                    let _ = view.set_visible(false);
                } else {
                    let _ = view.set_visible(true);
                    let _ = view.evaluate_script("player.unMute();player.playVideo()");
                }
                self.applied_pause = Some(paused);
            }
            if self.positioned != Some((rect, scale)) {
                let _ = view.set_bounds(bounds);
                self.positioned = Some((rect, scale));
            }
            return;
        }
        let Ok(url) = embed_page() else {
            self.failed = true;
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.notices = Some(rx);
        self.ready = false;
        let repaint = ctx.clone();
        #[cfg(windows)]
        let mut web_context = wry::WebContext::new(Some(match crate::storage::root() {
            Ok(dir) => dir.join("webview"),
            Err(_) => {
                self.failed = true;
                return;
            }
        }));
        #[cfg(windows)]
        let builder = wry::WebViewBuilder::new_with_web_context(&mut web_context);
        #[cfg(not(windows))]
        let builder = wry::WebViewBuilder::new();
        match builder
            .with_autoplay(true)
            .with_visible(false)
            .with_background_color((12, 10, 20, 255))
            .with_ipc_handler(move |msg| {
                let _ = tx.send(msg.into_body());
                repaint.request_repaint();
            })
            .with_bounds(bounds)
            .with_focused(false)
            .with_incognito(true)
            .with_url(url.clone())
            .with_navigation_handler(move |next| {
                next == url
                    || next.starts_with("https://www.youtube-nocookie.com/embed/")
                    || next == "about:blank"
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .build_as_child(frame)
        {
            Ok(v) => {
                self.view = Some(v);
                self.positioned = Some((rect, scale));
            }
            Err(e) => {
                eprintln!("Trailer WebView unavailable: {e}");
                self.failed = true;
            }
        }
        ctx.request_repaint();
    }
}
// Serve one local player page so the iframe receives a real browser referrer.
fn embed_page() -> std::io::Result<String> {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let origin = format!("http://{}", listener.local_addr()?);
    let html = format!(
        r#"<!doctype html><meta name="referrer" content="strict-origin-when-cross-origin">
<style>body{{margin:0;background:black}}iframe{{border:0;width:100vw;height:100vh;display:block}}</style>
<div id="stage"></div><script>
let player, generation=0;
function change(videos,token){{
generation=token;
if(player){{player.destroy();player=null;}}
const stage=document.getElementById('stage');
stage.replaceChildren();
if(!videos.length)return;
const mount=document.createElement('div');stage.appendChild(mount);
const notify=msg=>{{if(generation===token)window.ipc.postMessage(token+':'+msg)}};
document.documentElement.onmouseenter=()=>notify('enter');
document.documentElement.onmouseleave=()=>notify('leave');
player=new YT.Player(mount,{{host:'https://www.youtube-nocookie.com',videoId:videos.shift(),
playerVars:{{origin:'{origin}',playsinline:1,rel:0}},
events:{{onReady:()=>notify('ready'),onStateChange:e=>{{if(e.data===0)notify('end')}},onError:e=>{{if(generation!==token)return;if(videos.length)e.target.loadVideoById(videos.shift());else notify('failed')}}}}}});
}}
function onYouTubeIframeAPIReady(){{window.ipc.postMessage('loaded')}}
</script><script src="https://www.youtube.com/iframe_api"></script>"#
    );
    std::thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(12) {
            if let Ok((mut socket, _)) = listener.accept() {
                let _ = socket.set_read_timeout(Some(Duration::from_secs(1)));
                let mut buf = [0; 1024];
                if let Ok(n) = socket.read(&mut buf)
                    && buf[..n].starts_with(b"GET / HTTP/")
                {
                    let _ = write!(
                        socket,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
                        html.len(),
                        html
                    );
                    break;
                }
            } else {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    });
    Ok(format!("{origin}/"))
}
fn placement(card: Rect, area: Rect) -> Option<Rect> {
    let visible = card.intersect(area);
    (visible.width() >= 200. && visible.height() >= 200.).then_some(visible)
}
fn render(
    url: &str,
    quality: Quality,
    paused: &std::sync::atomic::AtomicBool,
    stop: &impl Fn() -> bool,
    frame: &impl Fn(ColorImage) -> bool,
) -> Result<bool, String> {
    let mut start = Instant::now();
    let mut visible = false;
    let dir = crate::storage::temporary().map_err(|_| "No cache")?;
    let script = dir.path().join("empty.lua");
    std::fs::write(&script, "").map_err(|_| "No script")?;
    let mut e = Engine::new(&script, true)?;
    e.command(&[
        "set",
        "hls-bitrate",
        if quality == Quality::Poster {
            "min"
        } else {
            "2500000"
        },
    ])?;
    e.command(&["set", "aid", "auto"])?;
    e.command(&["set", "cache-on-disk", "no"])?;
    e.command(&["set", "cache-pause-initial", "no"])?;
    e.command(&["set", "cache-pause-wait", "0.25"])?;
    e.command(&["set", "mute", "no"])?;
    e.command(&["loadfile", url, "replace"])?;
    e.command(&["set", "pause", "no"])?;
    let mut loaded = false;
    while !stop() && start.elapsed() < Duration::from_secs(50) {
        if paused.load(std::sync::atomic::Ordering::Relaxed) {
            let since = Instant::now();
            e.command(&["set", "pause", "yes"])?;
            while paused.load(std::sync::atomic::Ordering::Relaxed) {
                if stop() {
                    return Ok(visible);
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            start += since.elapsed();
            e.command(&["set", "pause", "no"])?;
        }
        e.poll(&mut loaded)?;
        if let Some(img) = e.frame(quality.size()) {
            if loaded {
                if !visible
                    && !img
                        .pixels
                        .iter()
                        .step_by(8)
                        .any(|p| p.r().max(p.g()).max(p.b()) > 24)
                {
                    if start.elapsed() > Duration::from_secs(10) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(35));
                    continue;
                }
                let keep = frame(img);
                if !visible {
                    visible = true;
                }
                if !keep {
                    break;
                }
            }
        }
        if (loaded && e.flag(c"eof-reached"))
            || (!visible && start.elapsed() > Duration::from_secs(10))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(35));
    }
    Ok(visible)
}
#[test]
fn details_banner_accepts_stationary_hover() {
    let ctx = Context::default();
    let mut art = crate::posters::Posters::default();
    let movie = serde_json::json!({"id":"fixture","name":"Preview","type":"movie","trailerStreams":[{"ytId":"EXeTwQWrcwY"}]});
    for i in 0..3 {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 500.))),
                time: Some(i as f64 * 0.1),
                events: if i == 0 {
                    vec![eframe::egui::Event::PointerMoved(pos2(650., 120.))]
                } else {
                    vec![]
                },
                ..Default::default()
            },
            |ctx| {
                art.preview.tick();
                CentralPanel::default().show(ctx, |ui| {
                    crate::design::feature(ui, &mut art, &movie, None, 0);
                });
            },
        );
    }
    assert!(art.preview.seen);
    assert_eq!(art.preview.id, "fixture");
    assert!(
        art.preview.frames.is_some() || art.preview.embed.is_some(),
        "preview must start before 250 ms"
    );
}
#[test]
fn prefers_direct_and_validates_ids() {
    let mut s = Sources::default();
    s.read(&serde_json::json!({"trailerStreams":[{"url":"https://example.org/720p.m3u8"},{"url":"https://example.org/240p.mp4?t=1"},{"url":"file:///bad.mp4"},{"ytId":"EXeTwQWrcwY"},{"ytId":"bad"}]}),Quality::Poster);
    assert_eq!(s.direct.len(), 2);
    assert!(s.direct[0].contains("240p"));
    assert_eq!(s.youtube, ["EXeTwQWrcwY"]);
}
#[test]
fn embed_stays_inside_artwork() {
    let area = Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.));
    for card in [
        Rect::from_min_size(pos2(15., 30.), vec2(360., 202.5)),
        Rect::from_min_size(pos2(450., 10.), vec2(550., 355.)),
    ] {
        assert_eq!(placement(card, area), Some(card));
    }
    let clipped = Rect::from_min_size(pos2(15., 510.), vec2(360., 203.));
    assert!(placement(clipped, area).is_none());
}
#[test]
#[ignore = "requires ffmpeg and libmpv"]
fn direct_trailer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preview.mp4");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=12",
                "-t",
                "2"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        render(
            path.to_str().unwrap(),
            Quality::Poster,
            &false.into(),
            &|| false,
            &|_| { false }
        )
        .unwrap()
    );
}
#[test]
fn featured_never_autoplays() {
    let mut art = crate::posters::Posters::default();
    let ctx = Context::default();
    let m = serde_json::json!({"id":"fixture","name":"Example"});
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            crate::design::feature(ui, &mut art, &m, Some(&mut 0), 1);
        });
    });

    assert!(art.preview.frames.is_none());
}
