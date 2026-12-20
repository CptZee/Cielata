use crate::{Job, Reply, Value, field, library::Library, posters::Posters};
use eframe::egui::{self, *};
use serde_json::json;
use std::{
    io::Read,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct News {
    offset: usize,
    jobs: Vec<Job>,
    items: Vec<Value>,
    started: Option<Instant>,
    failures: usize,
    category: usize,
    query: String,
    pub story: Option<Value>,
}
fn allowed(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && matches!(
                u.host_str(),
                Some("variety.com" | "deadline.com" | "www.variety.com" | "www.deadline.com")
            )
    })
}
fn text(s: &str) -> String {
    let s = s.trim();
    let s = s
        .strip_prefix("<![CDATA[")
        .and_then(|x| x.strip_suffix("]]>"))
        .unwrap_or(s);
    quick_xml::escape::unescape(s)
        .map(|s| s.into_owned())
        .unwrap_or_else(|_| s.into())
}
fn parse(xml: &str, source: &str, category: &str) -> Reply {
    let mut items = Vec::new();
    for part in xml.split("<item>").skip(1).take(20) {
        let Some((item, _)) = part.split_once("</item>") else {
            continue;
        };
        let get = |tag: &str| {
            text(
                item.split_once(&format!("<{tag}>"))
                    .and_then(|(_, s)| s.split_once(&format!("</{tag}>")))
                    .map_or("", |v| v.0),
            )
        };
        let title = get("title");
        let url = get("link");
        if title.is_empty() || title.len() > 900 || !allowed(&url) {
            continue;
        }
        let image = item
            .split_once("<media:thumbnail")
            .and_then(|(_, s)| s.split_once('>'))
            .and_then(|(s, _)| s.split_once("url=\""))
            .and_then(|(_, s)| s.split_once('"'))
            .map(|v| text(v.0))
            .filter(|s| allowed(s))
            .unwrap_or_default();
        let Ok(date) = chrono::DateTime::parse_from_rfc2822(&get("pubDate")) else {
            continue;
        };
        let topic = title
            .split_once('‘')
            .and_then(|(_, s)| s.split_once('’'))
            .map(|v| v.0.trim())
            .filter(|s| s.len() > 1 && s.len() <= 100)
            .unwrap_or("");
        items.push(json!({"title":title,"excerpt":excerpt(&get("description")),"source":source,"category":category,"url":url,"image":image,"time":date.timestamp(),"date":date.with_timezone(&chrono::Local).format("%b %e").to_string(),"topic":topic}));
    }
    if items.is_empty() {
        return Err("No recent stories available".into());
    }
    Ok(Value::Array(items))
}
fn fetch(host: &str, section: &str) -> Reply {
    let mut xml = String::new();
    ureq::AgentBuilder::new()
        .https_only(true)
        .timeout(Duration::from_secs(10))
        .build()
        .get(&format!("https://{host}/v/{section}/feed/"))
        .set("User-Agent", "Cielata/0.3 RSS reader")
        .call()
        .map_err(|_| "News feed unavailable")?
        .into_reader()
        .take(4 * 1024 * 1024)
        .read_to_string(&mut xml)
        .map_err(|_| "Could not read feed")?;
    parse(
        &xml,
        if host == "variety.com" {
            "Variety"
        } else {
            "Deadline"
        },
        if section == "film" {
            "Movies"
        } else {
            "Series"
        },
    )
}
impl News {
    pub fn poll(&mut self, ctx: &Context) {
        if self
            .started
            .is_none_or(|t| t.elapsed() > Duration::from_secs(1800))
            && self.jobs.is_empty()
        {
            self.started = Some(Instant::now());
            self.failures = 0;
            for host in ["variety.com", "deadline.com"] {
                for section in ["film", "tv"] {
                    self.jobs.push(Job::run(ctx, move || fetch(host, section)));
                }
            }
        }
        self.jobs.retain_mut(|job| {
            let Some(result) = job.poll() else {
                return true;
            };
            if let Ok(Value::Array(items)) = result {
                for m in items {
                    self.items.retain(|v| v["url"] != m["url"]);
                    self.items.push(m.clone());
                }
                self.items
                    .sort_by_key(|s| std::cmp::Reverse(s["time"].as_i64()));
                self.items.truncate(60);
            } else {
                self.failures += 1;
            }
            false
        });
    }
    pub fn strip(&mut self, ui: &mut Ui, art: &mut Posters) -> bool {
        self.poll(ui.ctx());
        let mut open = false;
        let count = columns(ui.available_width(), true);
        let total = self.items.len().min(12);
        let per_page = count * 2;
        self.offset = (self.offset.min(total.saturating_sub(1)) / per_page) * per_page;
        ui.horizontal(|ui| {
            ui.heading("Latest news");
            if ui.link("All news  ›").clicked() {
                self.story = None;
                open = true;
            }
            if total > per_page {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    if crate::design::arrow(ui, true, self.offset + per_page < total) {
                        self.offset += per_page;
                    }
                    if crate::design::arrow(ui, false, self.offset > 0) {
                        self.offset = self.offset.saturating_sub(per_page);
                    }
                    ui.weak(format!(
                        "{} / {}",
                        self.offset / per_page + 1,
                        total.div_ceil(per_page)
                    ));
                });
            }
        });
        if total == 0 {
            self.status(ui, true);
            ui.add_space(10.);
            return open;
        }
        for (i, row) in self.items[self.offset..total.min(self.offset + per_page)]
            .chunks(count)
            .enumerate()
        {
            ui.push_id(("news_strip", self.offset + i * count), |ui| {
                ui.columns(count, |cols| {
                    for (col, item) in cols.iter_mut().zip(row) {
                        if card(col, art, item) {
                            self.story = Some(item.clone());
                            open = true;
                        }
                    }
                });
            });
        }
        ui.add_space(10.);
        open
    }
    fn status(&mut self, ui: &mut Ui, strip: bool) {
        if !self.jobs.is_empty() {
            if self.items.is_empty() && (strip || self.category != 3) {
                crate::skeleton::news(ui, columns(ui.available_width(), strip));
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if self.failures > 0 {
                ui.weak("Some publishers are unavailable.");
            }
            if self.jobs.is_empty() && ui.link("Refresh").clicked() {
                self.started = None;
                ui.ctx().request_repaint();
            }
        });
    }
    pub fn page(&mut self, ui: &mut Ui, art: &mut Posters, lib: &mut Library) -> Option<String> {
        self.poll(ui.ctx());
        if let Some(item) = self.story.clone() {
            if ui.add(crate::controls::action("Back")).clicked() {
                crate::navigation::back(ui.ctx());
                self.story = None;
                return None;
            }
            let url = field(&item, "url");
            Frame::NONE
                .fill(ui.visuals().window_fill)
                .inner_margin(20)
                .corner_radius(14.)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let image = field(&item, "image");
                    {
                        let width = ui.available_width();
                        let (r, _) = ui.allocate_exact_size(
                            vec2(width, (width * 0.35).min(315.)),
                            Sense::hover(),
                        );
                        art.paint(ui, if allowed(image) { image } else { "" }, r);
                    }
                    ui.colored_label(ui.visuals().hyperlink_color, byline(&item));
                    ui.label(RichText::new(field(&item, "title")).size(25.).strong());
                    ui.horizontal_wrapped(|ui| {
                        if allowed(url)
                            && ui
                                .button(format!("Read on {}", field(&item, "source")))
                                .clicked()
                        {
                            let _ = open::that_detached(url);
                        }
                        let saved = lib.saved_news.iter().any(|n| n["url"] == url);
                        if ui
                            .add(crate::controls::action(if saved {
                                "Saved"
                            } else {
                                "Save"
                            }))
                            .on_hover_text(if saved {
                                "Remove bookmark"
                            } else {
                                "Save article"
                            })
                            .clicked()
                        {
                            if saved {
                                lib.saved_news.retain(|n| n["url"] != url);
                            } else {
                                lib.saved_news.insert(0, item.clone());
                            }
                        }
                        if ui.link("Copy link").clicked() {
                            ui.ctx().copy_text(url.to_owned());
                        }
                    });
                });
            let topic = field(&item, "topic");
            if !topic.is_empty() {
                ui.add_space(6.);
                if ui.button(format!("Find “{topic}” in Forum")).clicked() {
                    return Some(topic.into());
                }
            }
            ui.add_space(8.);
            ui.heading("More headlines");
        } else {
            ui.heading("News");
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["Latest", "Movies", "Series", "Saved"].iter().enumerate() {
                    if crate::controls::tab(ui, label, self.category == i).clicked() {
                        self.category = i;
                    }
                }
            });
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .desired_width(400.)
                    .margin(Margin::symmetric(12, 9))
                    .hint_text("Search headlines or publishers"),
            );
            self.status(ui, false);
        }
        let q = self.query.trim().to_lowercase();
        let rows = if self.category == 3 {
            &lib.saved_news
        } else {
            &self.items
        };
        let current = self.story.as_ref();
        let shown: Vec<_> = rows
            .iter()
            .filter(|s| {
                current.is_none_or(|c| c["url"] != s["url"])
                    && (current.is_some()
                        || ((self.category != 1 || s["category"] == "Movies")
                            && (self.category != 2 || s["category"] == "Series")
                            && (field(s, "title").to_lowercase().contains(&q)
                                || field(s, "source").to_lowercase().contains(&q))))
            })
            .take(if current.is_some() { 6 } else { 60 })
            .collect();
        if shown.is_empty() && self.jobs.is_empty() {
            if self.category == 3 {
                crate::presentation::state(
                    ui,
                    "No matching bookmarks",
                    "Save a headline or clear your search to see more stories.",
                );
            } else {
                crate::presentation::state(
                    ui,
                    "No matching headlines",
                    "Try another category or clear your search.",
                );
            }
        }
        let n = columns(ui.available_width(), false);
        let mut picked = None;
        for group in shown.chunks(n) {
            ui.columns(n, |cols| {
                for (col, item) in cols.iter_mut().zip(group) {
                    if card(col, art, item) {
                        picked = Some((*item).clone());
                    }
                }
            });
        }
        if picked.is_some() {
            self.story = picked;
        }
        None
    }
}
fn byline(m: &Value) -> String {
    format!(
        "{}   ·   {}   ·   {}",
        field(m, "source"),
        field(m, "category"),
        field(m, "date")
    )
}
fn card(ui: &mut Ui, art: &mut Posters, item: &Value) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 116.), Sense::click());
    if ui.is_rect_visible(r) {
        let active = response.hovered() || response.has_focus();
        let accent = ui.visuals().hyperlink_color;
        ui.painter().rect_filled(
            r,
            12.,
            ui.visuals()
                .window_fill
                .lerp_to_gamma(accent, if active { 0.14 } else { 0. }),
        );
        let inner = r.shrink(12.);
        let width = if r.width() > 450. { 140. } else { 94. };
        let pic = Rect::from_min_size(inner.min, vec2(width, inner.height()));
        if allowed(field(item, "image")) {
            art.paint(ui, field(item, "image"), pic);
        } else {
            Posters::missing(ui, pic);
        }
        let area = Rect::from_min_max(inner.min + vec2(width + 12., 0.), inner.max);
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(area));
        painter.text(
            area.min,
            Align2::LEFT_TOP,
            byline(item),
            FontId::proportional(13.),
            accent,
        );
        let mut job = egui::text::LayoutJob::simple(
            field(item, "title").into(),
            FontId::proportional(16.),
            ui.visuals().text_color(),
            area.width(),
        );
        job.wrap.max_rows = 3;
        job.sections[0].format.line_height = Some(21.);
        painter.galley(
            area.min + vec2(0., 23.),
            painter.layout_job(job),
            Color32::WHITE,
        );
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, field(item, "title")));
    let opened = ui.is_rect_visible(r)
        && crate::design::hover_panel(ui, art, item, response.id.with(field(item, "url")), r, true);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() || opened {
        art.mini = None;
        true
    } else {
        false
    }
}
#[test]
fn parses_news_and_rejects_external_hosts() {
    let x = r#"<item><title>‘Test’ &amp; film</title><link>https://variety.com/story</link><pubDate>Thu, 17 Dec 2026 17:00:00 +0000</pubDate><media:thumbnail url="https://variety.com/image.jpg"/></item>"#;
    let rows = parse(x, "Variety", "Movies").unwrap();
    assert_eq!(rows[0]["topic"], "Test");
    assert_eq!(rows[0]["title"], "‘Test’ & film");
    assert!(
        parse(
            &x.replace("variety.com", "variety.com.example.org"),
            "X",
            "Movies"
        )
        .is_err()
    );
}
#[test]
#[ignore = "requires public RSS feeds"]
fn live_headlines() {
    for host in ["variety.com", "deadline.com"] {
        for section in ["film", "tv"] {
            let result = fetch(host, section).unwrap();
            assert!(result.as_array().unwrap().len() > 0, "{host} {section}");
        }
    }
}

fn excerpt(raw: &str) -> String {
    let mut tag = false;
    let clean: String = raw
        .chars()
        .filter_map(|c| match c {
            '<' => {
                tag = true;
                Some(' ')
            }
            '>' => {
                tag = false;
                None
            }
            _ if tag => None,
            _ => Some(c),
        })
        .take(480)
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn preview(
    ui: &mut Ui,
    art: &mut Posters,
    item: &Value,
    rect: Rect,
    media: Rect,
    body: Rect,
) -> bool {
    let accent = ui.visuals().hyperlink_color;
    if allowed(field(item, "image")) {
        art.paint(ui, field(item, "image"), media.intersect(rect));
    } else {
        Posters::missing(ui, media.intersect(rect));
    }
    let p = ui.painter().with_clip_rect(body);
    let mut y = body.top();
    let bottom = body.bottom() - 30.;
    for (line, size, color, limit) in [
        (byline(item), 13., accent, 1),
        (
            field(item, "title").to_owned(),
            19.,
            ui.visuals().text_color(),
            4,
        ),
        (
            field(item, "excerpt").to_owned(),
            14.,
            ui.visuals().weak_text_color(),
            4,
        ),
    ] {
        let height = size + 4.;
        let rows = (((bottom - y) / height) as usize).min(limit);
        if line.is_empty() || rows == 0 {
            continue;
        }
        let mut job = egui::text::LayoutJob::simple(
            line,
            FontId::proportional(size),
            color,
            body.width().max(1.),
        );
        job.wrap.max_rows = rows;
        job.sections[0].format.line_height = Some(height);
        let galley = p.layout_job(job);
        p.galley(pos2(body.left(), y), galley.clone(), color);
        y += galley.size().y + 7.;
    }
    p.text(
        body.left_bottom() - vec2(0., 4.),
        Align2::LEFT_BOTTOM,
        "Open story  ›",
        FontId::proportional(15.),
        accent,
    );
    ui.interact(rect, ui.id().with("open-story"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}
#[test]
fn news_card_preview() {
    assert_eq!(excerpt("<p>New <b>movie</b></p> today"), "New movie today");
    let ctx = Context::default();
    let mut art = Posters::default();
    let item = json!({"title":"Story","url":"https://variety.com/story"});
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            events: vec![Event::PointerMoved(pos2(200., 65.))],
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ui.set_width(600.);
                card(ui, &mut art, &item);
            });
        },
    );
    assert!(art.mini.unwrap().1.aspect_ratio() > 1.9);
}

fn columns(width: f32, strip: bool) -> usize {
    if strip && width > 1150. {
        3
    } else if width > if strip { 725. } else { 920. } {
        2
    } else {
        1
    }
}
