use super::Library;
use crate::{Value, field, player::Player, posters::Posters};
use eframe::egui::*;

fn numeric(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
pub(super) fn season(v: &Value) -> u64 {
    numeric(&v["season"])
        .or_else(|| field(v, "id").split(':').nth(1)?.parse().ok())
        .unwrap_or(0)
}
pub(super) fn number(v: &Value) -> u64 {
    numeric(&v["episode"])
        .or_else(|| numeric(&v["number"]))
        .or_else(|| field(v, "id").split(':').nth(2)?.parse().ok())
        .unwrap_or(0)
}

pub(super) struct Seasons<'a> {
    groups: Vec<(u64, Vec<&'a Value>)>,
}
impl<'a> Seasons<'a> {
    pub(super) fn new(m: &'a Value) -> Self {
        let mut map = std::collections::BTreeMap::new();
        for v in m["videos"].as_array().into_iter().flatten() {
            let key = field(v, "id");
            if m["type"] != "series"
                || key.is_empty()
                || key
                    .split_once(':')
                    .is_some_and(|(base, _)| base != field(m, "id"))
            {
                continue;
            }
            let s = season(v);
            map.entry((s == 0, s)).or_insert_with(Vec::new).push(v);
        }
        let groups = map
            .into_iter()
            .map(|((_, s), mut rows)| {
                rows.sort_by_key(|v| number(v));
                (s, rows)
            })
            .collect();
        Self { groups }
    }
    pub(super) fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
    pub(super) fn picker(
        &self,
        ui: &mut Ui,
        id: &str,
        current: &str,
        choice: Option<u64>,
    ) -> (u64, &[&'a Value]) {
        let mut idx = choice
            .and_then(|s| self.groups.iter().position(|g| g.0 == s))
            .or_else(|| {
                self.groups
                    .iter()
                    .position(|g| g.1.iter().any(|v| v["id"] == current))
            })
            .unwrap_or(0);
        let label = |i: usize| {
            let (s, rows) = &self.groups[i];
            let title = if *s == 0 {
                "Specials".into()
            } else {
                format!("Season {s}")
            };
            format!(
                "{title}  ·  {} {}",
                rows.len(),
                if rows.len() == 1 {
                    "episode"
                } else {
                    "episodes"
                }
            )
        };
        ui.push_id(("season", id), |ui| {
            ScrollArea::horizontal()
                .id_salt("season_strip")
                .auto_shrink([false, true])
                .follow(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, (number, _)) in self.groups.iter().enumerate() {
                            let name = if *number == 0 {
                                "Specials".to_string()
                            } else {
                                format!("S{number}")
                            };
                            let button = ui
                                .selectable_value(&mut idx, i, name)
                                .on_hover_text(label(i));
                            if i == idx && (button.clicked() || choice.is_none()) {
                                ui.scroll_to_rect(button.rect, Some(Align::Center));
                            }
                        }
                    })
                });
            ui.strong(label(idx));
        });
        (self.groups[idx].0, &self.groups[idx].1)
    }
}
#[test]
fn orders_seasons_and_episodes() {
    let m = serde_json::json!({"type":"series","id":"tt1","videos":[
        {"id":"tt1:0:2","season":0},{"id":"tt1:10:1","season":"10"},
        {"id":"tt1:2:10","number":"10"},{"id":"tt1:2:3","season":"2","episode":"3"},
        {"id":"tt1:1:1"},{"id":"tt2:4:2"}]});
    let seasons = Seasons::new(&m);
    assert_eq!(
        seasons.groups.iter().map(|g| g.0).collect::<Vec<_>>(),
        [1, 2, 10, 0]
    );
    assert_eq!(
        seasons.groups[1]
            .1
            .iter()
            .map(|v| number(v))
            .collect::<Vec<_>>(),
        [3, 10]
    );
}

impl Library {
    pub fn drawer(
        &self,
        ctx: &Context,
        art: &mut Posters,
        m: &Value,
        player: &mut Player,
        allow_switch: bool,
    ) -> Option<String> {
        let h = (ctx.screen_rect().height() - 118.).max(132.);
        let mut pick = None;
        let id = field(m, "id");
        let seasons = Seasons::new(m);
        let close = crate::player::panel::with_cover(
            ctx,
            "episodes",
            field(m, "name"),
            Some((art, field(m, "poster"))),
            |ui, art| {
                let Some(art) = art else { return };
                let has_episodes = !seasons.is_empty();
                if !has_episodes || h > 350. {
                    ScrollArea::vertical()
                        .id_salt(("overview", id))
                        .max_height(if has_episodes {
                            (h * 0.29).min(210.)
                        } else {
                            ui.available_height()
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(field(m, "releaseInfo"));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.strong(field(m, "runtime"));
                                });
                            });
                            ui.add(Label::new(crate::preview::summary(ui.ctx(), m, false)).wrap());
                        });
                }
                if !has_episodes {
                    return;
                }
                let (selected, rows) = seasons.picker(ui, id, &player.key, player.season);
                let focus = player.season != Some(selected);
                player.season = Some(selected);
                let mut list = ScrollArea::vertical()
                    .id_salt(("episodes", id, selected))
                    .auto_shrink([false, false]);
                if focus && let Some(i) = rows.iter().position(|v| v["id"] == player.key) {
                    list = list.vertical_scroll_offset(
                        ((86. + ui.spacing().item_spacing.y) * i as f32
                            - ui.available_height() * 0.4)
                            .max(0.),
                    );
                }
                list.follow(ui, |ui| {
                    for v in rows {
                        let key = field(v, "id");
                        let current = key == player.key;
                        let (r, res) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 86.), Sense::click());
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let t = crate::design::episode_preview(ui, art, m, v, &res);
                        let p = ui.painter();
                        let accent = ui.visuals().hyperlink_color;
                        if current || t > 0. {
                            p.rect_filled(
                                r,
                                9.,
                                if current {
                                    accent.gamma_multiply(0.18)
                                } else {
                                    Color32::from_white_alpha((22. * t) as u8)
                                },
                            );
                        }
                        let thumb = Rect::from_min_size(
                            r.min + vec2(6., 7.),
                            vec2((r.width() * 0.38).min(128.), 72.),
                        );
                        let src = field(v, "thumbnail");
                        art.paint(
                            ui,
                            if src.is_empty() {
                                field(m, "background")
                            } else {
                                src
                            },
                            thumb.expand(t * 3.),
                        );
                        if self.watched.contains(key) {
                            watched_badge(&p, thumb);
                        }
                        let fraction = if current {
                            player.progress().map(|(at, len, _)| at / len)
                        } else {
                            None
                        }
                        .or_else(|| {
                            self.progress
                                .get(key)
                                .map(|s| s.at as f64 / s.length.max(1) as f64)
                        });
                        if let Some(ratio) = fraction {
                            let start = thumb.left_bottom() + vec2(4., -4.);
                            p.line_segment(
                                [
                                    start,
                                    start
                                        + vec2(
                                            (thumb.width() - 8.) * ratio.clamp(0., 1.) as f32,
                                            0.,
                                        ),
                                ],
                                (3., accent),
                            );
                        }
                        let text = Rect::from_min_max(
                            pos2(thumb.right() + 12., r.top() + 16.),
                            r.max - vec2(5., 2.),
                        );
                        let mut info = ui.new_child(
                            UiBuilder::new()
                                .max_rect(text)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        let name = format!("{}. {}", number(v), field(v, "name"));
                        info.add(
                            Label::new(RichText::new(&name).strong().color(if current {
                                accent
                            } else {
                                Color32::WHITE
                            }))
                            .truncate()
                            .selectable(false),
                        );
                        let date = field(v, "released").get(..10).unwrap_or("");
                        info.add(
                            Label::new(
                                RichText::new(if current { "Now playing" } else { date }).weak(),
                            )
                            .selectable(false),
                        );
                        if !current
                            && allow_switch
                            && res.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        {
                            pick = Some(key.to_owned());
                        }
                    }
                });
            },
        );
        if close {
            player.drawer = false;
        }
        pick
    }
}

use crate::television::FollowFocus;

pub(super) fn watched_badge(p: &Painter, thumb: Rect) {
    let c = thumb.right_top() + vec2(-14., 14.);
    p.circle_filled(c, 10., Color32::GOLD);
    p.add(Shape::line(
        vec![c - vec2(5., 0.), c + vec2(-1., 4.), c + vec2(5., -4.)],
        (2., Color32::BLACK),
    ));
}
