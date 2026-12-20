use super::{
    Job, Value, field,
    library::Library,
    player::{self, Player},
};
use eframe::egui::*;
use serde_json::json;
use std::time::Duration;

#[derive(Default)]
pub struct Social {
    reviews: Feed,
    comments: Feed,
    timeline: Feed,
    lanes: Vec<Option<Flying>>,
    last_position: Option<f64>,
    sampled_at: f64,
}
const FLIGHT: f64 = 9.;
struct Flying {
    id: String,
    body: String,
    stamp: u64,
    mine: bool,
}
fn position(stamp: u64, now: f64) -> Option<f32> {
    let age = now - stamp as f64;
    (0.0..FLIGHT)
        .contains(&age)
        .then_some((age / FLIGHT) as f32)
}
#[test]
fn timeline_comments_follow_playback() {
    assert_eq!(position(10, 9.99), None);
    assert_eq!(position(10, 10.), Some(0.));
    assert_eq!(position(10, 10. + FLIGHT / 2.), Some(0.5));
    assert_eq!(position(10, 10. + FLIGHT), None);
    let mut settings: crate::playback::Playback = serde_json::from_str("{}").unwrap();
    assert!(settings.floating_chat);
    settings.floating_chat = false;
    let stored = serde_json::to_string(&settings).unwrap();
    assert!(
        !serde_json::from_str::<crate::playback::Playback>(&stored)
            .unwrap()
            .floating_chat
    );
}
#[derive(Default)]
struct Feed {
    subject: String,
    forum: bool,
    reply: Option<String>,
    focus_reply: bool,
    top: bool,
    media: String,
    posts: Vec<Value>,
    draft: String,
    rating: u8,
    job: Option<Job>,
    error: String,
    next: f64,
    posting: bool,
}
impl Social {
    pub fn title(&mut self, ui: &mut Ui, library: &Library, id: &str, show_link: bool) -> bool {
        let mut open = false;
        Frame::NONE
            .fill(ui.visuals().window_fill)
            .corner_radius(9.)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if show_link { "Community" } else { "Posts" })
                            .strong()
                            .size(18.),
                    );
                    if show_link {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            open = ui.add(crate::controls::action("Open forum")).clicked();
                        });
                    }
                });
                let key = ui.make_persistent_id(("discussion", id));
                let mut channel = ui
                    .data(|d| d.get_temp::<&'static str>(key))
                    .unwrap_or("comments");
                ui.horizontal_wrapped(|ui| {
                    for (kind, label) in [
                        ("comments", "Spoiler-free comments"),
                        ("reviews", "Reviews"),
                    ] {
                        if crate::controls::tab(ui, label, channel == kind).clicked() {
                            channel = kind;
                            ui.data_mut(|d| d.insert_temp(key, kind));
                        }
                    }
                });
                ui.add_space(4.);
                ui.push_id((id, channel), |ui| match channel {
                    "comments" => {
                        ui.weak("Keep plot twists and endings out of this discussion.");
                        if self.comments.media != id {
                            self.comments = Feed {
                                media: id.into(),
                                ..Default::default()
                            };
                        }
                        self.comments.forum = !show_link;
                        self.comments.show(ui, library, id, "comments", 0);
                    }
                    _ => {
                        ui.weak("Reviews may contain spoilers. Posting again updates your review.");
                        self.reviews.show(ui, library, id, "reviews", 0);
                    }
                });
            });
        open
    }
    pub fn floating(&mut self, ctx: &Context, library: &Library, player: &Player) {
        if player.mini()
            || !player.catalog
            || player.kids
            || !library.signed_in()
            || !player.preferences().floating_chat
        {
            self.lanes.clear();
            self.last_position = None;
            return;
        }
        let Some((now, _, false)) = player.progress() else {
            return;
        };
        let media = &player.key;
        let paused = player.activity().is_some_and(|(_, _, paused)| paused);
        let seek = self.timeline.media != *media
            || self
                .last_position
                .is_none_or(|t| now < t - 0.5 || now > t + 2.);
        if seek {
            self.lanes.clear();
        }
        let wall = ctx.input(|i| i.time);
        if self.last_position != Some(now) || paused {
            self.sampled_at = wall;
        }
        self.last_position = Some(now);
        self.timeline.update(ctx, media, true);
        if self.timeline.job.is_none() && (seek || (!paused && wall >= self.timeline.next)) {
            self.timeline.job=Some(library.discussion(ctx,json!({"action":"list","media":media,"channel":"chat","seconds":(now as u64+8).min(604800)})));
        }
        let screen = ctx.screen_rect();
        let font = FontId::proportional((screen.width() / 61.).clamp(17., 26.));
        let step = font.size + 12.;
        let count = ((screen.height() * 0.52 - 80.) / step).clamp(1., 8.) as usize;
        self.lanes.resize_with(count, || None);
        for lane in &mut self.lanes {
            if lane.as_ref().is_some_and(|c| {
                position(c.stamp, now).is_none()
                    || !self.timeline.posts.iter().any(|v| field(v, "id") == c.id)
            }) {
                *lane = None;
            }
        }
        for post in &self.timeline.posts {
            let Some(stamp) = post["seconds"].as_u64() else {
                continue;
            };
            let id = field(post, "id");
            if position(stamp, now).is_none()
                || id.is_empty()
                || self.lanes.iter().flatten().any(|c| c.id == id)
            {
                continue;
            }
            let Some(lane) = self.lanes.iter_mut().find(|l| l.is_none()) else {
                break;
            };
            let mut chars = field(post, "body")
                .chars()
                .map(|ch| if ch.is_whitespace() { ' ' } else { ch });
            let mut body: String = chars.by_ref().take(90).collect();
            if chars.next().is_some() {
                body.push('…');
            }
            *lane = Some(Flying {
                id: id.into(),
                body,
                stamp,
                mine: post["mine"] == true,
            });
        }
        if !paused && self.lanes.iter().any(Option::is_some) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let animation_time = if paused {
            now
        } else {
            now + (wall - self.sampled_at).clamp(0., 0.14) * player.preferences().speed
        };
        let p = ctx.layer_painter(LayerId::background());
        for (i, lane) in self.lanes.iter().enumerate() {
            let Some(c) = lane else {
                continue;
            };
            let Some(t) = position(c.stamp, animation_time) else {
                continue;
            };
            let color = if c.mine {
                Color32::from_rgb(214, 189, 255)
            } else {
                Color32::WHITE
            };
            let line = p.layout_no_wrap(c.body.clone(), font.clone(), color);
            let pt = pos2(
                screen.right() - (screen.width() + line.size().x) * t,
                screen.top() + 80. + step * i as f32,
            );
            for offset in [vec2(-1., -1.), vec2(1., -1.), vec2(-1., 1.), vec2(1., 2.)] {
                p.galley_with_override_text_color(pt + offset, line.clone(), Color32::BLACK);
            }
            p.galley(pt, line, color);
        }
    }
    pub fn chat(&mut self, ctx: &Context, library: &Library, media: &str, player: &mut Player) {
        let close = player::side_panel(ctx, "chat", "Timeline chat", |ui| {
            player::panel::card(ui, "On screen", |ui| player.chat_toggle(ui));
            ScrollArea::vertical()
                .id_salt("chat_body")
                .follow(ui, |ui| {
                    if let Some(t) = player.time() {
                        ui.colored_label(
                            ui.visuals().hyperlink_color,
                            format!("{}   ·   Timeline", player::clock(t as f64)),
                        );
                        if let Some(at) = self.timeline.show(ui, library, media, "chat", t)
                            && player.can_seek()
                        {
                            player.jump_to(at);
                        }
                    } else {
                        ui.label("Waiting for playback…");
                    }
                });
        });
        if close {
            player.chat = false;
        }
    }
}
impl Feed {
    fn update(&mut self, ctx: &Context, media: &str, chat: bool) {
        if self.media != media {
            *self = Self {
                media: media.into(),

                ..Default::default()
            };
        }
        let now = ctx.input(|i| i.time);

        if let Some(result) = self.job.as_mut().and_then(Job::poll).cloned() {
            self.job = None;
            match result {
                Ok(mut data) => {
                    self.posts = serde_json::from_value(data["posts"].take()).unwrap_or_default();
                    self.error.clear();
                    if self.posting {
                        self.draft.clear();
                        self.subject.clear();
                        self.reply = None;
                    }
                }
                Err(e) => self.error = e,
            }
            self.posting = false;
            self.next = now
                + if !self.error.is_empty() {
                    30.
                } else if chat {
                    5.
                } else {
                    30.
                };
        }
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        library: &Library,
        media: &str,
        channel: &str,
        seconds: u64,
    ) -> Option<u64> {
        if !library.signed_in() {
            ui.label("Sign in from Profile to join the discussion.");
            return None;
        }

        let now = ui.input(|i| i.time);
        let chat = channel == "chat";
        self.update(ui.ctx(), media, chat);
        let mut action = None;
        let mut target = String::new();
        let mut seek = None;
        let review = channel == "reviews";
        if !chat {
            ui.add_space(4.);
            self.composer(ui, review, &mut action);
            if !self.posts.is_empty() {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.top, false, "Newest");
                    ui.selectable_value(&mut self.top, true, "Most liked");
                });
            }
        } else {
            ui.add_enabled_ui(!self.posting, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.draft)
                        .char_limit(750)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Visible to signed-in viewers"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.job.is_none() && !self.draft.trim().is_empty(),
                        Button::new("Send"),
                    )
                    .clicked()
                {
                    action = Some("post");
                    self.posting = true;
                }
                if ui
                    .add_enabled(self.job.is_none(), Button::new("Refresh"))
                    .clicked()
                {
                    action = Some("list");
                }
                if self.job.is_some() {
                    crate::skeleton::inline(ui);
                }
            });
        }
        if !self.error.is_empty() {
            ui.label(&self.error);
        }
        let height = if chat {
            (ui.ctx().screen_rect().height() - 250.).clamp(90., 480.)
        } else {
            315.
        };
        ScrollArea::vertical()
            .id_salt((media, channel))
            .max_height(height)
            .auto_shrink([false, true])
            .follow(ui, |ui| {
                let mut count = 0;
                let mut ordered: Vec<_> = self.posts.iter().collect();
                if self.top {
                    ordered.sort_by_key(|p| {
                        std::cmp::Reverse(p["likes"].as_u64().unwrap_or_default())
                    });
                }
                if !chat && !review {
                    ordered = threaded(ordered);
                }
                for p in ordered {
                    let (parent, body) = if chat || review {
                        (None, field(p, "body"))
                    } else {
                        reply_body(field(p, "body"))
                    };
                    let stamp = p["seconds"].as_u64();
                    if stamp.is_some_and(|t| t > seconds) {
                        continue;
                    }
                    count += 1;
                    let mine = p["mine"] == true;
                    ui.separator();
                    if parent.is_some() {
                        ui.add_space(3.);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if parent.is_some() {
                            ui.weak("Reply");
                        }
                        if let Some(t) = stamp
                            && ui.link(player::clock(t as f64)).clicked()
                        {
                            seek = Some(t);
                        }
                        ui.colored_label(
                            ui.visuals().hyperlink_color,
                            if mine {
                                "You".to_owned()
                            } else {
                                format!("Viewer {}", field(p, "handle"))
                            },
                        );
                        if review && let Some(rating) = p["score"].as_u64().and_then(review_label) {
                            ui.colored_label(
                                Color32::from_rgb(255, 204, 80),
                                RichText::new(rating).strong(),
                            );
                        }
                        if let Some(id) = parent {
                            if let Some(root) = self.posts.iter().find(|m| field(m, "id") == id) {
                                ui.weak(format!("Reply to @{}", field(root, "handle")));
                            } else {
                                ui.weak("Original comment unavailable");
                            }
                        }
                        ui.weak(field(p, "created").get(..10).unwrap_or(""));
                    });
                    ui.add(Label::new(RichText::new(body).line_height(Some(22.))).wrap());
                    ui.add_enabled_ui(self.job.is_none(), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let likes = p["likes"].as_u64().unwrap_or_default();
                            let liked = p["liked"] == true;
                            if !chat && !review && ui.link("Reply").clicked() {
                                self.reply = Some(parent.unwrap_or(field(p, "id")).to_owned());
                                self.focus_reply = true;
                            }
                            if mine {
                                ui.weak(format!("{likes} likes"));
                                let delete=ui.button("Delete my post").clicked();
                                if crate::presentation::confirm(ui,("delete-post",field(p,"id")),delete,"Delete your post?","This removes the post from the discussion for everyone. You cannot undo this action.","Delete post"){
                                    action = Some("delete");
                                    target = field(p, "id").into();
                                }
                            } else {
                                if ui
                                    .selectable_label(
                                        liked,
                                        format!(
                                            "{} · {likes}",
                                            if liked { "Unlike" } else { "Like" }
                                        ),
                                    )
                                    .clicked()
                                {
                                    action = Some(if liked { "unlike" } else { "like" });
                                    target = field(p, "id").into();
                                }
                                if ui.small_button("Report & hide").clicked() {
                                    action = Some("report");
                                    target = field(p, "id").into();
                                }
                            }
                        });
                    });
                }
                if count == 0 && self.job.is_some() {
                    crate::skeleton::text(ui);
                }
                if count == 0 && self.job.is_none() && self.error.is_empty() {
                    ui.weak(if review {
                        "No reviews yet."
                    } else if chat {
                        "No messages yet."
                    } else {
                        "No comments yet."
                    });
                }
            });
        if self.job.is_none() {
            if let Some(op) = action.or_else(|| (now >= self.next).then_some("list")) {
                let mut body = String::new();
                if op == "post" {
                    if channel == "comments"
                        && let Some(id) = &self.reply
                    {
                        body = format!("[Reply #{id}]\n");
                    }
                    if self.reply.is_none() && !self.subject.trim().is_empty() {
                        body.push_str(self.subject.trim());
                        body.push('\n');
                    }
                    body.push_str(self.draft.trim());
                }
                self.job=Some(library.discussion(ui.ctx(),json!({"action":op,"id":target,"media":media,"channel":channel,"seconds":seconds,"body":body,"score":if review {self.rating*2}else{8}})));
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(self.next - now));
            }
        }
        seek
    }
}

use crate::television::FollowFocus;

// Keep the server's ten-point scale so existing odd scores retain half stars.
fn review_label(score: u64) -> Option<String> {
    (1..=10)
        .contains(&score)
        .then(|| format!("{} / 5", score as f32 / 2.))
}

impl Feed {
    fn composer(&mut self, ui: &mut Ui, review: bool, action: &mut Option<&'static str>) {
        let accent = ui.visuals().hyperlink_color;
        let idle = self.job.is_none();
        let editor_id = ui.make_persistent_id("community_editor");
        if std::mem::take(&mut self.focus_reply) {
            ui.memory_mut(|m| m.request_focus(editor_id));
            ui.scroll_to_cursor(Some(Align::Center));
        }
        if let Some(id) = &self.reply {
            let handle = self
                .posts
                .iter()
                .find(|m| field(m, "id") == id)
                .map(|p| field(p, "handle"))
                .unwrap_or("viewer");
            let cancel = ui
                .horizontal(|ui| {
                    ui.label(format!("Replying to @{handle}"));
                    ui.link("Cancel reply").clicked()
                })
                .inner;
            if cancel {
                self.reply = None;
            }
        }
        let topic = self.reply.is_none() && (self.forum || !self.subject.is_empty());
        let limit = if self.reply.is_some() {
            700
        } else if topic && !self.subject.trim().is_empty() {
            749 - self.subject.chars().count()
        } else {
            750
        };
        let focus = ui.memory(|m| m.has_focus(editor_id));
        Frame::NONE
            .fill(ui.visuals().extreme_bg_color)
            .stroke((
                1.,
                if focus {
                    accent
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke.color
                },
            ))
            .corner_radius(12.)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.;
                ui.add_enabled_ui(!self.posting, |ui| {
                    if review {
                        ui.spacing_mut().interact_size.y = 32.;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.;
                            ui.strong("Your rating");
                            self.rating = crate::profiles::rating_stars(ui, self.rating);
                        });
                    }
                    if topic {
                        ui.add(
                            TextEdit::singleline(&mut self.subject)
                                .hint_text("Post title (optional)")
                                .font(TextStyle::Heading)
                                .frame(false)
                                .char_limit(120)
                                .desired_width(f32::INFINITY),
                        );
                        ui.separator();
                    }
                    ui.add(
                        TextEdit::multiline(&mut self.draft)
                            .id(editor_id)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .desired_rows(if review { 4 } else { 3 })
                            .char_limit(limit)
                            .hint_text(if review {
                                "Write your review…"
                            } else if topic {
                                "Share a question or a spoiler-free take…"
                            } else {
                                "Add a spoiler-free comment…"
                            }),
                    );
                });
                ui.separator();
                ui.spacing_mut().interact_size.y = 34.;
                ui.horizontal(|ui| {
                    ui.weak(format!("{} / {limit}", self.draft.chars().count()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ready = idle
                            && self.draft.chars().count() <= limit
                            && !self.draft.trim().is_empty()
                            && (!review || self.rating > 0);
                        let text = if self.posting {
                            "Posting…"
                        } else if review {
                            "Post review"
                        } else if self.reply.is_some() {
                            "Post reply"
                        } else if topic {
                            "Post"
                        } else {
                            "Comment"
                        };
                        if ui
                            .add_enabled(
                                ready,
                                Button::new(RichText::new(text).strong().color(Color32::WHITE))
                                    .min_size(vec2(104., 34.))
                                    .corner_radius(8.)
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            *action = Some("post");
                            self.posting = true;
                        }
                        if !self.posting
                            && (!self.draft.is_empty()
                                || !self.subject.is_empty()
                                || self.rating > 0)
                            && ui.add(Button::new("Cancel").frame(false)).clicked()
                        {
                            self.draft.clear();
                            self.subject.clear();
                            self.reply = None;
                            self.rating = 0;
                        }
                    });
                });
            });
        ui.horizontal_wrapped(|ui| {
            ui.weak("Visible to signed-in viewers");
            if !idle {
                crate::skeleton::inline(ui);
            } else if ui.link("Refresh").clicked() {
                *action = Some("list");
            }
        });
    }
}

#[test]
fn reviews_display_five_stars_without_rounding_old_scores() {
    for n in 1..=5 {
        assert_eq!(review_label(n * 2), Some(format!("{n} / 5")));
    }
    assert_eq!(review_label(7).as_deref(), Some("3.5 / 5"));
    assert_eq!(review_label(0), None);
}

#[test]
fn composer_requires_a_rating_only_for_reviews() {
    for (review, rating, can_post) in [(false, 0, true), (true, 0, false), (true, 4, true)] {
        let ctx = Context::default();
        let mut feed = Feed {
            draft: "A thoughtful performance".into(),
            rating,
            ..Default::default()
        };
        let mut action = None;
        let mut point = Pos2::ZERO;
        for press in [None, Some(true), Some(false)] {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(360., 480.))),
                ..Default::default()
            };
            if let Some(pressed) = press {
                input.events.push(Event::PointerMoved(point));
                input.events.push(Event::PointerButton {
                    pos: point,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let output = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let right = ui.max_rect().right();
                    feed.composer(ui, review, &mut action);
                    assert!(ui.min_rect().right() <= right + 1.);
                });
            });
            if press.is_none() {
                point = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t)
                            if t.galley.text()
                                == if review { "Post review" } else { "Comment" } =>
                        {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap();
            }
        }
        assert_eq!(action, can_post.then_some("post"));
    }
}

#[test]
fn review_controls_share_centerlines() {
    let ctx = Context::default();
    let mut feed = Feed {
        rating: 4,
        ..Default::default()
    };
    let out = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            feed.composer(ui, true, &mut None);
        });
    });
    let y = |label: &str| {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos.y + t.galley.rect.center().y)
                }
                _ => None,
            })
            .unwrap()
    };
    let star = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Path(p) if p.points.len() == 10 => Some(p.points[0].y + 11.),
            _ => None,
        })
        .unwrap();
    assert!((y("Your rating") - star).abs() < 2.);
    assert!((y("4/5") - star).abs() < 2.);
    assert!((y("0 / 750") - y("Post review")).abs() < 2.);
}

pub(crate) fn reply_body(s: &str) -> (Option<&str>, &str) {
    if let Some((id, body)) = s.strip_prefix("[Reply #").and_then(|v| v.split_once("]\n"))
        && !id.is_empty()
        && id.len() <= 20
        && id.bytes().all(|b| b.is_ascii_digit())
    {
        return (Some(id), body);
    }
    (None, s)
}
fn threaded(posts: Vec<&Value>) -> Vec<&Value> {
    let mut out = Vec::new();
    let parent = |p: &Value| reply_body(field(p, "body")).0.is_some();
    for root in posts.iter().copied().filter(|p| !parent(p)) {
        out.push(root);
        out.extend(
            posts
                .iter()
                .copied()
                .filter(|p| reply_body(field(p, "body")).0 == Some(field(root, "id"))),
        );
    }
    for p in posts {
        if parent(p) && !out.contains(&p) {
            out.push(p)
        }
    }
    out
}
#[test]
fn replies_stay_with_root_and_survive_deletion() {
    let posts = json!([{"id":"4","body":"[Reply #1]\nYes"},{"id":"3","body":"[Reply #2]\nOK"},{"id":"1","body":"Original"}]);
    let ordered = threaded(posts.as_array().unwrap().iter().collect());
    assert_eq!(
        ordered.iter().map(|p| field(p, "id")).collect::<Vec<_>>(),
        ["1", "4", "3"]
    );
    assert_eq!(reply_body("plain"), (None, "plain"));
}
