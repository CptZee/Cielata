#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use eframe::egui::{self, Color32, RichText, ScrollArea};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    sync::mpsc::{self, Receiver},
    time::Duration,
};
struct Browse {
    kind: String,
    q: Option<String>,
    id: Option<String>,
}

fn encode(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}

fn path(b: Browse) -> Option<String> {
    let kind = b.kind;
    if !matches!(kind.as_str(), "movie" | "series") {
        return None;
    }
    if let Some(id) = b.id {
        let digits = id.strip_prefix("tt")?;
        if !(1..=12).contains(&digits.len()) || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        return Some(format!("meta/{kind}/{id}.json"));
    }
    let q = b.q.unwrap_or_default();
    if q.len() > 300 {
        return None;
    }
    let extra = if q.trim().is_empty() {
        String::new()
    } else {
        format!("/search={}", encode(q.trim()))
    };
    Some(format!("catalog/{kind}/top{extra}.json"))
}

fn magnet(s: &Value) -> Option<String> {
    let hash = s["infoHash"].as_str()?;
    if hash.len() != 40 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut link = format!("magnet:?xt=urn:btih:{hash}");
    if let Some(i) = s["fileIdx"].as_u64() {
        link.push_str(&format!("&so={i}"))
    }
    for src in s["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some(t) = src.strip_prefix("tracker:") {
            if ["udp://", "https://", "http://"]
                .iter()
                .any(|p| t.starts_with(p))
            {
                link.push_str("&tr=");
                link.push_str(&encode(t));
            }
        }
    }
    Some(link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn torrentio() {
        let hash = "abcdef0123".repeat(4);
        let m =
            magnet(&json!({"infoHash":hash,"fileIdx":0,"sources":["dht:abc","tracker:udp://a&b"]}))
                .unwrap();
        assert_eq!(
            m,
            format!("magnet:?xt=urn:btih:{hash}&so=0&tr=udp%3A%2F%2Fa%26b")
        );
        assert!(magnet(&json!({"infoHash":"&bad"})).is_none());
    }
    #[test]
    fn catalog() {
        assert_eq!(
            path(Browse {
                kind: "series".into(),
                q: Some("a/b".into()),
                id: None
            })
            .unwrap(),
            "catalog/series/top/search=a%2Fb.json"
        );
        assert!(
            path(Browse {
                kind: "movie".into(),
                q: None,
                id: Some("tt../".into())
            })
            .is_none()
        );
    }
}

type Reply = Result<Value, String>;
mod calendar;
mod chrome;
mod community;
mod controls;
mod motion;
mod credits;
mod design;
mod outputs;
const TORRENTIO: &str = "https://torrentio.strem.fun";
fn fetch(url: &str) -> Reply {
    use std::io::Read;
    static CLIENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let response = CLIENT
        .get_or_init(|| {
            ureq::AgentBuilder::new()
                .https_only(true)
                .timeout(Duration::from_secs(12))
                .build()
        })
        .get(url)
        .set("User-Agent", "CielataDesktop/0.3 (movie credits)")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("Provider returned HTTP {code}"),
            _ => "Connection failed. Check your network.".to_owned(),
        })?;
    serde_json::from_reader(response.into_reader().take(12582912))
        .map_err(|_| "Invalid provider response".into())
}
#[derive(Serialize, Deserialize, Clone)]
struct Provider {
    #[serde(default)]
    version: String,
    #[serde(default)]
    logo: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    resources: Vec<String>,
    #[serde(default)]
    catalogs: Vec<(String, String, String)>,
    name: String,
    #[cfg_attr(windows, serde(with = "vault"))]
    base: String,
    #[serde(default)]
    denied: std::collections::BTreeSet<String>,
    types: Vec<String>,
    prefixes: Vec<String>,
    enabled: bool,
}
const OFFICIAL: [(&str, &str); 4] = [
    ("Cinemeta", "https://v3-cinemeta.strem.io"),
    ("WatchHub", "https://watchhub.strem.io"),
    (
        "Public Domain Movies",
        "https://caching.stremio.net/publicdomainmovies.now.sh",
    ),
    ("OpenSubtitles v3", "https://opensubtitles-v3.strem.io"),
];
fn series_catalog(url: &str, titles: &[Value]) -> Option<String> {
    let root = url.strip_prefix("https://v3-cinemeta.strem.io/catalog/series/")?;
    let param = match root {
        "last-videos.json" => "lastVideosIds",
        "calendar-videos.json" => "calendarVideosIds",
        _ => return None,
    };
    let ids = titles
        .iter()
        .rev()
        .filter(|v| v["type"] == "series")
        .map(|v| field(v, "id"))
        .filter(|id| {
            id.strip_prefix("tt")
                .is_some_and(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
        })
        .take(100)
        .collect::<Vec<_>>()
        .join(",");
    Some(if ids.is_empty() {
        String::new()
    } else {
        format!("{}/{param}={ids}.json", url.trim_end_matches(".json"))
    })
}
fn cinemeta(ctx: &egui::Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::new("cinemeta.catalog"))
            .unwrap_or(false)
    })
}
#[cfg(windows)]
mod vault;
impl Provider {
    fn permits(&self, resource: &str) -> bool {
        self.enabled
            && self.base.starts_with("https://")
            && !self.denied.contains(resource)
            && !(resource == "meta"
                && self.base.trim_end_matches('/') == OFFICIAL[0].1
                && self.denied.contains("catalog"))
    }
    fn catalog_active(&self) -> bool {
        self.permits("catalog") && self.resources.iter().any(|r| r == "catalog")
    }
    fn cinema(&self) -> bool {
        self.catalog_active() && self.base.trim_end_matches('/') == OFFICIAL[0].1
    }

    // The former built-in provider was constructed without manifest resources.
    fn bundled_legacy(&self) -> bool {
        self.base == TORRENTIO && self.resources.is_empty() && self.catalogs.is_empty()
    }
    fn accepts(&self, kind: &str, id: &str) -> bool {
        self.permits("stream")
            && (self.resources.is_empty() || self.resources.iter().any(|r| r == "stream"))
            && self.supports(kind, id)
    }
    fn supports(&self, kind: &str, id: &str) -> bool {
        self.enabled
            && self.types.iter().any(|t| t == kind)
            && (self.prefixes.is_empty() || self.prefixes.iter().any(|p| id.starts_with(p)))
    }
    fn parse(base: String, v: &Value) -> Result<Self, String> {
        let rs = v["resources"]
            .as_array()
            .ok_or("Manifest has no resources")?;
        let resources: Vec<String> = rs
            .iter()
            .map(|r| r.as_str().unwrap_or(field(r, "name")))
            .filter(|s| matches!(*s, "catalog" | "meta" | "stream" | "subtitles"))
            .map(String::from)
            .collect();
        if resources.is_empty() {
            return Err("No compatible resources".into());
        }
        let r = rs
            .iter()
            .find(|r| *r == "stream" || r["name"] == "stream")
            .unwrap_or(v);
        let catalogs = v["catalogs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| {
                matches!(field(c, "type"), "movie" | "series") && !field(c, "id").is_empty()
            })
            .map(|c| {
                (
                    field(c, "type").to_owned(),
                    field(c, "id").to_owned(),
                    field(c, "name").to_owned(),
                )
            })
            .collect();
        if v["behaviorHints"]["configurationRequired"] == true {
            return Err("Configure this add-on first.".into());
        }
        let fields = |k: &str| -> Vec<String> {
            r.get(k)
                .unwrap_or(&v[k])
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        let types = fields("types");
        if !types.iter().any(|s| s == "movie" || s == "series") {
            return Err("Expected movie or series support.".into());
        }
        Ok(Self {
            resources,
            catalogs,
            version: field(v, "version").chars().take(30).collect(),
            logo: url::Url::parse(field(v, "logo"))
                .ok()
                .filter(|u| {
                    u.scheme() == "https"
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.query().is_none()
                })
                .map(|u| u.to_string())
                .unwrap_or_default(),
            description: field(v, "description").chars().take(640).collect(),
            name: field(v, "name").chars().take(90).collect(),
            base,
            types,
            prefixes: fields("idPrefixes"),
            denied: Default::default(),
            enabled: true,
        })
    }
}
fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
struct Job {
    _interest: Option<std::sync::Arc<()>>,
    rx: Receiver<Reply>,
    result: Option<Reply>,
}
impl Job {
    fn start(ctx: &egui::Context, url: String) -> Self {
        requests::start(ctx, url)
    }
    fn run(ctx: &egui::Context, work: impl FnOnce() -> Reply + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint()
        });
        Self {
            _interest: None,
            rx,
            result: None,
        }
    }
    fn poll(&mut self) -> Option<&Reply> {
        if self.result.is_none() {
            self.result = match self.rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err("Request interrupted".into())),
            };
        }
        self.result.as_ref()
    }
}
mod addon_manager;
mod avatars;
mod discovery;
mod downloads;
mod engine;
mod extras;
mod forum;
mod genres;
mod imports;
#[cfg(windows)]
mod instance;
mod library;
mod navigation;
mod news;
mod party;
mod playback;
mod player;
mod posters;
mod presence;
mod presentation;
mod presets;
mod preview;
mod analytics;
mod privacy;
mod profiles;
mod quick;
mod requests;
mod search;
mod skeleton;
mod settings_search;
mod social;
mod sources;
mod startup;
mod storage;
mod television;
mod title;
mod torrent;
fn localize(ctx: &egui::Context, job: &mut Job, labels: &mut Option<Job>, lang: String) {
    if !lang.is_empty()
        && let Some(Ok(data)) = job.poll()
    {
        if labels.is_none() {
            let ids = data
                .get("metas")
                .unwrap_or(&data["metasDetailed"])
                .as_array()
                .into_iter()
                .flatten()
                .chain(data.get("meta"))
                .map(|m| field(m, "id").to_owned())
                .collect();
            *labels = Some(Job::run(ctx, move || credits::localized(ids, &lang)));
        }
        if let Some(task) = labels
            && task.result.is_none()
            && let Some(Ok(names)) = task.poll()
            && let Some(Ok(data)) = &mut job.result
        {
            let translate = |m: &mut Value| {
                if let Some(name) = names[field(m, "id")].as_str() {
                    m["name"] = Value::String(name.into());
                }
            };
            if let Some(rows) = data["metas"].as_array_mut() {
                rows.iter_mut().for_each(translate);
            }
            if let Some(m) = data.get_mut("meta") {
                translate(m);
            }
        }
    }
}
struct Upcoming {
    episode: String,
    provider: String,
    torrent: bool,
    filter: sources::Filter,
    jobs: Vec<(String, Job)>,
    prepared: Option<player::Player>,
    attempted: bool,
}
fn source_jobs(
    ctx: &egui::Context,
    providers: &[Provider],
    kind: &str,
    id: &str,
) -> Vec<(String, Job)> {
    providers
        .iter()
        .filter(|p| p.accepts(kind, id))
        .map(|p| {
            (
                p.name.clone(),
                Job::start(
                    ctx,
                    format!(
                        "{}/stream/{}/{}.json",
                        p.base,
                        kind,
                        encode(id).replace("%3A", ":")
                    ),
                ),
            )
        })
        .collect()
}
fn in_range(pos: f64, duration: f64) -> bool {
    duration >= 30. && pos >= duration * 0.85 && duration - pos <= 90.
}
impl App {
    fn prepare_next(&mut self, ctx: &egui::Context, next: Option<&str>) {
        let Some(episode) = next else {
            self.upcoming = None;
            return;
        };
        let e = &self.playback.extras;
        if !e.prebuffer
            || self.playback.low_data
            || self.player.kids
            || !self.player.catalog
            || self.party.active()
            || (e.sleep && e.minutes == 0)
            || !self
                .player
                .progress()
                .is_some_and(|(pos, len, end)| end || in_range(pos, len))
        {
            self.upcoming = None;
            return;
        }
        let torrent = self.player.torrent();
        if self.upcoming.as_ref().is_some_and(|u| {
            u.episode != episode
                || u.provider != self.player.provider
                || u.torrent != torrent
                || u.filter != self.source_filter.preferred(&self.playback)
        }) {
            self.upcoming = None;
        }
        if self.player.advance || self.advancing.is_some() || !self.player.can_prepare() {
            return;
        }
        let up = self.upcoming.get_or_insert_with(|| Upcoming {
            episode: episode.into(),
            provider: self.player.provider.clone(),
            torrent,
            filter: self.source_filter.preferred(&self.playback),
            jobs: source_jobs(ctx, &self.providers, "series", episode),
            prepared: None,
            attempted: false,
        });
        if up.attempted {
            return;
        }
        let last = self.watch.last_sources.get(episode).copied();
        let mut choice = None;
        if let Some(pair) = up.jobs.iter_mut().find(|(name, _)| name == &up.provider) {
            if pair.1.poll().is_none() {
                return;
            }
            choice = up.filter.best(
                std::slice::from_mut(pair),
                false,
                &self.player.language,
                last,
                Some(torrent),
                &[],
            );
        }
        if choice.is_none() && self.playback.failover {
            choice = up.filter.best(
                &mut up.jobs,
                false,
                &self.player.language,
                last,
                Some(torrent),
                &[],
            );
            if choice.is_none() && up.jobs.iter_mut().any(|(_, j)| j.poll().is_none()) {
                return;
            }
        }
        up.attempted = true;
        if let Some(choice) = choice
            && let Some(m) = &self.selected
        {
            let mut pending = self.player.prepare();
            pending.provider = choice.provider;
            pending.start_at = self.watch.resume(episode);
            pending.start(
                ctx,
                choice.url,
                field(m, "name").into(),
                (field(m, "id"), episode),
                &self.playback,
                None,
            );
            up.prepared = Some(pending);
        }
    }
}
#[test]
fn prebuffer_window() {
    assert!(!in_range(100., 120.));
    assert!(in_range(110., 120.));
    assert!(!in_range(3000., 3600.));
    assert!(in_range(3510., 3600.));
    assert!(!in_range(0., 0.));
}

struct App {
    upcoming: Option<Upcoming>,
    hub: forum::Hub,
    #[cfg(windows)]
    taskbar: instance::Taskbar,
    #[cfg(windows)]
    maximize_after_paint: bool,
    startup: Option<startup::Splash>,
    notes: startup::Notes,
    calendar: calendar::Calendar,
    community: community::Community,
    presence: presence::Presence,
    outputs: outputs::Outputs,
    advancing: Option<String>,
    downloads: downloads::Downloads,
    house: profiles::House,
    expanded: Option<String>,
    social: social::Social,
    menu_open: bool,
    parked_until: Option<std::time::Instant>,
    browse_video: Option<(player::Player, Option<Value>, String)>,
    player: player::Player,
    party: party::Party,
    playback: playback::Playback,
    category: String,
    crew: Option<Job>,
    discovery: discovery::Discovery,
    trail: Vec<Value>,
    watch: library::Library,
    profile_page: bool,
    profile_tab: &'static str,
    settings_query: String,
    palette: controls::Theme,
    slide: usize,
    results: Vec<search::Group>,
    submitted: String,
    posters: posters::Posters,
    kind: String,
    query: String,
    metadata: Option<Job>,
    catalog: Option<Job>,
    home_index: Option<profiles::HomeIndex>,
    genres: genres::Feed,
    labels: Option<Job>,
    selected: Option<Value>,
    episode: String,
    sources: Vec<(String, Job)>,
    source_filter: sources::Filter,
    recovery: Option<String>,
    ranking: sources::Ranking,
    show_sources: bool,
    providers: Vec<Provider>,
    settings: bool,
    address: String,
    migration: imports::Import,
    addon_manager: addon_manager::Manager,
    install: Option<(String, Job)>,
    notice: String,
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        design::theme(&mut style);
        cc.egui_ctx.set_style(style);
        let palette: controls::Theme = cc
            .storage
            .and_then(|s| eframe::get_value(s, "theme"))
            .unwrap_or_default();
        palette.apply(&cc.egui_ctx);
        quick::start_cleanup();
        let mut providers: Vec<Provider> = cc
            .storage
            .and_then(|s| eframe::get_value(s, "providers"))
            .unwrap_or_default();
        providers.retain(|p| !p.bundled_legacy());
        Self {
            #[cfg(windows)]
            maximize_after_paint: false,
            startup: Some(startup::Splash::new()),
            notes: startup::Notes::load(cc.storage),
            calendar: Default::default(),
            hub: Default::default(),
            #[cfg(windows)]
            taskbar: Default::default(),
            community: Default::default(),
            presence: Default::default(),
            outputs: Default::default(),
            advancing: None,
            upcoming: None,
            downloads: cc
                .storage
                .and_then(|s| eframe::get_value(s, "downloads"))
                .unwrap_or_default(),
            house: profiles::House::load(cc.storage),
            expanded: None,
            social: Default::default(),
            menu_open: false,
            parked_until: None,
            browse_video: None,
            player: Default::default(),
            party: Default::default(),
            playback: cc
                .storage
                .and_then(|s| eframe::get_value(s, "playback"))
                .unwrap_or_default(),
            category: String::new(),
            crew: None,
            discovery: Default::default(),
            trail: vec![],
            profile_page: false,
            profile_tab: "Library",
            settings_query: String::new(),
            watch: cc
                .storage
                .and_then(|s| s.get_string("library"))
                .and_then(|j| serde_json::from_str(&j).ok())
                .unwrap_or_default(),
            palette,
            slide: 0,
            results: Vec::new(),
            submitted: String::new(),
            posters: Default::default(),
            kind: "home".into(),
            query: String::new(),
            metadata: None,
            catalog: None,
            home_index: None,
            genres: Default::default(),
            labels: None,
            selected: None,
            episode: String::new(),
            sources: vec![],
            source_filter: cc.storage.map(sources::Filter::load).unwrap_or_default(),
            recovery: None,
            ranking: Default::default(),
            show_sources: false,
            providers,
            settings: false,
            address: String::new(),
            migration: Default::default(),
            addon_manager: Default::default(),
            install: None,
            notice: String::new(),
        }
    }
    fn search(&mut self, ctx: &egui::Context) {
        navigation::forward(ctx);
        self.calendar.returning = false;
        self.labels = None;
        self.home_index = None;
        self.expanded = None;
        self.selected = None;
        self.sources.clear();
        self.notice.clear();
        self.settings = false;
        self.trail.clear();
        self.category.clear();
        self.profile_page = false;
        self.slide = 0;
        self.submitted = self.query.trim().to_owned();
        let q = self.submitted.as_str();
        if !self.watch.private && !self.house.user().kid {
            self.watch.tools.record(q);
        }
        self.watch.tools.suggestions = Default::default();
        self.results.clear();
        self.posters.clear();
        if self.house.user().kid {
            self.catalog = None;
            return;
        }
        if !self.providers.iter().any(Provider::cinema) {
            self.catalog = if !q.is_empty() {
                self.providers
                    .iter()
                    .find(|p| p.catalog_active() && p.base == OFFICIAL[2].1)
                    .map(|p| {
                        self.submitted.clear();
                        self.category = format!("Public Domain Movies · {}", self.query.trim());
                        Job::start(
                            ctx,
                            format!(
                                "{}/catalog/movie/publicdomainmovies/search={}.json",
                                p.base,
                                encode(self.query.trim())
                            ),
                        )
                    })
            } else {
                self.providers
                    .iter()
                    .filter(|p| p.catalog_active())
                    .find_map(|p| {
                        let (kind, id, name) = p
                            .catalogs
                            .iter()
                            .find(|(k, _, _)| self.kind == "home" || k == &self.kind)?;
                        self.category = if name.is_empty() {
                            p.name.clone()
                        } else {
                            name.clone()
                        };
                        Some(Job::start(
                            ctx,
                            format!("{}/catalog/{}/{}.json", p.base, encode(kind), encode(id)),
                        ))
                    })
            };
            return;
        }
        if !q.is_empty() {
            self.catalog = None;
            self.results = search::groups(ctx, q);
            return;
        }
        if self.kind == "home" {
            let source = self.house.user().catalog.clone();
            self.catalog = Some(Job::run(ctx, move || discovery::mixed_home(&source)));
            return;
        }
        self.catalog = path(Browse {
            kind: self.kind.clone(),
            q: Some(q.into()),
            id: None,
        })
        .map(|mut p| {
            let source = &self.house.user().catalog;
            if q.is_empty() && matches!(source.as_str(), "year" | "imdbRating") {
                p = p.replace("/top.json", &format!("/{source}.json"));
            }
            Job::start(ctx, format!("https://v3-cinemeta.strem.io/{p}"))
        });
    }
    fn lookup(&mut self, ctx: &egui::Context, id: &str) {
        self.recovery = None;
        self.ranking = Default::default();
        self.notice.clear();
        let kind = self
            .selected
            .as_ref()
            .map(|m| field(m, "type"))
            .unwrap_or(&self.kind);
        self.sources = source_jobs(ctx, &self.providers, kind, id);
        if self.sources.is_empty() {
            self.notice = "Enable a compatible provider under Add-ons.".into()
        }
    }
    fn browse_category(&mut self, ctx: &egui::Context, genre: String) {
        navigation::forward(ctx);
        self.calendar.returning = false;
        self.labels = None;
        self.home_index = None;
        self.expanded = None;
        self.query.clear();
        if genre.is_empty() || !cinemeta(ctx) {
            self.search(ctx);
            return;
        }
        self.selected = None;
        self.sources.clear();
        self.trail.clear();
        self.profile_page = false;
        self.notice.clear();
        self.submitted.clear();
        self.posters.clear();
        self.discovery = Default::default();
        self.category = genre;
        self.slide = 0;
        self.catalog = Some(Job::start(
            ctx,
            format!(
                "https://v3-cinemeta.strem.io/catalog/{}/top/genre={}.json",
                self.kind,
                encode(&self.category)
            ),
        ));
    }
    fn close_pages(&mut self) {
        self.hub.page = forum::Page::Closed;
        self.hub.returning = forum::Page::Closed;
        self.calendar.open = false;
        self.party.open = false;
        self.downloads.open = false;
        self.outputs.source = None;
    }
    fn open_release(&mut self, ctx: &egui::Context, m: Value, episode: String) {
        self.close_pages();
        self.settings = false;
        self.profile_page = false;
        self.trail.clear();
        self.select(ctx, m);
        if !episode.is_empty() {
            self.episode = episode.clone();
            self.lookup(ctx, &episode);
        }
    }
    fn party_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let size = ui.available_width().min(840.);
        let mut pick = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_space((ui.available_width() - size) * 0.5);
            ui.allocate_ui_with_layout(
                egui::vec2(size, 0.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(14., 12.);
                    ui.heading("Watch party");
                    title::section(
                        ui,
                        if self.party.active() {
                            "Your room"
                        } else {
                            "Room setup"
                        },
                        |ui| {
                            let current = self
                                .selected
                                .as_ref()
                                .and_then(|m| party::Title::from(m, &self.episode));
                            pick = self.party.panel(ui, current, false);
                        },
                    );
                },
            );
        });
        if let Some(t) = pick {
            if self.selected.as_ref().is_some_and(|m| m["id"] == t.id) && self.episode == t.episode
            {
                self.close_pages();
                self.settings = false;
                self.profile_page = false;
                self.show_sources = true;
            } else {
                self.open_release(
                    ctx,
                    serde_json::json!({"id":t.id,"name":t.name,"type":t.kind}),
                    t.episode,
                );
            }
        }
        if std::mem::take(&mut self.party.browse) {
            self.close_pages();
            self.kind = "home".into();
            self.query.clear();
            self.search(ctx);
        }
    }
    fn utility_page(&mut self, ctx: &egui::Context) {
        let label = if self.party.open {
            "Watch party"
        } else if self.downloads.open {
            "Downloads"
        } else {
            "Play on another device"
        };
        egui::CentralPanel::default().show(ctx, |ui| {
            presentation::page(ui, label);
            navigation::page_scroll(ui, label)
                .auto_shrink([false, false])
                .follow(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(presentation::margin(ui), 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if (!self.party.open && ui.add(controls::action("Back")).clicked())
                                || (!presentation::modal(ctx)
                                    && ctx.input(|i| i.key_pressed(egui::Key::Escape)))
                            {
                                navigation::back(ctx);
                                self.close_pages();
                                return;
                            }
                            if self.party.open {
                                self.party_page(ui, ctx);
                                return;
                            }
                            ui.add_space(10.);
                            title::section(ui, label, |ui| {
                                if self.downloads.open {
                                    if let Some((file, name)) =
                                        self.downloads.page(ui, self.house.index())
                                    {
                                        self.player.start(
                                            ctx,
                                            file,
                                            name,
                                            ("", ""),
                                            &self.playback,
                                            None,
                                        );
                                    }
                                } else {
                                    self.outputs.page(ui);
                                }
                            });
                        });
                });
        });
    }
    fn loading_catalog(&mut self, ui: &mut egui::Ui, show_continue: bool) {
        if self.expanded.is_none() {
            if self.watch.tools.news_first
                && self.kind == "home"
                && show_continue
                && self.playback.home_news
                && self.hub.news.strip(ui, &mut self.posters)
            {
                self.hub.page = forum::Page::News;
                return;
            }
            let waiting_pair = [&Value::Null, &Value::Null];
            let pair: &[&Value] = if self.kind == "home" && self.watch.choices.double {
                &waiting_pair
            } else {
                &[]
            };
            if show_continue
                && let Some(m) = self
                    .watch
                    .discovery_row(ui, &mut self.posters, pair, &self.kind)
            {
                self.select(ui.ctx(), m);
                return;
            }
            if !self.watch.tools.news_first
                && self.kind == "home"
                && show_continue
                && self.playback.home_news
                && self.hub.news.strip(ui, &mut self.posters)
            {
                self.hub.page = forum::Page::News;
                return;
            }
            self.watch.discovery_controls(ui, show_continue);
        }
        skeleton::shelf(ui, self.expanded.is_none());
        skeleton::shelf(ui, self.expanded.is_none());
    }
    fn library(&mut self, ui: &mut egui::Ui) {
        if !cinemeta(ui.ctx()) && self.catalog.is_none() {
            title::section(ui, "Catalog unavailable", |ui| {
                ui.label("Install or enable Cinemeta for Home, search, recommendations and the calendar. Other installed catalogs are available in Add-ons.");
                if ui.button("Manage add-ons").clicked() {
                    self.settings = true;
                }
            });
            if let Some(m) = self.watch.continuing(ui, &mut self.posters, &self.kind) {
                self.select(ui.ctx(), m);
            }
            if self.kind == "home"
                && self.playback.home_news
                && self.hub.news.strip(ui, &mut self.posters)
            {
                self.hub.page = forum::Page::News;
            }
            return;
        }
        if !self.submitted.is_empty() {
            ui.heading(format!("Results for “{}”", self.submitted));
            if self.watch.tools.advanced {
                self.watch.tools.filters.show(ui);
            }
            if self.results.is_empty() {
                ui.label("Check your search or IMDb ID.");
            }
            let mut pick = None;
            for group in &mut self.results {
                let chosen = ui
                    .push_id((&self.submitted, group.kind), |ui| {
                        group.filtered(
                            ui,
                            &mut self.posters,
                            &self.house.user().locale,
                            self.watch
                                .tools
                                .advanced
                                .then_some(&self.watch.tools.filters),
                        )
                    })
                    .inner;
                if chosen.is_some() {
                    pick = chosen;
                }
            }
            if let Some(m) = pick {
                self.select(ui.ctx(), m);
            }
            return;
        }
        let show_continue = self.category.is_empty() && self.submitted.is_empty();
        let has_banner = self.expanded.is_none()
            && self.submitted.is_empty()
            && self
                .catalog
                .as_mut()
                .and_then(Job::poll)
                .and_then(|reply| reply.as_ref().ok())
                .and_then(|data| data["metas"].as_array())
                .is_some_and(|rows| rows.len() >= 4);
        let waiting = self.catalog.as_mut().is_some_and(|j| j.poll().is_none());
        if show_continue
            && !waiting
            && !has_banner
            && let Some(m) = self.watch.continuing(ui, &mut self.posters, &self.kind)
        {
            self.select(ui.ctx(), m);
            return;
        }

        let Some(job) = &mut self.catalog else {
            ui.label("Check your search or IMDb ID.");
            return;
        };
        let lang = self.house.user().locale.trim().to_lowercase();
        localize(ui.ctx(), job, &mut self.labels, lang);
        let Some(reply) = job.poll() else {
            if self.expanded.is_none() {
                skeleton::banner(ui);
            }
            self.loading_catalog(ui, show_continue);
            return;
        };
        let data = match reply {
            Ok(d) => d,
            Err(e) => {
                presentation::state(ui, "Couldn’t load this catalog", e);
                if !self.house.user().kid && self.category.is_empty() {
                    let saved: Vec<_> = self
                        .watch
                        .titles
                        .iter()
                        .filter(|m| {
                            self.watch.saved.contains(field(m, "id"))
                                && (self.kind == "home" || m["type"] == self.kind)
                        })
                        .collect();
                    if !saved.is_empty() {
                        ui.weak("Browsing saved titles on this device. Streaming still needs a connection.");
                        if let Some(m) = design::shelf(ui, &mut self.posters, "Saved", &saved, true)
                        {
                            self.select(ui.ctx(), m);
                            return;
                        }
                    }
                }
                if ui.add(controls::action("Retry")).clicked() {
                    if self.category.is_empty() {
                        self.search(ui.ctx())
                    } else {
                        self.browse_category(ui.ctx(), self.category.clone())
                    }
                }
                return;
            }
        };
        let rows = if let Some(m) = data.get("meta") {
            std::slice::from_ref(m)
        } else {
            data.get("metas")
                .unwrap_or(&data["metasDetailed"])
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
        };
        if rows.is_empty() {
            presentation::state(
                ui,
                "No titles found",
                "Try a shorter title, an IMDb ID or another category.",
            );
            return;
        }
        if self.expanded.is_none() && !has_banner {
            self.watch.discovery_controls(ui, false);
            if let Some(result) = self.watch.explore.filtered(ui, &mut self.posters, rows) {
                if let Some(m) = result {
                    self.select(ui.ctx(), m);
                }
                return;
            }
        }
        let personal = self.watch.choices.personal;
        let mut candidates: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, m)| !personal || self.watch.explore.visible(m))
            .map(|(i, _)| i)
            .take(6)
            .collect();
        if personal
            && let Some(idx) = self
                .home_index
                .as_mut()
                .filter(|i| !i.stale(&self.watch))
                .and_then(|i| i.poll())
        {
            let mut featured_ids = std::collections::HashSet::new();
            let ranked: Vec<_> = idx
                .iter()
                .filter(|(k, _)| *k == "For you" || *k == "Following")
                .flat_map(|(_, v)| v)
                .copied()
                .filter(|i| *i < rows.len() && featured_ids.insert(*i))
                .take(6)
                .collect();
            if !ranked.is_empty() {
                candidates = ranked;
            }
        }
        if has_banner && !candidates.is_empty() {
            let count = candidates.len();
            let featured = &rows[candidates[self.slide % count]];
            if design::feature(
                ui,
                &mut self.posters,
                featured,
                Some(&mut self.slide),
                count,
            ) {
                let selected = featured.clone();
                self.select(ui.ctx(), selected);
                return;
            }
        }
        let mut pick = None;
        let mut shelves = Vec::new();
        if self.expanded.is_some() || (self.submitted.is_empty() && rows.len() >= 4) {
            if self
                .home_index
                .as_ref()
                .is_none_or(|index| index.stale(&self.watch))
            {
                self.home_index = Some(profiles::HomeIndex::load(
                    ui.ctx(),
                    self.house.user(),
                    &self.watch,
                    rows,
                    self.category.clone(),
                ));
            }
            let Some(index) = self.home_index.as_mut().and_then(|i| i.poll()) else {
                self.loading_catalog(ui, show_continue);
                return;
            };
            if index.is_empty() && !has_banner {
                ui.horizontal_wrapped(|ui| {
                    ui.weak("No rows available. Check your homepage preferences.");
                    if ui.button("Retry").clicked() {
                        self.home_index = None;
                    }
                });
                return;
            }
            shelves = index
                .iter()
                .map(|(key, indices)| (*key, indices.iter().map(|&i| &rows[i]).collect::<Vec<_>>()))
                .collect();
        }
        if let Some(key) = self.expanded.clone() {
            if ui.button("Back to rows").clicked() {
                navigation::back(ui.ctx());
                self.expanded = None;
            }
            if let Some((name, items)) = shelves.into_iter().find(|(k, _)| *k == key) {
                pick = design::shelf(
                    ui,
                    &mut self.posters,
                    self.house.user().label(name, name),
                    &items,
                    true,
                );
            }
        } else if has_banner {
            let label = if self.category.is_empty() && self.house.user().catalog == "year" {
                "New releases"
            } else if self.category.is_empty() && self.house.user().catalog == "imdbRating" {
                "Featured titles"
            } else if self.category.is_empty() {
                if self.kind == "home" {
                    "Popular movies and TV shows"
                } else if self.kind == "movie" {
                    "Popular movies"
                } else {
                    "Popular series"
                }
            } else {
                &self.category
            };
            if self.watch.tools.news_first
                && self.kind == "home"
                && show_continue
                && self.playback.home_news
                && self.hub.news.strip(ui, &mut self.posters)
            {
                self.hub.page = forum::Page::News;
                self.posters.mini = None;
                return;
            }
            if show_continue {
                let pair = shelves
                    .iter()
                    .find(|(key, _)| self.kind == "home" && *key == "Double Feature")
                    .map(|(_, items)| items.as_slice())
                    .unwrap_or_default();
                if let Some(m) = self
                    .watch
                    .discovery_row(ui, &mut self.posters, pair, &self.kind)
                {
                    let resume = self.watch.interrupted.clone().filter(|key| {
                        !self.house.user().kid
                            && self.browse_video.is_none()
                            && m.get("fraction").is_some()
                            && key.split(':').next() == Some(field(&m, "id"))
                            && self.watch.resume(key) > 0
                    });
                    let series = m["type"] == "series";
                    self.select(ui.ctx(), m);
                    if let Some(key) = resume {
                        if series && self.episode != key {
                            self.episode = key.clone();
                            self.lookup(ui.ctx(), &key);
                        }
                        self.show_sources = true;
                        self.recovery = Some(key);
                    }
                    return;
                }
            }
            if !self.watch.tools.news_first
                && self.kind == "home"
                && show_continue
                && self.expanded.is_none()
                && self.playback.home_news
                && self.hub.news.strip(ui, &mut self.posters)
            {
                self.hub.page = forum::Page::News;
                self.posters.mini = None;
                return;
            }
            if show_continue
                && self.kind == "home"
                && let Some(m) = self.watch.surprise(ui, rows)
            {
                self.select(ui.ctx(), m);
                return;
            }
            self.watch.discovery_controls(ui, show_continue);
            if let Some(result) = self.watch.explore.filtered(ui, &mut self.posters, rows) {
                if let Some(m) = result {
                    self.select(ui.ctx(), m);
                }
                return;
            }
            let mut explore = None;
            let profile = self.house.user();
            if self.category.is_empty() && self.kind != "home" {
                profile.include_genres(&mut shelves, self.kind == "series");
                self.genres
                    .update(ui.ctx(), &self.kind, shelves.iter().map(|(k, _)| *k));
            }
            ui.push_id((&self.kind, &self.category, self.house.index()), |ui| {
                for (key, mut items) in shelves {
                    if key == "Double Feature" {
                        continue;
                    }
                    if self.category.is_empty()
                        && let Some(genre) = self.genres.row(&self.kind, key)
                        && genre.len() >= items.len().min(8)
                    {
                        items = genre.iter().collect();
                    }
                    items.truncate(20);
                    if personal {
                        items.retain(|m| self.watch.explore.visible(m));
                    }
                    if items.is_empty()
                        || (items.len() < 4
                            && !matches!(
                                key,
                                "For you"
                                    | "Following"
                                    | "Because you watched"
                                    | "Also because you watched"
                            ))
                        || (self.category.is_empty()
                            && credits::GENRES.contains(&key)
                            && items.len() < 8)
                    {
                        continue;
                    }
                    let mut clicked = None;
                    let why;
                    let caption =
                        if matches!(key, "Because you watched" | "Also because you watched") {
                            why = format!(
                                "Because you watched {}",
                                self.watch
                                    .inspiration(usize::from(key.starts_with("Also")))
                                    .map(|m| field(m, "name"))
                                    .unwrap_or("a favorite")
                            );
                            profile.custom_label(key, &why)
                        } else {
                            profile.label(key, label)
                        };
                    ui.push_id(key, |ui| {
                        pick = pick.take().or(design::rail(
                            ui,
                            &mut self.posters,
                            caption,
                            &items,
                            &mut clicked,
                        ));
                    });
                    if clicked.is_some() {
                        explore = Some(key);
                    }
                }
            });
            if let Some(name) = explore {
                match name {
                    _ if self.kind == "home" => self.expanded = Some(name.to_owned()),
                    "Popular"
                    | "For you"
                    | "From your region"
                    | "Following"
                    | "Because you watched" => self.expanded = Some(name.to_owned()),
                    _ => self.browse_category(ui.ctx(), name.into()),
                }
                return;
            }
        } else {
            let heading = if self.category.is_empty() {
                "All titles".into()
            } else {
                self.category.clone()
            };
            pick = design::shelf(
                ui,
                &mut self.posters,
                &heading,
                &rows.iter().collect::<Vec<_>>(),
                true,
            );
        }
        if let Some(m) = pick {
            self.select(ui.ctx(), m)
        }
    }
    fn select(&mut self, ctx: &egui::Context, m: Value) {
        if self.house.user().kid
            && !self
                .house
                .approved
                .iter()
                .any(|v| v["id"] == m["id"] && v["type"] == m["type"])
        {
            return;
        }
        self.show_sources = false;
        self.posters.mini = None;
        self.discovery = Default::default();
        self.recovery = None;
        self.episode.clear();
        self.sources.clear();
        self.notice.clear();
        let id = field(&m, "id");
        let kind = field(&m, "type");
        let bases: Vec<_> = self
            .providers
            .iter()
            .filter(|p| {
                p.permits("meta") && p.supports(kind, id) && p.resources.iter().any(|r| r == "meta")
            })
            .map(|p| p.base.clone())
            .collect();

        let suffix = format!("/meta/{}/{}.json", encode(kind), encode(id));
        let expected = id.to_owned();
        let summary = preview::description(&m).to_owned();
        let poster = field(&m, "poster").to_owned();
        self.metadata = if bases.is_empty() {
            None
        } else {
            Some(Job::run(ctx, move || {
                for base in bases {
                    if let Ok(mut data) = fetch(&format!("{base}{suffix}"))
                        && data["meta"]["id"] == expected
                    {
                        if field(&data["meta"], "poster").is_empty() && !poster.is_empty() {
                            data["meta"]["poster"] = Value::String(poster);
                        }
                        if preview::description(&data["meta"]).is_empty() && !summary.is_empty() {
                            data["meta"]["description"] = Value::String(summary);
                        }
                        return Ok(data);
                    }
                }
                Err("No metadata available".into())
            }))
        };
        let credit_id = id.to_owned();
        self.crew = Some(Job::run(ctx, move || credits::crew(&credit_id)));
        let movie = kind == "movie";
        let id = id.to_owned();
        self.selected = Some(m);
        if movie {
            self.lookup(ctx, &id)
        } else if let Some(key) = self.watch.latest(&id).map(str::to_owned) {
            self.episode = key.clone();
            self.lookup(ctx, &key);
        }
    }
    fn details(&mut self, ui: &mut egui::Ui) {
        if let Some(key) = self.recovery.take() {
            let last = self.watch.last_sources.get(&key).copied();
            let choice = self.ranking.current(
                &self.source_filter.preferred(&self.playback),
                &mut self.sources,
                self.playback.low_data,
                &self.player.language,
                last,
            );
            if !self.party.active()
                && last.is_some()
                && let Some(choice) = choice
                && last == Some(sources::fingerprint(&choice.url))
            {
                self.launch_choice(ui.ctx(), key, choice);
                return;
            }
            if last.is_some()
                && !self.party.active()
                && self.sources.iter_mut().any(|(_, job)| job.poll().is_none())
            {
                ui.horizontal(|ui| {
                    crate::skeleton::inline(ui);
                    ui.label("Finding your previous source…");
                    if !ui.button("Cancel").clicked()
                        && !ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        self.recovery = Some(key);
                    }
                });
                return;
            }
            self.notice = "Previous source unavailable. Choose a source to resume playback.".into();
        }
        let compact = ui.available_width() < 820.;
        let back = ui
            .horizontal(|ui| {
                let back = ui.add(controls::action("Back")).clicked()
                    || (!self.menu_open
                        && !presentation::modal(ui.ctx())
                        && ui.input(|i| i.key_pressed(egui::Key::Escape)));
                if compact {
                    ui.selectable_value(&mut self.show_sources, false, "Details");
                    ui.selectable_value(&mut self.show_sources, true, "Sources");
                }
                back
            })
            .inner;
        if back {
            navigation::back(ui.ctx());
            if let Some(prev) = self.trail.pop() {
                self.select(ui.ctx(), prev);
                return;
            }
            self.hub.page = std::mem::take(&mut self.hub.returning);
            if std::mem::take(&mut self.calendar.returning) {
                self.calendar.open = true;
            }
            self.discovery = Default::default();
            self.selected = None;
            self.metadata = None;
            self.sources.clear();
            self.notice.clear();
            return;
        }
        let title_id = egui::Id::new(("title", field(self.selected.as_ref().unwrap(), "id")));
        let reset_page = navigation::enter(ui.ctx(), title_id);
        let (left, right) = sources::panes(ui.available_rect_before_wrap(), self.show_sources);
        if let Some(rect) = left {
            let mut pane = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            pane.shrink_clip_rect(rect);
            pane.spacing_mut().item_spacing.x = 12.;
            let scroll = navigation::pane(&pane, title_id, reset_page).auto_shrink([false, false]);
            title::scrollable(&mut pane, scroll, |ui| self.title_panel(ui));
        }
        if let (Some(rect), Some(m)) = (right, self.selected.as_ref()) {
            let id = egui::Id::new(("streams", field(m, "id"), &self.episode));
            let mut pane = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            pane.shrink_clip_rect(rect);
            pane.spacing_mut().item_spacing.x = 8.;
            self.source_panel(&mut pane, id, reset_page);
        }
    }
    fn title_panel(&mut self, ui: &mut egui::Ui) {
        let summary = self.selected.as_ref().unwrap();
        if !self.house.user().locale.trim().is_empty()
            && let Some(meta) = &mut self.metadata
            && meta.result.is_none()
        {
            meta.poll();
            if let Some(Ok(data)) = &mut meta.result
                && data["meta"]["id"] == summary["id"]
                && !field(summary, "name").is_empty()
            {
                data["meta"]["name"] = summary["name"].clone();
            }
        }
        let mut pending = false;
        let requested = self.metadata.is_some();
        let m = match self.metadata.as_mut().and_then(Job::poll) {
            Some(Ok(data)) if data["meta"]["id"] == summary["id"] => &data["meta"],
            None => {
                pending = requested;
                summary
            }
            _ => {
                ui.weak("Full credits unavailable. Showing catalog information.");
                summary
            }
        };
        let kids = self.house.user().kid;
        let waiting_episodes = pending && m["type"] == "series" && !m["videos"].is_array();
        if let Some(genre) = title::header(ui, &mut self.posters, m, kids, |ui| {
            self.house.rate(ui, m);
            self.home_index = None;
            self.watch.actions(ui, m);
        }) {
            self.kind = field(m, "type").to_owned();
            self.browse_category(ui.ctx(), genre);
            return;
        }
        if kids && waiting_episodes {
            skeleton::episodes(ui);
        }
        if self.house.user().kid {
            if m["type"] == "series"
                && let Some(id) = self.watch.episodes(ui, &mut self.posters, m, &self.episode)
            {
                self.episode = id.clone();
                self.show_sources = true;
                self.lookup(ui.ctx(), &id);
            }
            return;
        }
        if let Some((name, role, id)) =
            library::credits(ui, m, self.crew.as_mut().and_then(Job::poll))
        {
            if role == "genres" {
                self.kind = field(m, "type").to_owned();
                self.browse_category(ui.ctx(), name);
                return;
            }
            if cinemeta(ui.ctx()) {
                self.discovery.person(ui.ctx(), name, role, id);
            }
        }
        if waiting_episodes {
            skeleton::episodes(ui);
        }
        let episode = if m["type"] == "series" {
            self.watch.episodes(ui, &mut self.posters, m, &self.episode)
        } else {
            None
        };
        self.watch
            .explore
            .details(ui, m, self.watch.choices.personal);
        title::section(ui, "Playback", |ui| self.playback.controls(ui, m));
        if self.social.title(ui, &self.watch, field(m, "id"), true) {
            self.hub.forum.board = Some(m.clone());
            self.hub.forum.from_news = false;
            self.hub.page = forum::Page::Forum;
        }

        let pick = if cinemeta(ui.ctx()) {
            self.discovery.show(ui, m, &mut self.posters)
        } else {
            None
        };
        if let Some(id) = episode {
            self.episode = id.clone();
            self.show_sources = true;
            self.lookup(ui.ctx(), &id)
        }
        if let Some(title) = pick {
            self.trail.push(self.selected.take().unwrap());
            self.select(ui.ctx(), title);
        }
    }
    fn source_panel(&mut self, ui: &mut egui::Ui, id: egui::Id, reset_page: bool) {
        if (self.player.active() && ui.available_height() < 620.)
            || (!self.player.active() && !self.episode.is_empty() && ui.available_height() < 730.)
        {
            title::scrollable(
                ui,
                navigation::pane(ui, id.with("compact_sources"), reset_page)
                    .auto_shrink([false, false]),
                |ui| {
                    self.source_header(ui);
                    self.source_rows(ui);
                },
            );
            return;
        }
        let reset = self.source_header(ui);
        let mut scroll = navigation::pane(ui, id, reset_page).auto_shrink([false, false]);
        if reset {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        title::scrollable(ui, scroll, |ui| self.source_rows(ui));
    }
    fn source_header(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.player.active()
            && let Some(m) = &self.selected
        {
            let key = if self.episode.is_empty() {
                self.watch.resume_controls(ui, field(m, "id"));
                field(m, "id")
            } else {
                let meta = self
                    .metadata
                    .as_mut()
                    .and_then(Job::poll)
                    .and_then(|r| r.as_ref().ok())
                    .map(|d| &d["meta"])
                    .filter(|meta| meta["id"] == m["id"] && meta["videos"].is_array())
                    .unwrap_or(m);
                self.watch
                    .episode_card(ui, &mut self.posters, meta, &self.episode);
                &self.episode
            };
            let party_allowed =
                !self.house.user().kid && party::Title::from(m, &self.episode).is_some();
            self.play_actions(ui, key.to_owned(), party_allowed);
        }
        let mut changed = false;
        if self.playback.low_data {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui.visuals().hyperlink_color, "Low data hides 1080p and 4K");
                if ui.button("Turn off Low data").clicked() {
                    self.playback.low_data = false;
                    self.player.disable_low_data();
                    changed = true;
                }
            });
        }
        self.source_filter.controls(ui) || changed
    }
    fn play_actions(&mut self, ui: &mut egui::Ui, source_key: String, party_allowed: bool) {
        let choice = if self.sources.is_empty() {
            None
        } else {
            self.ranking.current(
                &self.source_filter.preferred(&self.playback),
                &mut self.sources,
                self.playback.low_data,
                &self.player.language,
                self.watch.last_sources.get(&source_key).copied(),
            )
        };
        let detail = choice.as_ref().map(|c| {
            format!(
                "{}   ·   {}",
                c.provider,
                if player::is_torrent(&c.url) {
                    "torrent"
                } else {
                    "web"
                }
            )
        });
        let (play, party) = controls::play_actions(ui, detail.as_deref(), party_allowed);
        if party {
            self.party.open = true;
        }
        if play && let Some(choice) = choice {
            self.launch_choice(ui.ctx(), source_key, choice);
        }
    }
    fn launch_choice(&mut self, ctx: &egui::Context, source_key: String, choice: sources::Choice) {
        if let Some(m) = &self.selected {
            let id = field(m, "id");
            match self.party.bridge(id, &self.episode) {
                Ok(bridge) => {
                    self.player.provider = choice.provider;
                    self.player.start_at = self.watch.resume(&source_key);
                    self.watch
                        .record_source(source_key, sources::fingerprint(&choice.url));
                    self.player.start(
                        ctx,
                        choice.url,
                        field(m, "name").to_owned(),
                        (id, &self.episode),
                        &self.playback,
                        bridge,
                    );
                }
                Err(err) => self.notice = err,
            }
        }
    }
    fn source_rows(&mut self, ui: &mut egui::Ui) {
        ui.weak("Torrent playback temporarily caches video and exposes your IP to peers.");
        if self.sources.is_empty() {
            ui.weak(
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|m| m["type"] == "series")
                    && self.episode.is_empty()
                {
                    "Choose an episode to see available sources."
                } else {
                    "No compatible providers enabled. Open Add-ons in the menu to install or import a provider."
                },
            );
        }
        let source_key = if self.episode.is_empty() {
            self.selected
                .as_ref()
                .map(|m| field(m, "id"))
                .unwrap_or_default()
        } else {
            &self.episode
        }
        .to_owned();
        for (name, job) in &mut self.sources {
            ui.separator();
            ui.colored_label(Color32::WHITE, RichText::new(name.as_str()).size(18.));
            match job.poll() {
                None => {
                    skeleton::sources(ui);
                }
                Some(Err(e)) => {
                    ui.label(e);
                }
                Some(Ok(data)) => {
                    let mut count = 0;
                    let mut available = 0;
                    let popular = data["streams"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(sources::seeders)
                        .max()
                        .filter(|n| *n >= 10);
                    for row in data["streams"].as_array().into_iter().flatten() {
                        let Some((label, url)) = link(row) else {
                            continue;
                        };
                        if (self.player.active() || self.house.user().kid)
                            && label == "Open provider"
                        {
                            continue;
                        }
                        available += 1;
                        if self.playback.low_data && sources::high_bandwidth(row) {
                            continue;
                        }
                        if !self.source_filter.matches(name, row, label) {
                            continue;
                        }
                        count += 1;
                        egui::Frame::NONE
                            .fill(ui.visuals().window_fill)
                            .corner_radius(7.)
                            .inner_margin(16)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let key=sources::fingerprint(&url);
                                let last=self.watch.last_sources.get(&source_key)==Some(&key);
                                let hot=popular.is_some() && sources::seeders(row)==popular;
                                if last||hot{
                                    ui.horizontal_wrapped(|ui|{
                                        if last {ui.colored_label(ui.visuals().hyperlink_color,"Last used");}
                                        if hot {ui.colored_label(egui::Color32::GOLD,"Popular").on_hover_text("Highest reported seeder count from this provider (at least 10).");}
                                    });
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(field(row, "name").replace('\n', "   ·   "))
                                            .color(ui.visuals().hyperlink_color)
                                            .strong(),
                                    )
                                    .wrap(),
                                );
                                let text =
                                    row["title"].as_str().unwrap_or(field(row, "description"));
                                for line in text.lines() {
                                    let cleaned = line
                                        .replace("👤", "Peers ")
                                        .replace("💾", "Size ")
                                        .replace("⚙", "Source ")
                                        .replace('\u{fe0f}', "");
                                    ui.add(
                                        egui::Label::new(RichText::new(cleaned).size(14.)).wrap(),
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                                    if !self.house.user().kid
                                        && !self.player.active()
                                        && label != "Open provider"
                                        && !url.split('?').next().unwrap_or("").ends_with(".m3u8")
                                        && ui
                                            .add(controls::action("Download"))
                                            .on_hover_text("Download for offline viewing")
                                            .clicked()
                                    {
                                        let title = field(self.selected.as_ref().unwrap(), "name");
                                        self.downloads.start(
                                            ui.ctx(),
                                            self.house.index(),
                                            format!("{title} {}", self.episode),
                                            url.clone(),
                                        );
                                    }
                                    if !self.house.user().kid
                                        && label == "Play"
                                        && ui
                                            .add(controls::action("Cast"))
                                            .on_hover_text("Cast or open externally")
                                            .clicked()
                                    {
                                        self.outputs.source = Some(url.clone());
                                    }
                                    if self.player.playing(&url) {
                                        ui.colored_label(
                                            ui.visuals().hyperlink_color,
                                            "Current source",
                                        );
                                    } else if ui
                                        .add(controls::action(if self.player.active() {
                                            "Switch source"
                                        } else {
                                            label
                                        }))
                                        .clicked()
                                    {
                                        if !self.watch.private && label!="Open provider" && self.playback.extras.remember {
 let pref=sources::Preference::read(name,row);
 self.playback.extras.learned=Some(pref.clone());
 self.player.remember_source(pref);
 }
 if self.player.active() {
                                            self.watch.record_source(source_key.clone(),key);
                                            self.player.provider = name.clone();
                                            self.player.manual_switch(ui.ctx(), url);
                                        } else if label == "Open provider" {
                                            if open::that_detached(&url).is_err() {
                                                self.notice = "Could not open provider".into();
                                            }
                                        } else {
                                            let m = self.selected.as_ref().unwrap();
                                            let id = field(m, "id");
                                            self.player.provider = name.clone();
                                            self.player.start_at =
                                                self.watch.resume(if self.episode.is_empty() {
                                                    id
                                                } else {
                                                    &self.episode
                                                });
                                            match self.party.bridge(id, &self.episode) {
                                                Ok(bridge) => {self.watch.record_source(source_key.clone(),key); self.player.start(
                                                    ui.ctx(),
                                                    url,
                                                    field(m, "name").to_owned(),
                                                    (
                                                        id,
                                                        if m["type"] == "series" {
                                                            &self.episode
                                                        } else {
                                                            ""
                                                        },
                                                    ),
                                                    &self.playback,
                                                    bridge,
                                                );},
                                                Err(err) => self.notice = err,
                                            }
                                        }
                                    }
                                });
                            });
                    }
                    if count == 0 {
                        if available == 0 {
                            presentation::state(
                                ui,
                                "No supported sources",
                                "Try another provider or check the enabled add-ons.",
                            );
                        } else {
                            presentation::state(
                                ui,
                                "No matching sources",
                                "Clear the filters or try a different quality.",
                            );
                        }
                    }
                }
            }
        }
    }
    fn continuity(&mut self, ctx: &egui::Context) {
        let Some(m) = &self.selected else { return };
        let id = field(m, "id");
        let key = &self.player.key;
        if key.is_empty() || key.split(':').next() != Some(id) {
            return;
        }
        if !self.watch.private
            && let Some((at, len, end)) = self.player.progress()
        {
            self.watch.checkpoint(m, key, at, len, end);
            if end || at >= len * 0.95 {
                self.watch.interrupted = None;
            } else if at >= 2. && self.watch.interrupted.as_ref() != Some(key) {
                self.watch.interrupted = Some(key.clone());
            }
        }
        if self.party.active() {
            self.player.next_label = None;
            return;
        }
        if self.advancing.is_none()
            && !self.player.advance
            && self
                .player
                .quality_prompt(ctx, &self.source_filter, &mut self.sources)
        {
            return;
        }
        let torrent = self.player.torrent();
        if self.advancing.is_none()
            && !self.player.advance
            && let Some(skip) = self.player.retry_candidates(ctx)
            && let Some(choice) = self.source_filter.preferred(&self.playback).best(
                &mut self.sources,
                self.playback.low_data,
                &self.house.user().language,
                None,
                Some(torrent),
                skip,
            )
        {
            self.watch
                .record_source(self.player.key.clone(), sources::fingerprint(&choice.url));
            self.player.provider = choice.provider;
            self.player.switch(ctx, choice.url);
            return;
        }
        let key = &self.player.key;
        let meta = self
            .metadata
            .as_mut()
            .and_then(Job::poll)
            .and_then(|r| r.as_ref().ok())
            .map(|d| &d["meta"])
            .unwrap_or(m);
        let next = library::progress::next(meta, key);
        self.player.next_label = next.as_ref().map(|v| v.1.clone());
        self.prepare_next(ctx, next.as_ref().map(|v| v.0.as_str()));
        if std::mem::take(&mut self.player.advance)
            && self.advancing.is_none()
            && let Some((episode, _)) = next
        {
            if let Some(mut up) = self.upcoming.take()
                && up.episode == episode
                && let Some(prepared) = up.prepared.take()
                && prepared.ready()
            {
                let url = self.player.promote(prepared, ctx);
                self.watch
                    .record_source(episode.clone(), sources::fingerprint(&url));
                self.episode = episode;
                self.ranking = Default::default();
                self.sources = up.jobs;
                ctx.request_repaint();
                return;
            }
            self.advancing = Some(episode.clone());
            self.lookup(ctx, &episode);
            self.player.cancel_next();
        }
        let Some(episode) = self.advancing.clone() else {
            return;
        };
        let mut cancel = false;
        let close = player::side_panel(ctx, "loading_episode", "Loading episode", |ui| {
            skeleton::compact(ui, 1);
            cancel = ui.button("Cancel").clicked();
        });
        if cancel || close {
            self.advancing = None;
            self.lookup(ctx, &self.episode.clone());
            return;
        }
        let preferred = self
            .sources
            .iter_mut()
            .find(|(name, _)| name == &self.player.provider);
        let last = self.watch.last_sources.get(&episode).copied();
        let mut choice = None;
        if let Some(provider) = preferred {
            if provider.1.poll().is_none() {
                return;
            }
            choice = self.source_filter.preferred(&self.playback).best(
                std::slice::from_mut(provider),
                self.playback.low_data,
                &self.player.language,
                last,
                Some(torrent),
                &[],
            );
        }
        if choice.is_none() && self.playback.failover {
            choice = self.source_filter.preferred(&self.playback).best(
                &mut self.sources,
                self.playback.low_data,
                &self.player.language,
                last,
                Some(torrent),
                &[],
            );
            if choice.is_none() && self.sources.iter_mut().any(|(_, job)| job.poll().is_none()) {
                return;
            }
        }
        self.advancing = None;
        self.episode = episode;
        if let Some(sources::Choice { url, provider, .. }) = choice {
            self.player.provider = provider;
            let m = self.selected.as_ref().unwrap();
            self.watch
                .record_source(self.episode.clone(), sources::fingerprint(&url));
            self.player.start_at = self.watch.resume(&self.episode);
            self.player.start(
                ctx,
                url,
                field(m, "name").to_owned(),
                (field(m, "id"), &self.episode),
                &self.playback,
                None,
            );
        } else {
            self.player.close(ctx);
            self.show_sources = true;
            self.notice = "No matching source for the next episode. Choose one to continue.".into();
        }
    }
    fn manage_providers(&mut self, ui: &mut egui::Ui) {
        let before = self
            .providers
            .iter()
            .filter(|p| p.enabled)
            .map(|p| (p.base.clone(), p.denied.clone()))
            .collect::<Vec<_>>();
        self.addons(ui);
        if !before.iter().eq(self
            .providers
            .iter()
            .filter(|p| p.enabled)
            .map(|p| (p.base.clone(), p.denied.clone()))
            .collect::<Vec<_>>()
            .iter())
        {
            self.genres = Default::default();
            self.calendar = Default::default();
            self.discovery = Default::default();
            self.metadata = None;
            self.hub.forum.reset_catalog();
            if let Some((video, _, _)) = &mut self.browse_video {
                let services = self
                    .providers
                    .iter()
                    .filter(|p| {
                        p.permits("subtitles") && p.resources.iter().any(|r| r == "subtitles")
                    })
                    .map(|p| (p.name.clone(), p.base.clone()))
                    .collect::<Vec<_>>();
                video.apply_browse_preferences(&self.playback, &services);
            }
            let notice = std::mem::take(&mut self.notice);
            self.query.clear();
            self.search(ui.ctx());
            self.settings = true;
            self.notice = notice;
            ui.ctx().request_repaint();
        }
    }
    fn addons(&mut self, ui: &mut egui::Ui) {
        use addon_manager::View;
        let prev = self.addon_manager.view;
        self.addon_manager.toolbar(
            ui,
            self.providers.len(),
            self.install.is_some() || self.migration.busy(),
        );
        if prev != self.addon_manager.view {
            self.migration = Default::default();
            self.address.clear();
            self.notice.clear();
        }
        if self.addon_manager.view == View::Installed {
            ui.horizontal_wrapped(|ui| {
                for (name, base) in OFFICIAL {
                    if !self.providers.iter().any(|p| p.base == base)
                        && ui
                            .add_enabled(
                                self.install.is_none(),
                                egui::Button::new(format!("+ {name}")),
                            )
                            .on_hover_text("Install this add-on")
                            .clicked()
                    {
                        self.install = Some((
                            base.into(),
                            Job::start(ui.ctx(), format!("{base}/manifest.json")),
                        ));
                        self.notice.clear();
                    }
                }
            });
            let chosen = self
                .addon_manager
                .list(ui, &mut self.providers, &mut self.posters);
            if let Some((kind, name, url)) = chosen {
                let url = series_catalog(&url, &self.watch.titles).unwrap_or(url);
                if url.is_empty() {
                    self.notice = "Save a series or watch an episode first.".into();
                    return;
                }
                self.notice.clear();
                self.kind = kind;
                self.settings = false;
                self.profile_page = false;
                self.category = name;
                self.selected = None;
                self.query.clear();
                self.submitted.clear();
                self.labels = None;
                self.home_index = None;
                self.expanded = None;
                self.catalog = Some(Job::start(ui.ctx(), url));
                return;
            }
        } else if self.addon_manager.view == View::Migrate {
            ui.set_max_width(780.);
            title::section(ui, "Migrate from Stremio", |ui| {
                self.migration.ui(ui, &mut self.providers)
            });
        } else {
            ui.set_max_width(680.);
            title::section(ui, "Install a manifest", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.address)
                        .password(true)
                        .desired_width(ui.available_width().min(460.))
                        .hint_text("https://…/manifest.json"),
                );
                ui.horizontal(|ui| {
                    if motion::install(ui,self.install.is_some())
                    {
                        if let Some(base) = imports::manifest_base(&self.address) {
                            let url = format!("{base}/manifest.json");
                            self.install = Some((base.into(), Job::start(ui.ctx(), url)));
                            self.notice.clear();
                        } else {
                            self.notice =
                                "Enter an HTTPS or stremio manifest URL ending in /manifest.json."
                                    .into()
                        }
                    }
                });
            });
        }
        ui.weak("Enabled providers can receive title and episode IDs. Review each permission below. Windows protects stored links for your Windows user.");
        if let Some((base, job)) = &mut self.install {
            if let Some(result) = job.poll() {
                match result
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|v| Provider::parse(base.clone(), v))
                {
                    Ok(p) => {
                        self.providers.retain(|old| old.base != p.base);
                        self.providers.push(p);
                        self.address.clear();
                        self.addon_manager = Default::default();
                        self.notice.clear();
                        ui.ctx().request_repaint();
                    }
                    Err(e) => self.notice = e,
                }
                self.install = None;
            } else {
                crate::skeleton::inline(ui);
            }
        }
    }
}
fn link(row: &Value) -> Option<(&'static str, String)> {
    for (key, label) in [("url", "Play"), ("externalUrl", "Open provider")] {
        let u = field(row, key);
        if u.starts_with("https://") || u.starts_with("http://") {
            return Some((
                if label == "Play"
                    && u.split(['?', '#'])
                        .next()
                        .unwrap_or("")
                        .to_lowercase()
                        .ends_with(".torrent")
                {
                    "Play torrent"
                } else {
                    label
                },
                u.into(),
            ));
        }
        if u.starts_with("magnet:?xt=urn:btih:") {
            return Some(("Play torrent", u.into()));
        }
    }
    magnet(row).map(|u| ("Play torrent", u))
}
impl eframe::App for App {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        television::input(
            ctx,
            raw,
            self.playback.tv_mode && !self.house.locked && !self.player.mini(),
            self.playback.large_text && !self.player.mini(),
            self.player.direct_input() && !self.party.open,
        );
    }
    fn auto_save_interval(&self) -> std::time::Duration {
        Duration::from_secs(if self.player.active() { 5 } else { 15 })
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("release_seen", self.notes.0.clone());
        eframe::set_value(storage, "downloads", &self.downloads);
        self.house.save(storage, &self.watch);
        eframe::set_value(storage, "source_filters", &self.source_filter);
        if let Ok(j) = serde_json::to_string(&self.watch) {
            storage.set_string("library", j)
        }
        eframe::set_value(storage, "playback", &self.playback);
        eframe::set_value(storage, "theme", &self.palette);
        eframe::set_value(storage, "providers", &self.providers)
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        self.taskbar.sync(frame, self.palette);
        if !self.player.mini() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            if self.player.active() || self.browse_video.is_some() {
                let video = self
                    .browse_video
                    .as_ref()
                    .map(|v| &v.0)
                    .unwrap_or(&self.player);
                self.watch.interrupted = if !self.watch.private
                    && self.playback.quick_resume
                    && video.can_park()
                    && self.watch.resume(&video.key) > 0
                    && !self.party.active()
                {
                    Some(video.key.clone())
                } else {
                    None
                };
            }
            self.browse_video = None;
            self.upcoming = None;
            self.player.stop_for_shutdown();
            self.posters.preview.suspend();
            return;
        }
        // eframe applies viewport commands after presenting the painted frame.
        #[cfg(windows)]
        if std::mem::take(&mut self.maximize_after_paint) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        presentation::accessibility(
            ctx,
            self.palette,
            self.playback.high_contrast,
            self.playback.reduce_motion,
        );
        if let Some(splash) = &mut self.startup {
            if splash.show(ctx, self.playback.reduce_motion) {
                return;
            }
            if splash.finished() {
                self.startup = None;
            }
        }
        self.posters.begin_frame(ctx);
        self.posters.preview.tick();
        if !self.player.fullscreen() && !self.player.mini() {
            chrome::title_bar(ctx);
        }
        let help = television::shortcuts(ctx, self.player.active(), self.player.mini());
        if help
            || self.house.locked
            || self.player.mini()
            || (self.posters.menu.is_some()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
        {
            self.posters.menu = None;
        }
        self.draw(ctx);
        if ctx
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::new("persist-profile-reset")))
            .unwrap_or(false)
            && let Some(storage) = frame.storage_mut()
        {
            self.save(storage);
            storage.flush();
        }
        if !self.player.active() {
            if let Some(startup) = &mut self.startup {
                startup.prompt(ctx);
            } else {
                self.notes.show(ctx);
            }
        }
        let (video, meta) = self
            .browse_video
            .as_ref()
            .map(|v| (&v.0, v.1.as_ref()))
            .unwrap_or((&self.player, self.selected.as_ref()));
        self.presence.tick(
            &self.watch,
            self.house.locked || self.house.user().kid,
            meta,
            video.activity(),
            video.progress(),
        );
        if !self.player.active()
            || self.party.active()
            || !self.playback.extras.prebuffer
            || self.playback.low_data
        {
            self.upcoming = None;
        }
        self.browse_overlay(ctx);
        let menu_open = self.posters.menu.is_some();
        if self
            .posters
            .menu
            .as_ref()
            .is_some_and(|menu| menu.show(ctx, &mut self.watch))
        {
            self.posters.menu = None;
        }
        if self.house.locked {
            self.notice.clear();
            presentation::clear(ctx);
        } else if !self.player.mini() {
            if !self.notice.is_empty() {
                presentation::notify(ctx, std::mem::take(&mut self.notice));
            }
            presentation::notifications(ctx);
        }
        television::highlight(ctx);
        if !self.player.fullscreen() {
            chrome::resize_edges(ctx);
        }
        let editing = ctx.output(|o| o.ime.is_some()) || navigation::search_focused(ctx);
        if editing
            || !self.playback.hover_trailers
            || self.browse_video.is_some()
            || help
            || presentation::modal(ctx)
            || menu_open
            || self.posters.scrolling
        {
            self.posters.preview.suspend();
            #[cfg(windows)]
            if editing {
                instance::focus_editor(frame);
            }
        } else {
            self.posters.preview.finish(ctx, frame);
        }
    }
}
impl App {
    fn feature_settings(&mut self, ui: &mut egui::Ui, filter: &settings_search::Filter) {
        use player::panel::switch;
        let p = &mut self.playback;
        filter.section(ui, "Playback extras", |ui| {
            crate::extras::settings(ui, p);
        });
        filter.section(ui, "Quick Resume", |ui| {
            let was = p.quick_resume && p.disk_resume;
            switch(
                ui,
                "Keep the last session ready for 5 minutes",
                &mut p.quick_resume,
            );
            ui.weak("Closing the player pauses it. Use Resume to return without reloading. A paused stream may stay connected.");
            if p.quick_resume {
                switch(ui, "Reuse torrent data after restart", &mut p.disk_resume);
                ui.weak("One video per installation, up to 2 GB for 30 minutes. Stored locally without encryption. Expired data is cleared on next launch if the app is closed.");
            }
            if (was && !(p.quick_resume && p.disk_resume))
                || ui.button("Clear Quick Resume cache").clicked()
            {
                quick::clear();
                if self.parked_until.take().is_some() {
                    self.browse_video = None;
                    self.watch.interrupted = None;
                }
                self.notice = "Quick Resume cache cleanup requested.".into();
            }
        });
        filter.section(ui, "Browsing features", |ui| {
            switch(
                ui,
                "Continue in mini player when browsing",
                &mut p.browse_mini,
            );
            switch(ui, "Play trailers on hover", &mut p.hover_trailers);
            switch(ui, "News on Home", &mut p.home_news);
        });
        filter.section(ui, "Player features", |ui| {
            switch(ui, "Timeline thumbnail previews", &mut p.thumbnails);
            switch(ui, "Buffer and network text", &mut p.buffer_network_text);
            switch(ui, "Automatically switch failed sources", &mut p.failover);
            switch(ui, "Low data · hide 1080p and 4K", &mut p.low_data);
            switch(ui, "Adaptive buffering", &mut p.adaptive);
            switch(ui, "Play next episode", &mut p.autoplay);
            switch(ui, "Auto-skip intro", &mut p.intro);
            switch(ui, "Auto-skip recap", &mut p.recap);
            switch(ui, "Auto-skip outro", &mut p.outro);
            switch(ui, "Floating comments", &mut p.floating_chat);
        });
    }
    fn browse_overlay(&mut self, ctx: &egui::Context) {
        use player::BrowseAction;
        let Some((video, title, _)) = &mut self.browse_video else {
            return;
        };
        if self.house.locked || self.player.active() || self.party.active() {
            self.parked_until = None;
            self.browse_video = None;
            return;
        }
        if let Some(m) = title
            && let Some((at, len, end)) = video.progress()
        {
            self.watch.checkpoint(m, &video.key, at, len, end);
        }
        if let Some((_, _, ended)) = video.progress()
            && self.playback.extras.due(ended)
        {
            self.browse_video = None;
            self.parked_until = None;
            self.watch.interrupted = None;
            self.notice = "Sleep timer finished.".into();
            return;
        }
        let action = if let Some(until) = self.parked_until {
            if self.watch.private
                || !self.playback.quick_resume
                || std::time::Instant::now() >= until
                || !video.can_park()
            {
                self.browse_video = None;
                self.parked_until = None;
                self.watch.interrupted = None;
                return;
            }
            ctx.request_repaint_after(until.saturating_duration_since(std::time::Instant::now()));
            let mut resume = false;
            let mut dismiss = false;
            egui::Area::new(egui::Id::new("quick_resume"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0., -20.))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::window(ui.style())
                        .corner_radius(12.)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.add(controls::action("Resume")).clicked() {
                                    resume = true;
                                }
                                let name = video
                                    .details
                                    .as_ref()
                                    .map(|d| d.0.as_str())
                                    .unwrap_or("Last video");
                                ui.add_sized(
                                    [210., 32.],
                                    egui::Label::new(format!(
                                        "{}  ·  {}",
                                        player::clock(video.time().unwrap_or_default() as f64),
                                        name
                                    ))
                                    .truncate(),
                                );
                                dismiss = ui.button("Dismiss").clicked();
                            });
                        });
                });
            if dismiss {
                self.browse_video = None;
                self.parked_until = None;
                self.watch.interrupted = None;
                return;
            }
            if !resume {
                return;
            }
            self.parked_until = None;
            video.park(false);
            BrowseAction::Restore
        } else if !self.playback.browse_mini {
            BrowseAction::Stop
        } else {
            video.browse_view(ctx)
        };
        self.playback
            .sub_language
            .clone_from(&video.preferences().sub_language);
        self.playback.sub_service = video.preferences().sub_service;
        match action {
            BrowseAction::Stay if self.playback.browse_mini => (),
            BrowseAction::Stop
                if !self.watch.private
                    && self.playback.quick_resume
                    && video.can_park()
                    && video.park(true) =>
            {
                self.parked_until = Some(std::time::Instant::now() + Duration::from_secs(300));
                ctx.request_repaint();
            }
            BrowseAction::Restore => {
                let (mut video, title, ep) = self.browse_video.take().unwrap();
                if video.catalog
                    && let Some(m) = title
                {
                    self.open_release(ctx, m, ep);
                }
                video.apply_browse_preferences(&self.playback, &self.player.subtitles);
                self.player = video;
                ctx.request_repaint();
            }
            _ => {
                self.browse_video = None;
                self.watch.interrupted = None;
            }
        }
    }
    fn draw(&mut self, ctx: &egui::Context) {
        if privacy::reader(ctx) {
            self.posters.preview.suspend();
            return;
        }
        if self.profile_page || self.selected.is_some() || self.house.locked {
            self.home_index = None;
        }
        if self.house.locked {
            self.calendar = Default::default();
            self.hub = Default::default();
            self.outputs = Default::default();
            self.community = Default::default();
            self.downloads.hide();
            self.posters.clear();
            self.party = Default::default();
            self.social = Default::default();
            let previous = self.house.index();
            if self.house.picker(ctx, &mut self.watch) {
                self.profile_tab = "Library";
                self.settings_query.clear();
                if !self.house.user().kid {
                    self.watch.restore_session(ctx);
                }
                let old = profiles::Devices {
                    theme: self.palette,
                    providers: std::mem::take(&mut self.providers),
                    filter: std::mem::take(&mut self.source_filter),
                    playback: std::mem::take(&mut self.playback),
                };
                let next = self.house.swap_settings(previous, old);
                let prefs = next.unwrap_or_else(|| profiles::Devices {
                    theme: Default::default(),
                    filter: Default::default(),
                    playback: Default::default(),
                    providers: vec![],
                });
                self.palette = prefs.theme;
                self.palette.apply(ctx);
                self.source_filter = prefs.filter;
                self.providers = prefs.providers;
                self.providers.retain(|p| !p.bundled_legacy());
                self.migration = Default::default();
                self.addon_manager = Default::default();
                self.playback = prefs.playback;
                self.house
                    .presets()
                    .activate(&mut self.playback, &mut self.watch);
                self.address.clear();
                self.install = None;
                self.discovery = Default::default();
                self.episode.clear();
                let guard = self.player.shutdown_guard.take();
                self.player = Default::default();
                self.player.shutdown_guard = guard;
                self.menu_open = false;
                self.kind = "home".into();
                self.query.clear();
                self.search(ctx);
                ctx.request_repaint();
            }
            return;
        }
        let enabled = self.providers.iter().any(Provider::cinema);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("cinemeta.catalog"), enabled));
        let kids = self.house.user().kid;
        if enabled
            && !kids
            && !self.player.active()
            && !self.house.locked
            && !self.watch.private
            && self.watch.choices.personal
            && self.watch.tools.releases
        {
            self.calendar.notify_followed(ctx, &mut self.watch);
        }
        if !kids {
            self.downloads.poll();
            self.watch.sync_tick(ctx);
            if !self.watch.private {
                self.watch.trakt_tick(
                    ctx,
                    self.browse_video
                        .as_ref()
                        .and_then(|v| v.0.activity())
                        .or_else(|| self.player.activity()),
                );
            }
        }
        self.player.profile = (!self.watch.private).then_some(self.house.index());
        self.player.kids = kids;
        self.player.language = self.house.user().language.clone();
        if !self.player.active() {
            self.player.subtitles = self
                .providers
                .iter()
                .filter(|p| p.permits("subtitles") && p.resources.iter().any(|r| r == "subtitles"))
                .map(|p| (p.name.clone(), p.base.clone()))
                .collect();
        }
        if self.party.auth.is_some() && !self.watch.signed_in() {
            self.party = Default::default();
        }
        self.party.auth = self.watch.room_token();
        self.party.suggest_name(self.house.user().nav_avatar().0);
        if !self.player.active() {
            self.party.idle();
        }
        self.posters.low_data = self.playback.low_data;
        self.posters.preview.disabled = !self.playback.hover_trailers;
        self.posters.reduce_motion = self.playback.reduce_motion;
        self.posters.cache_mb = self.playback.cache_mb;
        self.posters.artwork_tint = self.playback.artwork_tint;

        if !kids {
            if let Some(error) = self.player.input(ctx, &self.party, &self.playback) {
                self.notice = error;
            }
        }
        if self.player.active() {
            self.posters.clear();
            self.menu_open = false;
            self.continuity(ctx);
            if !self.party.active() && self.player.sleep_due() {
                self.player.close(ctx);
                self.playback.extras.sleep = false;
                self.playback.extras.started = None;
                self.advancing = None;
                self.watch.interrupted = None;
                self.notice = "Sleep timer finished.".into();
                ctx.request_repaint();
                return;
            }
            if !self.player.active() {
                return;
            }
            self.player.loading = self.advancing.is_some();
            if self.player.catalog
                && self.player.details.is_none()
                && let Some(summary) = self.selected.as_ref()
            {
                let loaded = self.metadata.as_ref().is_none_or(|j| j.result.is_some());
                let m = self
                    .metadata
                    .as_mut()
                    .and_then(Job::poll)
                    .and_then(|r| r.as_ref().ok())
                    .map(|d| &d["meta"])
                    .unwrap_or(summary);
                let ep = m["videos"]
                    .as_array()
                    .and_then(|vs| vs.iter().find(|v| v["id"] == self.episode));
                let description = ep
                    .map(preview::description)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| preview::description(m));
                let subtitle = if let Some(v) = ep {
                    format!(
                        "S{} E{}  ·  {}",
                        v["season"],
                        v.get("episode").unwrap_or(&v["number"]),
                        if field(v, "name").is_empty() {
                            field(v, "title")
                        } else {
                            field(v, "name")
                        }
                    )
                } else {
                    [field(m, "releaseInfo"), field(m, "runtime")]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join("  ·  ")
                };
                if ep.is_some() || (self.episode.is_empty() && !description.is_empty()) || loaded {
                    self.player.details =
                        Some((field(m, "name").into(), subtitle, description.into()));
                }
            }
            self.player.sync_timings(ctx, &self.watch);
            self.player.show(ctx, &mut self.party);
            if self.player.browse {
                self.player.browse = false;
                self.playback = self.player.preferences().clone();
                let video = std::mem::take(&mut self.player);
                self.player.shutdown_guard = video.shutdown_guard.clone();
                self.parked_until = None;
                self.browse_video = Some((video, self.selected.clone(), self.episode.clone()));
                self.party.open = false;
                ctx.request_repaint();
                return;
            }
            if !self.player.active() {
                self.watch.interrupted = None;
            }
            if self.player.active()
                && self.player.drawer
                && self.player.catalog
                && let Some(summary) = self.selected.as_ref()
            {
                self.posters.poll(ctx);
                let m = self
                    .metadata
                    .as_mut()
                    .and_then(Job::poll)
                    .and_then(|r| r.as_ref().ok())
                    .map(|d| &d["meta"])
                    .unwrap_or(summary);
                if let Some(key) = self.watch.drawer(
                    ctx,
                    &mut self.posters,
                    m,
                    &mut self.player,
                    !self.party.active() && self.advancing.is_none(),
                ) {
                    self.player.drawer = false;
                    self.player.cancel_next();
                    self.advancing = Some(key.clone());
                    self.lookup(ctx, &key);
                }
            }
            if !self.player.active() && self.advancing.take().is_some() {
                self.lookup(ctx, &self.episode.clone());
            }
            if self.player.chat
                && let Some(m) = &self.selected
            {
                let media = if self.episode.is_empty() {
                    field(m, "id")
                } else {
                    &self.episode
                };
                self.social.chat(ctx, &self.watch, media, &mut self.player);
            }
            self.playback = self.player.preferences().clone();
            self.social.floating(ctx, &self.watch, &self.player);
            if self.player.active() && self.party.open {
                let current = self
                    .selected
                    .as_ref()
                    .and_then(|m| party::Title::from(m, &self.episode))
                    .filter(|t| {
                        self.player.key
                            == if t.episode.is_empty() {
                                &t.id
                            } else {
                                &t.episode
                            }
                            .as_str()
                    });
                let mut pick = None;
                let was_active = self.party.active();
                let close = player::side_panel(ctx, "watch_party", "Watch party", |ui| {
                    ScrollArea::vertical().follow(ui, |ui| {
                        pick = self.party.panel(ui, current, true);
                    });
                });
                if let Some(t) = pick {
                    self.player.close(ctx);
                    self.open_release(
                        ctx,
                        serde_json::json!({"id":t.id,"name":t.name,"type":t.kind}),
                        t.episode,
                    );
                    return;
                }
                if std::mem::take(&mut self.party.browse) {
                    self.player.close(ctx);
                    self.close_pages();
                    self.kind = "home".into();
                    self.query.clear();
                    self.search(ctx);
                    return;
                }
                if close || (was_active && !self.party.active()) {
                    self.party.open = false;
                }
            }
            if self.player.explorer {
                let close = player::side_panel(ctx, "source_explorer", "Switch source", |ui| {
                    ui.weak("Continue from the current playback time");
                    self.source_panel(ui, egui::Id::new("source_explorer"), false);
                });
                if close {
                    self.player.explorer = false;
                }
            }
            return;
        }
        if !self.watch.signed_in() {
            self.community = Default::default();
            self.hub.forum.clear_private_posts();
            self.social = Default::default();
        }
        if kids {
            egui::TopBottomPanel::top("kids").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Kids");
                    if ui.button("Switch profile").clicked() {
                        self.house.lock();
                    }
                })
            });
            if self.selected.is_none() {
                self.posters.poll(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    presentation::page(ui, "kids");
                    navigation::page_scroll(ui, "kids").follow(ui, |ui| {
                        let items: Vec<_> = self.house.approved.iter().collect();
                        if items.is_empty() {
                            presentation::state(
                                ui,
                                "No approved titles yet",
                                "An adult can add movies and shows from the title details page.",
                            );
                        }
                        if let Some(title) =
                            design::shelf(ui, &mut self.posters, "Approved titles", &items, true)
                        {
                            self.select(ctx, title);
                        }
                    })
                });
                return;
            }
        } else {
            self.navigation(ctx);
            if self.hub.page != forum::Page::Closed {
                self.posters.poll(ctx);
                self.hub_page(ctx);
                return;
            }
            if self.calendar.open {
                if !cinemeta(ctx) {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        presentation::state(
                            ui,
                            "Calendar unavailable",
                            "Enable Cinemeta in Add-ons to view releases.",
                        );
                    });
                    return;
                }
                self.posters.poll(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        navigation::back(ctx);
                        self.calendar.back();
                        return;
                    }
                    presentation::page(ui, "calendar");
                    if let Some((m, episode)) =
                        self.calendar.page(ui, &mut self.watch, &mut self.posters)
                    {
                        self.open_release(ctx, m, episode);
                        self.calendar.returning = true;
                    }
                });
                return;
            }
            if self.party.open || self.downloads.open || self.outputs.source.is_some() {
                self.utility_page(ctx);
                return;
            }
        }
        self.posters.poll(ctx);
        let page = if self.settings {
            egui::Id::new(("addons", self.addon_manager.view as u8))
        } else if let Some(title) = &self.selected {
            egui::Id::new(("details", field(title, "id"), &self.episode))
        } else if self.profile_page {
            egui::Id::new(("profile", self.house.index(), self.profile_tab))
        } else {
            egui::Id::new((
                "catalog",
                &self.kind,
                &self.submitted,
                &self.category,
                &self.expanded,
            ))
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(0))
            .show(ctx, |ui| {
                presentation::page(ui,page);
                if !self.settings && self.selected.is_some() {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(presentation::margin(ui), 12))
                        .show(ui, |ui| {
                            self.details(ui);
                        });
                    return;
                }
                navigation::page_scroll(ui,page)
                    .auto_shrink([false, false])
                    .follow(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(presentation::margin(ui), 14))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                if self.settings {
                                    self.manage_providers(ui);
                                } else if self.profile_page {
                                    ui.spacing_mut().item_spacing = egui::vec2(10., 10.);
                                    ui.spacing_mut().button_padding = egui::vec2(14., 8.);
                                    ui.spacing_mut().interact_size.y = 34.;
                                    ui.visuals_mut().widgets.inactive.corner_radius =
                                        egui::CornerRadius::same(8);
                                    ui.visuals_mut().widgets.hovered.corner_radius =
                                        egui::CornerRadius::same(8);
                                    ui.visuals_mut().widgets.active.corner_radius =
                                        egui::CornerRadius::same(8);
                                    self.house.dashboard(ui, &self.watch, &mut self.profile_tab);
                                    match self.profile_tab {
                                        "Preferences"=>{
                                        let filter = settings_search::search(ui, &mut self.settings_query);
                                        let retained=self.playback.quick_resume;
                                        if filter.matches("Profile presets") && self.house.presets().settings(ui,&mut self.playback,&mut self.watch){
                                            presentation::notify(ctx,"Profile preset applied.");
                                            if retained && !self.playback.quick_resume {
                                                quick::clear();
                                                if self.parked_until.take().is_some(){self.browse_video=None;}
                                                self.watch.interrupted=None;
                                            }
                                            ui.ctx().request_repaint();
                                        }
                                        if filter.matches("Accessibility") { presentation::access_settings(ui,&mut self.playback); }
                                        if filter.matches("Discovery tools") { self.watch.tools.settings(ui); }
                                        self.feature_settings(ui, &filter);
                                        filter.section(ui,"Display and performance",|ui|{
                                            crate::player::panel::switch(ui,"TV mode · larger interface",&mut self.playback.tv_mode);
                                            television::controller_feedback(ui);


                                            crate::player::panel::switch(ui,"Tint featured banners with artwork colors",&mut self.playback.artwork_tint);
                                            ui.add(egui::Slider::new(&mut self.playback.cache_mb,32..=256).text("Artwork memory budget (MB)"));
                                            ui.weak(self.posters.usage());
                                            if ui.button("Clear cached artwork").clicked(){self.posters.clear_artwork();}
                                        });
                                        self.home_index=None;
                                        self.house.preferences(ui, &filter);
                                        },
                                        "Privacy" => {title::section(ui,"Private browsing",|ui| {crate::player::panel::switch(ui,"Private mode for this session",&mut self.watch.private); ui.weak("Pauses history, source learning, Trakt playback reports and presence. Providers and parties can still see requests.");});self.watch.presence_ui(ui,&self.presence);self.watch.choices.page(ui);self.data_controls(ui)},
"Account" => title::section(ui, "Cielata account", |ui| {
                                            self.watch.cloud_ui(ui)
                                        }),
                                        "Community" => {
 self.watch.presence_ui(ui,&self.presence);
                                            if let Some(m) = self.community.show(
                                                ui,
                                                &self.watch,
                                                self.party.invite_link(),
                                            ) {
                                                self.select(ui.ctx(), m)
                                            }
                                        }
                                        "Library" => {
                                            ui.horizontal_wrapped(|ui|{
 ui.heading("Your library");
 ui.label(RichText::new(format!("{} saved   ·   {} watched",self.watch.saved.len(),self.watch.watched.len())).color(Color32::from_gray(190)));
 });
                                            if let Some(m) = self.watch.page(ui, &mut self.posters)
                                            {
                                                self.select(ui.ctx(), m)
                                            }
                                            self.house.rating_history(ui);
                                            self.watch.integrations(ui);
                                        }
                                        _ => {}
                                    }
                                } else {
                                    self.library(ui)
                                }
                            });
                    });
            });
    }
}
fn main() -> eframe::Result {
    #[cfg(windows)]
    let instance = match storage::root().and_then(|path| instance::acquire(&path)) {
        Ok(Some(instance)) => instance,
        Ok(None) => return Ok(()),
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("Cielata")
                .set_description(format!(
                    "Could not check for another running copy.\n{error}"
                ))
                .show();
            return Ok(());
        }
    };
    #[cfg(windows)]
    let tag = instance.tag.clone();
    #[cfg(windows)]
    if let Ok(root) = storage::root() {
        storage::collect_abandoned(&root.join("temp"));
    }
    let persistence_path = match storage::settings() {
        Ok(path) => {
            analytics::start(path.parent().expect("settings folder"));
            Some(path)
        },
        Err(error) => {
            rfd::MessageDialog::new().set_title("Cielata needs a writable folder")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!("Cielata cannot use its Data folder. Extract the app to a folder you can write to, then launch it again.\n\n{error}"))
                .show();
            return Ok(());
        }
    };
    let (guard, finished) = std::sync::mpsc::channel();
    #[cfg(windows)]
    let maximize = std::rc::Rc::new(std::cell::Cell::new(false));
    let result = eframe::run_native(
        "Cielata",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_app_id("Cielata")
                .with_decorations(false)
                .with_resizable(true)
                .with_icon(design::app_icon())
                .with_inner_size([1320., 820.])
                .with_min_inner_size([540., 420.]),
            persistence_path,
            #[cfg(windows)]
            window_builder: Some({
                let maximize = maximize.clone();
                Box::new(move |builder| startup::defer_maximize(builder, &maximize))
            }),
            ..Default::default()
        },
        Box::new(move |cc| {
            #[cfg(windows)]
            instance::register(cc, &tag)?;
            let mut app = App::new(cc);
            #[cfg(windows)]
            {
                app.maximize_after_paint = maximize.get();
            }
            app.player.shutdown_guard = Some(guard);
            Ok(Box::new(app))
        }),
    );
    // The window is gone. Let mpv and torrent workers release files off the UI path.
    #[cfg(windows)]
    drop(instance);
    let _ = finished.recv_timeout(Duration::from_secs(4));
    result
}

#[cfg(test)]
mod desktop_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn manifest_filters() {
        let p=Provider::parse(TORRENTIO.into(),&json!({"name":"Torrentio","resources":[{"name":"stream","types":["movie","series"],"idPrefixes":["tt"]}]})).unwrap();
        assert!(p.accepts("series", "tt123:1:2"));
        assert!(!p.accepts("movie", "other"));
        assert!(link(&json!({"url":"file:///private"})).is_none());
        assert!(link(&json!({"url":"https://example.org/movie.mp4"})).is_some());
    }
    #[test]
    #[ignore = "requires live providers"]
    fn live() {
        let p = Provider::parse(
            TORRENTIO.into(),
            &fetch(&format!("{TORRENTIO}/manifest.json")).unwrap(),
        )
        .unwrap();
        assert!(p.accepts("movie", "tt1254207"));
        let streams = fetch(&format!("{TORRENTIO}/stream/movie/tt1254207.json")).unwrap();
        assert!(
            streams["streams"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| link(s).is_some())
        );
        let data = fetch("https://v3-cinemeta.strem.io/catalog/movie/top.json").unwrap();
        assert!(data["metas"][0]["id"].is_string());
        let show = fetch("https://v3-cinemeta.strem.io/meta/series/tt0903747.json").unwrap();
        assert!(show["meta"]["cast"][0].is_string());
        assert!(show["meta"]["videos"][0]["id"].is_string());
    }
}

use crate::television::FollowFocus;

#[test]
fn official_provider_switches() {
    for (i, (name, base)) in OFFICIAL.iter().enumerate() {
        let resources = [
            vec!["catalog", "meta"],
            vec!["stream"],
            vec!["catalog", "stream"],
            vec!["subtitles"],
        ];
        let mut p=Provider::parse(base.to_string(),&serde_json::json!({"name":name,"resources":resources[i],"types":["movie"],"idPrefixes":["tt"]})).unwrap();
        assert_eq!(p.accepts("movie", "tt42"), i == 1 || i == 2);
        assert_eq!(p.cinema(), i == 0);
        p.enabled = false;
        assert!(!p.cinema() && !p.accepts("movie", "tt42") && !p.catalog_active());
    }
    assert_eq!(
        link(&serde_json::json!({"externalUrl":"https://example.com"}))
            .unwrap()
            .0,
        "Open provider"
    );
    let url = "https://v3-cinemeta.strem.io/catalog/series/last-videos.json";
    assert_eq!(series_catalog(url, &[]).unwrap(), "");
    assert!(
        series_catalog(url, &[serde_json::json!({"type":"series","id":"tt42"})])
            .unwrap()
            .ends_with("/lastVideosIds=tt42.json")
    );
}

impl App {
    fn data_controls(&mut self, ui: &mut egui::Ui) {
        if analytics::endpoint().is_some() {
            title::section(ui, "Optional usage analytics", analytics::settings);
        }
        title::section(ui, "Your data", |ui| {
            ui.weak("Export ratings, library, progress, bookmarks, searches, follows and homepage choices as unencrypted JSON. Keep the file private.");
            if ui.button("Export profile data").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("Cielata-profile.json")
                    .save_file()
                {
                    let data = self
                        .watch
                        .export_personal(self.house.personal_export(), &self.playback);
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let write = || -> std::io::Result<()> {
                            let mut file = std::fs::OpenOptions::new()
                                .write(true)
                                .create_new(true)
                                .open(path)?;
                            serde_json::to_writer_pretty(&mut file, &data)?;
                            file.sync_all()
                        };
                        presentation::notify(
                            &ctx,
                            if write().is_ok() {
                                "Profile exported"
                            } else {
                                "Export failed. Choose a new filename in a writable folder."
                            },
                        );
                        ctx.request_repaint();
                    });
                }
            }
            ui.separator();
            ui.weak("Clear library, history, bookmarks, add-ons, avatar and preferences and sign out. Keeps the profile name, PIN, downloads, shared artwork and cloud account.");
            let ready =
                self.browse_video.is_none() && !self.party.active() && !self.watch.deleting();
            let clicked = ui
                .add_enabled(ready, egui::Button::new("Clear local profile data"))
                .clicked();
            if presentation::confirm(
                ui,
                "reset_local",
                clicked,
                "Clear this profile on this device?",
                "This cannot be undone. Cloud data is separate. Export first to keep a copy.",
                "Clear local data",
            ) && ready
            {
                self.house.reset_personal();
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("persist-profile-reset"), true));
                self.watch = Default::default();
                self.playback = Default::default();
                self.providers.clear();
                self.source_filter = Default::default();
                self.results.clear();
                self.catalog = None;
                self.home_index = None;
                self.query.clear();
                self.submitted.clear();
                self.trail.clear();
                self.selected = None;
                self.metadata = None;
                self.sources.clear();
                self.calendar = Default::default();
                self.hub = Default::default();
                self.social = Default::default();
                self.community = Default::default();
                self.address.clear();
                self.install = None;
                self.migration = Default::default();
                self.posters.clear();
                self.house.lock();
                presentation::notify(ui.ctx(), "Local profile data cleared.");
                return;
            }
            ui.separator();
            self.watch.cloud_delete_ui(ui);
        });
    }
}
