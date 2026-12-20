use super::{Value, field};
use eframe::egui::{self, Rect, Ui};

#[derive(Clone)]
pub struct Choice {
    pub url: String,
    pub provider: String,
    rank: (bool, bool, bool, usize, u8, u8, u64, u64),
}

#[derive(Default)]
pub struct Ranking {
    inputs: Option<(Filter, bool, String, Option<u64>, usize)>,
    choice: Option<Choice>,
}
impl Ranking {
    pub fn current(
        &mut self,
        filter: &Filter,
        jobs: &mut [(String, super::Job)],
        low: bool,
        language: &str,
        last: Option<u64>,
    ) -> Option<Choice> {
        let ready = jobs.iter_mut().filter_map(|(_, job)| job.poll()).count();
        let inputs = (filter.clone(), low, language.to_owned(), last, ready);
        if self.inputs.as_ref() != Some(&inputs) {
            self.choice = filter.best(jobs, low, language, last, None, &[]);
            self.inputs = Some(inputs);
        }
        self.choice.clone()
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Preference {
    provider: u64,
    resolution: usize,
    codec: u8,
    group: Option<u64>,
}
impl Preference {
    pub fn read(provider: &str, row: &serde_json::Value) -> Self {
        let filename = field(&row["behaviorHints"], "filename");
        let name = if filename.is_empty() {
            field(row, "title")
                .lines()
                .chain(field(row, "description").lines())
                .next()
                .unwrap_or("")
        } else {
            filename
        };
        let text = format!(
            "{} {} {}",
            field(row, "name"),
            name,
            field(row, "description")
        )
        .to_lowercase();
        let codec = if text.contains("265") || text.contains("hevc") {
            1
        } else if text.contains("264") || text.contains("avc") {
            2
        } else if text.contains("av1") {
            3
        } else {
            0
        };
        let group = name
            .rsplit_once('-')
            .map(|(_, g)| g.split(['.', ' ', '[']).next().unwrap_or(""))
            .filter(|g| (2..=30).contains(&g.len()) && g.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map(|g| fingerprint(&g.to_lowercase()));
        Self {
            provider: fingerprint(provider),
            resolution: quality(&text),
            codec,
            group,
        }
    }
    fn score(&self, p: &Self) -> u8 {
        4 * u8::from(self.provider == p.provider)
            + 4 * u8::from(self.resolution != 5 && self.resolution == p.resolution)
            + 2 * u8::from(self.codec > 0 && self.codec == p.codec)
            + 3 * u8::from(self.group.is_some() && self.group == p.group)
    }
}
impl Filter {
    pub fn preferred(&self, p: &crate::playback::Playback) -> Self {
        let mut f = self.clone();
        f.reliable = p.extras.reliable;
        f.preference = p.extras.preference().cloned();
        f
    }
    pub fn lower(
        &self,
        jobs: &mut [(String, super::Job)],
        current: &str,
        language: &str,
        excluded: &[u64],
        low: bool,
    ) -> Option<(Choice, &'static str)> {
        let mut from = None;
        for (_, job) in jobs.iter_mut() {
            if let Some(Ok(data)) = job.poll() {
                for row in data["streams"].as_array().into_iter().flatten() {
                    if super::link(row).is_some_and(|(_, url)| url == current) {
                        from = Some(quality(
                            &format!(
                                "{} {} {}",
                                field(row, "name"),
                                field(row, "title"),
                                field(row, "description")
                            )
                            .to_lowercase(),
                        ));
                        break;
                    }
                }
            }
        }
        let mut f = self.clone();
        for i in from? + 1..=4 {
            f.quality = i;
            if let Some(c) = f.best(
                jobs,
                low,
                language,
                None,
                Some(super::player::is_torrent(current)),
                excluded,
            ) {
                return Some((c, QUALITIES[i]));
            }
        }
        None
    }
    pub fn best(
        &self,
        jobs: &mut [(String, super::Job)],
        low: bool,
        language: &str,
        last: Option<u64>,
        torrent: Option<bool>,
        excluded: &[u64],
    ) -> Option<Choice> {
        let mut best: Option<Choice> = None;
        let languages = super::player::source_languages(language);
        for (provider, job) in jobs {
            let Some(Ok(data)) = job.poll() else { continue };
            for row in data["streams"].as_array().into_iter().flatten() {
                let Some((label, url)) = super::link(row) else {
                    continue;
                };
                let p2p = super::player::is_torrent(&url);
                if label == "Open provider"
                    || torrent.is_some_and(|t| t != p2p)
                    || low && high_bandwidth(row)
                    || !self.matches(provider, row, label)
                {
                    continue;
                }
                let key = fingerprint(&url);
                if excluded.contains(&key) {
                    continue;
                }
                let text = format!(
                    "{} {} {}",
                    field(row, "name"),
                    field(row, "title"),
                    field(row, "description")
                )
                .to_lowercase();
                let peers = seeders(row);
                let preferred = languages
                    .iter()
                    .position(|aliases| {
                        text.split(|c: char| !c.is_alphanumeric())
                            .any(|word| aliases.iter().any(|alias| alias == word))
                    })
                    .map_or(0, |i| languages.len() - i);
                let q = match quality(&text) {
                    1 => 40,
                    2 => 35,
                    3 => 20,
                    4 => 5,
                    _ => 0,
                };
                let n = peers.unwrap_or(0);
                let rank = (
                    last == Some(key) && !(self.reliable && p2p && peers == Some(0)),
                    !p2p,
                    peers != Some(0),
                    preferred,
                    if self.reliable && p2p {
                        health(peers, quality(&text))
                    } else {
                        0
                    },
                    self.preference
                        .as_ref()
                        .map_or(0, |p| p.score(&Preference::read(provider, row))),
                    q + n.min(50),
                    n,
                );
                if best.as_ref().is_none_or(|b| rank > b.rank) {
                    best = Some(Choice {
                        url,
                        provider: provider.clone(),
                        rank,
                    });
                }
            }
        }
        best
    }
}

#[test]
fn smart_play_respects_filters_history_and_transport() {
    let rows = serde_json::json!({"streams":[
        {"url":"https://example.org/one.torrent","name":"1080p","seeders":5},
        {"url":"https://example.org/two.torrent","name":"1080p","seeders":84},
        {"url":"https://example.org/direct","name":"720p"},
        {"externalUrl":"https://example.org/external","name":"4K"}
    ]});
    let mut jobs = [(
        "Test".to_owned(),
        super::Job {
            _interest: None,
            rx: std::sync::mpsc::channel().1,
            result: Some(Ok(rows)),
        },
    )];
    let first = fingerprint("https://example.org/one.torrent");
    let second = fingerprint("https://example.org/two.torrent");
    let filter = Filter::default();
    let mut pick = |low, last, kind, excluded: &[u64]| {
        filter
            .best(&mut jobs, low, "", last, kind, excluded)
            .map(|c| c.url)
    };
    assert!(pick(false, None, None, &[]).unwrap().ends_with("direct"));
    assert!(
        pick(false, None, Some(true), &[])
            .unwrap()
            .ends_with("two.torrent")
    );
    assert!(
        pick(false, Some(first), Some(true), &[])
            .unwrap()
            .ends_with("one.torrent")
    );
    assert!(
        pick(false, None, Some(true), &[second])
            .unwrap()
            .ends_with("one.torrent")
    );
    assert!(pick(false, None, Some(true), &[first, second]).is_none());
    assert!(pick(true, None, Some(true), &[]).is_none());
    assert!(
        filter
            .best(
                &mut jobs,
                false,
                "",
                None,
                Some(false),
                &[fingerprint("https://example.org/direct")]
            )
            .is_none()
    );
}
#[test]
fn source_activity_and_identity() {
    assert_eq!(
        seeders(&serde_json::json!({"title":"1080p 👤 42 💾 2 GB"})),
        Some(42)
    );
    assert_eq!(seeders(&serde_json::json!({"seeders":18})), Some(18));
    assert_eq!(seeders(&serde_json::json!({"name":"4K"})), None);
    assert_ne!(fingerprint("stream1"), fingerprint("stream2"));
}
pub fn fingerprint(url: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut key = DefaultHasher::new();
    url.hash(&mut key);
    key.finish()
}
pub fn seeders(row: &Value) -> Option<u64> {
    row["seeders"]
        .as_u64()
        .or_else(|| field(row, "seeders").parse().ok())
        .or_else(|| {
            ["description", "title", "name"].into_iter().find_map(|k| {
                field(row, k)
                    .split_once('👤')?
                    .1
                    .trim_start()
                    .split(|c: char| !c.is_ascii_digit())
                    .next()?
                    .parse()
                    .ok()
            })
        })
}

pub fn panes(rect: Rect, sources: bool) -> (Option<Rect>, Option<Rect>) {
    if rect.width() < 820. {
        return if sources {
            (None, Some(rect))
        } else {
            (Some(rect), None)
        };
    }
    let split = rect.right() - (rect.width() * 0.37).clamp(344., 540.);
    let mut left = rect;
    let mut right = rect;
    left.max.x = split - 24.;
    right.min.x = split;
    (Some(left), Some(right))
}

#[derive(Default, PartialEq, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Filter {
    #[serde(skip)]
    preference: Option<Preference>,
    #[serde(skip)]
    reliable: bool,
    peers: u32,
    gb: f32,
    exclude: String,
    codec: String,
    language: String,
    hdr: bool,
    query: String,
    quality: usize,
    source: usize,
}

const QUALITIES: [&str; 6] = ["All qualities", "4K", "1080p", "720p", "SD", "Other"];
const TYPES: [&str; 4] = ["All types", "Torrent", "Direct", "External"];
pub fn high_bandwidth(row: &Value) -> bool {
    matches!(
        quality(
            &format!(
                "{} {} {}",
                field(row, "name"),
                field(row, "title"),
                field(row, "description")
            )
            .to_lowercase()
        ),
        1 | 2
    )
}
fn quality(text: &str) -> usize {
    for word in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        match word {
            "2160p" | "2160" | "4k" | "uhd" | "3840x2160" => return 1,
            "1080p" | "1080i" | "1080" | "1920x1080" | "fhd" => return 2,
            "720p" | "720" | "1280x720" => return 3,
            "480p" | "360p" | "576p" | "sd" => return 4,
            _ => {}
        }
    }
    5
}
impl Filter {
    pub fn load(storage: &dyn eframe::Storage) -> Self {
        let mut saved: Self = eframe::get_value(storage, "source_filters").unwrap_or_default();
        if saved.quality >= QUALITIES.len() {
            saved.quality = 0;
        }
        if saved.source >= TYPES.len() {
            saved.source = 0;
        }
        saved
    }
    pub fn controls(&mut self, ui: &mut Ui) -> bool {
        let before = self.clone();
        ui.horizontal(|ui| {
            ui.heading("Sources");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(*self != Self::default(), egui::Button::new("Clear filters"))
                    .clicked()
                {
                    *self = Self::default();
                }
            });
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .margin(egui::Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY)
                .hint_text("Filter by provider, language, codec…")
                .char_limit(100),
        );
        ui.horizontal(|ui| {
            ui.set_height(36.);
            ui.spacing_mut().interact_size.y = 36.;
            let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
            for (key, index, items) in [
                ("quality", &mut self.quality, QUALITIES.as_slice()),
                ("type", &mut self.source, TYPES.as_slice()),
            ] {
                egui::ComboBox::from_id_salt(key)
                    .width(width)
                    .selected_text(items[*index])
                    .show_ui(ui, |ui| {
                        for (i, label) in items.iter().enumerate() {
                            ui.selectable_value(index, i, *label);
                        }
                    });
            }
        });
        egui::ComboBox::from_id_salt("advanced_sources")
            .selected_text(if self.advanced() {
                "Advanced filters · On"
            } else {
                "Advanced filters"
            })
            .width(ui.available_width())
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_min_width(260.);
                ui.horizontal(|ui| {
                    ui.label("Minimum seeders");
                    ui.add(egui::DragValue::new(&mut self.peers).range(0..=100000));
                });
                ui.horizontal(|ui| {
                    ui.label("Maximum GB");
                    ui.add(
                        egui::DragValue::new(&mut self.gb)
                            .speed(0.1)
                            .range(0.0..=5000.),
                    );
                });
                ui.weak("Zero disables a limit. Unknown values are excluded when limited.");
                crate::player::panel::switch(ui, "HDR or Dolby Vision", &mut self.hdr);
                for (s, h) in [
                    (&mut self.codec, "Codec (HEVC, AV1…)"),
                    (&mut self.language, "Language keyword"),
                    (&mut self.exclude, "Exclude keywords, comma separated"),
                ] {
                    ui.add(egui::TextEdit::singleline(s).hint_text(h).char_limit(120));
                }
            });
        before != *self
    }
    fn advanced(&self) -> bool {
        self.peers > 0
            || self.gb > 0.
            || self.hdr
            || !self.codec.is_empty()
            || !self.language.is_empty()
            || !self.exclude.is_empty()
    }
    pub fn matches(&self, provider: &str, row: &Value, label: &str) -> bool {
        if self.source != 0
            && self.source
                != match label {
                    "Play torrent" => 1,
                    "Play" => 2,
                    _ => 3,
                }
        {
            return false;
        }
        if self.quality == 0 && self.query.is_empty() && !self.advanced() {
            return true;
        }
        let text = format!(
            "{} {} {} {}",
            field(row, "name"),
            field(row, "title"),
            field(row, "description"),
            field(&row["behaviorHints"], "filename")
        )
        .to_lowercase();
        if label != "Open provider" && self.quality != 0 && self.quality != quality(&text) {
            return false;
        }
        let provider = provider.to_lowercase();
        if self.peers > 0 && label == "Play torrent" {
            if seeders(row).unwrap_or(0) < self.peers as u64 {
                return false;
            }
        }
        if self.gb > 0. {
            let size = row["behaviorHints"]["videoSize"]
                .as_f64()
                .map(|v| v / 1073741824.)
                .or_else(|| {
                    let s = text.split_once('💾')?.1.trim_start();
                    let i = s.find(|c: char| !c.is_ascii_digit() && c != '.')?;
                    let n = s[..i].parse::<f64>().ok()?;
                    let unit = s[i..].trim_start();
                    if unit.starts_with("mb") || unit.starts_with("mib") {
                        Some(n / 1024.)
                    } else if unit.starts_with("gb") || unit.starts_with("gib") {
                        Some(n)
                    } else {
                        None
                    }
                });
            if size.is_none_or(|n| n > self.gb as f64) {
                return false;
            }
        }
        let tokens = || text.split(|c: char| !c.is_ascii_alphanumeric());
        if self.hdr
            && !tokens().any(|s| s.starts_with("hdr") || matches!(s, "dv" | "dovi"))
            && !text.contains("dolby vision")
        {
            return false;
        }
        let normalized = text
            .replace("h.265", "hevc")
            .replace("x265", "hevc")
            .replace("h265", "hevc")
            .replace("x264", "h264")
            .replace("h.264", "h264");
        let codec = self.codec.trim().to_lowercase().replace('.', "");
        let codec = match codec.as_str() {
            "x265" | "h265" => "hevc",
            "x264" => "h264",
            s => s,
        };
        if !normalized.contains(codec) || !text.contains(&self.language.trim().to_lowercase()) {
            return false;
        }
        if self
            .exclude
            .to_lowercase()
            .split(',')
            .map(str::trim)
            .any(|s| !s.is_empty() && (text.contains(s) || provider.contains(s)))
        {
            return false;
        }
        self.query
            .to_lowercase()
            .split_whitespace()
            .all(|term| text.contains(term) || provider.contains(term))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_filters() {
        let row = serde_json::json!({"name":"4K DV","title":"Movie.2160p.HEVC English"});
        let mut f = Filter {
            quality: 1,
            source: 1,
            query: "torrentio hevc ENGLISH".into(),
            ..Default::default()
        };
        assert!(f.matches("Torrentio", &row, "Play torrent"));
        assert!(!f.matches("Torrentio", &row, "Play"));
        f.quality = 2;
        assert!(!f.matches("Torrentio", &row, "Play torrent"));
        assert_eq!(quality("file.1920x1080.h264"), 2);
        assert_eq!(quality("unknown"), 5);
        assert!(Filter::default().matches("Example", &Value::Null, "Open provider"));
    }
    #[test]
    fn saved_filters() {
        #[derive(Default)]
        struct Store(String);
        impl eframe::Storage for Store {
            fn get_string(&self, _: &str) -> Option<String> {
                Some(self.0.clone())
            }
            fn set_string(&mut self, _: &str, v: String) {
                self.0 = v
            }
            fn flush(&mut self) {}
        }
        let mut store = Store::default();
        let mut f = Filter {
            query: "hevc".into(),
            quality: 2,
            source: 1,
            ..Default::default()
        };
        eframe::set_value(&mut store, "source_filters", &f);
        assert!(Filter::load(&store) == f);
        f.source = 99;
        eframe::set_value(&mut store, "source_filters", &f);
        assert_eq!(Filter::load(&store).source, 0);
    }
    #[test]
    fn advanced_source_filters() {
        let row = serde_json::json!({"name":"4K HDR","title":"Movie x265 English 👤 28 💾 3.8 GB"});
        let mut f = Filter {
            gb: 4.,
            peers: 20,
            hdr: true,
            codec: "HEVC".into(),
            language: "english".into(),
            ..Default::default()
        };
        assert!(f.matches("Torrentio", &row, "Play torrent"));
        f.peers = 29;
        assert!(!f.matches("Torrentio", &row, "Play torrent"));
        f.peers = 0;
        f.gb = 3.;
        assert!(!f.matches("Torrentio", &row, "Play torrent"));
        f.gb = 0.;
        f.exclude = "cam, English".into();
        assert!(!f.matches("Torrentio", &row, "Play torrent"));
    }
    #[test]
    fn filters_align() {
        use egui::*;
        let ctx = Context::default();
        ctx.style_mut(crate::design::theme);
        let mut filter = Filter {
            quality: 2,
            ..Default::default()
        };
        for width in [344., 540.] {
            let output = ctx.run(RawInput::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(width);
                    filter.controls(ui);
                });
            });
            let y = |label: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.text() == label => Some(t.pos.y),
                        _ => None,
                    })
                    .unwrap()
            };
            assert_eq!(y("1080p"), y("All types"));
        }
    }
    #[test]
    fn wheel_only_moves_results() {
        use egui::*;
        let ctx = Context::default();
        ctx.style_mut(crate::design::theme);
        let mut filter = Filter::default();
        let mut frame = |scroll| {
            let mut events = vec![Event::PointerMoved(pos2(940., 360.))];
            if scroll {
                events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., -96.),
                    modifiers: Modifiers::NONE,
                });
            }
            let mut positions = [0.; 3];
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 500.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let (left, right) = panes(ui.available_rect_before_wrap(), false);
                        for (i, rect) in [left.unwrap(), right.unwrap()].into_iter().enumerate() {
                            let mut pane = ui.new_child(UiBuilder::new().max_rect(rect));
                            pane.shrink_clip_rect(rect);
                            if i == 1 {
                                filter.controls(&mut pane);
                                positions[1] = pane.cursor().top();
                            }
                            let result = ScrollArea::vertical()
                                .id_salt(i)
                                .auto_shrink([false, false])
                                .show(&mut pane, |ui| {
                                    positions[i * 2] = ui.cursor().top();
                                    ui.set_min_height(2400.);
                                });
                            assert!(result.inner_rect.bottom() <= rect.bottom() + 1.);
                        }
                    });
                },
            );
            positions
        };
        frame(false);
        let start = frame(false);
        frame(true);
        let end = frame(false);
        assert_eq!(start[..2], end[..2]);
        assert!(end[2] < start[2]);
    }
    #[test]
    fn viewport_bounds() {
        for (width, height) in [(492., 250.), (820., 300.), (1872., 940.)] {
            let rect = Rect::from_min_size(egui::pos2(24., 124.), egui::vec2(width, height));
            let (left, right) = panes(rect, true);
            let right = right.unwrap();
            assert_eq!(right.bottom(), rect.bottom());
            assert_eq!(right.right(), rect.right());
            if width < 820. {
                assert!(left.is_none());
                assert_eq!(panes(rect, false), (Some(rect), None));
            } else {
                assert_eq!(left.unwrap().right() + 24., right.left());
            }
        }
    }
}

#[test]
fn smart_play_uses_audio_fallback_and_preference_order() {
    let mut jobs = [(
        "Test".into(),
        super::Job {
            _interest: None,
            rx: std::sync::mpsc::channel().1,
            result: Some(Ok(serde_json::json!({"streams":[
            {"url":"https://example.org/jp","name":"Japanese 1080p"},
            {"url":"https://example.org/us","name":"ENG 1080p"},
            {"url":"https://example.org/fil","name":"Tagalog 1080p"}
            ]}))),
        },
    )];
    let mut pick = |lang: &str| {
        Filter::default()
            .best(&mut jobs, false, lang, None, None, &[])
            .unwrap()
            .url
    };
    assert!(pick("").ends_with("/us"));
    assert!(pick("English, ja").ends_with("/us"));
    assert!(pick("jpn, en").ends_with("/jp"));
    assert!(pick("fr, fil, eng").ends_with("/fil"));
}

#[test]
fn preference_requires_opt_in() {
    let rows = serde_json::json!({"streams":[{"url":"https://example.org/high","name":"4K"},{"url":"https://example.org/medium","name":"1080p"}]});
    let mut p = crate::playback::Playback::default();
    p.extras.learned = Some(Preference::read("Example", &rows["streams"][1]));
    let mut jobs = [(
        "Example".into(),
        super::Job {
            _interest: None,
            rx: std::sync::mpsc::channel().1,
            result: Some(Ok(rows)),
        },
    )];
    let mut filter = Filter::default();
    assert!(
        filter
            .preferred(&p)
            .best(&mut jobs, false, "", None, None, &[])
            .unwrap()
            .url
            .ends_with("high")
    );
    p.extras.remember = true;
    assert!(
        filter
            .preferred(&p)
            .best(&mut jobs, false, "", None, None, &[])
            .unwrap()
            .url
            .ends_with("medium")
    );
    filter.quality = 1;
    assert!(
        filter
            .preferred(&p)
            .best(&mut jobs, false, "", None, None, &[])
            .unwrap()
            .url
            .ends_with("high")
    );
}

// Estimate availability relative to the resolution's bandwidth demands.
fn health(peers: Option<u64>, quality: usize) -> u8 {
    let demand = match quality {
        1 => 8,
        2 => 3,
        3 => 2,
        _ => 1,
    };
    match peers {
        None => 1,
        Some(0) => 0,
        Some(n) => 2 + (n / demand).min(20) as u8,
    }
}
#[test]
fn lower_quality_respects_transport() {
    let rows = serde_json::json!({"streams":[{"name":"1080p","url":"https://example.org/hd"},{"name":"720p","url":"https://example.org/a.torrent"},{"name":"480p","url":"https://example.org/sd"}]});
    let mut jobs = [(
        "Test".into(),
        super::Job {
            _interest: None,
            rx: std::sync::mpsc::channel().1,
            result: Some(Ok(rows)),
        },
    )];
    let f = Filter::default();
    let (c, q) = f
        .lower(&mut jobs, "https://example.org/hd", "", &[], false)
        .unwrap();
    assert_eq!(q, "SD");
    assert!(c.url.ends_with("/sd"));
    assert!(f.lower(&mut jobs, &c.url, "", &[], false).is_none());
    assert!(health(Some(15), 3) > health(Some(15), 1));
}
