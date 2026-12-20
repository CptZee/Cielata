use super::{Cmd, clock};
use crate::presentation::reduced;
use eframe::egui::*;

fn cue(ctx: &Context, label: String) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(Id::new("player-feedback"), (now, label)));
    ctx.request_repaint();
}

pub(super) fn action(ctx: &Context, cmd: &Cmd) {
    match cmd {
        Cmd::Jump(delta) => cue(ctx, format!("{delta:+.0} s")),
        Cmd::Volume(v) => cue(ctx, format!("Volume {v:.0}%")),
        _ => {}
    }
}

pub(super) fn feedback(ui: &Ui, rect: Rect, paused: bool, muted: bool, show: bool) {
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data_mut(|d| {
        let key = Id::new("playback-state");
        let last = d.get_temp::<(u64, bool, bool)>(key);
        d.insert_temp(key, (pass, paused, muted));
        last
    });
    let key = Id::new("player-feedback");
    if !show || rect.height() < 260. || last.is_none_or(|v| pass.saturating_sub(v.0) > 1) {
        ctx.data_mut(|d| d.remove::<(f64, String)>(key));
        return;
    }
    if let Some((_, p, m)) = last {
        if m != muted {
            cue(ctx, if muted { "Muted" } else { "Sound on" }.into());
        } else if p != paused {
            cue(ctx, if paused { "Paused" } else { "Playing" }.into());
        }
    }
    let Some((start, label)) = ctx.data(|d| d.get_temp::<(f64, String)>(key)) else {
        return;
    };
    let age = ctx.input(|i| i.time) - start;
    if age >= 0.72 {
        return;
    }
    let still = reduced(ctx);
    let fade = if still {
        1.
    } else {
        ((0.72 - age) / 0.18).clamp(0., 1.) as f32
    };
    let lift = if still {
        0.
    } else {
        6. * (1. - (age as f32 / 0.13).clamp(0., 1.)).powi(3)
    };
    let center = pos2(rect.center().x, rect.top() + 71. + lift * 0.4);
    let mut p = ui.painter().clone();
    p.set_opacity(fade);
    p.rect_filled(
        Rect::from_center_size(center, vec2(134., 24.)),
        18.,
        Color32::from_black_alpha(221),
    );
    p.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(16.),
        Color32::WHITE,
    );
    ctx.request_repaint_after(if still {
        std::time::Duration::from_secs_f64(0.72 - age)
    } else {
        std::time::Duration::from_millis(16)
    });
}

fn duration_label(duration: f64, pos: f64, remaining: bool) -> String {
    if duration <= 0. {
        "--:--".into()
    } else if remaining {
        format!("-{}", clock((duration - pos).clamp(0., duration)))
    } else {
        clock(duration)
    }
}

pub(super) fn duration(ui: &Ui, center: Pos2, total: f64, pos: f64) -> String {
    let id = ui.id().with("remaining-time");
    let mut remaining = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if total > 0. {
        let hint = if remaining {
            "Show total duration"
        } else {
            "Show time remaining"
        };
        let r = ui
            .interact(
                Rect::from_center_size(center, vec2(82., 32.)),
                id,
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(hint);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hint));
        crate::controls::feedback(ui, &r, r.rect, 8.);
        if r.clicked() {
            remaining = !remaining;
            ui.data_mut(|d| d.insert_temp(id, remaining));
        }
    }
    duration_label(total, pos, remaining)
}

pub(super) fn entrance(ctx: &Context, id: Id) -> f32 {
    if reduced(ctx) {
        return 1.;
    }
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let start = ctx.data_mut(|d| {
        let start = d
            .get_temp::<(u64, f64)>(id)
            .filter(|v| pass.saturating_sub(v.0) <= 1)
            .map_or(now, |v| v.1);
        d.insert_temp(id, (pass, start));
        start
    });
    let t = ((now - start) / 0.17).clamp(0., 1.) as f32;
    if t < 1. {
        ctx.request_repaint();
    }
    1. - (1. - t).powi(3)
}

#[test]
fn panel_reopens_and_respects_reduced_motion() {
    let ctx = Context::default();
    let frame = |time: f64, open: bool| {
        let mut t = None;
        let _ = ctx.run(
            RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                if open {
                    t = Some(entrance(ctx, Id::new("panel-test")));
                }
            },
        );
        t
    };
    assert_eq!(frame(0., true), Some(0.));
    assert_eq!(frame(0.2, true), Some(1.));
    frame(0.3, false);
    assert_eq!(frame(0.4, true), Some(0.));
    crate::presentation::set_motion(&ctx, true);
    assert_eq!(frame(0.41, true), Some(1.));
}
#[test]
fn remaining_time_clamps_at_both_edges() {
    assert_eq!(duration_label(0., 0., true), "--:--");
    assert_eq!(duration_label(90., 30., true), "-00:01:00");
    assert_eq!(duration_label(90., 91., true), "-00:00:00");
    assert_eq!(duration_label(90., -2., true), "-00:01:30");
    assert_eq!(duration_label(90., 30., false), "00:01:30");
}
