use eframe::egui::*;

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Theme {
    #[default]
    MidnightPurple,
    CinemaRed,
    OceanBlue,
    Emerald,
}
impl Theme {
    pub(crate) fn colors(self) -> (&'static str, Color32, Color32, Color32) {
        let (name, bg, accent, primary) = match self {
            Self::MidnightPurple => (
                "Midnight Purple",
                [15, 11, 27],
                [188, 151, 255],
                [113, 62, 210],
            ),
            Self::CinemaRed => ("Cinema Red", [14, 11, 13], [255, 80, 92], [199, 24, 45]),
            Self::OceanBlue => ("Ocean Blue", [7, 17, 31], [104, 194, 255], [22, 99, 188]),
            Self::Emerald => ("Emerald", [7, 21, 20], [80, 224, 176], [5, 119, 89]),
        };
        let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        (name, rgb(bg), rgb(accent), rgb(primary))
    }
    pub fn apply(self, ctx: &Context) {
        let (_, bg, accent, primary) = self.colors();
        crate::design::install_icon(ctx, (self != Self::MidnightPurple).then_some(accent));
        let contrast = crate::presentation::contrast(ctx);
        let reduced = crate::presentation::reduced(ctx);
        ctx.style_mut(|style| {
            style.animation_time = if reduced { 0.0 } else { 1. / 12. };
            let v = &mut style.visuals;
            v.override_text_color = contrast.then_some(Color32::WHITE);
            let bg = if contrast { Color32::BLACK } else { bg };
            let accent = if contrast {
                accent.lerp_to_gamma(Color32::WHITE, 0.45)
            } else {
                accent
            };
            let primary = if contrast {
                primary.lerp_to_gamma(Color32::BLACK, 0.24)
            } else {
                primary
            };
            v.widgets.inactive.bg_stroke = if contrast {
                Stroke::new(1_f32, Color32::from_gray(155))
            } else {
                Stroke::NONE
            };
            v.widgets.noninteractive.fg_stroke.color = if contrast {
                Color32::WHITE
            } else {
                Color32::from_gray(218)
            };
            v.panel_fill = bg;
            v.hyperlink_color = accent;
            v.selection.bg_fill = primary;
            v.selection.stroke.color = Color32::WHITE;
            v.window_fill = bg.lerp_to_gamma(accent, 0.09);
            v.extreme_bg_color = bg.lerp_to_gamma(accent, 0.12);
            v.widgets.inactive.weak_bg_fill = bg.lerp_to_gamma(accent, 0.16);
            v.widgets.hovered.weak_bg_fill = bg.lerp_to_gamma(accent, 0.27);
            v.widgets.active.weak_bg_fill = primary;
            v.widgets.active.bg_stroke = Stroke::new(1.5_f32, accent);
            v.widgets.hovered.bg_stroke = Stroke::new(1_f32, accent.gamma_multiply(0.7));
            v.widgets.hovered.expansion = 1.;
            v.widgets.active.expansion = -1.;
            v.widgets.noninteractive.bg_stroke.color =
                bg.lerp_to_gamma(accent, if contrast { 0.58 } else { 0.19 });
        });
    }
    pub fn picker(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.label("Themes");
            for theme in [
                Self::MidnightPurple,
                Self::CinemaRed,
                Self::OceanBlue,
                Self::Emerald,
            ] {
                let (name, _, accent, primary) = theme.colors();
                let (rect, r) = ui.allocate_exact_size(vec2(34., 36.), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                ui.painter().circle_filled(rect.center(), 10., primary);
                if *self == theme || r.hovered() || r.has_focus() {
                    ui.painter().circle_stroke(rect.center(), 14., (2., accent));
                }
                if r.on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(name)
                    .clicked()
                {
                    *self = theme;
                    theme.apply(ui.ctx());
                }
            }
        });
    }
}

// Animate the painted bounds only. The hit target and surrounding layout stay fixed.
pub fn feedback(ui: &Ui, response: &Response, rect: Rect, rounding: f32) -> Rect {
    if !response.enabled() || !ui.is_rect_visible(rect) {
        return rect;
    }
    if crate::presentation::reduced(ui.ctx()) {
        if response.hovered() || response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                rounding,
                (1.5, ui.visuals().hyperlink_color),
                StrokeKind::Inside,
            );
        }
        return rect;
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("glow"),
        response.hovered() || response.has_focus(),
        0.12,
    );
    // Keyboard focus should be obvious on the very first frame.
    let hover = if response.has_focus() {
        1.
    } else {
        1. - (1. - hover).powi(3)
    };
    let press = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on() || response.clicked(),
        0.065,
    );
    let now = ui.input(|i| i.time);
    let release = response.id.with("release");
    if response.clicked() {
        ui.data_mut(|d| d.insert_temp(release, now));
    }
    let pulse = ui
        .data(|d| d.get_temp::<f64>(release))
        .map_or(0., |t| (1. - (now - t) / 0.18).clamp(0., 1.) as f32);
    if pulse > 0. {
        ui.ctx().request_repaint();
    }
    let accent = ui.visuals().hyperlink_color;
    let painted = rect
        .expand(hover * 0.8 - press * 1.8 + 0.7 * (4. * pulse * (1. - pulse)))
        .translate(vec2(0., press));
    if hover > 0. || pulse > 0. {
        ui.painter().rect_stroke(
            painted.expand(1. + pulse * 3.),
            rounding,
            Stroke::new(
                if response.has_focus() { 2_f32 } else { 1_f32 },
                accent.gamma_multiply((hover * 0.65 + pulse).min(1.)),
            ),
            StrokeKind::Outside,
        );
    }
    painted
}
pub fn action(label: &str) -> impl Widget + '_ {
    move |ui: &mut Ui| button(ui, label, false, false)
}
pub fn tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    button(ui, label, true, active)
}
pub fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    if button(ui, label, false, *value).clicked() {
        *value = !*value;
    }
}
pub fn menu_action(ui: &mut Ui, label: &str) -> Response {
    draw_button(
        ui,
        label,
        false,
        false,
        Some(vec2(ui.available_width(), 38.)),
    )
}
fn button(ui: &mut Ui, label: &str, tab: bool, active: bool) -> Response {
    draw_button(ui, label, tab, active, None)
}
fn draw_button(ui: &mut Ui, label: &str, tab: bool, active: bool, size: Option<Vec2>) -> Response {
    let toggle = matches!(
        label,
        "Low data" | "Auto-skip intro" | "Auto-skip outro" | "Play next episode"
    );
    let hero = matches!(label, "View sources" | "View episodes");
    let secondary = size.is_some()
        || matches!(
            label,
            "Audio"
                | "Subtitles"
                | "Fullscreen"
                | "Windowed"
                | "Mute"
                | "Unmute"
                | "−10 s"
                | "+10 s"
                | "Themes"
                | "Remove"
                | "Back"
                | "IMDb"
                | "Trailer"
                | "Mark watched"
                | "Download"
                | "Cast"
                | "Back to results"
                | "Retry"
                | "Reset"
                | "Shuffle"
                | "Filters"
                | "Close filters"
        )
        || (toggle && !active);
    let pad = if tab {
        6.
    } else if hero {
        21.
    } else {
        14.
    };
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(if hero { 16. } else { 15. }),
        Color32::WHITE,
    );
    let (r, response) = ui.allocate_exact_size(
        size.unwrap_or_else(|| vec2(text.size().x + 2. * pad + 25., if hero { 43. } else { 34. })),
        Sense::click(),
    );
    response.widget_info(|| {
        if toggle || tab {
            WidgetInfo::selected(
                if toggle {
                    WidgetType::Checkbox
                } else {
                    WidgetType::SelectableLabel
                },
                ui.is_enabled(),
                active,
                label,
            )
        } else {
            WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label)
        }
    });
    let accent = ui.visuals().hyperlink_color;
    let hover = response.hovered() || response.has_focus();
    let color = if tab && !active && !hover {
        Color32::from_gray(195)
    } else {
        Color32::WHITE
    };
    let p = ui.painter();
    let lean = if hero {
        crate::motion::magnet(ui, &response)
    } else {
        Vec2::ZERO
    };
    let r = feedback(ui, &response, r, 7.).translate(lean);
    if !tab {
        let watch_action = label == "Mark watched" && size.is_none();
        let bg = if watch_action {
            ui.visuals().window_fill.lerp_to_gamma(accent, 0.22)
        } else if secondary {
            ui.visuals().extreme_bg_color
        } else {
            ui.visuals().selection.bg_fill
        };
        p.rect_filled(
            r,
            6.,
            if response.is_pointer_button_down_on() {
                bg.lerp_to_gamma(Color32::BLACK, 0.25)
            } else if hover {
                bg.lerp_to_gamma(accent, 0.23)
            } else {
                bg
            },
        );
        if watch_action {
            p.rect_stroke(r, 6., (1., accent), StrokeKind::Inside);
        }
    } else if active {
        crate::motion::tab(ui, response.rect);
    }
    let center = r.left_center() + lean + vec2(pad + 8., 0.);
    if matches!(label, "Save" | "Saved" | "Remove from saved") {
        crate::motion::heart(ui, response.id, center, label != "Save", color);
    } else {
        icon(
            p,
            center,
            if toggle {
                if active { "Watched" } else { "Unchecked" }
            } else {
                label
            },
            if (tab && active) || label == "Themes" {
                accent
            } else {
                color
            },
        );
    }
    p.galley_with_override_text_color(
        r.left_center() + lean + vec2(pad + 25., -text.size().y / 2.),
        text,
        color,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn icon(p: &Painter, c: Pos2, label: &str, color: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    let pt = |x, y| c + vec2(x, y);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| pt(x, y)).collect(),
            stroke,
        ));
    };
    let play = |x: f32, w: f32| {
        p.add(Shape::convex_polygon(
            vec![pt(x, -w), pt(x + w * 1.5, 0.), pt(x, w)],
            color,
            Stroke::NONE,
        ));
    };
    let box_at = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h)),
            1.,
            stroke,
            StrokeKind::Middle,
        );
    };
    match label {
        "Watch party" | "Party" | "Start party" | "Join party" => {
            for x in [-4., 4.] {
                p.circle_stroke(pt(x, -4.), 2.5, stroke);
                line(&[
                    (x - 3., 6.),
                    (x - 3., 3.),
                    (x, 1.),
                    (x + 3., 3.),
                    (x + 3., 6.),
                ]);
            }
        }
        "Send" => {
            line(&[(-7., -6.), (8., 0.), (-7., 6.), (-4., 0.), (-7., -6.)]);
            line(&[(-4., 0.), (7., 0.)]);
        }
        "End party" | "Leave party" | "Close mini player" => {
            line(&[(-6., -6.), (6., 6.)]);
            line(&[(6., -6.), (-6., 6.)]);
        }
        "Pause" => {
            for x in [-3., 3.] {
                p.line_segment([pt(x, -6.), pt(x, 6.)], (3., color));
            }
        }
        "Audio" => {
            for (x, h) in [(-6., 3.), (-2., 6.), (2., 4.), (6., 2.)] {
                line(&[(x, -h), (x, h)]);
            }
        }
        "Mute" | "Unmute" => {
            line(&[
                (-7., -3.),
                (-4., -3.),
                (0., -6.),
                (0., 6.),
                (-4., 3.),
                (-7., 3.),
                (-7., -3.),
            ]);
            if label == "Unmute" {
                line(&[(3., -3.), (7., 3.)]);
                line(&[(3., 3.), (7., -3.)]);
            } else {
                line(&[(3., -4.), (6., 0.), (3., 4.)]);
            }
        }
        "Unchecked" | "Mark unwatched" => {
            p.circle_stroke(c, 7., stroke);
        }
        "Timeline chat" => {
            p.circle_stroke(c, 7., stroke);
            line(&[(0., -4.), (0., 0.), (4., 2.)]);
        }
        "Reviews" => {
            line(&[
                (0., -8.),
                (2., -3.),
                (8., -2.),
                (4., 2.),
                (5., 8.),
                (0., 5.),
                (-5., 8.),
                (-4., 2.),
                (-8., -2.),
                (-2., -3.),
                (0., -8.),
            ]);
        }
        "Legal & safety" => {
            line(&[
                (0., -9.),
                (8., -6.),
                (7., 2.),
                (4., 6.),
                (0., 9.),
                (-4., 6.),
                (-7., 2.),
                (-8., -6.),
                (0., -9.),
            ]);
            line(&[(-4., 0.), (-1., 3.), (4., -3.)]);
        }
        "News" => {
            box_at(-8., -7., 16., 14.);
            for y in [-4., 0., 4.] {
                line(&[(-5., y), (5., y)]);
            }
        }
        "Forum" | "Open forum" | "Chat" => {
            line(&[
                (-5., 5.),
                (-6., 9.),
                (0., 5.),
                (5., 5.),
                (8., 3.),
                (9., 0.),
                (9., -3.),
                (7., -6.),
                (4., -7.),
                (-4., -7.),
                (-7., -6.),
                (-9., -3.),
                (-9., 1.),
                (-8., 3.),
                (-5., 5.),
            ]);
            for x in [-4., 0., 4.] {
                p.circle_filled(pt(x, -1.), 1.2, color);
            }
        }
        "Subtitles" | "Spoiler-free comments" => {
            box_at(-7., -5., 14., 10.);
            line(&[(-5., 2.), (0., 2.)]);
            line(&[(2., 2.), (5., 2.)]);
        }
        "Mini player" => {
            box_at(-9., -7., 18., 14.);
            let center = pt(4., 2.);
            p.rect_filled(Rect::from_center_size(center, vec2(7., 5.)), 1., color);
        }
        "Fullscreen" | "Windowed" => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    let (a, b) = if label == "Fullscreen" {
                        (7., 3.)
                    } else {
                        (3., 7.)
                    };
                    line(&[(x * b, y * a), (x * a, y * a), (x * a, y * b)]);
                }
            }
        }
        "−10 s" | "+10 s" => {
            let d = if label == "+10 s" { 1. } else { -1. };
            for a in [-3., 3.] {
                line(&[(a - 3. * d, -5.), (a + 2. * d, 0.), (a - 3. * d, 5.)]);
            }
        }
        "Search" => {
            p.circle_stroke(pt(-1.5, -1.5), 5., stroke);
            line(&[(2., 2.), (7., 7.)]);
        }
        "Home" => {
            line(&[(-9., 0.), (0., -8.), (9., 0.)]);
            line(&[
                (-7., -1.),
                (-7., 8.),
                (-2., 8.),
                (-2., 2.),
                (2., 2.),
                (2., 8.),
                (7., 8.),
                (7., -1.),
            ]);
        }
        "Movies" => {
            box_at(-7., -6., 14., 12.);
            for x in [-4., 4.] {
                line(&[(x, -6.), (x, 6.)]);
            }
            for y in [-2., 2.] {
                line(&[(-7., y), (-4., y)]);
                line(&[(4., y), (7., y)]);
            }
        }
        "Series" | "TV mode" => {
            box_at(-7., -6., 14., 10.);
            line(&[(-4., 7.), (4., 7.)]);
        }
        "Add-ons" => {
            for x in [-7., 1.5] {
                for y in [-7., 1.5] {
                    box_at(x, y, 5.5, 5.5);
                }
            }
        }
        "Themes" => {
            p.circle_stroke(c, 7., stroke);
            for (x, y) in [(-3., -2.), (1., -3.), (3., 1.), (-2., 3.)] {
                p.circle_filled(pt(x, y), 1.3, color);
            }
        }
        "View sources" | "Switch source" => {
            play(-7., 4.5);
            for y in [-5., 0., 5.] {
                line(&[(2., y), (8., y)]);
            }
        }
        "Episode drawer" => {
            box_at(-9., -3., 13., 10.);
            line(&[(-6., -6.), (7., -6.), (7., 4.)]);
            line(&[(-3., -9.), (10., -9.), (10., 1.)]);
            p.add(Shape::convex_polygon(
                vec![pt(-4., -1.), pt(1., 2.), pt(-4., 5.)],
                color,
                Stroke::NONE,
            ));
        }
        "More options" => {
            for x in [-6., 0., 6.] {
                p.circle_filled(pt(x, 0.), 1.8, color);
            }
        }
        "Next episode" => {
            play(-7., 4.);
            line(&[(6., -7.), (6., 7.)]);
        }
        "View episodes" => {
            for y in [-5., 0., 5.] {
                p.circle_filled(pt(-6., y), 1.3, color);
                line(&[(-2., y), (7., y)]);
            }
        }
        "Calendar" => {
            box_at(-7., -6., 14., 13.);
            line(&[(-7., -2.), (7., -2.)]);
            for x in [-4., 4.] {
                line(&[(x, -8.), (x, -4.)]);
            }
        }
        "Downloads" | "Download" => {
            line(&[(0., -7.), (0., 3.)]);
            line(&[(-4., -1.), (0., 3.), (4., -1.)]);
            line(&[(-7., 3.), (-7., 7.), (7., 7.), (7., 3.)]);
        }
        "Profile" => {
            p.circle_stroke(pt(0., -4.), 3.4, stroke);
            line(&[
                (-7., 7.),
                (-7., 5.),
                (-5., 2.),
                (-2., 1.),
                (2., 1.),
                (5., 2.),
                (7., 5.),
                (7., 7.),
            ]);
        }
        "Follow board" | "Save" | "Remove from saved" => {
            line(&[
                (-5., 7.),
                (-5., -7.),
                (5., -7.),
                (5., 7.),
                (0., 3.),
                (-5., 7.),
            ]);
        }
        "Cast" => {
            box_at(-8., -6., 16., 11.);
            line(&[(-4., 8.), (4., 8.)]);
        }
        "Mark watched" => {
            p.circle_stroke(c, 7., stroke);
            line(&[(-4., 0.), (-1., 3.), (4., -3.)]);
        }
        "Following" | "Saved" | "Watched" => {
            line(&[(-7., 0.), (-2., 5.), (7., -5.)]);
        }
        "Open party title" | "Player" | "Play torrent" | "Replay" | "Play" | "Next unwatched"
        | "Trailer" => play(-5., 7.),
        "Import" | "Open torrent" => {
            line(&[(0., -7.), (0., 3.)]);
            line(&[(-5., -2.), (0., 3.), (5., -2.)]);
            line(&[(-7., 4.), (-7., 7.), (7., 7.), (7., 4.)]);
        }
        "IMDb" | "Open provider" => {
            line(&[(-1., -6.), (-7., -6.), (-7., 7.), (6., 7.), (6., 1.)]);
            line(&[(0., 0.), (7., -7.)]);
            line(&[(1., -7.), (7., -7.), (7., -1.)]);
        }
        "Back" | "Back to results" | "Back to title" => {
            line(&[(-7., 0.), (7., 0.)]);
            line(&[(-1., -6.), (-7., 0.), (-1., 6.)]);
        }
        "Remove" => {
            line(&[(-7., -4.), (7., -4.)]);
            line(&[(-5., -4.), (-4., 7.), (4., 7.), (5., -4.)]);
            line(&[(-3., -7.), (3., -7.)]);
        }
        "Copy invite" => {
            box_at(-6., -5., 12., 12.);
            box_at(-3., -7., 6., 4.);
        }
        "Shuffle" => {
            line(&[(-8., -5.), (-4., -5.), (4., 5.), (8., 5.)]);
            line(&[(-8., 5.), (-4., 5.), (-2., 2.)]);
            line(&[(2., -2.), (4., -5.), (8., -5.)]);
            for y in [-5., 5.] {
                line(&[(5., y - 3.), (8., y), (5., y + 3.)]);
            }
        }
        "Filters" | "Close filters" => {
            for (x, y) in [(-3., -5.), (4., 0.), (-1., 5.)] {
                line(&[(-8., y), (8., y)]);
                line(&[(x, y - 2.), (x, y + 2.)]);
            }
        }
        "Retry" | "Reset" => {
            line(&[
                (6., -2.),
                (3., -6.),
                (-3., -6.),
                (-7., -1.),
                (-5., 5.),
                (1., 7.),
                (6., 4.),
            ]);
            line(&[(6., -7.), (6., -2.), (1., -2.)]);
        }
        _ => {
            line(&[(-6., 0.), (6., 0.)]);
            line(&[(0., -6.), (0., 6.)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Memory(std::collections::HashMap<String, String>);
    impl eframe::Storage for Memory {
        fn get_string(&self, k: &str) -> Option<String> {
            self.0.get(k).cloned()
        }
        fn set_string(&mut self, k: &str, v: String) {
            self.0.insert(k.into(), v);
        }
        fn flush(&mut self) {}
    }
    #[test]
    fn palette_round_trip() {
        let mut store = Memory::default();
        let read = |s: &Memory| eframe::get_value::<Theme>(s, "theme").unwrap_or_default();
        assert!(read(&store) == Theme::MidnightPurple);
        let ctx = Context::default();
        for t in [
            Theme::CinemaRed,
            Theme::OceanBlue,
            Theme::Emerald,
            Theme::MidnightPurple,
        ] {
            eframe::set_value(&mut store, "theme", &t);
            let loaded = read(&store);
            assert!(loaded == t);
            loaded.apply(&ctx);
            assert_eq!(ctx.style().visuals.panel_fill, t.colors().1);
            assert_eq!(ctx.style().visuals.selection.bg_fill, t.colors().3);
        }
    }
}

/// Keep the secondary action aligned with Smart Play even in a narrow sources pane.
pub fn play_actions(ui: &mut Ui, detail: Option<&str>, party: bool) -> (bool, bool) {
    let mut result = (false, false);
    if detail.is_none() && !party {
        return result;
    }
    let width = ui.available_width();
    let gap = 10.;
    let together = width >= 294. && party && detail.is_some();
    let secondary = if together { 148. } else { width };
    let draw = |ui: &mut Ui, label: &str, icon_name: &str, w: f32, primary: bool| {
        let (bounds, response) = ui.allocate_exact_size(vec2(w, 42.), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        let rect = feedback(ui, &response, bounds, 8.);
        let accent = ui.visuals().hyperlink_color;
        let bg = if primary {
            ui.visuals().selection.bg_fill
        } else {
            ui.visuals().window_fill
        };
        let hover = response.hovered() || response.has_focus();
        let p = ui.painter();
        p.rect_filled(
            rect,
            8.,
            if response.is_pointer_button_down_on() {
                bg.lerp_to_gamma(Color32::BLACK, 0.2)
            } else if hover {
                bg.lerp_to_gamma(accent, 0.2)
            } else {
                bg
            },
        );
        if !primary {
            p.rect_stroke(
                rect,
                8.,
                (1., accent.gamma_multiply(if hover { 1. } else { 0.45 })),
                StrokeKind::Inside,
            );
        }
        let font = FontId::proportional(15.);
        let layout = |text: &str| p.layout_no_wrap(text.into(), font.clone(), Color32::WHITE);
        let full = layout(label);
        let text = if primary && full.size().x + 48. > w {
            layout("Smart Play")
        } else {
            full
        };
        let start = rect.center() - vec2((text.size().x + 24.) / 2., 0.);
        icon(
            p,
            start + vec2(8., 0.),
            icon_name,
            if primary { Color32::WHITE } else { accent },
        );
        p.galley(start + vec2(24., -text.size().y / 2.), text, Color32::WHITE);
        response.on_hover_cursor(CursorIcon::PointingHand)
    };
    let mut render = |ui: &mut Ui| {
        if let Some(detail) = detail {
            let label = format!("Smart Play   ·   {detail}");
            result.0 = draw(
                ui,
                &label,
                "Play",
                if together {
                    width - secondary - gap
                } else {
                    width
                },
                true,
            )
            .on_hover_text(&label)
            .clicked();
        }
        if party {
            result.1 = draw(ui, "Watch party", "Watch party", secondary, false)
                .on_hover_text("Host or join a watch party")
                .clicked();
        }
    };
    if together {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            render(ui);
        });
    } else {
        render(ui);
    }
    result
}
#[test]
fn playback_actions_fit_sources() {
    let ctx = Context::default();
    ctx.style_mut(crate::design::theme);
    for width in [245., 294., 360., 540.] {
        for (detail, party) in [
            (Some("A very long provider name   ·   torrent"), true),
            (None, true),
            (Some("Provider"), false),
        ] {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 240.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        let measured = ui.scope(|ui| play_actions(ui, detail, party)).response.rect;
                        assert!((measured.width() - width).abs() < 1.);
                        let stacked = width < 294. && detail.is_some() && party;
                        assert_eq!(measured.height(), if stacked { 93. } else { 42. });
                    });
                },
            );
        }
    }
}
