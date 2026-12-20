use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use egui::{Align2, FontId, Rect, pos2, vec2};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Default)]
pub struct Calendar {
    pub open: bool,
    pub returning: bool,
    month: Option<NaiveDate>,
    focus: Option<(NaiveDate, u64)>,
    filter: usize,
    saved_only: bool,
    jobs: BTreeMap<String, Job>,
    saved: BTreeSet<String>,
    days: BTreeMap<NaiveDate, Vec<Release>>,
    deadline: f64,
    check_after: f64,
}
struct Release {
    title: Arc<Value>,
    episode: String,
    label: String,
    saved: bool,
}
fn date(v: &Value) -> Option<NaiveDate> {
    let s = field(v, "released");
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Local).date_naive())
        .ok()
        .or_else(|| NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok())
}
fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday() as u64)
}
impl Release {
    fn series(&self) -> bool {
        self.title["type"] == "series"
    }
    fn kind(&self) -> &str {
        if self.series() { "Series" } else { "Movie" }
    }
    fn matches(&self, filter: usize, saved: bool) -> bool {
        (!saved || self.saved) && (filter == 0 || filter == if self.series() { 2 } else { 1 })
    }
    fn art(&self) -> &str {
        ["background", "poster"]
            .into_iter()
            .map(|k| field(&self.title, k))
            .find(|s| s.starts_with("https://"))
            .unwrap_or("")
    }
}
impl Calendar {
    pub fn back(&mut self) {
        if self.focus.take().is_none() {
            self.open = false;
        }
    }
    fn index(&mut self, m: Value) {
        let title = Arc::new(m);
        let id = field(&title, "id");
        if id.is_empty() || field(&title, "name").is_empty() {
            return;
        }
        let saved = self.saved.contains(id);
        let mut insert = |day: NaiveDate, episode: &str, label: String| {
            let entries = self.days.entry(day).or_default();
            if entries
                .iter()
                .any(|r| r.title["id"] == id && r.episode == episode)
            {
                return;
            }
            entries.push(Release {
                title: title.clone(),
                episode: episode.into(),
                label,
                saved,
            });
            entries.sort_by_key(|r| !r.saved);
        };
        let name = field(&title, "name");
        let mut premiere = false;
        if title["type"] == "series" {
            let prefix = format!("{id}:");
            for v in title["videos"].as_array().into_iter().flatten() {
                let ep = field(v, "id");
                if let Some(day) = date(v)
                    && let Some(code) = ep.strip_prefix(&prefix)
                    && let Some((season, number)) = code.split_once(':')
                {
                    premiere |= season == "1" && number == "1";
                    insert(day, ep, format!("{name} · S{season} E{number}"));
                }
            }
        }
        if !premiere && let Some(day) = date(&title) {
            insert(day, "", name.to_owned());
        }
    }
    fn load(&mut self, ctx: &egui::Context, watch: &library::Library) -> (usize, usize) {
        self.refresh(ctx, watch, false)
    }
    pub fn notify_followed(&mut self, ctx: &egui::Context, watch: &mut library::Library) {
        let now = ctx.input(|i| i.time);
        if now < self.check_after || !watch.explore.has_follows() {
            return;
        }
        let (running, _) = self.refresh(ctx, watch, true);
        let today = Local::now().date_naive();
        let fresh = self.follow_updates(watch, today);
        if let Some(first) = fresh.first() {
            let extra = if fresh.len() > 1 {
                format!(" and {} more", fresh.len() - 1)
            } else {
                String::new()
            };
            presentation::notify(ctx, format!("New release · {first}{extra}"));
        }
        let delay = if running > 0 { 2. } else { 3600. };
        self.check_after = now + delay;
        ctx.request_repaint_after(Duration::from_secs_f64(delay));
    }
    fn follow_updates<'a>(
        &'a self,
        watch: &mut library::Library,
        today: NaiveDate,
    ) -> Vec<&'a str> {
        let cutoff = (today - chrono::Duration::days(6)).to_string();
        watch
            .tools
            .notified
            .retain(|key| key.as_str() >= cutoff.as_str());
        let mut fresh = Vec::new();
        for (date, items) in self
            .days
            .range(today - chrono::Duration::days(6)..=today)
            .rev()
        {
            for r in items {
                if !watch.explore.follows(&r.title) {
                    continue;
                }
                let key = if r.episode.is_empty() {
                    field(&r.title, "id")
                } else {
                    &r.episode
                };
                if !watch.seen(key) && watch.tools.notified.insert(format!("{date}/{key}")) {
                    fresh.push(r.label.as_str());
                }
            }
        }
        fresh
    }
    fn refresh(
        &mut self,
        ctx: &egui::Context,
        watch: &library::Library,
        background: bool,
    ) -> (usize, usize) {
        let now = ctx.input(|i| i.time);
        if now >= self.deadline {
            self.days.clear();
            self.jobs.clear();
            self.deadline = now + 3600.;
        }
        if self.saved != watch.saved {
            self.saved = watch.saved.clone();
            for rows in self.days.values_mut() {
                for r in rows.iter_mut() {
                    r.saved = self.saved.contains(field(&r.title, "id"));
                }
                rows.sort_by_key(|r| !r.saved);
            }
        }
        let mut ready = vec![];
        let mut running = 0;
        let mut failed = 0;
        for job in self.jobs.values_mut() {
            if job.result.is_none() {
                job.poll();
            }
            match &mut job.result {
                None => running += 1,
                Some(Err(_)) => failed += 1,
                Some(Ok(data)) if !data.is_null() => {
                    if let Some(rows) = data["metas"].as_array_mut() {
                        ready.append(rows);
                    } else if data["meta"].is_object() {
                        ready.push(data["meta"].take());
                    }
                    *data = Value::Null;
                }
                _ => {}
            }
        }
        for m in ready {
            self.index(m);
        }
        let mut enqueue = |url: String| {
            if running < 3 && !self.jobs.contains_key(&url) {
                self.jobs.insert(url.clone(), Job::start(ctx, url));
                running += 1;
            }
        };
        for source in ["year", "top", "year/skip=50"] {
            for kind in ["movie", "series"] {
                enqueue(format!(
                    "https://v3-cinemeta.strem.io/catalog/{kind}/{source}.json"
                ));
            }
        }
        if background {
            for id in watch.explore.series_ids() {
                enqueue(format!(
                    "https://v3-cinemeta.strem.io/meta/series/{}.json",
                    encode(id)
                ));
            }
            return (running, failed);
        }
        for m in &watch.titles {
            let id = field(m, "id");
            if self.saved.contains(id) {
                let kind = if m["type"] == "series" {
                    "series"
                } else {
                    "movie"
                };
                enqueue(format!(
                    "https://v3-cinemeta.strem.io/meta/{kind}/{}.json",
                    encode(id)
                ));
            }
        }
        ctx.request_repaint_after(Duration::from_secs(3600));
        (running, failed)
    }
    pub fn page(
        &mut self,
        ui: &mut egui::Ui,
        watch: &mut library::Library,
        art: &mut posters::Posters,
    ) -> Option<(Value, String)> {
        let (running, failed) = self.load(ui.ctx(), watch);
        self.render(ui, watch, art, running, failed)
    }
    fn render(
        &mut self,
        ui: &mut egui::Ui,
        watch: &mut library::Library,
        art: &mut posters::Posters,
        running: usize,
        failed: usize,
    ) -> Option<(Value, String)> {
        let today = Local::now().date_naive();
        let mut month = *self.month.get_or_insert(today.with_day(1).unwrap());
        ui.horizontal_wrapped(|ui| {
            ui.heading("Release calendar");
            if ui.button("Previous").clicked() {
                month = month - Months::new(1);
                self.focus = None;
            }
            ui.label(
                RichText::new(month.format("%B %Y").to_string())
                    .size(21.)
                    .strong(),
            );
            if ui.button("Next").clicked() {
                month = month + Months::new(1);
                self.focus = None;
            }
            if ui.button("Today").clicked() {
                month = today.with_day(1).unwrap();
                self.focus = None;
            }
            if self.focus.is_some() && ui.button("Full month").clicked() {
                crate::navigation::back(ui.ctx());
                self.focus = None;
            }
            if running > 0 {
                crate::skeleton::inline(ui);
            }
            if failed > 0
                && ui
                    .button(format!("Retry {failed} unavailable feeds"))
                    .clicked()
            {
                self.jobs.retain(|_, j| !matches!(j.result, Some(Err(_))));
            }
        });
        self.month = Some(month);
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["All", "Movies", "Series"].iter().enumerate() {
                ui.selectable_value(&mut self.filter, i, *label);
            }
            crate::player::panel::switch(ui, "Saved only", &mut self.saved_only);
            crate::player::panel::switch(ui, "Highlight new episodes", &mut watch.alerts);
            ui.weak("Local dates · Select a date or week for all releases");
        });
        let filter = self.filter;
        let saved = self.saved_only;
        let days = &self.days;
        let entries = |d: NaiveDate| {
            days.get(&d)
                .into_iter()
                .flatten()
                .filter(move |r| r.matches(filter, saved))
        };
        let mut pick = None;
        let accent = ui.visuals().hyperlink_color;
        let bg = ui.visuals().window_fill;
        let new_episode = |r: &Release, d: NaiveDate| {
            watch.alerts
                && r.saved
                && !r.episode.is_empty()
                && (0..7).contains(&(today - d).num_days())
                && !watch.seen(&r.episode)
                && !watch.dismissed.contains(&r.episode)
        };
        let first = monday(month);
        let end = month + Months::new(1);
        let weeks = ((end - first).num_days() as u64).div_ceil(7);
        let mut focus = self.focus;
        let height = ui.available_height();
        crate::navigation::page_scroll(ui, ("calendar", month, self.focus))
            .auto_shrink([false, false])
            .follow(ui, |ui| {
                if let Some((start, n)) = self.focus {
                    for offset in 0..n {
                        let day = start + Days::new(offset);
                        ui.heading(day.format("%A, %B %-d").to_string());
                        let mut count = 0;
                        for r in entries(day) {
                            count += 1;
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 78.),
                                egui::Sense::click(),
                            );
                            ui.painter().rect_filled(
                                rect,
                                8.,
                                if response.hovered() {
                                    ui.visuals().extreme_bg_color
                                } else {
                                    bg
                                },
                            );
                            if !r.art().is_empty() {
                                art.paint(
                                    ui,
                                    r.art(),
                                    Rect::from_min_size(rect.min + vec2(6., 6.), vec2(116., 66.)),
                                );
                            }
                            let p = ui.painter().with_clip_rect(rect);
                            p.text(
                                rect.min + vec2(136., 12.),
                                Align2::LEFT_TOP,
                                r.kind(),
                                FontId::proportional(14.),
                                accent,
                            );
                            p.text(
                                rect.min + vec2(136., 36.),
                                Align2::LEFT_TOP,
                                &r.label,
                                FontId::proportional(17.),
                                Color32::WHITE,
                            );
                            if response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(&r.label)
                                .clicked()
                            {
                                pick = Some(((*r.title).clone(), r.episode.clone()));
                            }
                        }
                        if count == 0 {
                            if running > 0 {
                                crate::skeleton::compact(ui, 2);
                            } else {
                                ui.weak("No matching releases.");
                            }
                        }
                    }
                    return;
                }
                ScrollArea::horizontal()
                    .id_salt("calendar_width")
                    .auto_shrink([false, true])
                    .follow(ui, |ui| {
                        let width = ui.available_width().max(770.);
                        let gap = 5.;
                        let gutter = 40.;
                        let w = (width - gutter) / 7.;
                        let h = ((height - 54.) / weeks as f32).clamp(126., 220.);
                        let (grid, _) = ui.allocate_exact_size(
                            vec2(width, h * weeks as f32 + 32.),
                            egui::Sense::hover(),
                        );
                        let p = ui.painter();
                        let text = ui.visuals().text_color();
                        let muted = ui.visuals().weak_text_color();
                        let font = FontId::proportional(14.);
                        let x = |i: usize| grid.left() + gutter + i as f32 * w;
                        p.text(
                            grid.min + vec2(18., 14.),
                            Align2::CENTER_CENTER,
                            "Wk",
                            font.clone(),
                            muted,
                        );
                        for (i, name) in [
                            "Monday",
                            "Tuesday",
                            "Wednesday",
                            "Thursday",
                            "Friday",
                            "Saturday",
                            "Sunday",
                        ]
                        .iter()
                        .enumerate()
                        {
                            p.text(
                                pos2(x(i) + w / 2., grid.top() + 14.),
                                Align2::CENTER_CENTER,
                                name,
                                font.clone(),
                                text,
                            );
                        }
                        for week in 0..weeks {
                            let start = first + Days::new(7 * week);
                            let y = grid.top() + 32. + h * week as f32;
                            let wr = Rect::from_min_size(
                                pos2(grid.left(), y),
                                vec2(gutter - gap, h - gap),
                            );
                            let response = ui
                                .interact(wr, ui.id().with(("week", week)), egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            p.rect_filled(
                                wr,
                                6.,
                                if response.hovered() {
                                    ui.visuals().selection.bg_fill
                                } else {
                                    bg
                                },
                            );
                            p.text(
                                wr.center(),
                                Align2::CENTER_CENTER,
                                start.iso_week().week(),
                                font.clone(),
                                text,
                            );
                            if response.clicked() {
                                focus = Some((start, 7));
                            }
                            for col in 0..7 {
                                let day = start + Days::new(col);
                                let cell = Rect::from_min_size(
                                    pos2(x(col as usize), y),
                                    vec2(w - gap, h - gap),
                                );
                                let active = day.month() == month.month();
                                let header = Rect::from_min_size(cell.min, vec2(cell.width(), 29.));
                                let click = ui
                                    .interact(
                                        header,
                                        ui.id().with(("date", day)),
                                        egui::Sense::click(),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if click.clicked() {
                                    focus = Some((day, 1));
                                }
                                p.rect_filled(
                                    cell,
                                    6.,
                                    if click.hovered() || day == today {
                                        ui.visuals().selection.bg_fill
                                    } else if active {
                                        bg
                                    } else {
                                        ui.visuals().extreme_bg_color
                                    },
                                );
                                let ink = if active || day == today { text } else { muted };
                                p.text(
                                    header.left_center() + vec2(8., 0.),
                                    Align2::LEFT_CENTER,
                                    day.day(),
                                    FontId::proportional(16.),
                                    ink,
                                );
                                let mut releases = entries(day);
                                let Some(r) = releases.next() else { continue };
                                let extra = releases.count();
                                let badge = if extra > 0 {
                                    format!("+{extra}")
                                } else if new_episode(r, day) {
                                    "New".into()
                                } else {
                                    r.kind().into()
                                };
                                p.text(
                                    header.right_center() - vec2(7., 0.),
                                    Align2::RIGHT_CENTER,
                                    badge,
                                    FontId::proportional(12.),
                                    if day == today {
                                        text
                                    } else if r.series() {
                                        accent
                                    } else {
                                        Color32::from_rgb(96, 210, 190)
                                    },
                                );
                                let body =
                                    Rect::from_min_max(header.left_bottom(), cell.max).shrink(2.);
                                let image = Rect::from_min_max(
                                    body.min,
                                    body.right_bottom() - vec2(0., 29.),
                                );
                                if !r.art().is_empty() {
                                    art.paint(ui, r.art(), image);
                                }
                                let mut text = egui::text::LayoutJob::simple_singleline(
                                    r.label.clone(),
                                    font.clone(),
                                    Color32::WHITE,
                                );
                                text.wrap =
                                    egui::text::TextWrapping::truncate_at_width(body.width() - 10.);
                                let title = p.layout_job(text);
                                p.with_clip_rect(body.shrink(3.)).galley(
                                    body.left_bottom() + vec2(5., -24.),
                                    title,
                                    Color32::WHITE,
                                );
                                let response = ui
                                    .interact(
                                        body,
                                        ui.id().with(("release", day)),
                                        egui::Sense::click(),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(&r.label);
                                if response.hovered() {
                                    p.rect_stroke(body, 5., (2., accent), egui::StrokeKind::Inside);
                                }
                                if response.clicked() {
                                    pick = Some(((*r.title).clone(), r.episode.clone()));
                                }
                            }
                        }
                    });
                if running == 0
                    && days
                        .range(month..end)
                        .all(|(_, rows)| !rows.iter().any(|r| r.matches(filter, saved)))
                {
                    ui.weak("No matching releases in the available catalogs for this month.");
                }
            });
        self.focus = focus;
        if let Some((_, ep)) = &pick
            && !ep.is_empty()
        {
            watch.dismissed.insert(ep.clone());
        }
        pick
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn grid_and_day_navigation() {
        for width in [510., 1280.] {
            let ctx = egui::Context::default();
            let mut cal = Calendar::default();
            cal.month = NaiveDate::from_ymd_opt(2026, 12, 1);
            for (id, name) in [("tt1", "One"), ("tt2", "Two")] {
                cal.index(json!({"id":id,"name":name,"type":"movie","released":"2026-12-01"}));
            }
            let mut watch = library::Library::default();
            let mut art = posters::Posters::default();
            let mut frame = |events| {
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 900.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let right = ui.max_rect().right();
                            cal.render(ui, &mut watch, &mut art, 0, 0);
                            assert!(ui.min_rect().right() <= right + 1.);
                        });
                    },
                );
                out.shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => {
                            Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            frame(vec![]);
            let labels = frame(vec![]);
            let pos = labels
                .iter()
                .find(|(name, _)| name == "+1")
                .expect("additional release count")
                .1;
            frame(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(vec![egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                }]);
            }
            let day = frame(vec![]);
            assert!(
                day.iter().any(|(s, _)| s == "One") && day.iter().any(|(s, _)| s == "Two"),
                "{day:?}"
            );
        }
    }
    #[test]
    fn releases_and_week_boundaries() {
        let mut calendar = Calendar::default();
        let day = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(monday(day).to_string(), "2026-12-28");
        calendar.saved.insert("tt2".into());
        for _ in 0..2 {
            calendar
                .index(json!({"type":"movie","id":"tt1","name":"Film","released":"2027-01-01"}));
            calendar.index(json!({"type":"series","id":"tt2","name":"Show","released":"2027-01-01","videos":[{"id":"tt2:1:1","released":"2027-01-01"}]}));
        }
        let rows = &calendar.days[&day];
        assert_eq!(rows.len(), 2);
        assert!(rows[0].matches(2, true));
        assert_eq!(rows[0].episode, "tt2:1:1");
        assert!(rows[1].matches(1, false));
        assert!(!rows[1].matches(1, true));
        assert!(date(&json!({"year":2026})).is_none());
        calendar.open = true;
        calendar.focus = Some((day, 7));
        calendar.back();
        assert!(calendar.open && calendar.focus.is_none());
        calendar.back();
        assert!(!calendar.open);
    }
}

use crate::television::FollowFocus;

#[test]
fn release_window_and_deduplication() {
    let mut watch = library::Library::default();
    watch.explore =
        serde_json::from_value(serde_json::json!({"follows":["Series · tt22 · Test"]})).unwrap();
    let mut c = Calendar::default();
    c.index(serde_json::json!({"id":"tt22","name":"Test","type":"series","videos":[{"id":"tt22:2:1","released":"2025-01-01"},{"id":"tt22:2:2","released":"2025-01-08"},{"id":"tt22:2:3","released":"2025-01-15"}]}));
    let d = NaiveDate::from_ymd_opt(2025, 1, 9).unwrap();
    assert_eq!(c.follow_updates(&mut watch, d), ["Test · S2 E2"]);
    assert!(c.follow_updates(&mut watch, d).is_empty());
}
