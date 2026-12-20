use super::{Cmd, Duration, Engine, Job, State, Value, controls, fetch, field};
use eframe::egui::*;
use std::io::Read;

// Keep bitmap tracks, styled ASS and scripts requiring font fallback in mpv.
pub(super) fn simple_caption(codec: &str, text: &str) -> bool {
    matches!(codec, "subrip" | "srt" | "webvtt" | "mov_text")
        && text.chars().all(|c| {
            matches!(
                c,
                '\0'..='\u{024f}' | '…' | '–' | '—' | '’' | '‘' | '“' | '”'
            )
        })
}

pub(super) fn caption(
    ui: &Ui,
    rect: Rect,
    inset: f32,
    text: &str,
    italic: bool,
    prefs: &crate::playback::Playback,
) {
    let painter = ui.painter_at(rect);
    let scale = (rect.height() / 720.).clamp(0.45, 2.);
    let color = match prefs.sub_color.as_str() {
        "yellow" => Color32::YELLOW,
        "cyan" => Color32::from_rgb(0, 255, 255),
        "green" => Color32::GREEN,
        _ => Color32::WHITE,
    };
    let mut job = eframe::egui::text::LayoutJob::default();
    job.wrap.max_width = rect.width() * 0.9;
    job.halign = Align::Center;
    job.append(
        text,
        0.,
        TextFormat {
            font_id: FontId::new(
                34. * scale * prefs.sub_size.clamp(0.5, 2.5) as f32,
                if prefs.extras.styled && prefs.extras.mono {
                    FontFamily::Monospace
                } else {
                    FontFamily::Proportional
                },
            ),
            italics: italic,
            color,
            ..Default::default()
        },
    );
    let galley = painter.layout_job(job);
    let inset = if prefs.extras.styled {
        inset.max(rect.height() * (0.06 + prefs.extras.lift.min(35) as f32 / 100.))
    } else {
        inset
    };
    let origin = pos2(
        rect.center().x,
        (rect.bottom() - inset - galley.size().y).max(rect.top()),
    );
    if prefs.extras.styled && prefs.extras.background > 0 {
        let bg =
            Rect::from_min_size(origin - vec2(galley.size().x / 2., 0.), galley.size()).expand(5.);
        painter.rect_filled(
            bg,
            4.,
            Color32::from_black_alpha((prefs.extras.background.min(100) as f32 * 2.55) as u8),
        );
    }
    let radius = prefs.sub_border as f32 * scale;
    if radius > 0. {
        for i in 0..8 {
            let offset = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * radius;
            painter.galley_with_override_text_color(
                origin + offset,
                galley.clone(),
                Color32::BLACK,
            );
        }
    }
    painter.galley(origin, galley, color);
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Audio,
    Sub,
}
impl Kind {
    pub fn property(self) -> &'static str {
        if self == Self::Audio { "aid" } else { "sid" }
    }
    pub fn command(self) -> &'static str {
        if self == Self::Audio {
            "audio-add"
        } else {
            "sub-add"
        }
    }
    fn title(self) -> &'static str {
        if self == Self::Audio {
            "Audio"
        } else {
            "Subtitles"
        }
    }
    fn extensions(self) -> &'static [&'static str] {
        if self == Self::Audio {
            &[
                "aac", "ac3", "eac3", "dts", "mka", "mp3", "flac", "wav", "ogg", "opus", "m4a",
            ]
        } else {
            &["srt", "ass", "ssa", "vtt", "sub", "sup", "idx", "smi"]
        }
    }
}
pub(super) struct Track {
    kind: Kind,
    id: String,
    lang: String,
    codec: String,
    title: String,
    name: String,
    selected: bool,
}
pub(super) fn native_subtitles(tracks: &[Track], sharp: bool) -> bool {
    tracks
        .iter()
        .any(|t| t.kind == Kind::Sub && t.selected && (!sharp || !simple_caption(&t.codec, "")))
}
pub(super) fn read(e: &Engine) -> Vec<Track> {
    (0..(e.number(c"track-list/count") as usize).min(512))
        .filter_map(|i| {
            let get = |k: &str| e.string(&format!("track-list/{i}/{k}"));
            let kind = match get("type").as_str() {
                "audio" => Kind::Audio,
                "sub" => Kind::Sub,
                _ => return None,
            };
            let id = get("id");
            let lang = get("lang");
            let title = get("title");
            let codec = get("codec");
            let mut parts = vec![
                format!("#{id}"),
                language(&lang),
                title.clone(),
                codec.clone(),
            ];
            if get("external") == "yes" {
                let path = get("external-filename");
                parts.push(
                    std::path::Path::new(&path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            parts.retain(|p| !p.is_empty());
            Some(Track {
                kind,
                codec,
                id,
                lang,
                title,
                name: parts.join("  ·  "),
                selected: get("selected") == "yes",
            })
        })
        .collect()
}
const LANGS: &[(&str, &[&str])] = &[
    ("English", &["eng", "en"]),
    ("Filipino", &["fil", "tgl", "tl", "tagalog"]),
    ("Spanish", &["spa", "es"]),
    ("French", &["fra", "fre", "fr"]),
    ("German", &["deu", "ger", "de"]),
    ("Japanese", &["jpn", "ja"]),
    ("Korean", &["kor", "ko"]),
    ("Chinese", &["zho", "chi", "zh"]),
    ("Italian", &["ita", "it"]),
    ("Portuguese", &["por", "pt"]),
    ("Hindi", &["hin", "hi"]),
    ("Arabic", &["ara", "ar"]),
    ("Russian", &["rus", "ru"]),
    ("Indonesian", &["ind", "id"]),
    ("Thai", &["tha", "th"]),
    ("Vietnamese", &["vie", "vi"]),
    ("Dutch", &["nld", "dut", "nl"]),
    ("Turkish", &["tur", "tr"]),
    ("Polish", &["pol", "pl"]),
    ("Swedish", &["swe", "sv"]),
    ("Tamil", &["tam", "ta"]),
    ("Telugu", &["tel", "te"]),
    ("Cantonese", &["yue"]),
    ("Mandarin", &["cmn"]),
];
fn known(lang: &str) -> Option<&'static (&'static str, &'static [&'static str])> {
    let base = lang.trim().split(['-', '_']).next()?;
    LANGS.iter().find(|(name, codes)| {
        name.eq_ignore_ascii_case(base) || codes.iter().any(|code| code.eq_ignore_ascii_case(base))
    })
}
fn language(lang: &str) -> String {
    known(lang).map_or(lang, |v| v.0).to_owned()
}
fn code(lang: &str) -> String {
    known(lang).map_or_else(
        || lang.trim().replace('_', "-").to_ascii_lowercase(),
        |v| v.1[0].to_owned(),
    )
}
pub(super) fn preferences(input: &str) -> Vec<String> {
    let mut result = Vec::new();
    for item in input.split(',') {
        let c = code(item);
        if !c.is_empty()
            && c.split('-')
                .all(|s| (2..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic()))
            && !result.contains(&c)
        {
            result.push(c);
        }
    }
    result
}
pub(super) fn audio_preferences(input: &str) -> Vec<String> {
    let mut languages = preferences(input);
    if languages.is_empty() {
        languages.push("eng".into());
    }
    languages
}
pub(crate) fn source_languages(input: &str) -> Vec<Vec<String>> {
    audio_preferences(input)
        .into_iter()
        .map(|lang| {
            if let Some((name, codes)) = known(&lang) {
                std::iter::once(name.to_ascii_lowercase())
                    .chain(codes.iter().map(|s| s.to_string()))
                    .collect()
            } else {
                vec![lang]
            }
        })
        .collect()
}
pub(super) fn choose_audio<'a>(tracks: &'a [Track], prefs: &[String]) -> Option<&'a str> {
    tracks
        .iter()
        .filter(|t| t.kind == Kind::Audio)
        .filter_map(|t| {
            let tag = code(&t.lang);
            let untagged = matches!(tag.as_str(), "" | "und" | "unknown");
            let rank = prefs.iter().position(|p| {
                *p == tag
                    || (untagged
                        && t.title
                            .split(|c: char| !c.is_alphabetic())
                            .any(|word| code(word) == *p))
            })?;
            let title = t.title.to_lowercase();
            let extra = [
                "commentary",
                "audio description",
                "descriptive audio",
                "described video",
            ]
            .iter()
            .any(|s| title.contains(s));
            Some(((rank, extra, untagged, !t.selected), t))
        })
        .min_by_key(|(score, _)| *score)
        .and_then(|(_, t)| (!t.selected).then_some(t.id.as_str()))
}
fn subtitle_language(track: &Track) -> Option<String> {
    let lang = code(&track.lang);
    if !matches!(lang.as_str(), "" | "und" | "unknown" | "zxx") {
        return Some(lang);
    }
    track
        .title
        .split(|c: char| !c.is_alphabetic())
        .find_map(|word| known(word).map(|v| v.1[0].to_string()))
}
pub(super) fn choose_subtitle<'a>(tracks: &'a [Track], pref: &str) -> Option<&'a str> {
    if pref.is_empty() {
        return None;
    }
    let lang = code(pref);
    tracks
        .iter()
        .filter(|t| t.kind == Kind::Sub && subtitle_language(t).as_ref() == Some(&lang))
        .min_by_key(|t| {
            let s = t.title.to_ascii_lowercase();
            (
                s.contains("commentary"),
                s.contains("forced") || s.contains("signs"),
                !simple_caption(&t.codec, ""),
                !t.selected,
            )
        })
        .map(|t| t.id.as_str())
}
#[derive(Clone)]
enum Service {
    Open,
    Yts,
    Addon(String),
}
impl Service {
    fn fingerprint(&self) -> u64 {
        crate::sources::fingerprint(match self {
            Self::Open => "OpenSubtitles v3",
            Self::Yts => "YTS",
            Self::Addon(base) => base,
        })
    }
    fn list(&self, id: &str) -> super::Reply {
        let url = endpoint(id).ok_or("Subtitles unavailable for this video.")?;
        match self {
            Self::Yts => super::yts::search(id),
            Self::Open => fetch(&url),
            Self::Addon(base) => fetch(&url.replacen("https://opensubtitles-v3.strem.io", base, 1)),
        }
    }
    fn load(&self, url: String, path: std::path::PathBuf) -> super::Reply {
        match self {
            Self::Yts => super::yts::download(url, path),
            Self::Open => download(url, path),
            Self::Addon(base) => fetch_subtitle(url, path, Some(base)),
        }
    }
}
fn endpoint(id: &str) -> Option<String> {
    let mut parts = id.trim().split(':');
    let n = parts.next()?.strip_prefix("tt")?;
    if n.is_empty() || !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let kind = match (parts.next(), parts.next(), parts.next()) {
        (None, None, None) => "movie",
        (Some(s), Some(e), None) if [s, e].iter().all(|v| v.parse::<u32>().is_ok()) => "series",
        _ => return None,
    };
    Some(format!(
        "https://opensubtitles-v3.strem.io/subtitles/{kind}/{}.json",
        id.trim()
    ))
}
fn download(url: String, path: std::path::PathBuf) -> super::Reply {
    fetch_subtitle(url, path, None)
}
fn fetch_subtitle(url: String, path: std::path::PathBuf, source: Option<&str>) -> super::Reply {
    let u = url::Url::parse(&url).map_err(|_| "Invalid subtitle link")?;
    if u.scheme() != "https"
        || !(u.host_str().is_some_and(|h| h.ends_with(".strem.io"))
            || source
                .and_then(|s| url::Url::parse(s).ok())
                .is_some_and(|s| u.origin() == s.origin()))
    {
        return Err("Unsupported subtitle host".into());
    }
    let mut data = Vec::new();
    ureq::AgentBuilder::new()
        .https_only(true)
        .timeout(Duration::from_secs(20))
        .build()
        .get(&url)
        .call()
        .map_err(|_| "Subtitle unavailable. Try another release.")?
        .into_reader()
        .take(4_000_001)
        .read_to_end(&mut data)
        .map_err(|_| "Incomplete subtitle download")?;
    if data.len() > 4_000_000 || !data.windows(3).any(|s| s == b"-->" || s == b"Dia") {
        return Err("Unsupported subtitle file. Try another release.".into());
    }
    std::fs::write(&path, data).map_err(|_| "Cannot save temporary subtitle")?;
    Ok(Value::String(path.to_string_lossy().into_owned()))
}
#[derive(Default)]
pub(super) struct Picker {
    pub(super) remember: Option<(String, Option<u64>)>,
    pending: Option<(String, Option<u64>)>,
    automatic: Option<String>,
    pub providers: Vec<(String, String)>,
    source: usize,
    pub kids: bool,
    pub delay: f64,
    scale: Option<f64>,
    stepping: bool,
    pub open: Option<Kind>,
    id: String,
    filter: String,
    results: Option<Value>,
    search: Option<Job>,
    adding: Option<(Kind, Job)>,
    cues: Option<Job>,
    alignment: Option<Job>,
    phrase: String,
    error: String,
    cache: Option<tempfile::TempDir>,
    count: usize,
}
impl Picker {
    pub(super) fn replace_services(
        &mut self,
        providers: &[(String, String)],
        prefs: &crate::playback::Playback,
    ) {
        self.providers = providers.to_vec();
        self.results = None;
        self.search = None;
        self.restore(prefs);
    }
    fn service(&self, idx: usize) -> Service {
        match idx {
            0 => Service::Yts,
            _ if self.providers[idx - 1].1.trim_end_matches('/')
                == "https://opensubtitles-v3.strem.io" =>
            {
                Service::Open
            }
            _ => Service::Addon(self.providers[idx - 1].1.clone()),
        }
    }
    fn subtitle_path(&mut self, lang: &str) -> Option<std::path::PathBuf> {
        if self.cache.is_none() {
            self.cache = crate::storage::temporary().ok();
        }
        self.count += 1;
        let tag = lang
            .chars()
            .filter(char::is_ascii_alphabetic)
            .take(12)
            .collect::<String>();
        Some(
            self.cache
                .as_ref()?
                .path()
                .join(format!("Cielata-{tag}-{}.srt", self.count)),
        )
    }
    pub(super) fn restore(&mut self, prefs: &crate::playback::Playback) {
        self.pending = None;
        self.automatic = None;
        self.adding = None;
        self.remember = None;
        self.source = usize::from(!self.providers.is_empty());
        if let Some(hash) = prefs.sub_service
            && !prefs.sub_language.is_empty()
            && endpoint(&self.id).is_some()
        {
            if let Some(index) = (0..=self.providers.len()).find(|&i| {
                self.service(i).fingerprint() == hash && (i != 0 || !self.id.contains(':'))
            }) {
                self.source = index;
                self.automatic = Some(prefs.sub_language.clone());
            }
        }
    }
    fn auto_online(&mut self, ctx: &Context, s: &State) {
        if self.kids || s.tracks.is_empty() || !s.status.is_empty() || self.adding.is_some() {
            return;
        }
        let Some(lang) = self.automatic.take() else {
            return;
        };
        if choose_subtitle(&s.tracks, &lang).is_some()
            || s.tracks.iter().any(|t| t.kind == Kind::Sub && t.selected)
        {
            return;
        }
        let Some(path) = self.subtitle_path(&lang) else {
            return;
        };
        let id = self.id.clone();
        let service = self.service(self.source);
        self.adding = Some((
            Kind::Sub,
            Job::run(ctx, move || {
                let result = service.list(&id)?;
                let Some(item) = result["subtitles"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|v| code(field(v, "lang")) == lang))
                else {
                    return Ok(Value::Null);
                };
                service.load(field(item, "url").to_owned(), path)
            }),
        ));
    }
    fn choose(&mut self, lang: Option<String>) {
        self.automatic = None;
        if matches!(self.adding, Some((Kind::Sub, _))) {
            self.adding = None;
        }
        self.pending = None;
        self.remember = lang.map(|v| (v, None));
    }

    pub(super) fn clear_sync(&mut self) {
        self.alignment = None;
        self.scale = None;
        self.cues = None;
        self.phrase.clear();
        self.stepping = false;
    }
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            ..Default::default()
        }
    }
    pub fn show(&mut self, ctx: &Context, s: &State, send: &impl Fn(Cmd), seekable: bool) {
        self.auto_online(ctx, s);
        if let Some(result) = self.alignment.as_mut().and_then(Job::poll) {
            match result {
                Ok(value) => {
                    if let (Some(delay), Some(scale)) = (
                        value.get(0).and_then(Value::as_f64),
                        value.get(1).and_then(Value::as_f64),
                    ) {
                        self.scale = Some(scale);
                        send(Cmd::SubtitleScale(scale));
                        self.stepping = false;
                        self.delay = delay;
                        send(Cmd::SubtitleDelay(delay));
                        self.error.clear();
                    }
                }
                Err(err) => self.error = err.clone(),
            }
            self.alignment = None;
        }
        if let Some((kind, job)) = &mut self.adding {
            if let Some(result) = job.poll() {
                match result {
                    Ok(Value::String(path)) => {
                        if *kind == Kind::Sub {
                            self.remember = self.pending.take();
                            self.scale = None;
                            self.alignment = None;
                            self.stepping = false;
                            self.phrase.clear();
                            send(Cmd::SubtitleScale(1.));
                            self.delay = 0.;
                            send(Cmd::SubtitleDelay(0.));
                            let file = path.clone();
                            self.cues = Some(Job::run(ctx, move || {
                                use std::io::Read;
                                let mut body = String::new();
                                std::fs::File::open(file)
                                    .and_then(|f| f.take(4 * 1024 * 1024).read_to_string(&mut body))
                                    .map_err(|_| "Cannot index subtitles".to_string())?;
                                Ok(index_cues(&body))
                            }));
                        }
                        send(Cmd::Add(*kind, path.clone()))
                    }
                    Err(e) => self.error = e.clone(),
                    _ => {}
                }
                self.pending = None;
                self.adding = None;
            }
        }
        if let Some(result) = self.search.as_mut().and_then(Job::poll) {
            match result {
                Ok(v) => self.results = Some(v.clone()),
                Err(e) => self.error = e.clone(),
            }
            self.search = None;
        }
        let Some(kind) = self.open else { return };
        let close = super::side_panel(ctx, kind.title(), kind.title(), |ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            ui.add_enabled_ui(s.status.is_empty() && s.error.is_none(), |ui| {
                ScrollArea::vertical()
                    .id_salt(kind.title())
                    .max_height(ui.available_height())
                    .follow(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if ui
                            .add_enabled(
                                !self.kids && self.adding.is_none(),
                                Button::new(if kind == Kind::Audio {
                                    "+  Add audio file…"
                                } else {
                                    "+  Add subtitle file…"
                                }).min_size(vec2(ui.available_width(),40.)).fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            self.error.clear();
                            if kind==Kind::Sub{self.choose(None);}
                            self.adding = Some((
                                kind,
                                Job::run(ctx, move || {
                                    let path = rfd::FileDialog::new()
                                        .add_filter(kind.title(), kind.extensions())
                                        .pick_file();
                                    Ok(path.map_or(Value::Null, |p| {
                                        Value::String(p.to_string_lossy().into_owned())
                                    }))
                                }),
                            ));
                        }
                        if self.adding.is_some() {
                            crate::skeleton::inline(ui);
                        }
                        if s.track_error {
                            ui.label("Could not load track. Choose another file.");
                        }
                        if !self.error.is_empty() {
                            ui.label(&self.error);
                        }
                        ui.separator();
                        let tracks = s.tracks.iter().filter(|t| t.kind == kind);
                        if super::panel::option(ui,"Off",!tracks.clone().any(|t|t.selected))
                        {
                            if kind==Kind::Sub{self.choose(Some(String::new()));}
                            send(Cmd::Select(kind, "no".into()));
                        }
                        for track in tracks {
                            if super::panel::option(ui,&track.name,track.selected) {
                                if kind==Kind::Sub && !track.selected{self.clear_sync();self.delay=0.;send(Cmd::SubtitleScale(1.));send(Cmd::SubtitleDelay(0.));}
                                if kind==Kind::Sub{self.choose(subtitle_language(track));}
                                send(Cmd::Select(kind, track.id.clone()));
                            }
                        }
                        if kind == Kind::Sub {
                            if let Some(Ok(Value::Array(lines))) =
                                self.cues.as_mut().and_then(Job::poll)
                                && !lines.is_empty()
                            {
                                if ui.add_enabled(!self.kids && self.alignment.is_none(),Button::new("Auto-sync with a reference file…"))
                                    .on_hover_text("Select a correctly timed SRT or VTT with matching dialogue. Reset clears the adjustment.")
                                    .clicked(){
                                    let cues=lines.iter().step_by((lines.len()/300).max(1)).take(300).cloned().collect::<Vec<_>>();
                                    self.alignment=Some(Job::run(ctx,move||{
                                        let Some(path)=rfd::FileDialog::new().add_filter("Reference subtitles",&["srt","vtt"]).pick_file() else{return Ok(Value::Null)};
                                        let mut body=String::new();
                                        std::fs::File::open(path).and_then(|f|f.take(4*1024*1024).read_to_string(&mut body)).map_err(|_|"Cannot read reference subtitles".to_string())?;
                                        let reference=index_cues(&body);
                                        align(&cues,reference.as_array().map(Vec::as_slice).unwrap_or_default())
                                            .map(|(delay,scale)|serde_json::json!([delay,scale])).ok_or_else(||"No consistent dialogue offset found. Timing unchanged.".to_string())
                                    }));
                                }
                                ui.vertical(|ui| {
                                    if let Some(scale)=self.scale{ui.label(format!("Reference sync   ·   {:.4}×   ·   {:+.2} s",scale,self.delay));}
                                    ui.label("Search subtitles to seek or synchronize");
                                    ui.text_edit_singleline(&mut self.phrase);
                                    let term = self.phrase.trim().to_lowercase();
                                    if !term.is_empty() {
                                        for cue in lines
                                            .iter()
                                            .filter(|v| {
                                                v[1].as_str()
                                                    .unwrap_or_default()
                                                    .to_lowercase()
                                                    .contains(&term)
                                            })
                                            .take(8)
                                        {
                                            let t = (cue[0].as_f64().unwrap_or_default()*self.scale.unwrap_or(1.)
                                                + self.delay)
                                                .max(0.);
                                            if ui
                                                .add_enabled(
                                                    seekable,
                                                    Button::new(format!(
                                                        "{}   {}",
                                                        super::clock(t),
                                                        cue[1].as_str().unwrap_or_default()
                                                    ))
                                                    .wrap(),
                                                )
                                                .clicked()
                                            {
                                                send(Cmd::Seek(t));
                                            }
                                            if ui.button("Sync this line to now").clicked() {
                                                self.delay = s.position
                                                    - cue[0].as_f64().unwrap_or_default()*self.scale.unwrap_or(1.);
                                                self.stepping = false;
                                                send(Cmd::SubtitleDelay(self.delay));
                                            }
                                        }
                                    }
                                });
                            }
                            super::panel::card(ui,"Subtitle timing",|ui|{
                            if self.stepping && s.subtitle_delay != self.delay {
                                self.delay = s.subtitle_delay;
                                self.stepping = false;
                            }
                            if !s.subtitle_text.is_empty() {
                                ui.label(&s.subtitle_text);
                            }
                            ui.horizontal_wrapped(|ui| {
                                for (label, n) in [("Previous line", -1), ("Next line", 1)] {
                                    if ui.button(label).clicked() {
                                        self.stepping = true;
                                        send(Cmd::SubtitleStep(n));
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                let old = self.delay;
                                if ui.button("Earlier").clicked() {
                                    self.delay -= 0.1;
                                }
                                ui.add(
                                    DragValue::new(&mut self.delay)
                                        .speed(0.05)
                                        .suffix(" s")
                                        .fixed_decimals(2),
                                );
                                if ui.button("Later").clicked() {
                                    self.delay += 0.1;
                                }
                                if ui.button("Reset").clicked() {
                                    self.scale=None;send(Cmd::SubtitleScale(1.));
                                    self.delay = 0.;
                                }
                                if old != self.delay {
                                    self.stepping = false;
                                    send(Cmd::SubtitleDelay(self.delay));
                                }
                            });
                            if let Some(at) = s.subtitle_start {
                                if ui.button("Match displayed line to now").clicked() {
                                    self.delay = s.position - at;
                                    send(Cmd::SubtitleDelay(self.delay));
                                }
                            }
                            });
                            if !self.kids {
                                super::panel::card(ui,"Find subtitles",|ui|self.online(ui));
                            }
                        }
                    });
            });
        });
        if close {
            self.open = None;
        }
    }
    fn online(&mut self, ui: &mut Ui) {
        ui.separator();
        if self.providers.is_empty() && self.id.contains(':') {
            ui.weak("Enable a subtitle provider in Add-ons.");
            return;
        }
        let before = self.source;
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("subtitle_service")
                .width(162.)
                .selected_text(match self.source {
                    0 => "YTS",
                    i => &self.providers[i - 1].0,
                })
                .show_ui(ui, |ui| {
                    ui.add_enabled_ui(!self.id.contains(':'), |ui| {
                        ui.selectable_value(&mut self.source, 0, "YTS");
                    })
                    .response
                    .on_disabled_hover_text("YTS supports movies only");
                    for (i, (name, _)) in self.providers.iter().enumerate() {
                        ui.selectable_value(&mut self.source, i + 1, name);
                    }
                });
            if before != self.source {
                self.results = None;
                self.search = None;
                self.error.clear();
            }
            if ui
                .add_enabled(
                    self.search.is_none() && endpoint(&self.id).is_some(),
                    Button::new("Find subtitles"),
                )
                .clicked()
            {
                self.error.clear();
                self.results = None;
                let service = self.service(self.source);
                let id = self.id.clone();
                self.search = Some(Job::run(ui.ctx(), move || service.list(&id)));
            }
        });
        if self.search.is_some() {
            crate::skeleton::text(ui);
        }
        let Some(v) = &self.results else { return };
        let list = v["subtitles"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if list.is_empty() {
            ui.label("No subtitles found.");
            return;
        }
        ui.add(TextEdit::singleline(&mut self.filter).hint_text("Filter by language or release"));
        let filter = self.filter.to_lowercase();
        for item in list {
            let lang = field(item, "lang");
            let name = format!(
                "{}  ·  {}\n{}",
                language(lang),
                lang,
                field(item, "subtitleFileName")
            );
            if !name.to_lowercase().contains(&filter) {
                continue;
            }
            if ui
                .add_enabled(self.adding.is_none(), Button::new(name).wrap())
                .on_hover_text(field(item, "movieReleaseName"))
                .clicked()
            {
                self.error.clear();
                let language = code(lang);
                let url = field(item, "url").to_owned();
                let service = self.service(self.source);
                if let Some(path) = self.subtitle_path(&language) {
                    self.automatic = None;
                    self.pending = Some((language, Some(service.fingerprint())));
                    self.adding = Some((
                        Kind::Sub,
                        Job::run(ui.ctx(), move || service.load(url, path)),
                    ));
                } else {
                    self.error = "Cannot create subtitle cache".into();
                }
                break;
            }
        }
    }
}
fn align(cues: &[Value], reference: &[Value]) -> Option<(f64, f64)> {
    fn unique(lines: &[Value]) -> std::collections::HashMap<String, Option<f64>> {
        let mut out = std::collections::HashMap::new();
        for cue in lines {
            let phrase = cue[1]
                .as_str()
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(200)
                .collect::<String>()
                .to_lowercase();
            if phrase.chars().count() < 10 {
                continue;
            }
            out.entry(phrase)
                .and_modify(|t| *t = None)
                .or_insert(cue[0].as_f64());
        }
        out
    }
    let known = unique(reference);
    let mut pairs = unique(cues)
        .into_iter()
        .filter_map(|(line, t)| Some((t?, (*known.get(&line)?)?)))
        .collect::<Vec<_>>();
    if pairs.len() < 4 {
        return None;
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let fit = |scale: f64| {
        let mut offsets = pairs.iter().map(|(a, b)| b - a * scale).collect::<Vec<_>>();
        offsets.sort_by(f64::total_cmp);
        let delay = offsets[offsets.len() / 2];
        let agree = offsets
            .iter()
            .filter(|x| (**x - delay).abs() <= 0.35)
            .count();
        (delay.abs() <= 120. && agree * 4 >= pairs.len() * 3).then_some((delay, scale))
    };
    if let Some(offset) = fit(1.) {
        return Some(offset);
    }
    // Estimate drift from distant pairs without giving a single bad timestamp control.
    if pairs.len() < 8 {
        return None;
    }
    let mut rates = pairs
        .iter()
        .zip(pairs.iter().skip(pairs.len() / 2))
        .filter_map(|(&(a, b), &(c, d))| (c - a >= 60.).then_some((d - b) / (c - a)))
        .filter(|r| (0.94..=1.06).contains(r))
        .collect::<Vec<_>>();
    if rates.len() < 3 {
        return None;
    }
    rates.sort_by(f64::total_cmp);
    fit(rates[rates.len() / 2])
}
#[test]
fn sync_uses_consistent_dialogue() {
    let cues = |offset: f64| {
        (0..6)
            .map(|i| serde_json::json!([i as f64 + offset, format!("A matching line number {i}")]))
            .collect::<Vec<_>>()
    };
    assert_eq!(align(&cues(2.), &cues(0.)), Some((-2., 1.)));
    assert_eq!(align(&cues(2.)[..3], &cues(0.)), None);
    let mut drift = cues(0.);
    drift[0][0] = Value::from(99);
    drift[1][0] = Value::from(100);
    assert_eq!(align(&cues(2.), &drift), None);
}
fn index_cues(body: &str) -> Value {
    Value::Array(
        body.replace("\r\n", "\n")
            .split("\n\n")
            .filter_map(|block| {
                let mut lines = block.lines();
                let stamp = lines
                    .find_map(|l| l.split_once("-->"))?
                    .0
                    .trim()
                    .replace(',', ".");
                let time = stamp
                    .split(':')
                    .try_fold(0.0_f64, |a, n| Some(a * 60. + n.parse::<f64>().ok()?))?;
                let text = lines.collect::<Vec<_>>().join(" ");
                (time.is_finite() && (0.0..=86400.0).contains(&time) && !text.is_empty())
                    .then(|| serde_json::json!([time, text]))
            })
            .take(20000)
            .collect(),
    )
}
#[test]
fn subtitle_timestamps() {
    let cues = index_cues(
        "1\r\n00:01:02,500 --> 00:01:04,000\r\nHello\r\nworld\r\n\r\n02:01.000 --> 02:02.000\nNext",
    );
    assert_eq!(
        cues,
        serde_json::json!([[62.5, "Hello world"], [121.0, "Next"]])
    );
}
pub(super) fn volume(ui: &mut Ui, level: &mut f32, muted: bool, send: &impl Fn(Cmd)) {
    let (rect, r) = ui.allocate_exact_size(vec2(40., 40.), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Volume and mute"));
    controls::icon(
        ui.painter(),
        rect.center(),
        if muted || *level == 0. {
            "Unmute"
        } else {
            "Mute"
        },
        if r.hovered() {
            ui.visuals().hyperlink_color
        } else {
            Color32::WHITE
        },
    );
    if r.clicked() {
        if *level == 0. {
            *level = 50.;
            send(Cmd::Volume(*level));
            if muted {
                send(Cmd::Mute)
            }
        } else {
            send(Cmd::Mute)
        }
    }
    if ui.ctx().screen_rect().width() > 780. {
        r.on_hover_cursor(CursorIcon::PointingHand);
        return;
    }
    let id = r.id.with("volume");
    let bounds = Rect::from_min_size(rect.left_top() - vec2(4., 176.), vec2(48., 216.));
    let visible = r.hovered()
        || ui.ctx().data(|d| d.get_temp::<bool>(id).unwrap_or(false))
            && ui.input(|i| {
                i.pointer.hover_pos().is_some_and(|p| bounds.contains(p))
                    || i.pointer.primary_down()
            });
    ui.ctx().data_mut(|d| d.insert_temp(id, visible));
    r.on_hover_cursor(CursorIcon::PointingHand);
    if visible {
        Area::new(id)
            .default_size(vec2(48., 160.))
            .constrain(false)
            .order(Order::Foreground)
            .fixed_pos(bounds.min)
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(Color32::from_black_alpha(225))
                    .corner_radius(12.)
                    .inner_margin(7)
                    .show(ui, |ui| {
                        ui.set_width(34.);
                        ui.vertical_centered(|ui| {
                            ui.small(format!("{}%", *level as i32));
                            ui.spacing_mut().slider_width = 112.;
                            if ui
                                .add(Slider::new(level, 0.0..=100.).vertical().show_value(false))
                                .changed()
                            {
                                if muted {
                                    send(Cmd::Mute)
                                }
                                send(Cmd::Volume(*level))
                            }
                        });
                    });
            });
    }
}
#[test]
#[ignore = "requires internet"]
fn live_subtitles() {
    let results = fetch(&endpoint("tt0133093").unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    download(
        field(&results["subtitles"][0], "url").into(),
        dir.path().join("test.srt"),
    )
    .unwrap();
}
#[test]
#[ignore = "requires ffmpeg and libmpv"]
fn external_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let path = |n: &str| dir.path().join(n).to_str().unwrap().to_owned();
    let lua = path("empty.lua");
    std::fs::write(&lua, "").unwrap();
    let sub = path("captions.srt");
    std::fs::write(
        &sub,
        "1\n00:00:00,000 --> 00:00:02,000\n<i>Nick shot Sam,</i>\n\n",
    )
    .unwrap();
    let audio = path("voice.wav");
    let video = path("movie.mkv");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=gray:s=1920x1080:d=5",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=5",
                "-map",
                "0:v",
                "-c:v",
                "mpeg4",
                &video,
                "-map",
                "1:a",
                &audio
            ])
            .status()
            .unwrap()
            .success()
    );
    let mut engine = Engine::new(std::path::Path::new(&lua), true).unwrap();
    super::Work::configure(&engine, &crate::playback::Playback::default(), false).unwrap();
    engine.command(&["loadfile", &video]).unwrap();
    let mut loaded = false;
    let mut wait = |engine: &mut Engine, kind: Option<Kind>, selected: bool| {
        for _ in 0..250 {
            engine.poll(&mut loaded).unwrap();
            engine.frame([320, 180]);
            if loaded
                && kind.is_none_or(|k| {
                    read(engine)
                        .iter()
                        .any(|t| t.kind == k && t.selected == selected)
                })
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("track change timed out");
    };
    wait(&mut engine, None, false);
    for (kind, file) in [(Kind::Sub, sub), (Kind::Audio, audio)] {
        engine.track_command(&[kind.command(), &file, "select"]);
        wait(&mut engine, Some(kind), true);
        if kind == Kind::Sub {
            engine.command(&["seek", "1", "absolute+exact"]).unwrap();
            for size in [
                [1920, 1080],
                [1280, 720],
                [960, 540],
                [512, 288],
                [360, 224],
                [960, 540],
            ] {
                let mut visible = false;
                for _ in 0..100 {
                    let mut ready = true;
                    engine.poll(&mut ready).unwrap();
                    if let Some(frame) = engine.frame(size)
                        && frame
                            .pixels
                            .iter()
                            .filter(|p| p.r() > 150 && p.g() > 150 && p.b() > 150)
                            .count()
                            > 8
                    {
                        let artifacts = frame
                            .pixels
                            .iter()
                            .filter(|p| p.r().abs_diff(p.g()) > 8 || p.g().abs_diff(p.b()) > 8)
                            .count();
                        assert_eq!(
                            artifacts, 0,
                            "Colored pixels in grayscale caption at {size:?}"
                        );
                        visible = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                assert!(visible, "Subtitle pixels missing at {size:?}");
            }
            engine.command(&["set", "sub-visibility", "no"]).unwrap();
            for _ in 0..50 {
                if engine.string("sub-visibility") == "no" {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(engine.string("sub-visibility"), "no");
            assert!(simple_caption(
                &engine.string("current-tracks/sub/codec"),
                &engine.string("sub-text")
            ));
            assert!(engine.string("sub-text/ass").starts_with(r"{\i1}"));
            assert!(engine.string("sub-text").contains("Nick shot Sam"));
            engine.command(&["set", "sub-visibility", "yes"]).unwrap();
            engine.command(&["set", "sub-speed", "1.04"]).unwrap();
            engine.command(&["seek", "2.04", "absolute+exact"]).unwrap();
            for _ in 0..100 {
                engine.frame([320, 180]);
                if (engine.number(c"time-pos") - 2.04).abs() < 0.02
                    && engine.string("sub-text").contains("Nick shot Sam")
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            assert!(
                (engine.number(c"time-pos") - 2.04).abs() < 0.02
                    && engine.string("sub-text").contains("Nick shot Sam"),
                "sub speed timing {} {}",
                engine.number(c"time-pos"),
                engine.string("sub-text")
            );
            engine.command(&["set", "sub-speed", "1"]).unwrap();
        }
        let id = read(&engine)
            .into_iter()
            .find(|t| t.kind == kind)
            .unwrap()
            .id;
        engine.track_command(&["set", kind.property(), "no"]);
        wait(&mut engine, Some(kind), false);
        engine.track_command(&["set", kind.property(), &id]);
        wait(&mut engine, Some(kind), true);
    }
}
#[test]
fn subtitle_urls() {
    assert!(
        endpoint("tt0133093")
            .unwrap()
            .ends_with("/movie/tt0133093.json")
    );
    assert!(
        endpoint("tt0903747:1:2")
            .unwrap()
            .ends_with("/series/tt0903747:1:2.json")
    );
    assert!(endpoint("tt123:1").is_none());
    assert!(endpoint("tt123/../test").is_none());
}

use crate::television::FollowFocus;

#[test]
fn drift_fit_ignores_bad_cues() {
    let lines = |scale: f64| {
        (0..20)
            .map(|n| {
                serde_json::json!([
                    n as f64 * 30. * scale + 2.,
                    format!("Unique dialogue line {n}")
                ])
            })
            .collect::<Vec<_>>()
    };
    let mut reference = lines(1.04);
    reference[4][0] = Value::from(35);
    let (offset, speed) = align(&lines(1.), &reference).unwrap();
    assert!((speed - 1.04).abs() < 0.0001 && (offset + 0.08).abs() < 0.01);
    assert!(align(&lines(1.), &lines(1.25)).is_none());
}

#[test]
fn audio_language_order() {
    let track = |id: &str, lang: &str, title: &str| Track {
        kind: Kind::Audio,
        id: id.into(),
        codec: String::new(),
        lang: lang.into(),
        title: title.into(),
        selected: false,
        name: String::new(),
    };
    let tracks = [
        track("1", "eng", "Director commentary"),
        track("2", "en-US", "Main"),
        track("3", "und", "Japanese Stereo"),
    ];
    assert_eq!(choose_audio(&tracks, &preferences("English")), Some("2"));
    assert_eq!(choose_audio(&tracks, &preferences(" JA, eng ")), Some("3"));
    assert_eq!(choose_audio(&tracks, &preferences("Spanish")), None);
    assert_eq!(preferences("Tagalog,tl,English,en-GB"), ["fil", "eng"]);
}

#[test]
#[ignore = "requires ffmpeg and libmpv"]
fn multilingual_playback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bilingual.mkv");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=160x90:d=12",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=stereo",
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map",
                "1:a",
                "-t",
                "12",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "-metadata:s:a:0",
                "language=jpn",
                "-metadata:s:a:1",
                "language=eng",
                "-disposition:a:0",
                "default",
                "-disposition:a:1",
                "0"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let ctx = Context::default();
    for (pref, expected) in [
        ("", "eng"),
        ("Spanish, English", "eng"),
        ("Japanese", "jpn"),
        ("fr", "jpn"),
    ] {
        let mut p = super::Player::default();
        p.language = pref.into();
        let mut prefs = crate::playback::Playback::default();
        prefs.extras.equalizer = true;
        prefs.extras.bands = [1, -2, 3, 1, -2];
        prefs.extras.dialogue = true;
        prefs.extras.normalize = true;
        p.start(
            &ctx,
            path.to_string_lossy().into_owned(),
            "Test".into(),
            ("tt12", ""),
            &prefs,
            None,
        );
        let live = p.live.as_ref().unwrap();
        let selected = || {
            let mut state = live.shared.lock().unwrap();
            assert!(state.error.is_none(), "{:?}", state.error);
            state.image.take();
            state
                .tracks
                .iter()
                .find(|t| t.kind == Kind::Audio && t.selected)
                .map(|t| code(&t.lang))
        };
        let wait = |want: &str| {
            for _ in 0..200 {
                if selected().as_deref() == Some(want) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("preference {pref}: wanted {want}, got {:?}", selected());
        };
        wait(expected);
        if pref.is_empty() {
            live.tx.send(Cmd::Select(Kind::Audio, "1".into())).unwrap();
            wait("jpn");
            std::thread::sleep(Duration::from_millis(850));
            assert_eq!(selected().as_deref(), Some("jpn"));
        }
    }
}

#[test]
fn subtitle_preferences() {
    let mut p = crate::playback::Playback::default();
    let sub = |id: &str, lang: &str, title: &str| Track {
        kind: Kind::Sub,
        id: id.into(),
        codec: String::new(),
        lang: lang.into(),
        name: String::new(),
        title: title.into(),
        selected: false,
    };
    let list = [
        sub("1", "en", "Forced"),
        sub("2", "eng", "English"),
        sub("3", "ja", "Japanese"),
    ];
    assert_eq!(choose_subtitle(&list, &p.sub_language), None);
    p.sub_language = subtitle_language(&list[0]).unwrap();
    let restored: crate::playback::Playback =
        serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(choose_subtitle(&list, &restored.sub_language), Some("2"));
    assert_eq!(choose_subtitle(&list[2..], &restored.sub_language), None);
    assert_eq!(
        choose_subtitle(&[sub("5", "und", "English SDH")], &restored.sub_language),
        Some("5")
    );
    assert_eq!(choose_subtitle(&list, "English"), Some("2"));
    let mut image = sub("7", "eng", "English");
    image.codec = "hdmv_pgs_subtitle".into();
    image.selected = true;
    let mut text = sub("8", "eng", "English");
    text.codec = "subrip".into();
    let mut tracks = [image, text];
    assert_eq!(choose_subtitle(&tracks, "eng"), Some("8"));
    assert!(native_subtitles(&tracks, true));
    tracks[0].selected = false;
    tracks[1].selected = true;
    assert!(!native_subtitles(&tracks, true));
    assert!(native_subtitles(&tracks, false));
}
#[test]
#[ignore = "requires ffmpeg and libmpv"]
fn subtitle_playback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("movie.mkv");
    let captions = dir.path().join("sample.srt");
    std::fs::write(&captions, "1\n00:00:00,000 --> 00:00:10,000\nHello\n\n").unwrap();
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=160x90:d=12",
                "-i"
            ])
            .arg(&captions)
            .args([
                "-map",
                "0:v",
                "-map",
                "1:s",
                "-map",
                "1:s",
                "-c:v",
                "mpeg4",
                "-c:s",
                "srt",
                "-metadata:s:s:0",
                "language=spa",
                "-metadata:s:s:1",
                "language=eng",
                "-disposition:s:0",
                "default",
                "-disposition:s:1",
                "0"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    for (lang, want) in [("", None), ("eng", Some("eng")), ("fr", None)] {
        let mut p = super::Player::default();
        let mut prefs = crate::playback::Playback::default();
        prefs.sub_language = lang.into();
        p.start(
            &Context::default(),
            path.to_string_lossy().into_owned(),
            "Test".into(),
            ("tt12", ""),
            &prefs,
            None,
        );
        let live = p.live.as_ref().unwrap();
        let check = |expected: Option<&str>| {
            for _ in 0..200 {
                {
                    let mut state = live.shared.lock().unwrap();
                    assert!(state.error.is_none(), "{:?}", state.error);
                    state.image.take();
                    if state.tracks.len() >= 2
                        && state
                            .tracks
                            .iter()
                            .find(|t| t.kind == Kind::Sub && t.selected)
                            .map(|t| t.lang.as_str())
                            == expected
                    {
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("subtitle selection timed out: {lang} {expected:?}");
        };
        check(want);
        if want.is_some() {
            live.tx.send(Cmd::Select(Kind::Sub, "no".into())).unwrap();
            check(None);
        }
    }
}

#[test]
fn restore_requires_installed_service() {
    let mut picker = Picker::default();
    picker.id = "tt42:1:1".into();
    let mut prefs = crate::playback::Playback::default();
    prefs.sub_language = "eng".into();
    prefs.sub_service = Some(Service::Open.fingerprint());
    picker.restore(&prefs);
    assert!(picker.automatic.is_none());
    picker.replace_services(
        &[("OpenSubtitles".into(), crate::OFFICIAL[3].1.into())],
        &prefs,
    );
    assert!(picker.automatic.is_some());
    picker.replace_services(&[], &prefs);
    assert!(picker.automatic.is_none());
}
