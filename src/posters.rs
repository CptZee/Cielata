use eframe::egui::{self, ColorImage, TextureHandle};
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Read},
    path::PathBuf,
    sync::OnceLock,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[cfg(test)]
mod bench;
const LIMIT: usize = 6;
const CARD_SIZE: (u32, u32) = (384, 216);
const BANNER_SIZE: (u32, u32) = (1440, 810);
fn thumbnail_url(url: &str) -> std::borrow::Cow<'_, str> {
    if let Some(path) = url.strip_prefix("https://images.metahub.space/background/medium/")
        && !path.contains(['?', '#'])
    {
        return format!("https://images.metahub.space/background/small/{path}").into();
    }
    url.into()
}
struct Request {
    url: String,
    banner: bool,
    tx: mpsc::Sender<Option<Artwork>>,
    alive: std::sync::Weak<()>,
    ctx: egui::Context,
}
fn workers() -> &'static mpsc::SyncSender<Request> {
    static QUEUE: OnceLock<mpsc::SyncSender<Request>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (send, recv) = mpsc::sync_channel::<Request>(LIMIT * 2);
        let recv = std::sync::Arc::new(std::sync::Mutex::new(recv));
        for i in 0..4 {
            let recv = recv.clone();
            std::thread::Builder::new()
                .name(format!("artwork-{i}"))
                .spawn(move || {
                    loop {
                        let Ok(req) = recv.lock().unwrap().recv() else {
                            break;
                        };
                        if req.alive.upgrade().is_none() {
                            continue;
                        }
                        let result = download(&req.url, req.banner).map(Artwork::prepare);
                        if req.tx.send(result).is_ok() {
                            req.ctx.request_repaint();
                        }
                    }
                })
                .expect("artwork worker");
        }
        send
    })
}
struct Entry {
    loaded: Instant,
    tint: egui::Color32,
    texture: Option<TextureHandle>,
    dimensions: [usize; 2],
    used: Instant,
}
impl Entry {
    fn size(&self) -> usize {
        self.dimensions[0] * self.dimensions[1] * 4
    }
}
struct Artwork {
    image: ColorImage,
    tint: egui::Color32,
}
impl Artwork {
    fn prepare(image: ColorImage) -> Self {
        let mut sum = [0u32; 3];
        let mut n = 0;
        for p in image
            .pixels
            .iter()
            .step_by((image.pixels.len() / 256).max(1))
        {
            for (s, v) in sum.iter_mut().zip(p.to_array()) {
                *s += v as u32;
            }
            n += 1;
        }
        let [r, g, b] = sum.map(|v| (v / (n.max(1) * 5)) as u8);
        Self {
            image,
            tint: egui::Color32::from_rgb(r, g, b),
        }
    }
}
type Pending = (Receiver<Option<Artwork>>, std::sync::Arc<()>);
#[test]
fn visible_poster_survives_eviction() {
    let mut art = Posters::default();
    art.visible.insert("0".into());
    for i in 0..257 {
        art.cache.insert(
            i.to_string(),
            Entry {
                loaded: Instant::now(),
                tint: egui::Color32::BLACK,
                dimensions: [0, 0],
                used: Instant::now(),
                texture: None,
            },
        );
    }
    art.poll(&egui::Context::default());
    assert!(art.cache.contains_key("0"));
    assert_eq!(art.cache.len(), 256);
}
#[test]
fn artwork_cache_is_public_only() {
    assert!(slot("https://images.metahub.space/poster/small/tt1/img").is_some());
    assert!(slot("https://images.metahub.space/poster/small/tt1/img?key=private").is_none());
    assert!(slot("https://addon.example/poster").is_none());
}
#[test]
#[ignore = "requires live artwork"]
fn repeat_poster() {
    let url = "https://images.metahub.space/poster/small/tt45368240/img";
    let t = Instant::now();
    let first = download(url, false).unwrap();
    let initial = t.elapsed();
    let path = slot(url).unwrap();
    assert!(fs::read(path).unwrap().starts_with(url.as_bytes()));
    let t = Instant::now();
    let second = download(url, false).unwrap();
    eprintln!("Poster initial {initial:?}, repeated {:?}", t.elapsed());
    assert_eq!(first.size, second.size);
}
#[derive(Default)]
pub struct Posters {
    pub menu: Option<crate::library::CardMenu>,
    pub preview: crate::preview::Preview,
    pub mini: Option<(egui::Id, egui::Rect)>,
    visible: std::collections::HashSet<String>,
    pending: HashMap<String, Pending>,
    cache: HashMap<String, Entry>,
    pub low_data: bool,
    pub reduce_motion: bool,
    pub cache_mb: usize,
    pub artwork_tint: bool,
    pub scrolling: bool,
    last_scroll: Option<Instant>,
    ahead: Vec<String>,
}

// Direct-mapped slots bound the disk cache without scanning a directory on startup.
fn slot(url: &str) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    if !url.starts_with("https://images.metahub.space/") || url.contains(['?', '#']) {
        return None;
    }
    let mut hash = std::hash::DefaultHasher::new();
    url.hash(&mut hash);
    Some(
        crate::storage::root()
            .ok()?
            .join("artwork")
            .join(format!("{:03x}", hash.finish() % 512)),
    )
}
fn download(url: &str, banner: bool) -> Option<ColorImage> {
    if banner {
        return fetch_image(url, BANNER_SIZE);
    }
    let small = thumbnail_url(url);
    fetch_image(&small, CARD_SIZE).or_else(|| {
        if small != url {
            fetch_image(url, CARD_SIZE)
        } else {
            None
        }
    })
}
fn fetch_image(url: &str, limit: (u32, u32)) -> Option<ColorImage> {
    let file = slot(url);
    let mut stale = None;
    if let Some(path) = &file
        && let Ok(meta) = fs::metadata(path)
        && meta.len() <= 256 * 1024
        && let Ok(data) = fs::read(path)
        && let Some(raw) = data
            .strip_prefix(url.as_bytes())
            .and_then(|b| b.strip_prefix(b"\n"))
    {
        if meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < Duration::from_secs(7 * 86400))
        {
            if let Some(img) = decode(raw, limit) {
                return Some(img);
            }
        } else {
            stale = Some(data);
        }
    }
    fetch_remote(url, limit, file).or_else(|| decode(stale.as_ref()?.get(url.len() + 1..)?, limit))
}
fn fetch_remote(url: &str, limit: (u32, u32), file: Option<PathBuf>) -> Option<ColorImage> {
    use std::io::Write;
    static CLIENT: OnceLock<ureq::Agent> = OnceLock::new();
    let response = CLIENT
        .get_or_init(|| {
            ureq::AgentBuilder::new()
                .https_only(true)
                .timeout(Duration::from_secs(9))
                .build()
        })
        .get(url)
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(4 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let img = decode(&bytes, limit)?;
    if let Some(path) = file
        && bytes.len() + url.len() + 1 <= 256 * 1024
        && let Some(dir) = path.parent()
        && fs::create_dir_all(dir).is_ok()
        && let Ok(mut temp) = tempfile::NamedTempFile::new_in(dir)
        && writeln!(temp, "{url}").is_ok()
        && temp.write_all(&bytes).is_ok()
    {
        let _ = temp.persist(path);
    }
    Some(img)
}
fn decode(bytes: &[u8], limit: (u32, u32)) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let (width, height) = if img.width() > img.height() {
        limit
    } else {
        (360, 540)
    };
    let img = if img.width() <= width && img.height() <= height {
        img
    } else {
        img.thumbnail(width, height)
    }
    .into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}
impl Posters {
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| {
            i.raw_scroll_delta != egui::Vec2::ZERO || i.smooth_scroll_delta != egui::Vec2::ZERO
        }) {
            self.last_scroll = Some(Instant::now());
        }
        let settle = Duration::from_millis(140);
        self.scrolling = self.last_scroll.is_some_and(|t| t.elapsed() < settle);
        if self.scrolling
            || self.mini.is_some_and(|(_, panel)| {
                ctx.input(|i| {
                    i.pointer.hover_pos().is_some_and(|p| !panel.contains(p))
                        || i.key_pressed(egui::Key::Escape)
                })
            })
        {
            self.mini = None;
        }
        if self.scrolling {
            ctx.request_repaint_after(settle);
        }
    }
    pub fn clear(&mut self) {
        self.pending.clear();
        self.ahead.clear();
        self.preview = Default::default();
        self.mini = None;
    }
    pub fn tint(&self, url: &str) -> egui::Color32 {
        if self.artwork_tint
            && let Some(entry) = self.cache.get(url)
        {
            return entry.tint;
        }
        egui::Color32::from_rgb(12, 9, 22)
    }
    pub fn usage(&self) -> String {
        let bytes: usize = self.cache.values().map(Entry::size).sum();
        format!(
            "{:.1} MiB of artwork   ·   {} images loading",
            bytes as f64 / 1048576.,
            self.pending.len()
        )
    }
    pub fn clear_artwork(&mut self) {
        self.cache.clear();
        self.pending.clear();
        self.ahead.clear();
        std::thread::spawn(|| {
            if let Ok(root) = crate::storage::root() {
                let dir = root.join("artwork");
                clear_slots(&dir);
            }
        });
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut remaining = if self.scrolling { 1 } else { 2 };
        self.pending.retain(|url, (rx, _)| {
            if self.scrolling && url.starts_with("banner:") {
                return true;
            }
            if remaining == 0 {
                ctx.request_repaint();
                return true;
            }
            let result = match rx.try_recv() {
                Ok(image) => image,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(_) => None,
            };
            remaining -= 1;
            self.cache.insert(
                url.clone(),
                Entry {
                    loaded: Instant::now(),
                    tint: result.as_ref().map_or(egui::Color32::BLACK, |a| a.tint),
                    dimensions: result.as_ref().map_or([0, 0], |a| a.image.size),
                    used: Instant::now(),
                    texture: result
                        .map(|img| ctx.load_texture(url, img.image, egui::TextureOptions::LINEAR)),
                },
            );
            false
        });
        let mut bytes: usize = self.cache.values().map(Entry::size).sum();
        let budget = self.cache_mb.clamp(32, 256) * 1024 * 1024;
        if bytes > budget || self.cache.len() > 256 {
            let mut candidates: Vec<_> = self
                .cache
                .iter()
                .filter(|(url, _)| !self.visible.contains(*url))
                .map(|(key, e)| (e.used, key.clone()))
                .collect();
            candidates.sort_unstable_by_key(|(used, _)| *used);
            for (_, key) in candidates {
                if bytes <= budget && self.cache.len() <= 256 {
                    break;
                }
                bytes -= self.cache.remove(&key).unwrap().size();
            }
        }
        self.visible.clear();
        let mut ahead = std::mem::take(&mut self.ahead);
        for url in ahead.drain(..) {
            if self.scrolling || self.low_data || self.pending.len() >= 3 {
                break;
            }
            self.request(ctx, &url);
        }
        self.ahead = ahead;
    }
    fn request(&mut self, ctx: &egui::Context, url: &str) {
        let source = url.strip_prefix("banner:").unwrap_or(url);
        if !source.starts_with("https://")
            || self.pending.len() >= LIMIT
            || self.pending.contains_key(url)
            || self.cache.contains_key(url)
        {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let alive = std::sync::Arc::new(());
        if workers()
            .try_send(Request {
                alive: std::sync::Arc::downgrade(&alive),
                url: source.into(),
                banner: source != url,
                ctx: ctx.clone(),
                tx,
            })
            .is_ok()
        {
            self.pending.insert(url.into(), (rx, alive));
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    pub fn missing(ui: &egui::Ui, rect: egui::Rect) {
        if !rect.is_positive() || !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 5., ui.visuals().widgets.inactive.bg_fill);
        let size = (rect.width().min(rect.height()) * 0.44).clamp(12., 52.);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "?",
            egui::FontId::proportional(size),
            ui.visuals().text_color(),
        );
    }

    pub fn paint(&mut self, ui: &egui::Ui, url: &str, rect: egui::Rect) {
        if ui.is_rect_visible(rect) {
            self.visible.insert(url.to_owned());
            if self
                .cache
                .get(url)
                .is_some_and(|e| e.texture.is_none() && e.used.elapsed() > Duration::from_secs(30))
            {
                self.cache.remove(url);
            }
            if let Some(Entry {
                texture: Some(tex),
                loaded,
                dimensions,
                used,
                ..
            }) = self.cache.get_mut(url)
            {
                *used = Instant::now();
                let ratio = rect.aspect_ratio() * dimensions[1] as f32 / dimensions[0] as f32;
                let uv = egui::Rect::from_center_size(
                    egui::pos2(0.5, 0.5),
                    egui::vec2(ratio.min(1.), (1. / ratio).min(1.)),
                );
                egui::Image::new(&*tex)
                    .uv(uv)
                    .corner_radius(5.)
                    .paint_at(ui, rect);
                if !self.scrolling
                    && loaded.elapsed() < Duration::from_millis(240)
                    && !crate::presentation::reduced(ui.ctx())
                {
                    crate::skeleton::reveal(ui, rect, loaded.elapsed().as_secs_f32() / 0.24);
                }
            } else {
                if self.cache.contains_key(url)
                    || !url
                        .strip_prefix("banner:")
                        .unwrap_or(url)
                        .starts_with("https://")
                {
                    Self::missing(ui, rect);
                    return;
                }
                crate::skeleton::tile(ui, rect);
                self.request(ui.ctx(), url);
            }
        } else if !self.scrolling
            && !self.low_data
            && self.ahead.len() < 12
            && rect.top() >= ui.clip_rect().bottom()
            && rect.top() < ui.clip_rect().bottom() + 320.
            && !self.cache.contains_key(url)
            && !self.pending.contains_key(url)
            && url.starts_with("https://")
        {
            self.ahead.push(url.into());
            if self.pending.len() < 3 {
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            }
        }
    }
}

fn clear_slots(dir: &std::path::Path) {
    for slot in 0..512 {
        let _ = fs::remove_file(dir.join(format!("{slot:03x}")));
    }
}
#[test]
fn memory_budget_and_scoped_cleanup() {
    let mut art = Posters {
        cache_mb: 32,
        ..Default::default()
    };
    for i in 0..12 {
        art.cache.insert(
            i.to_string(),
            Entry {
                loaded: Instant::now(),
                dimensions: [1024, 1024],
                texture: None,
                used: Instant::now(),
                tint: egui::Color32::BLACK,
            },
        );
    }
    art.visible.insert("0".into());
    art.poll(&egui::Context::default());
    assert_eq!(art.cache.len(), 8);
    assert!(art.cache.contains_key("0"));
    let temp = tempfile::tempdir().unwrap();
    for name in ["000", "1ff", "app.ron"] {
        fs::write(temp.path().join(name), b"test").unwrap();
    }
    clear_slots(temp.path());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
    assert!(temp.path().join("app.ron").exists());
}

#[test]
fn missing_and_failed_art_show_question_marks_while_pending_keeps_skeleton() {
    let ctx = egui::Context::default();
    let mut art = Posters::default();
    let (tx, rx) = mpsc::channel();
    art.pending
        .insert("https://failed".into(), (rx, std::sync::Arc::new(())));
    tx.send(None).unwrap();
    art.poll(&ctx);
    let (_tx, rx) = mpsc::channel();
    art.pending
        .insert("https://pending".into(), (rx, std::sync::Arc::new(())));
    let out = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for url in ["", "https://failed", "https://pending"] {
                let (r, _) = ui.allocate_exact_size(egui::vec2(120., 70.), egui::Sense::hover());
                art.paint(ui, url, r);
            }
        });
    });
    assert_eq!(
        out.shapes
            .iter()
            .filter(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "?"))
            .count(),
        2
    );
    assert_eq!(art.pending.len(), 1);
}
