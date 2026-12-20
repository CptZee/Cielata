//! Paint-only motion keeps hit areas and keyboard order stable.
use crate::presentation::reduced;
use eframe::egui::*;

// A cancelled hold drains visually but never carries time into a second attempt.
#[derive(Clone, Copy, Default)]
struct Hold {
    since: Option<f64>,
    fill: f32,
}
impl Hold {
    fn step(&mut self, now: f64, dt: f32, down: bool) -> bool {
        if down {
            let start = *self.since.get_or_insert(now);
            self.fill = ((now - start) / 0.85).clamp(0., 1.) as f32;
            now - start >= 0.85
        } else {
            self.since = None;
            self.fill = (self.fill - dt * 5.).max(0.);
            false
        }
    }
}
pub fn confirm_action(ui: &mut Ui, id: Id, action: &str) -> bool {
    let hold = action.starts_with("Delete ") || action == "Clear local data";
    let label = if hold {
        format!("Hold to {}", action.to_lowercase())
    } else {
        action.to_owned()
    };
    let response = ui.add(
        Button::new(RichText::new(label).color(Color32::WHITE))
            .min_size(vec2(108., 36.))
            .fill(ui.visuals().selection.bg_fill),
    );
    if !hold {
        return response.clicked();
    }
    let (now, dt, focused, primary) =
        ui.input(|i| (i.time, i.stable_dt, i.focused, i.pointer.primary_down()));
    let down =
        focused && primary && response.is_pointer_button_down_on() && response.contains_pointer();
    let state = id.with("hold");
    let (done, fill) = ui.data_mut(|d| {
        let h = d.get_temp_mut_or_default::<Hold>(state);
        let done = h.step(now, dt, down);
        (done, h.fill)
    });
    if down || fill > 0. {
        ui.ctx().request_repaint();
        let bar = response.rect.shrink(4.);
        let p = ui.painter();
        p.hline(
            bar.x_range(),
            bar.bottom(),
            (3., Color32::from_white_alpha(55)),
        );
        if !reduced(ui.ctx()) {
            p.hline(
                bar.left()..=bar.left() + bar.width() * fill,
                bar.bottom(),
                (3., Color32::WHITE),
            );
        } else if down {
            p.hline(bar.x_range(), bar.bottom(), (3., Color32::WHITE));
        }
    }
    let keyboard = response.clicked() && !response.clicked_by(PointerButton::Primary);
    response.on_hover_text("Hold for 0.85 seconds, or focus this button and press Enter.");
    done || keyboard
}

pub fn knob(rail: Rect, t: f32) -> Rect {
    let stretch = 4. * t * (1. - t);
    Rect::from_center_size(
        rail.left_center() + vec2(11. + 18. * t, 0.),
        vec2(16. + 6. * stretch, 16. - 2. * stretch),
    )
}

pub fn magnet(ui: &Ui, response: &Response) -> Vec2 {
    if reduced(ui.ctx()) {
        return Vec2::ZERO;
    }
    let target = response.hover_pos().map_or(Vec2::ZERO, |p| {
        ((p - response.rect.center()) * 0.07).clamp(vec2(-3., -1.5), vec2(3., 1.5))
    });
    let axis = |name, value| {
        ui.ctx()
            .animate_value_with_time(response.id.with(name), value, 0.085)
    };
    vec2(axis("lean-x", target.x), axis("lean-y", target.y))
}

pub fn tab(ui: &Ui, r: Rect) {
    let key = ui.id().with("active-pill");
    let origin = ui.max_rect().left();
    let target = r.center().x - origin;
    let previous = ui.data_mut(|d| {
        let prev = d.get_temp::<(f32, bool, f32)>(key);
        let forward = prev.map_or(true, |(x, forward, _)| {
            if (target - x).abs() < 1. {
                forward
            } else {
                x < target
            }
        });
        d.insert_temp(key, (target, forward, ui.max_rect().width()));
        (
            forward,
            prev.is_some_and(|(_, _, w)| (w - ui.max_rect().width()).abs() > 1.),
        )
    });
    let duration = if reduced(ui.ctx()) || previous.1 {
        0.
    } else {
        0.20
    };
    let edge = |tag, x, lead| {
        origin
            + ui.ctx().animate_value_with_time(
                key.with(tag),
                x - origin,
                if lead { duration * 0.65 } else { duration },
            )
    };
    let left = edge("left", r.left(), !previous.0);
    let right = edge("right", r.right(), previous.0);
    let pill = Rect::from_x_y_ranges(left..=right, r.y_range());
    let accent = ui.visuals().hyperlink_color;
    ui.painter()
        .rect_filled(pill, 10., accent.gamma_multiply(0.14));
    ui.painter()
        .hline(pill.x_range().shrink(8.), pill.bottom(), (2., accent));
}

pub fn heart(ui: &Ui, id: Id, c: Pos2, saved: bool, color: Color32) {
    let t = if reduced(ui.ctx()) {
        u8::from(saved) as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(id.with("heart"), saved, 0.34)
    };
    let points: Vec<_> = (0..=40)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 40.;
            c + vec2(
                8. * a.sin().powi(3),
                1. - 0.5
                    * (13. * a.cos() - 5. * (2. * a).cos() - 2. * (3. * a).cos() - (4. * a).cos()),
            )
        })
        .collect();
    let p = ui.painter();
    if t > 0. {
        // Clip each narrow column to the heart outline with a moving waterline.
        for i in 0..16 {
            let x = c.x - 7.5 + i as f32;
            let mut top = c.y + 10.;
            let mut bottom = c.y - 10.;
            for segment in points.windows(2) {
                let (a, b) = (segment[0], segment[1]);
                if (a.x <= x) != (b.x <= x) {
                    let y = a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
                    top = top.min(y);
                    bottom = bottom.max(y);
                }
            }
            let wave = (t * 13. + i as f32 * 0.34).sin() * 7. * t * (1. - t);
            top = top.max(c.y + 10. - 20. * t + wave);
            if top < bottom {
                p.rect_filled(
                    Rect::from_min_max(pos2(x - 0.55, top), pos2(x + 0.55, bottom)),
                    0.,
                    color,
                );
            }
        }
    }
    p.add(Shape::closed_line(points, Stroke::new(1.6_f32, color)));
}

pub fn time_bubble(ui: &Ui, rect: Rect, label: String, dragging: bool) {
    let ctx = ui.ctx();
    let angle = if reduced(ctx) {
        0.
    } else {
        let v = if dragging {
            ui.input(|i| i.pointer.velocity().x)
        } else {
            0.
        };
        ctx.animate_value_with_time(
            ui.id().with("seek-tilt"),
            (v * 0.00009).clamp(-0.105, 0.105),
            0.10,
        )
    };
    let center = rect.center();
    let rot = emath::Rot2::from_angle(angle);
    let mut corners = Vec::with_capacity(20);
    for (i, corner) in [
        vec2(37., 7.),
        vec2(-37., 7.),
        vec2(-37., -7.),
        vec2(37., -7.),
    ]
    .iter()
    .enumerate()
    {
        for j in 0..=4 {
            corners.push(
                center
                    + rot
                        * (*corner
                            + Vec2::angled((i * 4 + j) as f32 * std::f32::consts::PI / 8.) * 7.),
            );
        }
    }
    let p = ui.painter();
    p.add(Shape::convex_polygon(
        corners,
        Color32::from_black_alpha(230),
        Stroke::NONE,
    ));
    let text = p.layout_no_wrap(label, FontId::monospace(14.), Color32::WHITE);
    p.add(
        epaint::TextShape::new(center - rot * (text.size() * 0.5), text, Color32::WHITE)
            .with_angle(angle),
    );
}

pub fn install(ui: &mut Ui, busy: bool) -> bool {
    let id = ui.next_auto_id().with("install");
    let t = if reduced(ui.ctx()) {
        u8::from(busy) as f32
    } else {
        ui.ctx().animate_bool_with_time(id, busy, 0.15)
    };
    if !busy && t == 0. {
        return ui
            .add(crate::controls::action("Install manifest"))
            .clicked();
    }
    let (r, response) = ui.allocate_exact_size(
        vec2(
            ui.painter()
                .layout_no_wrap(
                    "Install manifest".into(),
                    FontId::proportional(15.),
                    Color32::WHITE,
                )
                .size()
                .x
                + 53.,
            34.,
        ),
        Sense::hover(),
    );
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::ProgressIndicator, true, "Installing manifest")
    });
    let p = ui.painter();
    let bar = r.shrink2(vec2(0., t * 4.));
    p.rect_filled(bar, 7., ui.visuals().selection.bg_fill);
    if !reduced(ui.ctx()) {
        let x = ui.input(|i| (i.time * 3.8).sin() as f32 * 0.5 + 0.5);
        let w = bar.width() * 0.32;
        let start = bar.left() + x * (bar.width() - w);
        p.rect_filled(
            Rect::from_min_size(pos2(start, bar.top()), vec2(w, bar.height())),
            7.,
            Color32::from_white_alpha((54. * t) as u8),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(32));
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        if busy {
            "Installing…"
        } else {
            "Install manifest"
        },
        FontId::proportional(15.),
        Color32::WHITE,
    );
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_hold_never_counts_toward_confirmation() {
        let mut h = Hold::default();
        assert!(!h.step(0., 0., true));
        assert!(!h.step(0.8, 0.01, true));
        let peak = h.fill;
        assert!(!h.step(0.81, 0.01, false));
        assert!(h.fill < peak && h.fill > 0.);
        assert!(!h.step(0.9, 0.09, true));
        assert_eq!(h.fill, 0.);
        assert!(!h.step(1.7, 0.01, true));
        assert!(h.step(1.76, 0.01, true));
    }
    #[test]
    fn knob_stays_in_rail_and_lands_round() {
        let rail = Rect::from_min_size(Pos2::ZERO, vec2(40., 22.));
        for i in 0..=100 {
            let k = knob(rail, i as f32 / 100.);
            assert!(rail.contains_rect(k));
            if i == 0 || i == 100 {
                assert_eq!(k.width(), k.height());
            } else {
                assert!(k.width() > k.height());
            }
        }
    }
}
pub fn clear_hold(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.remove::<Hold>(id.with("hold")));
}
