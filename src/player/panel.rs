use eframe::egui::*;

/// Draw over the video, leaving the seek bar and toolbar available.
/// Returns true when the viewer dismisses the panel.
pub(crate) fn side_panel(ctx: &Context, id: &str, title: &str, body: impl FnOnce(&mut Ui)) -> bool {
    with_cover(ctx, id, title, None, |ui, _| body(ui))
}

pub(crate) fn with_cover(
    ctx: &Context,
    id: &str,
    title: &str,
    mut cover: Option<(&mut crate::posters::Posters, &str)>,
    body: impl FnOnce(&mut Ui, Option<&mut crate::posters::Posters>),
) -> bool {
    let mut screen = ctx.screen_rect();
    screen.min.y = screen
        .min
        .y
        .max(ctx.available_rect().top().min(screen.top() + 36.));
    let size = vec2(
        (screen.width() - 32.).clamp(160., 412.),
        if screen.height() < 320. {
            screen.height() - 28.
        } else {
            screen.height() - 118.
        },
    );
    let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
    let enter = super::hud::entrance(ctx, Id::new(("panel-enter", id)));
    Area::new(Id::new(("playback_panel", id)))
        .order(Order::Foreground)
        .fixed_pos(pos2(
            screen.right() - size.x - 16. * enter,
            screen.top() + 14.,
        ))
        .default_size(size)
        .movable(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_opacity(0.4 + 0.6 * enter);
            let panel = Rect::from_min_size(ui.min_rect().min, size);
            ui.set_min_size(size);
            ui.painter()
                .rect_filled(panel, 18., ui.visuals().window_fill.gamma_multiply(0.96));
            let mut inner = ui.new_child(
                UiBuilder::new()
                    .max_rect(panel.shrink(16.))
                    .layout(Layout::top_down(Align::Min)),
            );
            let ui = &mut inner;
            ui.set_clip_rect(panel.shrink(12.));
            ui.horizontal(|ui| {
                if let Some((art, url)) = cover.as_mut() {
                    let h = (size.y * 0.16).clamp(42., 114.);
                    let (rect, _) = ui.allocate_exact_size(vec2(h * 2. / 3., h), Sense::hover());
                    art.paint(ui, url, rect);
                }
                let width = ui.available_width() - 36. - ui.spacing().item_spacing.x;
                ui.add_sized(
                    [width.max(1.), 36.],
                    Label::new(RichText::new(title).size(21.).strong()).truncate(),
                );
                let (r, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
                crate::television::focus_start(&response);
                let c = r.center();
                let color = if response.hovered() || response.has_focus() {
                    ui.visuals().hyperlink_color
                } else {
                    Color32::WHITE
                };
                ui.painter().add(Shape::line(
                    vec![c - vec2(4., 8.), c + vec2(4., 0.), c + vec2(-4., 8.)],
                    (2.5, color),
                ));
                response
                    .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Close panel"));
                close |= response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Close panel (Esc)")
                    .clicked();
            });
            if !matches!(id, "episodes" | "source_explorer") {
                ui.painter().rect_stroke(
                    panel,
                    18.,
                    (1., Color32::from_white_alpha(34)),
                    StrokeKind::Inside,
                );
                ui.spacing_mut().item_spacing = vec2(8., 10.);
                ui.spacing_mut().button_padding = vec2(10., 7.);
                ui.spacing_mut().interact_size.y = 32.;
                let v = ui.visuals_mut();
                v.interact_cursor = Some(CursorIcon::PointingHand);
                for widget in [
                    &mut v.widgets.inactive,
                    &mut v.widgets.active,
                    &mut v.widgets.hovered,
                    &mut v.widgets.open,
                ] {
                    widget.corner_radius = CornerRadius::same(9);
                }
                ui.separator();
            }
            body(ui, cover.map(|(art, _)| art));
        });
    close
}

pub fn card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    crate::presentation::surface(ui)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 7.;
            ui.label(
                RichText::new(title)
                    .size(13.)
                    .strong()
                    .color(ui.visuals().hyperlink_color),
            );
            body(ui);
        });
}

pub fn switch(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let width = if matches!(
        ui.layout().main_dir(),
        Direction::LeftToRight | Direction::RightToLeft
    ) {
        ui.painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(15.), Color32::WHITE)
            .size()
            .x
            + 60.
    } else {
        ui.available_width()
    };
    let width = width.min(ui.max_rect().width()).max(1.);
    let text = ui.painter().layout(
        label.to_owned(),
        FontId::proportional(15.),
        ui.visuals().text_color(),
        (width - 56.).max(1.),
    );
    let (rect, mut r) =
        ui.allocate_exact_size(vec2(width, (text.size().y + 10.).max(34.)), Sense::click());
    if r.clicked() {
        *value = !*value;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, label));
    let accent = ui.visuals().hyperlink_color;
    let t = if crate::presentation::reduced(ui.ctx()) {
        if *value { 1. } else { 0. }
    } else {
        ui.ctx().animate_bool_with_time(r.id, *value, 0.13)
    };
    let p = ui.painter();
    if r.hovered() || r.has_focus() {
        p.rect_filled(rect.expand(2.), 8., Color32::from_white_alpha(12));
    }
    let rail = Rect::from_center_size(rect.right_center() - vec2(22., 0.), vec2(40., 22.));
    p.rect_filled(
        rail,
        12.,
        Color32::from_gray(78).lerp_to_gamma(ui.visuals().selection.bg_fill, t),
    );
    p.rect_filled(crate::motion::knob(rail, t), 8., Color32::WHITE);
    if r.has_focus() {
        p.rect_stroke(rail.expand(2.), 13., (1.5, accent), StrokeKind::Outside);
    }
    if crate::presentation::contrast(ui.ctx()) {
        p.rect_stroke(rail, 12., (1.5, Color32::WHITE), StrokeKind::Inside);
    }
    p.galley(
        rect.left_center() - vec2(0., text.size().y / 2.),
        text,
        Color32::WHITE,
    );
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    let changed = r.changed();
    r.on_hover_cursor(CursorIcon::PointingHand);
    changed
}

pub fn option(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    r.widget_info(|| {
        WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, label)
    });
    let p = ui.painter();
    let accent = ui.visuals().hyperlink_color;
    let bg = if selected {
        ui.visuals().selection.bg_fill.gamma_multiply(0.48)
    } else if r.hovered() || r.has_focus() {
        Color32::from_white_alpha(22)
    } else {
        Color32::from_white_alpha(9)
    };
    p.rect_filled(rect, 10., bg);
    let c = rect.left_center() + vec2(18., 0.);
    p.circle_stroke(
        c,
        7.,
        (
            1.5,
            if selected {
                accent
            } else {
                ui.visuals().weak_text_color()
            },
        ),
    );
    if selected {
        p.circle_filled(c, 4., accent);
    }
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        label.into(),
        FontId::proportional(15.),
        ui.visuals().text_color(),
    );
    job.wrap.max_width = (rect.width() - 44.).max(1.);
    job.wrap.max_rows = 1;
    let text = p.layout_job(job);
    p.galley(
        rect.left_center() + vec2(36., -text.size().y / 2.),
        text,
        Color32::WHITE,
    );
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}

fn adjust(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    unit: &str,
) -> bool {
    let old = *value;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button("+")
                .on_hover_text(format!("Increase {label}"))
                .clicked()
            {
                *value += step;
            }
            let display = if step >= 1. {
                format!("{value:.0}{unit}")
            } else {
                format!("{value:.2}{unit}")
            };
            ui.add_sized(
                [69., 28.],
                Label::new(
                    RichText::new(display)
                        .monospace()
                        .color(ui.visuals().hyperlink_color),
                ),
            );
            if ui
                .button("−")
                .on_hover_text(format!("Decrease {label}"))
                .clicked()
            {
                *value -= step;
            }
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    ui.add(
        Slider::new(value, range.clone())
            .step_by(step)
            .show_value(false)
            .trailing_fill(true),
    )
    .on_hover_cursor(CursorIcon::PointingHand);
    *value = value.clamp(*range.start(), *range.end());
    old != *value
}

pub(super) fn settings(
    ui: &mut Ui,
    tab: &mut usize,
    p: &mut crate::playback::Playback,
    stats: &mut bool,
    s: &super::State,
    skip: &mut super::skip::Skip,
    guest: bool,
    catalog: bool,
    party: bool,
    advanced: impl FnOnce(&mut Ui, &mut crate::extras::Extras),
) -> bool {
    let mut changed = false;
    let items = if guest { 2 } else { 4 };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let w = (ui.available_width() - 4. * (items - 1) as f32) / items as f32;
        for (i, label) in ["Playback", "Captions", "Skipping", "Extras"]
            .iter()
            .take(items)
            .enumerate()
        {
            if ui
                .add_sized(
                    [w, 34.],
                    Button::new(*label).selected(i == *tab).corner_radius(10.),
                )
                .clicked()
            {
                *tab = i;
            }
        }
    });
    ScrollArea::vertical()
        .id_salt(("playback_options", *tab))
        .follow(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if *stats {
                card(ui, "Live statistics", |ui| {
                    ui.monospace(&s.stats);
                });
            }
            match *tab {
 3=>{advanced(ui,&mut p.extras);card(ui,"Playback extras",|ui|{changed|=crate::extras::settings(ui,p);});}
 1 => {
                    card(ui, "Subtitle style", |ui| {
                        let (area, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 86.), Sense::hover());
                        ui.painter()
                            .rect_filled(area, 10., Color32::from_black_alpha(160));
                        let color = match p.sub_color.as_str() {
                            "yellow" => Color32::YELLOW,
                            "green" => Color32::GREEN,
                            "cyan" => Color32::from_rgb(0, 255, 255),
                            _ => Color32::WHITE,
                        };
                        let font = FontId::proportional(18. * p.sub_size as f32);
                        let draw = |offset: Vec2, c| {
                            ui.painter().text(
                                area.center() + offset,
                                Align2::CENTER_CENTER,
                                "Cielata",
                                font.clone(),
                                c,
                            )
                        };
                        if p.sub_border > 0. {
                            for i in 0..8 {
                                draw(
                                    Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4)
                                        * p.sub_border as f32
                                        / 2.,
                                    Color32::BLACK,
                                );
                            }
                        }
                        draw(Vec2::ZERO, color);
                        ui.horizontal_wrapped(|ui| {
                            for (name, c) in [
                                ("white", Color32::WHITE),
                                ("yellow", Color32::YELLOW),
                                ("cyan", Color32::from_rgb(0, 255, 255)),
                                ("green", Color32::GREEN),
                            ] {
                                let (r, response) =
                                    ui.allocate_exact_size(vec2(40., 35.), Sense::click());
                                response.widget_info(|| {
                                    WidgetInfo::selected(
                                        WidgetType::RadioButton,
                                        true,
                                        p.sub_color == name,
                                        name,
                                    )
                                });
                                ui.painter().circle_filled(r.center(), 10., c);
                                if p.sub_color == name || response.hovered() {
                                    ui.painter().circle_stroke(
                                        r.center(),
                                        14.,
                                        (2., ui.visuals().hyperlink_color),
                                    );
                                }
                                if response
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    p.sub_color = name.into();
                                    changed = true;
                                }
                            }
                        });
                        changed |= adjust(ui, "Text size", &mut p.sub_size, 0.5..=2.5, 0.05, "×");
                        changed |= adjust(ui, "Outline", &mut p.sub_border, 0.0..=6., 0.25, "");
                        changed |= switch(ui, "Sharp text subtitles", &mut p.sharp_subtitles);
                    });
                }
                2 if !guest => {
                    card(ui, "Automatic skips", |ui| {
                        switch(ui, "Intro", &mut p.intro);
                        switch(ui, "Recap chapters", &mut p.recap);
                        switch(ui, "Outro", &mut p.outro);
                    });
                    card(ui, "Custom timings", |ui| skip.editor(ui, s, p, catalog));
                }
                _ => {
                    card(ui, "Watching", |ui| {
                        ui.add_enabled_ui(!party, |ui| {
                            changed |= adjust(ui, "Speed", &mut p.speed, 0.25..=3., 0.05, "×")
                        });
                        switch(ui, "Play next episode", &mut p.autoplay);
                        if catalog {
                            switch(ui, "Floating comments", &mut p.floating_chat);
                        }
                    });
                    card(ui, "Streaming", |ui| {
                        if catalog && !party {
                            switch(ui, "Try another source on failure", &mut p.failover);
                        }
                        changed |= switch(ui, "Adapt buffer after stalls", &mut p.adaptive);
                        let mut buffer = p.buffer as f64;
                        if adjust(ui, "Buffer", &mut buffer, 2.0..=90., 1., " s") {
                            p.buffer = buffer as u32;
                            changed = true;
                        }
                        switch(ui, "Low data on next load", &mut p.low_data);
                        if p.low_data {
                            ui.weak("Low data hides 1080p and 4K sources and pauses adaptive buffering.");
                        }
                    });
                    card(ui, "Diagnostics", |ui| {
                        switch(ui, "Buffer and network text", &mut p.buffer_network_text);
                        switch(ui, "Playback statistics  ·  D", stats);
                    });
                }
            }
        });
    changed
}

#[test]
fn playback_tabs_fit_panel() {
    for screen in [vec2(432., 336.), vec2(1280., 720.)] {
        for mut tab in 0..4 {
            let ctx = Context::default();
            ctx.style_mut(crate::design::theme);
            let mut p = crate::playback::Playback::default();
            let mut skip = super::skip::Skip::default();
            for pass in 0..4 {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
                        time: Some(pass as f64 * 0.2),
                        ..Default::default()
                    },
                    |ctx| {
                        side_panel(ctx, "settings", "Playback settings", |ui| {
                            let width = ui.available_width();
                            settings(
                                ui,
                                &mut tab,
                                &mut p,
                                &mut false,
                                &super::State::default(),
                                &mut skip,
                                false,
                                true,
                                false,
                                |_, _| {},
                            );
                            if pass >= 2 {
                                assert!(
                                    ui.min_rect().width() <= width + 1.,
                                    "tab {tab}, {} > {width}",
                                    ui.min_rect().width()
                                );
                            }
                        });
                    },
                );
            }
        }
    }
}

use crate::television::FollowFocus;
