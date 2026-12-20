use super::*;
use serde_json::json;
use std::collections::BTreeSet;
mod cloud;
mod discovery_tools;
mod drawer;
mod explore;
pub mod progress;
pub(crate) mod session;
mod trakt_sync;

#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    #[serde(default)]
    pub explore: explore::Explore,
    #[serde(default)]
    pub tools: discovery_tools::Tools,
    #[serde(default)]
    pub sharing: crate::presence::Sharing,
    #[serde(skip)]
    pub private: bool,
    #[serde(default)]
    sync_approvals: std::collections::BTreeMap<String, [bool; 2]>,
    #[serde(default)]
    pub choices: crate::privacy::Choices,
    #[serde(default)]
    pub(crate) boards: Vec<Value>,
    #[serde(default)]
    pub(crate) saved_news: Vec<Value>,
    #[serde(default)]
    pub interrupted: Option<String>,
    #[serde(skip)]
    resume_cards: Option<Vec<Value>>,
    #[serde(skip)]
    tracking: trakt_sync::Trakt,
    #[serde(default)]
    pub alerts: bool,
    #[serde(default)]
    pub dismissed: BTreeSet<String>,
    #[serde(default)]
    progress: std::collections::BTreeMap<String, progress::Mark>,
    #[serde(skip)]
    cloud: cloud::Cloud,
    #[serde(default)]
    session: Vec<u8>,
    pub(super) titles: Vec<Value>,
    pub(super) saved: BTreeSet<String>,
    #[serde(default)]
    pub(super) last_sources: std::collections::BTreeMap<String, u64>,
    pub(super) watched: BTreeSet<String>,
    #[serde(skip)]
    username: String,
    #[serde(skip)]
    client: String,
    #[serde(skip)]
    import: Option<Job>,
    #[serde(skip)]
    status: String,
}

fn valid(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}
fn toggle(set: &mut BTreeSet<String>, id: &str) {
    if !set.remove(id) {
        set.insert(id.into());
    }
}
impl Library {
    pub(super) fn ranking_snapshot(&self) -> Self {
        let mut snapshot = Self::default();
        snapshot.progress = self.progress.clone();
        snapshot.saved = self.saved.clone();
        snapshot.watched = self.watched.clone();
        snapshot.titles = self
            .titles
            .iter()
            .map(|m| json!({"id":m["id"],"type":m["type"],"genres":m["genres"],"director":m["director"],"cast":m["cast"]}))
            .collect();
        snapshot
    }
    pub(crate) fn started_ids(&self) -> BTreeSet<String> {
        self.watched
            .iter()
            .chain(self.progress.keys())
            .filter_map(|k| k.split(':').next().map(str::to_owned))
            .collect()
    }
    pub(super) fn ranking_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.saved.len(),
            self.watched.len(),
            self.titles.len(),
            self.progress.len(),
        )
    }
    pub fn reset_progress(&mut self, key: &str) {
        self.resume_cards = None;
        self.progress.remove(key);
    }
    pub fn seen(&self, id: &str) -> bool {
        self.watched.contains(id) || self.watched.iter().any(|s| s.split(':').next() == Some(id))
    }
    fn remember(&mut self, m: &Value) {
        let id = field(m, "id");
        if !valid(id) {
            return;
        }
        self.resume_cards = None;
        self.titles.retain(|v| v["id"] != id);
        if self.saved.contains(id)
            || self.latest(id).is_some()
            || self.watched.contains(id)
            || self
                .watched
                .iter()
                .any(|e| e.starts_with(&format!("{id}:")))
        {
            let mut snapshot = json!({});
            for k in [
                "id",
                "type",
                "name",
                "poster",
                "background",
                "description",
                "genres",
                "director",
                "cast",
                "releaseInfo",
                "runtime",
                "imdbRating",
                "trailerStreams",
            ] {
                snapshot[k] = m[k].clone();
            }
            self.titles.insert(0, snapshot);
        }
    }
    pub fn actions(&mut self, ui: &mut egui::Ui, m: &Value) {
        let id = field(m, "id");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(controls::action(if self.saved.contains(id) {
                    "Saved"
                } else {
                    "Save"
                }))
                .clicked()
            {
                toggle(&mut self.saved, id);
                self.remember(m)
            }
            if !self.private && self.saved.contains(id) && self.tools.priorities {
                self.tools.priority(ui, id);
            }
            if m["type"] == "movie" {
                self.check(ui, m, id)
            }
            if valid(id) && ui.add(controls::action("IMDb")).clicked() {
                let _ = open::that_detached(format!("https://www.imdb.com/title/{id}/"));
            }
        });
    }
    fn check(&mut self, ui: &mut egui::Ui, m: &Value, id: &str) {
        let done = self.watched.contains(id);
        if ui
            .add(controls::action(if done {
                "Watched"
            } else {
                "Mark watched"
            }))
            .on_hover_text(if done {
                "Mark unwatched"
            } else {
                "Mark as watched"
            })
            .clicked()
        {
            self.toggle_watched(m, id)
        }
    }
    fn toggle_watched(&mut self, m: &Value, id: &str) {
        toggle(&mut self.watched, id);
        self.progress.remove(id);
        self.resume_cards = None;
        self.remember(m)
    }
    fn mark_season(&mut self, m: &Value, rows: &[&Value]) {
        for v in rows.iter().filter(|v| aired(v)) {
            let key = field(v, "id");
            if !key.is_empty() && self.watched.insert(key.into()) {
                self.progress.remove(key);
            }
        }
        self.resume_cards = None;
        self.remember(m);
    }
    pub fn episodes(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut posters::Posters,
        m: &Value,
        current: &str,
    ) -> Option<String> {
        use egui::{Align2, Color32, FontId, Rect, vec2};
        let seasons = drawer::Seasons::new(m);
        if seasons.is_empty() {
            return None;
        }
        let id = field(m, "id");
        let key = ui.make_persistent_id(("browsing_season", id));
        let choice = ui
            .data(|d| d.get_temp::<(String, u64)>(key))
            .filter(|(last, _)| last == current)
            .map(|(_, s)| s);
        ui.add_space(8.);
        ui.heading("Episodes");
        let (season, rows) = seasons.picker(ui, id, current, choice);
        ui.data_mut(|d| d.insert_temp(key, (current.to_owned(), season)));
        let done = |v: &Value| self.watched.contains(field(v, "id"));
        let count = rows.iter().filter(|v| done(v)).count();
        let mut pick = None;
        let mut mark = false;
        ui.horizontal_wrapped(|ui| {
            mark = ui
                .add_enabled(
                    rows.iter().any(|v| !done(v) && aired(v)),
                    egui::Button::new("Mark season watched"),
                )
                .on_hover_text("Mark all released episodes in this season as watched")
                .clicked();
            ui.add_sized(
                [128., 34.],
                egui::Label::new(format!("{count} of {} watched", rows.len()))
                    .halign(egui::Align::Min),
            );
            if let Some(next) = rows.iter().find(|v| !done(v) && aired(v))
                && ui.add(controls::action("Next unwatched")).clicked()
            {
                pick = Some(field(next, "id").to_owned());
            }
        });
        let width = ui.available_width();
        let cols = ((width + 10.) / 360.).floor().clamp(1., 3.) as usize;
        let card_width = ((width - 10. * (cols - 1) as f32) / cols as f32).floor();
        let page_size = cols * 6;
        let page_key = key.with(season);
        let active_page = rows.iter().position(|v| v["id"] == current).unwrap_or(0) / page_size;
        let last = (rows.len() - 1) / page_size;
        let mut page = if choice.is_none() {
            active_page
        } else {
            ui.data(|d| d.get_temp::<usize>(page_key))
                .unwrap_or(active_page)
        }
        .min(last);
        if last > 0 {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    page -= 1;
                }
                ui.label(format!("{} / {}", page + 1, last + 1));
                if ui
                    .add_enabled(page < last, egui::Button::new("Next"))
                    .clicked()
                {
                    page += 1;
                }
            });
        }
        ui.data_mut(|d| d.insert_temp(page_key, page));
        for row in rows[page * page_size..rows.len().min((page + 1) * page_size)].chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                for &v in row {
                    let ep = field(v, "id");
                    let (r, response) =
                        ui.allocate_exact_size(vec2(card_width, 80.), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            ep == current,
                            format!(
                                "Episode {} {} {}",
                                v["episode"],
                                field(v, "title"),
                                if done(v) { "watched" } else { "" }
                            ),
                        )
                    });
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let t = design::episode_preview(ui, art, m, v, &response);
                    let p = ui.painter();
                    let accent = ui.visuals().hyperlink_color;
                    let active = ep == current;
                    let bg = ui.visuals().window_fill;
                    p.rect_filled(
                        r,
                        8.,
                        bg.lerp_to_gamma(accent, if active { 0.14 + 0.06 * t } else { 0.14 * t }),
                    );
                    let mut x = r.left() + 12.;
                    if card_width >= 280. {
                        let thumb = Rect::from_min_size(r.min + vec2(8., 8.), vec2(112., 64.));
                        let url = field(v, "thumbnail");
                        art.paint(
                            ui,
                            if url.is_empty() {
                                field(m, "background")
                            } else {
                                url
                            },
                            thumb.expand(t * 3.),
                        );
                        if done(v) {
                            drawer::watched_badge(p, thumb);
                        }
                        x = thumb.right() + 12.;
                    }
                    if active {
                        p.rect_stroke(r, 8., (1.5, accent), egui::StrokeKind::Inside);
                    }
                    let name = field(v, "name");
                    let n = drawer::number(v);
                    let title = if name.is_empty() {
                        format!("Episode {n}")
                    } else {
                        format!("{n}.  {name}")
                    };
                    let progress = self.progress.get(ep).filter(|p| p.at > 0 && p.length > 0);
                    let subtitle = if done(v) && card_width >= 280. {
                        field(v, "released")
                            .get(..10)
                            .unwrap_or("Watched")
                            .to_owned()
                    } else if done(v) {
                        "Watched".to_owned()
                    } else if let Some(mark) = progress {
                        format!("Resume at {}", player::clock(mark.at as f64))
                    } else if active {
                        "Selected".into()
                    } else {
                        field(v, "released")
                            .get(..10)
                            .unwrap_or("Not watched")
                            .to_owned()
                    };
                    let mut line = egui::text::LayoutJob::simple(
                        title.clone(),
                        FontId::proportional(16.),
                        if active { accent } else { Color32::WHITE },
                        (r.right() - x - 10.).max(1.),
                    );
                    line.wrap.max_rows = 1;
                    let text = p.layout_job(line);
                    p.galley(egui::pos2(x, r.top() + 17.), text, Color32::WHITE);
                    p.text(
                        egui::pos2(x, r.top() + 50.),
                        Align2::LEFT_CENTER,
                        subtitle,
                        FontId::proportional(13.),
                        ui.visuals().text_color(),
                    );
                    if let Some(mark) = progress {
                        let start = egui::pos2(x, r.bottom() - 10.);
                        let length = r.right() - x - 12.;
                        p.line_segment(
                            [start, start + vec2(length, 0.)],
                            (3., Color32::from_white_alpha(40)),
                        );
                        p.line_segment(
                            [
                                start,
                                start
                                    + vec2(
                                        length * (mark.at as f32 / mark.length as f32).min(1.),
                                        0.,
                                    ),
                            ],
                            (3., accent),
                        );
                    }
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title)
                    });
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        pick = Some(ep.to_owned());
                    }
                }
            });
        }
        if mark {
            self.mark_season(m, rows);
        }
        pick
    }
    fn episode_actions(&mut self, ui: &mut egui::Ui, m: &Value, key: &str) {
        ui.spacing_mut().interact_size.y = 34.;
        let stacked = ui.available_width() < 438.;
        ui.horizontal(|ui| {
            self.check(ui, m, key);
            if !stacked && self.resume(key) > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.resume_row(ui, key)
                });
            }
        });
        if stacked && self.resume(key) > 0 {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.resume_row(ui, key)
                });
            });
        }
    }
    fn resume_row(&mut self, ui: &mut egui::Ui, key: &str) {
        let label = format!("Resume at {}", player::clock(self.resume(key) as f64));
        let rtl = ui.layout().prefer_right_to_left();
        if !rtl {
            ui.label(&label);
        }
        if ui
            .add(
                egui::Button::new("Start over")
                    .corner_radius(6.)
                    .min_size(egui::vec2(98., 34.)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.reset_progress(key);
        }
        if rtl {
            ui.label(label);
        }
    }
    pub fn resume_controls(&mut self, ui: &mut egui::Ui, key: &str) {
        if self.resume(key) > 0 {
            ui.horizontal(|ui| {
                ui.set_height(34.);
                self.resume_row(ui, key);
            });
        }
    }
    pub fn episode_card(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut posters::Posters,
        m: &Value,
        current: &str,
    ) {
        let Some(v) = m["videos"]
            .as_array()
            .and_then(|rows| rows.iter().find(|v| v["id"] == current))
        else {
            self.resume_controls(ui, current);
            return;
        };
        ui.push_id(("selected_episode", current), |ui| {
            egui::Frame::NONE
                .fill(ui.visuals().window_fill)
                .corner_radius(10.)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(12., 10.);
                    let width = (ui.available_width() * 0.36).clamp(96., 176.);
                    ui.horizontal_top(|ui| {
                        let image = [
                            field(v, "thumbnail"),
                            field(v, "poster"),
                            field(m, "background"),
                            field(m, "poster"),
                        ]
                        .into_iter()
                        .find(|s| !s.is_empty());
                        if let Some(url) = image {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(width, width * 0.5625),
                                egui::Sense::hover(),
                            );
                            art.paint(ui, url, rect);
                        }
                        ui.vertical(|ui| {
                            let season = drawer::season(v);
                            let number = drawer::number(v);
                            ui.colored_label(
                                ui.visuals().hyperlink_color,
                                if season == 0 {
                                    format!("Special {number}")
                                } else {
                                    format!("Season {season}  ·  Episode {number}")
                                },
                            );
                            let name = field(v, "name");
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if name.is_empty() {
                                        field(m, "name")
                                    } else {
                                        name
                                    })
                                    .strong()
                                    .size(19.),
                                )
                                .wrap(),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if let Some(date) = field(v, "released").get(..10) {
                                    ui.weak(date);
                                }
                                if let Some(score) = v["rating"]
                                    .as_str()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .or_else(|| v["rating"].as_f64())
                                {
                                    ui.strong(format!("{score}/10"));
                                }
                            });
                        });
                    });
                    self.episode_actions(ui, m, current);
                    let synopsis = preview::description(v);
                    if !synopsis.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(synopsis).size(15.).line_height(Some(23.)),
                            )
                            .wrap(),
                        );
                        ui.add_space(2.);
                    }
                });
        });
    }
    fn merge(&mut self, items: &[Value]) -> usize {
        let before = self.saved.len();
        for item in items.iter().rev() {
            let (kind, v) = match field(item, "type") {
                "movie" => ("movie", &item["movie"]),
                "show" => ("series", &item["show"]),
                _ => continue,
            };
            let id = field(&v["ids"], "imdb");
            if valid(id) && self.saved.insert(id.into()) {
                if !self.titles.iter().any(|m| m["id"] == id) {
                    self.remember(&json!({"id":id,"name":v["title"],"type":kind,"poster":format!("https://images.metahub.space/poster/small/{id}/img"),"background":format!("https://images.metahub.space/background/medium/{id}/img")}));
                }
            }
        }
        self.saved.len() - before
    }
    pub fn integrations(&mut self, ui: &mut egui::Ui) {
        self.trakt_panel(ui);
        if let Some(reply) = self.import.as_mut().and_then(Job::poll).cloned() {
            self.import = None;
            self.status = match reply {
                Ok(Value::Array(items)) => format!("Added {} new titles.", self.merge(&items)),
                Err(e) => e,
                _ => "Unexpected Trakt response.".into(),
            };
        }
        title::section(ui, "Import from Trakt", |ui| {
            ui.label("Copy movies and shows from a public watchlist. Imports only add titles. Credentials are kept in memory for this session.");
            ui.hyperlink_to(
                "Get a Trakt client ID",
                "https://trakt.tv/oauth/applications",
            );
            ui.horizontal_wrapped(|ui| {
                ui.add(profiles::field_input(&mut self.username).hint_text("Public username"));
                ui.add(
                    profiles::field_input(&mut self.client)
                        .hint_text("Client ID, not secret")
                        .password(true),
                );
                if ui
                    .add_enabled(
                        self.import.is_none()
                            && !self.username.trim().is_empty()
                            && !self.client.trim().is_empty(),
                        controls::action("Import"),
                    )
                    .clicked()
                {
                    let user = self.username.trim().to_owned();
                    let key = self.client.trim().to_owned();
                    self.status.clear();
                    self.import = Some(Job::run(ui.ctx(), move || trakt(&user, &key)));
                }
            });
            if self.import.is_some() {
                crate::skeleton::inline(ui);
            }
            ui.label(&self.status);
        });
    }
    pub fn page(&mut self, ui: &mut egui::Ui, art: &mut posters::Posters) -> Option<Value> {
        if let Some(m) = self.explore.collections(ui, art) {
            return Some(m);
        }
        if self.choices.insights && !self.private {
            self.year_ui(ui);
        }
        if let Some(m) = self.organized(ui) {
            return Some(m);
        }
        if self.titles.is_empty() && self.explore.empty() {
            title::section(ui, "Your library is empty", |ui| {
                ui.label("Save a movie or series to see it here alongside your watch history.");
            });
        }
        let mut pick = None;
        for (label, saved) in [("Saved", true), ("Watch history", false)] {
            if saved
                && !self.private
                && (self.tools.priorities || self.tools.smart && self.choices.personal)
            {
                continue;
            }
            let rows: Vec<_> = self
                .titles
                .iter()
                .filter(|v| {
                    let id = field(v, "id");
                    if saved {
                        self.saved.contains(id)
                    } else {
                        self.watched.contains(id)
                            || self
                                .watched
                                .iter()
                                .any(|e| e.starts_with(&format!("{id}:")))
                    }
                })
                .collect();

            if !rows.is_empty() {
                egui::Frame::NONE
                    .fill(ui.visuals().window_fill)
                    .corner_radius(9.)
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        pick = pick.take().or(design::shelf(ui, art, label, &rows, true));
                    });
            }
        }
        pick
    }
}
fn aired(v: &Value) -> bool {
    let Some(date) = field(v, "released").get(..10) else {
        return false;
    };
    let Ok(parts) = date
        .split('-')
        .map(str::parse::<i64>)
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    let [y, m, d] = parts[..] else { return false };
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return false;
    }
    let y = y - i64::from(m <= 2);
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * ((m + 9) % 12) + 2) / 5 + d - 719469;
    days <= std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        / 86400
}
fn trakt(user: &str, key: &str) -> Reply {
    use std::io::Read;
    if !key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Check your Trakt client ID.".into());
    }
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(15))
        .build();
    let mut rows = vec![];
    for page in 1..=100 {
        let url = format!(
            "https://api.trakt.tv/users/{}/watchlist?page={page}&limit=100",
            encode(user)
        );
        let r = agent
            .get(&url)
            .set("trakt-api-version", "2")
            .set("trakt-api-key", key)
            .set("Content-Type", "application/json")
            .call()
            .map_err(|_| "Import failed. Check the username, public visibility and client ID.")?;
        let pages = r
            .header("X-Pagination-Page-Count")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1);
        let batch: Vec<Value> = serde_json::from_reader(r.into_reader().take(8_000_000))
            .map_err(|_| "Unexpected response from Trakt.")?;
        rows.extend(batch);
        if page >= pages {
            return Ok(Value::Array(rows));
        }
    }
    Err("Watchlist exceeds 10,000 items.".into())
}

pub fn credits(
    ui: &mut egui::Ui,
    m: &Value,
    crew: Option<&Reply>,
) -> Option<(String, String, Option<String>)> {
    let mut selection = None;
    egui::Frame::NONE
        .fill(ui.visuals().window_fill)
        .corner_radius(9.)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if let Some(score) = m["imdbRating"].as_str() {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 209, 75),
                        RichText::new(format!("IMDb   {score} / 10"))
                            .size(18.)
                            .strong(),
                    );
                }
                for value in [
                    field(m, "released").get(..10).unwrap_or(""),
                    field(m, "country"),
                    field(m, "status"),
                ] {
                    if !value.is_empty() {
                        ui.strong(value);
                    }
                }
            });
            let description = preview::summary(ui.ctx(), m, false);
            if !description.is_empty() {
                ui.label(description);
                ui.separator();
            }
            for (label, key) in [
                ("Starring", "cast"),
                ("Directed by", "director"),
                ("Written by", "writer"),
                ("Awards", "awards"),
            ] {
                let text = match &m[key] {
                    Value::Array(a) => a
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("   ·   "),
                    Value::String(s) => s.clone(),
                    _ => continue,
                };
                if !text.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            eframe::egui::RichText::new(label)
                                .color(eframe::egui::Color32::from_gray(184))
                                .strong(),
                        );
                        if key != "awards" {
                            for name in m[key]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                            {
                                if ui.link(name).clicked() {
                                    selection = crew
                                        .and_then(|r| r.as_ref().ok())
                                        .and_then(|rows| credits::person(rows, key, name))
                                        .or_else(|| Some((name.into(), key.into(), None)));
                                }
                            }
                        } else {
                            ui.label(text);
                        }
                    });
                }
            }
            match crew {
                Some(Ok(rows)) => {
                    if let Some((name, role, id)) = credits::crew_links(ui, rows, m) {
                        selection = Some((name, role, Some(id)))
                    }
                }
                Some(Err(_)) => {
                    ui.weak("Additional crew credits unavailable.");
                }
                None => {
                    crate::skeleton::text(ui);
                }
            }
        });
    selection
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mark_season_only_changes_released_episodes_in_selection() {
        let mut lib = Library::default();
        let m = json!({"id":"tt42","type":"series","name":"Example"});
        let a = json!({"id":"tt42:1:1","released":"2000-01-01"});
        let b = json!({"id":"tt42:1:2","released":"2000-01-02"});
        let upcoming = json!({"id":"tt42:1:3","released":"2999-01-02"});
        lib.watched.insert("tt42:2:1".into());
        lib.mark_season(&m, &[&a, &b, &upcoming]);
        assert_eq!(
            lib.watched,
            BTreeSet::from(["tt42:1:1".into(), "tt42:1:2".into(), "tt42:2:1".into()])
        );
    }
    #[test]
    fn episode_card_shows_selected_synopsis_even_when_unwatched() {
        let ctx = egui::Context::default();
        let mut library = Library::default();
        let mut art = posters::Posters::default();
        let show = json!({"id":"tt42","type":"series","videos":[
            {"id":"tt42:6:5","name":"Fifth","overview":"First synopsis"},
            {"id":"tt42:6:6","name":"Sixth","overview":"Second synopsis"}
        ]});
        library.watched.insert("tt42:6:5".into());
        library.checkpoint(&show, "tt42:6:6", 2593., 3600., false);
        for (key, width, title, details) in [
            ("tt42:6:5", 540., "Fifth", "First synopsis"),
            ("tt42:6:6", 344., "Sixth", "Second synopsis"),
            ("tt42:6:6", 540., "Sixth", "Second synopsis"),
        ] {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 640.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let right = ui.max_rect().right();
                        library.episode_card(ui, &mut art, &show, key);
                        assert!(ui.min_rect().right() <= right + 1.);
                    });
                },
            );
            let texts: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            assert!(
                texts.contains(&title) && texts.contains(&details),
                "{texts:?}"
            );
            assert_eq!(texts.contains(&"Resume at 00:43:13"), key == "tt42:6:6");
            assert_eq!(texts.contains(&"Start over"), key == "tt42:6:6");
            assert!(!texts.contains(&"Reveal episode synopsis"));
            if key == "tt42:6:6" {
                let bounds = |label: &str| {
                    output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == label => {
                                Some(t.galley.rect.translate(t.pos.to_vec2()))
                            }
                            _ => None,
                        })
                        .unwrap()
                };
                let watch = bounds("Mark watched");
                let resume = bounds("Resume at 00:43:13");
                let reset = bounds("Start over");
                assert!(watch.left() < 80. && reset.right() > width - 60.);
                assert!(resume.right() < reset.left());
                assert!((reset.center().y - resume.center().y).abs() < 2.);
                if width > 500. {
                    assert!(
                        (watch.center().y - resume.center().y).abs() < 2.,
                        "{watch:?} {resume:?}"
                    );
                } else {
                    assert!(watch.bottom() < resume.top());
                }
                assert!(bounds(details).height() >= 22.);
            }
            assert!(!texts.contains(&if key.ends_with(":5") {
                "Second synopsis"
            } else {
                "First synopsis"
            }));
        }
    }
    #[test]
    fn episode_grid_reserves_full_rows_near_bottom() {
        let videos:Vec<_>=(1..=12).map(|n|json!({"id":format!("tt42:6:{n}"),"name":"Sample title","episode":n,"season":6})).collect();
        let show = json!({"id":"tt42","type":"series","videos":videos});
        for (width, rows) in [(1320., 4.), (820., 6.), (410., 6.)] {
            let ctx = egui::Context::default();
            let mut library = Library::default();
            let mut art = posters::Posters::default();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 420.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        crate::title::scrollable(ui, egui::ScrollArea::vertical(), |ui| {
                            ui.add_space(240.);
                            let start = ui.next_widget_position().y;
                            let right = ui.max_rect().right();
                            library.episodes(ui, &mut art, &show, "tt42:6:11");
                            assert!(ui.next_widget_position().y - start >= rows * 80. + 100.);
                            assert!(ui.min_rect().right() <= right + 1.);
                        });
                    });
                },
            );
        }
    }
    #[test]
    fn import_and_progress() {
        let mut l = Library::default();
        let items = json!([{"type":"show","show":{"ids":{"imdb":"tt123"},"title":"Example"}},{"type":"movie","movie":{"ids":{"imdb":"tt456"},"title":"Example 2"}},{"type":"movie","movie":{"ids":{"imdb":null}}}]);
        let items = items.as_array().unwrap();
        assert_eq!(l.merge(items), 2);
        assert_eq!(l.merge(items), 0);
        toggle(&mut l.watched, "tt123:1:1");
        toggle(&mut l.saved, "tt123");
        l.remember(&l.titles[0].clone());
        l.client = "private".into();
        let json = serde_json::to_string(&l).unwrap();
        assert!(!json.contains("private"));
        let saved: Library = serde_json::from_str(&json).unwrap();
        assert_eq!(saved.titles.len(), 2);
        assert!(saved.watched.contains("tt123:1:1"));
        assert!(aired(&json!({"released":"2001-01-01"})));
        assert!(!aired(&json!({"released":"2099-01-01"})));
    }
}

pub struct CardMenu {
    opened: std::time::Instant,
    at: egui::Pos2,
    title: Value,
    key: String,
    label: String,
}
impl CardMenu {
    pub fn open(
        art: &mut posters::Posters,
        at: egui::Pos2,
        title: &Value,
        episode: Option<&Value>,
    ) {
        let id = field(title, "id");
        let item = episode.unwrap_or(title);
        let key = field(item, "id");
        if !valid(id) || key.is_empty() {
            return;
        }
        let name = |v: &Value| {
            ["name", "title"]
                .into_iter()
                .map(|k| field(v, k).trim().to_owned())
                .find(|s| !s.is_empty())
        };
        let series = name(title).unwrap_or_else(|| "Untitled".into());
        let label = if let Some(v) = episode {
            format!(
                "({series}) Season {} | Ep {} | {}",
                drawer::season(v),
                drawer::number(v),
                name(v).unwrap_or_else(|| "Untitled episode".into())
            )
        } else {
            series
        };
        art.mini = None;
        art.menu = Some(Self {
            opened: std::time::Instant::now(),
            at,
            title: title.clone(),
            key: key.into(),
            label,
        });
    }

    pub fn show(&self, ctx: &egui::Context, lib: &mut Library) -> bool {
        use egui::*;
        let id = Id::new("card_actions");
        let anchor = self.at - ctx.screen_rect().min;
        let mut close = false;
        let result = Modal::new(id)
            .area(
                Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, anchor)
                    .constrain(true),
            )
            .backdrop_color(Color32::from_black_alpha(30))
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let t = if crate::presentation::reduced(ctx) {
                    1.
                } else {
                    (self.opened.elapsed().as_secs_f32() / 0.15).min(1.)
                };
                if t < 1. {
                    ctx.request_repaint();
                }
                let scale = 1. - 0.14 * (1. - t).powi(3);
                let transform = emath::TSTransform::new(self.at.to_vec2() * (1. - scale), scale);
                ui.with_visual_transform(transform, |ui| {
                    Frame::popup(&ctx.style())
                        .inner_margin(12)
                        .corner_radius(12)
                        .show(ui, |ui| {
                            let width = if self.key == field(&self.title, "id") {
                                224.0_f32
                            } else {
                                332.0
                            };
                            ui.set_width(width.min((ctx.screen_rect().width() - 36.).max(1.)));
                            ui.spacing_mut().item_spacing.y = 6.;
                            ui.add(Label::new(RichText::new(&self.label).strong()).wrap());
                            ui.separator();
                            let done = lib.watched.contains(&self.key);
                            if controls::menu_action(
                                ui,
                                if done {
                                    "Mark unwatched"
                                } else {
                                    "Mark watched"
                                },
                            )
                            .clicked()
                            {
                                lib.toggle_watched(&self.title, &self.key);
                                close = true;
                            }
                            let title_id = field(&self.title, "id");
                            if self.key == title_id
                                && lib.choices.personal
                                && controls::menu_action(
                                    ui,
                                    if lib.explore.visible(&self.title) {
                                        "Not interested"
                                    } else {
                                        "Restore suggestions"
                                    },
                                )
                                .clicked()
                            {
                                lib.explore.dismiss(&self.title);
                                close = true;
                            }
                            if self.key == title_id
                                && controls::menu_action(
                                    ui,
                                    if lib.saved.contains(title_id) {
                                        "Remove from saved"
                                    } else {
                                        "Save"
                                    },
                                )
                                .clicked()
                            {
                                toggle(&mut lib.saved, title_id);
                                lib.remember(&self.title);
                                close = true;
                            }
                        });
                });
            });
        close || result.should_close()
    }
}

#[test]
fn episode_menu_only_changes_target() {
    let mut lib = Library::default();
    let mut art = posters::Posters::default();
    let m = json!({"id":"tt1234567","type":"series","name":"Series"});
    let v = json!({"id":"tt1234567:1:3","title":"Third"});
    lib.checkpoint(&m, "tt1234567:1:2", 30., 100., false);
    lib.checkpoint(&m, "tt1234567:1:3", 40., 100., false);
    CardMenu::open(&mut art, egui::Pos2::ZERO, &m, Some(&v));
    let menu = art.menu.unwrap();
    assert_eq!(menu.label, "(Series) Season 1 | Ep 3 | Third");
    lib.toggle_watched(&menu.title, &menu.key);
    assert!(lib.watched.contains("tt1234567:1:3"));
    assert!(!lib.watched.contains("tt1234567"));
    assert_eq!(lib.resume("tt1234567:1:3"), 0);
    assert_eq!(lib.resume("tt1234567:1:2"), 30);
    lib.toggle_watched(&menu.title, &menu.key);
    assert!(lib.watched.is_empty());
}

#[test]
fn menu_uses_catalog_episode_name() {
    let mut art = posters::Posters::default();
    let m = json!({"id":"tt0773262","name":"Dexter"});
    let v = json!({"id":"tt0773262:6:6","name":"Just Let Go"});
    CardMenu::open(&mut art, egui::Pos2::ZERO, &m, Some(&v));
    assert_eq!(
        art.menu.unwrap().label,
        "(Dexter) Season 6 | Ep 6 | Just Let Go"
    );
}

impl Library {
    pub(crate) fn export_personal(&self, profile: Value, playback: &playback::Playback) -> Value {
        let titles: Vec<_> = self
            .titles
            .iter()
            .map(|m| json!({"id":m["id"],"name":m["name"],"type":m["type"]}))
            .collect();
        let tools = serde_json::to_value(&self.tools).unwrap_or_default();
        let explore = serde_json::to_value(&self.explore).unwrap_or_default();
        json!({"profile":profile,"titles":titles,"saved":self.saved,"watched":self.watched,"progress":self.progress,"bookmarks":playback.extras.marks,"recentSearches":self.tools.history,"priorities":tools["ranks"],"following":explore["follows"],"hidden":explore["ignored"]})
    }
}
#[test]
fn export_is_allowlisted() {
    let mut l = Library::default();
    l.session = b"secret".to_vec();
    l.titles
        .push(json!({"id":"tt12","name":"Example","poster":"secret"}));
    let value = l.export_personal(Value::Null, &Default::default());
    assert_eq!(value["titles"][0]["name"], "Example");
    assert!(!value.to_string().contains("secret"));
    assert!(value.get("session").is_none());
}
