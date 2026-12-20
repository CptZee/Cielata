use eframe::egui::{self, ViewportCommand as Command, *};

fn maximized(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

fn edges(rect: Rect, pos: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    use ResizeDirection::*;
    let x = (pos.x - rect.left()).min(rect.right() - pos.x);
    let y = (pos.y - rect.top()).min(rect.bottom() - pos.y);
    if !rect.contains(pos) || x.min(y) > 5. {
        return None;
    }
    let left = pos.x < rect.center().x;
    let top = pos.y < rect.center().y;
    Some(if x <= 13. && y <= 13. {
        match (left, top) {
            (true, true) => (NorthWest, CursorIcon::ResizeNwSe),
            (false, false) => (SouthEast, CursorIcon::ResizeNwSe),
            (true, false) => (SouthWest, CursorIcon::ResizeNeSw),
            (false, true) => (NorthEast, CursorIcon::ResizeNeSw),
        }
    } else if x < y {
        (if left { West } else { East }, CursorIcon::ResizeHorizontal)
    } else {
        (if top { North } else { South }, CursorIcon::ResizeVertical)
    })
}
pub fn resize_edges(ctx: &Context) {
    if maximized(ctx) {
        return;
    }
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    if let Some((direction, cursor)) = edges(ctx.screen_rect(), pos) {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(Command::BeginResize(direction));
        }
    }
}

pub fn buttons(ui: &mut Ui, rect: Rect) {
    let max = maximized(ui.ctx());
    let w = rect.width() / 3.;
    for (i, label) in [
        "Minimize",
        if max { "Restore window" } else { "Maximize" },
        "Close Cielata",
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::from_min_size(rect.min + vec2(w * i as f32, 0.), vec2(w, rect.height()));
        let response = ui.interact(r, ui.id().with(label), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        let p = ui.painter();
        let hover = response.hovered() || response.has_focus();
        if hover {
            p.rect_filled(
                r.shrink(2.),
                6.,
                if i == 2 {
                    Color32::from_rgb(196, 42, 72)
                } else {
                    ui.visuals().selection.bg_fill
                },
            );
        }
        let c = r.center();
        let stroke = Stroke::new(
            1.5_f32,
            if hover {
                Color32::WHITE
            } else {
                Color32::from_gray(222)
            },
        );
        match i {
            0 => {
                p.line_segment([c - vec2(6., 0.), c + vec2(6., 0.)], stroke);
            }
            1 if max => {
                p.rect_stroke(
                    Rect::from_center_size(c + vec2(-1.5, 1.5), Vec2::splat(9.)),
                    1.,
                    stroke,
                    StrokeKind::Middle,
                );
                p.add(Shape::line(
                    vec![
                        c + vec2(-3., -4.),
                        c + vec2(-3., -6.),
                        c + vec2(6., -6.),
                        c + vec2(6., 3.),
                        c + vec2(4., 3.),
                    ],
                    stroke,
                ));
            }
            1 => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::splat(11.)),
                    2.,
                    stroke,
                    StrokeKind::Middle,
                );
            }
            _ => {
                for d in [vec2(5., 5.), vec2(5., -5.)] {
                    p.line_segment([c - d, c + d], stroke);
                }
            }
        }
        if response.on_hover_text(label).clicked() {
            ui.ctx().send_viewport_cmd(match i {
                0 => Command::Minimized(true),
                1 => Command::Maximized(!max),
                _ => Command::Close,
            });
        }
    }
}

pub fn title_bar(ctx: &Context) {
    TopBottomPanel::top("custom_title")
        .exact_height(36.)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(ctx.style().visuals.extreme_bg_color))
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            let controls =
                Rect::from_min_max(bar.right_top() + vec2(-140., 5.), bar.max - vec2(5., 0.));
            buttons(ui, controls);
            let drag = Rect::from_min_max(bar.min + vec2(5., 5.), controls.left_bottom());
            let r = ui.interact(drag, ui.id().with("move"), Sense::click_and_drag());
            if r.double_clicked() {
                ctx.send_viewport_cmd(Command::Maximized(!maximized(ctx)));
            } else if r.drag_started_by(PointerButton::Primary) {
                ctx.send_viewport_cmd(Command::StartDrag);
            }
            let p = ui.painter();
            let center = drag.left_center() + vec2(15., 0.);
            Image::new(&crate::design::logo(ui))
                .paint_at(ui, Rect::from_center_size(center, Vec2::splat(20.)));
            p.text(
                center + vec2(14., 0.),
                Align2::LEFT_CENTER,
                "Cielata",
                FontId::proportional(14.),
                ui.visuals().text_color(),
            );
        });
}

#[test]
fn custom_controls_send_window_commands() {
    for (x, expected) in [
        (682., Command::Minimized(true)),
        (727., Command::Maximized(true)),
        (772., Command::Close),
    ] {
        let ctx = Context::default();
        let pos = pos2(x, 20.);
        let frame = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    events,
                    ..Default::default()
                },
                title_bar,
            )
        };
        frame(vec![Event::PointerMoved(pos)]);
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        frame(vec![button(true)]);
        let out = frame(vec![button(false)]);
        assert!(
            out.viewport_output[&ViewportId::ROOT]
                .commands
                .contains(&expected),
            "{expected:?}"
        );
    }
}
#[test]
fn resize_handles_leave_content_free() {
    let r = Rect::from_min_size(Pos2::ZERO, vec2(360., 224.));
    assert!(edges(r, r.center()).is_none());
    for (p, d) in [
        (r.left_top(), ResizeDirection::NorthWest),
        (r.right_bottom(), ResizeDirection::SouthEast),
        (r.left_center(), ResizeDirection::West),
        (r.center_bottom(), ResizeDirection::South),
    ] {
        assert_eq!(edges(r, p).unwrap().0, d);
    }
}
