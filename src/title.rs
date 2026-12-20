use super::{Value, field, posters::Posters, preview::Quality};
use eframe::egui::*;

pub fn header(
    ui: &mut Ui,
    art: &mut Posters,
    m: &Value,
    kids: bool,
    actions: impl FnOnce(&mut Ui),
) -> Option<String> {
    let width = ui.available_width();
    let split = width >= 820.;
    let gap = 20.;
    let left = if split {
        (width * 0.46).clamp(392., 620.)
    } else {
        width
    };
    let mut selected = None;
    let info = |ui: &mut Ui, art: &mut Posters| {
        ui.set_width(left);
        ui.spacing_mut().item_spacing = vec2(10., 12.);
        ui.horizontal_top(|ui| {
            let poster = field(m, "poster");
            if left >= 360. {
                let w = (left * 0.24).clamp(88., 144.);
                let (rect, _) = ui.allocate_exact_size(vec2(w, w * 1.5), Sense::hover());
                art.paint(ui, poster, rect);
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.;
                ui.colored_label(
                    ui.visuals().hyperlink_color,
                    RichText::new(if m["type"] == "series" {
                        "SERIES"
                    } else {
                        "MOVIE"
                    })
                    .strong()
                    .size(13.),
                );
                ui.add(
                    Label::new(
                        RichText::new(field(m, "name"))
                            .size((left * 0.069).clamp(25., 40.))
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .wrap(),
                );
                let meta = [field(m, "releaseInfo"), field(m, "runtime")]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("   •   ");
                if !meta.is_empty() {
                    ui.strong(meta);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6., 5.);
                    for genre in m["genres"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        if kids {
                            ui.label(genre);
                        } else if ui
                            .add(
                                Button::new(
                                    RichText::new(genre).color(ui.visuals().hyperlink_color),
                                )
                                .corner_radius(12.)
                                .min_size(vec2(0., 26.)),
                            )
                            .on_hover_text(format!("Browse {genre}"))
                            .clicked()
                        {
                            selected = Some(genre.to_owned());
                        }
                    }
                });
            });
        });
        if !kids {
            actions(ui);
        }
    };
    let media = |ui: &mut Ui, art: &mut Posters, w: f32| {
        let h = (w * 9. / 16.).max(201.);
        let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        art.paint(ui, &format!("banner:{}", field(m, "background")), rect);
        if !kids
            && !art.scrolling
            && art.mini.is_none()
            && rect.intersect(ui.clip_rect()).height() >= h * 0.75
        {
            art.preview.show(
                ui,
                rect,
                m,
                if art.low_data {
                    Quality::Poster
                } else {
                    Quality::Banner
                },
            );
        }
    };
    if split {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| info(ui, art));
            media(ui, art, width - left - gap);
        });
    } else {
        ui.vertical(|ui| info(ui, art));
        ui.add_space(6.);
        media(ui, art, width);
    }
    ui.add_space(8.);
    selected
}

pub fn section(ui: &mut Ui, name: &str, show: impl FnOnce(&mut Ui)) {
    crate::presentation::surface(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(name).strong().size(18.));
        show(ui);
    });
}

pub fn scrollable(ui: &mut Ui, scroll: ScrollArea, draw: impl FnOnce(&mut Ui)) {
    let style = &mut ui.spacing_mut().scroll;
    style.floating = false;
    style.bar_width = 9.;
    style.bar_inner_margin = 6.;
    scroll.follow(ui, draw);
}

#[test]
fn recommendation_hover_in_scrolling_pane() {
    let ctx = Context::default();
    let mut art = Posters::default();
    let m =
        serde_json::json!({"id":"fixture","name":"Film","trailerStreams":[{"ytId":"EXeTwQWrcwY"}]});
    for x in [60., 60., 890.] {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 480.))),
                events: vec![Event::PointerMoved(pos2(x, 180.))],
                ..Default::default()
            },
            |ctx| {
                art.begin_frame(ctx);
                art.preview.tick();
                CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(640.);
                    scrollable(
                        ui,
                        ScrollArea::vertical().vertical_scroll_offset(500.),
                        |ui| {
                            ui.add_space(530.);
                            crate::design::shelf(
                                ui,
                                &mut art,
                                "Recommended movies",
                                &[&m; 8],
                                false,
                            );
                            ui.add_space(500.);
                        },
                    );
                });
            },
        );
        assert_eq!(art.mini.is_some(), x < 640.);
        if x < 640. {
            assert!(art.preview.active_last_frame());
        }
    }
}

#[test]
fn header_fits_each_pane() {
    let ctx = Context::default();
    ctx.style_mut(crate::design::theme);
    let m = serde_json::json!({"id":"test","name":"You Can See Everything","genres":["Documentary","Biography"],"poster":"test","type":"movie"});
    for w in [410., 540., 819., 820., 1308.] {
        let mut art = Posters::default();
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w + 16., 900.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let right = ui.max_rect().right();
                    header(ui, &mut art, &m, false, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for label in ["Save", "Mark watched", "IMDb"] {
                                ui.add(crate::controls::action(label));
                            }
                        });
                    });
                    assert!(ui.min_rect().right() <= right + 1., "overflow at {w}");
                });
            },
        );
    }
}

use crate::television::FollowFocus;
