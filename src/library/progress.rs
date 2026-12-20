use super::*;
use chrono::{Datelike, Utc};
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct Mark {
    pub at: u64,
    pub length: u64,
    pub updated: i64,
    pub finished: bool,
}
impl Library {
    pub fn checkpoint(&mut self, m: &Value, key: &str, at: f64, duration: f64, ended: bool) {
        if self.private {
            return;
        }
        let id = field(m, "id");
        if !valid(id)
            || key.split(':').next() != Some(id)
            || !duration.is_finite()
            || duration < 1.
            || !at.is_finite()
            || at < 0.
        {
            return;
        }
        let finished = ended || at / duration >= 0.95;
        if !finished && at < 2. {
            return;
        }
        let at = if finished { 0 } else { at as u64 };
        if self
            .progress
            .get(key)
            .is_some_and(|p| p.finished == finished && p.at == at)
        {
            return;
        }
        if finished {
            self.watched.insert(key.into());
        }
        self.progress.insert(
            key.into(),
            Mark {
                at,
                length: duration.ceil() as u64,
                updated: Utc::now().timestamp_millis(),
                finished,
            },
        );
        self.remember(m);
    }
    pub fn resume(&self, id: &str) -> u64 {
        self.progress.get(id).map_or(0, |v| v.at)
    }
    pub fn latest(&self, id: &str) -> Option<&str> {
        self.progress
            .iter()
            .filter(|(k, p)| k.split(':').next() == Some(id) && !p.finished && p.at > 0)
            .max_by_key(|(_, p)| p.updated)
            .map(|(k, _)| k.as_str())
    }
    pub fn continuing(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut posters::Posters,
        kind: &str,
    ) -> Option<Value> {
        self.discovery_row(ui, art, &[], kind)
    }
    pub fn discovery_row(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut posters::Posters,
        pair: &[&Value],
        kind: &str,
    ) -> Option<Value> {
        if self.resume_cards.is_none() {
            let mut latest = std::collections::HashMap::<&str, &Mark>::new();
            for (key, p) in &self.progress {
                if p.finished || p.at == 0 {
                    continue;
                }
                let id = key.split(':').next().unwrap_or_default();
                let best = latest.entry(id).or_insert(p);
                if p.updated >= best.updated {
                    *best = p;
                }
            }
            let mut rows: Vec<_> = self
                .titles
                .iter()
                .filter_map(|m| {
                    let p = latest.get(field(m, "id"))?;
                    let mut card = m.clone();
                    card["fraction"] = json!((p.at as f64 / p.length.max(1) as f64).clamp(0., 1.));
                    card["resume_label"] = json!(format!(
                        "{}%  ·  {}",
                        100 * p.at / p.length.max(1),
                        field(m, "name")
                    ));
                    Some((p.updated, card))
                })
                .collect();
            rows.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
            self.resume_cards = Some(rows.into_iter().map(|(_, m)| m).collect());
        }
        let rows: Vec<_> = self
            .resume_cards
            .as_ref()?
            .iter()
            .filter(|m| kind == "home" || m["type"] == kind)
            .collect();
        let mut shuffle = false;
        let pick = design::discovery_row(ui, art, &rows, pair, &mut shuffle);
        if shuffle {
            self.choices.offset = self.choices.offset.wrapping_add(1);
        }
        pick
    }
    // Cap the effect of repeated episodes from the same show.
    pub(crate) fn viewing_signals(&self) -> std::collections::HashMap<&str, i32> {
        let mut signals = std::collections::HashMap::new();
        let now = Utc::now().timestamp_millis();
        for (key, mark) in &self.progress {
            if mark.length == 0 || (!mark.finished && mark.at < mark.length.div_ceil(4)) {
                continue;
            }
            let id = key.split(':').next().unwrap_or_default();
            let age = now.saturating_sub(mark.updated);
            let weight = if mark.finished && age < 28 * 86400000_i64 {
                2
            } else {
                1
            };
            let total = signals.entry(id).or_insert(0);
            *total = (*total + weight).min(4);
        }
        signals
    }
    pub fn year_ui(&self, ui: &mut egui::Ui) {
        title::section(ui, "Cielata Insights", |ui| {
            let id = ui.id().with("insight_period");
            let mut period = ui.data(|d| d.get_temp::<i64>(id)).unwrap_or(0);
            ui.horizontal_wrapped(|ui| {
                for (days, label) in [
                    (0, "All time"),
                    (7, "7 days"),
                    (28, "28 days"),
                    (365, "365 days"),
                ] {
                    ui.selectable_value(&mut period, days, label);
                }
            });
            ui.data_mut(|d| d.insert_temp(id, period));
            let mut days = [0u32; 28];
            let mut runtime = 0u64;
            let mut counts = [0u32; 2];
            let mut genres = std::collections::BTreeMap::new();
            let mut actors = std::collections::BTreeMap::new();
            let mut directors = std::collections::BTreeMap::new();
            let mut decades = std::collections::BTreeMap::new();
            let titles: std::collections::HashMap<_, _> =
                self.titles.iter().map(|m| (field(m, "id"), m)).collect();
            let today = chrono::Local::now().date_naive();
            for (key, mark) in &self.progress {
                if !mark.finished {
                    continue;
                }

                if let Some(date) = chrono::DateTime::from_timestamp_millis(mark.updated) {
                    let age = (today - date.with_timezone(&chrono::Local).date_naive()).num_days();
                    if (0..28).contains(&age) {
                        days[27 - age as usize] += 1;
                    }
                }
                if period > 0
                    && chrono::DateTime::from_timestamp_millis(mark.updated).is_none_or(|date| {
                        !(0..period).contains(
                            &(today - date.with_timezone(&chrono::Local).date_naive()).num_days(),
                        )
                    })
                {
                    continue;
                }
                counts[usize::from(key.contains(':'))] += 1;
                runtime += mark.length;
                if let Some(&m) = titles.get(key.split(':').next().unwrap_or_default()) {
                    if let Some(year) = field(m, "releaseInfo")
                        .get(..4)
                        .and_then(|y| y.parse::<u32>().ok())
                    {
                        *decades.entry(year / 10 * 10).or_insert(0u32) += 1;
                    }
                    for (k, stats) in [("director", &mut directors), ("cast", &mut actors)] {
                        for name in m[k]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .chain(field(m, k).split(','))
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .take(10)
                        {
                            *stats.entry(name).or_insert(0u32) += 1;
                        }
                    }
                    for genre in m["genres"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        *genres.entry(genre).or_insert(0u32) += 1;
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "{}h {}m completed",
                    runtime / 3600,
                    runtime / 60 % 60
                ));
                ui.label(format!(
                    "{} movies    ·    {} episodes",
                    counts[0], counts[1]
                ));
                if let Some((genre, _)) = genres.into_iter().max_by_key(|(_, count)| *count) {
                    ui.label(format!("Top genre   {genre}"));
                }
                if let Some((decade, _)) = decades.into_iter().max_by_key(|(_, n)| *n) {
                    ui.label(format!("Top decade   {decade}s"));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (label, stats) in [
                    ("Most watched actor", actors),
                    ("Most watched director", directors),
                ] {
                    if let Some((name, n)) = stats.into_iter().max_by_key(|(_, n)| *n)
                        && n >= 2
                    {
                        ui.label(format!("{label}   {name}   ·   {n}"));
                    }
                }
            });
            let (week, change, active, longest) = trends(&days);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("Last 7 days   {week} completed"));
                ui.label(format!("{change:+} vs previous 7 days"));
            });
            ui.weak(format!(
                "Last 28 days   ·   {active} active days   ·   Best streak   {longest} days"
            ));
            let side = (ui.available_width() / 28.).clamp(5., 18.);
            let (row, _) =
                ui.allocate_exact_size(egui::vec2(side * 28., side), egui::Sense::hover());
            for (i, n) in days.iter().enumerate() {
                let cell = egui::Rect::from_min_size(
                    row.min + egui::vec2(i as f32 * side, 0.),
                    egui::Vec2::splat(side - 2.),
                );
                let color = if *n == 0 {
                    ui.visuals().widgets.inactive.bg_fill
                } else {
                    ui.visuals()
                        .hyperlink_color
                        .gamma_multiply(0.4 + 0.2 * (*n).min(3) as f32)
                };
                ui.painter().rect_filled(cell, 2., color);
                ui.interact(cell, ui.id().with(i), egui::Sense::hover())
                    .on_hover_text(format!(
                        "{}   ·   {n} completed",
                        today - chrono::Duration::days(27 - i as i64)
                    ));
            }
            ui.separator();
            for year in (Utc::now().year() - 4..=Utc::now().year()).rev() {
                let mut movies = 0;
                let mut episodes = 0;
                let mut minutes = 0;
                for (id, p) in &self.progress {
                    if !p.finished
                        || chrono::DateTime::from_timestamp_millis(p.updated)
                            .is_none_or(|d| d.year() != year)
                    {
                        continue;
                    }
                    if id.contains(':') {
                        episodes += 1
                    } else {
                        movies += 1
                    }
                    minutes += p.length / 60;
                }
                if minutes > 0 || year == Utc::now().year() {
                    let recap = format!(
                        "{year}    {movies} movies   ·   {episodes} episodes   ·   {}h {}m of completed titles",
                        minutes / 60,
                        minutes % 60
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(&recap);
                        if minutes > 0 && ui.button("Copy recap").clicked() {
                            ui.ctx()
                                .copy_text(format!("Cielata Insights   ·   {recap}"));
                        }
                    });
                }
            }
            ui.weak("Based on the latest completion per title or episode, using full runtime.");
        });
    }
}
pub fn next(m: &Value, key: &str) -> Option<(String, String)> {
    fn number(id: &str) -> Option<(u32, u32)> {
        let mut parts = id.split(':').skip(1);
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    }
    let n = number(key)?;
    m["videos"]
        .as_array()?
        .iter()
        .filter_map(|v| {
            let id = field(v, "id");
            let k = number(id)?;
            if k <= n || k.0 == 0 || !aired(v) || id.split(':').next() != Some(field(m, "id")) {
                return None;
            }
            Some((
                k,
                id.to_owned(),
                format!("S{} E{} · {}", k.0, k.1, field(v, "name")),
            ))
        })
        .min_by_key(|v| v.0)
        .map(|(_, id, name)| (id, name))
}
#[test]
fn progress_roundtrip() {
    let m = json!({"id":"tt42","type":"series","name":"Example","videos":[{"id":"tt42:2:1","released":"2020-01-01"},{"id":"tt42:1:4","released":"2099-01-01"}]});
    let mut lib = Library::default();
    let key = "tt42:1:3";
    lib.checkpoint(&m, key, 12., 100., false);
    lib.interrupted = Some(key.into());
    let mut lib: Library = serde_json::from_str(&serde_json::to_string(&lib).unwrap()).unwrap();
    assert_eq!(lib.latest("tt42"), Some(key));
    assert_eq!(lib.interrupted.as_deref(), Some(key));
    assert_eq!(lib.resume(key), 12);
    assert_eq!(next(&m, key).unwrap().0, "tt42:2:1");
    lib.checkpoint(&m, key, 96., 100., false);
    assert!(lib.watched.contains(key));
    assert_eq!(lib.latest("tt42"), None);
}

fn trends(days: &[u32; 28]) -> (u32, i64, usize, usize) {
    let week = days[21..].iter().sum::<u32>();
    let previous = days[14..21].iter().sum::<u32>();
    let longest = days.split(|&n| n == 0).map(|s| s.len()).max().unwrap_or(0);
    (
        week,
        i64::from(week) - i64::from(previous),
        days.iter().filter(|n| **n > 0).count(),
        longest,
    )
}
#[test]
fn weekly_trends_and_episode_weights() {
    let mut days = [0; 28];
    days[20..24].copy_from_slice(&[3, 1, 1, 2]);
    assert_eq!(trends(&days), (4, 1, 4, 4));
    let mut lib = Library::default();
    let show = json!({"id":"tt123","type":"series"});
    lib.checkpoint(&show, "tt123:1:1", 5., 100., false);
    assert!(lib.viewing_signals().is_empty());
    for n in 1..=8 {
        lib.checkpoint(&show, &format!("tt123:1:{n}"), 100., 100., true);
    }
    assert_eq!(lib.ranking_snapshot().viewing_signals()["tt123"], 4);
}
