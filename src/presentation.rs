//! Shared layout, page motion and interaction feedback for the native app.
use eframe::egui::*;
use std::time::Duration;

pub fn surface(ui: &Ui) -> Frame {
    Frame::NONE
        .fill(ui.visuals().window_fill)
        .corner_radius(12.)
        .inner_margin(16)
}
pub fn margin(ui: &Ui) -> i8 {
    gutter(ui.available_width())
}
pub fn gutter(width: f32) -> i8 {
    match width as i32 {
        ..=539 => 12,
        540..=999 => 20,
        _ => 32,
    }
}
pub fn state(ui: &mut Ui, title: &str, detail: &str) {
    surface(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).strong().size(17.));
        ui.add(Label::new(RichText::new(detail).line_height(Some(21.))).wrap());
    });
}
pub fn reduced(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(Id::new("reduce-motion"))
            .unwrap_or(false)
    })
}
pub fn set_motion(ctx: &Context, reduce: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("reduce-motion"), reduce));
}
fn fraction(ctx: &Context, key: Id) -> f32 {
    let now = ctx.input(|i| i.time);
    let start = ctx.data_mut(|d| {
        let id = Id::new("page-motion");
        let last = d.get_temp::<(Id, f64)>(id);
        let start = match last {
            Some((k, t)) if k == key => t,
            Some(_) => now,
            None => now - 1.,
        };
        d.insert_temp(id, (key, start));
        start
    });
    if reduced(ctx) {
        return 1.;
    }
    let t = ((now - start) / 0.16).clamp(0., 1.) as f32;
    if t < 1. {
        ctx.request_repaint();
    }
    1. - (1. - t).powi(3)
}
pub fn page(ui: &mut Ui, key: impl std::hash::Hash) {
    let t = fraction(ui.ctx(), Id::new(key));
    if t < 1. {
        ui.set_opacity(0.62 + 0.38 * t);
        ui.add_space(7. * (1. - t));
    }
}
#[derive(Clone)]
struct Toast {
    message: String,
    until: f64,
}
fn toast_id() -> Id {
    Id::new("cielata-notice")
}
pub fn notify(ctx: &Context, message: impl Into<String>) {
    let until = ctx.input(|i| i.time) + 7.;
    let message = message.into();
    ctx.data_mut(|d| d.insert_temp(toast_id(), Toast { message, until }));
    ctx.request_repaint();
}
pub fn clear(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Toast>(toast_id()));
}
pub fn notifications(ctx: &Context) {
    let Some(mut toast) = ctx.data(|d| d.get_temp::<Toast>(toast_id())) else {
        return;
    };
    let now = ctx.input(|i| i.time);
    if ctx.memory(|m| m.top_modal_layer().is_some()) {
        return;
    }
    if now >= toast.until {
        clear(ctx);
        return;
    }
    let width = (ctx.screen_rect().width() - 64.).clamp(120., 348.);
    let pos = ctx
        .data(|d| d.get_temp::<f32>(Id::new("notice-top")))
        .unwrap_or(46.);
    let mut close = false;
    let panel = Area::new(toast_id().with("panel"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, vec2(-16., pos + 10.))
        .movable(false)
        .fade_in(!reduced(ctx))
        .show(ctx, |ui| {
            surface(ui)
                .stroke(Stroke::new(1_f32, ui.visuals().hyperlink_color))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            ui.visuals().hyperlink_color,
                            RichText::new("Cielata").strong(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            close = ui.button("Dismiss").clicked();
                        });
                    });
                    ui.add(Label::new(RichText::new(&toast.message).line_height(Some(21.))).wrap());
                });
        });
    if close {
        clear(ctx);
        return;
    }
    if panel.response.contains_pointer() {
        toast.until = now + 7.;
        ctx.data_mut(|d| d.insert_temp(toast_id(), toast.clone()));
    }
    ctx.request_repaint_after(Duration::from_secs_f64(toast.until - now));
}

// The owner must render the same action every frame. Scope the decision to the target.
pub fn confirm(
    ui: &Ui,
    key: impl std::hash::Hash,
    clicked: bool,
    heading: &str,
    detail: &str,
    action: &str,
) -> bool {
    let ctx = ui.ctx();
    let id = ui.id().with(("confirm", key));
    let frame = ctx.cumulative_pass_nr();
    let active = ctx
        .data(|d| d.get_temp::<u64>(id))
        .is_some_and(|last| frame.saturating_sub(last) <= 1);
    if !clicked && !active {
        return false;
    }
    if clicked {
        crate::motion::clear_hold(ctx, id);
    }
    ctx.data_mut(|d| d.insert_temp(id, frame));
    let mut cancel = false;
    let mut accept = false;
    let result = Modal::new(id)
        .frame(surface(ui).inner_margin(22))
        .show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 78.).clamp(175., 410.));
            ui.spacing_mut().item_spacing.y = 12.;
            ui.label(RichText::new(heading).size(21.).strong());
            ui.add(Label::new(RichText::new(detail).line_height(Some(22.))).wrap());
            ui.horizontal_wrapped(|ui| {
                let back = ui.add(Button::new("Cancel").min_size(vec2(94., 36.)));
                if clicked {
                    back.request_focus();
                }
                cancel = back.clicked();
                accept = crate::motion::confirm_action(ui, id, action);
            });
        });
    let dismissed = cancel || result.should_close();
    if accept || dismissed {
        ctx.data_mut(|d| d.remove::<u64>(id));
    }
    accept && !dismissed && !clicked
}

pub fn modal(ctx: &Context) -> bool {
    ctx.memory(|m| m.top_modal_layer().is_some())
}

pub fn accessibility(ctx: &Context, theme: crate::controls::Theme, contrast: bool, reduce: bool) {
    set_motion(ctx, reduce);
    let key = Id::new("access-style");
    let changed = ctx.data_mut(|d| {
        let next = (contrast, reduce);
        if d.get_temp::<(bool, bool)>(key) == Some(next) {
            return false;
        }
        d.insert_temp(key, next);
        true
    });
    if changed {
        theme.apply(ctx);
    }
}
pub fn contrast(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<(bool, bool)>(Id::new("access-style"))
            .is_some_and(|v| v.0)
    })
}
pub fn access_settings(ui: &mut Ui, p: &mut crate::playback::Playback) {
    use crate::player::panel::switch;
    crate::title::section(ui, "Accessibility", |ui| {
        if switch(ui, "Larger text and controls", &mut p.large_text)
            | switch(ui, "High contrast", &mut p.high_contrast)
            | switch(ui, "Reduce motion", &mut p.reduce_motion)
        {
            ui.ctx().request_repaint();
        }
        ui.weak("Larger text scales the interface by 20%. TV mode uses 25% instead. Reduce motion turns off page transitions and preview animations.");
        ui.horizontal_wrapped(|ui| {
            ui.label("Keyboard shortcuts");
            if ui.button("Show guide  ·  F1").clicked() {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::new("keyboard-guide"), true));
                ui.ctx().request_repaint();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(time: f64, width: f32, events: Vec<Event>) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 560.))),
            time: Some(time),
            events,
            ..Default::default()
        }
    }
    #[test]
    fn routing_motion_is_bounded_and_optional() {
        let ctx = Context::default();
        let frame = |t, name, reduce| {
            let mut opacity = 0.;
            let _ = ctx.run(input(t, 600., vec![]), |ctx| {
                set_motion(ctx, reduce);
                opacity = fraction(ctx, Id::new(name));
            });
            opacity
        };
        assert_eq!(frame(0., "home", false), 1.);
        assert_eq!(frame(1., "profile", false), 0.);
        assert!(frame(1.08, "profile", false) > 0.5);
        assert_eq!(frame(2., "profile", false), 1.);
        assert_eq!(frame(3., "news", true), 1.);
    }
    #[test]
    fn toast_is_transient_and_never_changes_layout() {
        let ctx = Context::default();
        for t in [0., 1., 9.] {
            let _ = ctx.run(input(t, 432., vec![]), |ctx| {
                if t == 0. {
                    notify(ctx, "Test");
                }
                let available = ctx.available_rect();
                notifications(ctx);
                assert_eq!(ctx.available_rect(), available);
                assert_eq!(
                    ctx.data(|d| d.get_temp::<Toast>(toast_id()).is_some()),
                    t < 7.
                );
            });
        }
    }
    #[test]
    fn settings_fit_at_supported_scales() {
        for width in [408., 432., 540., 720., 1024., 1366., 1920.] {
            let ctx = Context::default();
            ctx.style_mut(crate::design::theme);
            let mut p = Playback::default();
            let _=ctx.run(input(1.,width,vec![]),|ctx|{
 CentralPanel::default().show(ctx,|ui|{
 Frame::NONE.inner_margin(margin(ui)).show(ui,|ui|{
 access_settings(ui,&mut p);
 state(ui,"No results","Try a different search.");
 crate::player::panel::switch(ui,"A long label that should wrap before it reaches the end of its row and the switch",&mut p.tv_mode);
 });
 assert!(ui.min_rect().right()<=width+1.,"{width} {:?}",ui.min_rect());
 });
 });
        }
    }
    use crate::playback::Playback;
    #[test]
    fn accessible_preferences_are_backward_compatible() {
        let mut p: Playback = serde_json::from_str("{}").unwrap();
        assert!(!p.large_text && !p.high_contrast && !p.reduce_motion);
        p.large_text = true;
        p.high_contrast = true;
        p.reduce_motion = true;
        let saved: Playback = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert!(saved.large_text && saved.high_contrast && saved.reduce_motion);
    }
    #[test]
    fn theme_contrast_is_reversible() {
        use crate::controls::Theme::*;
        for theme in [MidnightPurple, CinemaRed, OceanBlue, Emerald] {
            let ctx = Context::default();
            ctx.style_mut(crate::design::theme);
            accessibility(&ctx, theme, false, false);
            let base = ctx.style().visuals.panel_fill;
            accessibility(&ctx, theme, true, true);
            let style = ctx.style();
            assert_eq!(style.visuals.panel_fill, Color32::BLACK);
            assert_eq!(style.visuals.text_color(), Color32::WHITE);
            assert_eq!(style.animation_time, 0.);
            accessibility(&ctx, theme, false, false);
            assert_eq!(ctx.style().visuals.panel_fill, base);
            assert!(ctx.style().animation_time > 0.);
        }
    }
    #[test]
    fn confirmation_requires_an_explicit_second_click() {
        let ctx = Context::default();
        let mut t = 0.;
        let mut frame = |open: bool, events| {
            t += 0.1;
            let mut accepted = false;
            let out = ctx.run(input(t, 540., events), |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    accepted = confirm(ui, "id", open, "Remove?", "Test item", "Remove");
                });
            });
            (
                accepted,
                out.shapes.into_iter().find_map(|s| match s.shape {
                    Shape::Text(v) if v.galley.text() == "Remove" => {
                        Some(v.pos + v.galley.size() / 2.)
                    }
                    _ => None,
                }),
            )
        };
        assert!(!frame(true, vec![]).0);
        frame(false, vec![]);
        let pos = frame(false, vec![]).1.unwrap();
        let event = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(false, vec![Event::PointerMoved(pos)]);
        assert!(!frame(false, vec![event(true)]).0);
        assert!(frame(false, vec![event(false)]).0);
        assert!(!frame(false, vec![]).0);
    }
}
