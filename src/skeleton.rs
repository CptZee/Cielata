//! Static placeholders keep loading screens inexpensive during scrolling.
use eframe::egui::*;
fn tint(ui: &Ui) -> Color32 {
    ui.visuals()
        .window_fill
        .lerp_to_gamma(ui.visuals().hyperlink_color, 0.12)
}
pub fn tile(ui: &Ui, r: Rect) {
    if ui.is_rect_visible(r) {
        ui.painter().rect_filled(r, 7., tint(ui));
    }
}
// A single moving highlight uncovers freshly uploaded art. Cached images stay still.
pub fn reveal(ui: &Ui, r: Rect, t: f32) {
    let x = r.left() + (r.width() + 36.) * t;
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    if x < r.right() {
        painter.rect_filled(Rect::from_min_max(pos2(x, r.top()), r.max), 5., tint(ui));
    }
    for i in 0..9 {
        let fraction = i as f32 / 9.;
        let strip =
            Rect::from_min_size(pos2(x - 4. * (i + 1) as f32, r.top()), vec2(4., r.height()));
        painter.rect_filled(strip, 0., tint(ui).gamma_multiply(1. - fraction));
        painter.rect_filled(
            strip,
            0.,
            Color32::from_white_alpha((32. * (1. - fraction)) as u8),
        );
    }
    ui.ctx().request_repaint();
}
fn block(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width().max(1.), h), Sense::hover())
        .0
}
fn line(ui: &Ui, r: Rect, y: f32, width: f32, h: f32) {
    tile(
        ui,
        Rect::from_min_size(r.min + vec2(0., y), vec2(r.width() * width, h)),
    );
}
pub fn inline(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(
        vec2(ui.available_width().clamp(1., 52.), 10.),
        Sense::hover(),
    );
    tile(ui, r);
}
pub fn text(ui: &mut Ui) {
    let r = block(ui, 46.);
    line(ui, r, 4., 0.72, 12.);
    line(ui, r, 27., 0.46, 10.);
}
pub fn banner(ui: &mut Ui) {
    let h = (ui.available_width() * 0.5625)
        .clamp(
            210.,
            (ui.ctx().screen_rect().height() * 0.56).clamp(255., 650.),
        )
        .max(370.);
    let r = block(ui, h);
    ui.painter().rect_filled(r, 10., ui.visuals().window_fill);
    let r = r.shrink(34.);
    let y = r.height() * 0.32;
    for (dy, w, h) in [
        (0., 0.12, 11.),
        (32., 0.46, 38.),
        (90., 0.25, 13.),
        (126., 0.55, 12.),
        (149., 0.43, 12.),
        (184., 0.18, 36.),
    ] {
        line(ui, r, y + dy, w, h);
    }
}
pub fn shelf(ui: &mut Ui, wide: bool) {
    let head = block(ui, 36.);
    if wide && head.width() > 400. {
        for x in [18., 68.] {
            ui.painter()
                .circle_filled(head.right_center() - vec2(x, 0.), 17., tint(ui));
        }
    }
    line(ui, head, 8., (176. / head.width()).min(0.7), 18.);
    let width = ui.available_width();
    let count = crate::design::columns(width, wide).0.max(1);
    let w = ((width - 14. * (count - 1) as f32) / count as f32).max(1.);
    let h = if wide { w * 0.5625 } else { w * 1.5 };
    let row = block(ui, h + 7. + ui.text_style_height(&TextStyle::Body).ceil());
    ui.add_space(12.);
    for i in 0..count {
        let r = Rect::from_min_size(row.min + vec2(i as f32 * (w + 14.), 0.), vec2(w, h));
        tile(ui, r);
        line(ui, r, h + 9., 0.68, 12.);
    }
}
pub fn cards(ui: &mut Ui, n: usize) {
    for _ in 0..n {
        let r = block(ui, 116.);
        if !ui.is_rect_visible(r) {
            continue;
        }
        ui.painter().rect_filled(r, 12., ui.visuals().window_fill);
        let mut inner = r.shrink(12.);
        let w = (if r.width() > 450. { 140_f32 } else { 94_f32 }).min(inner.width() * 0.48);
        tile(ui, Rect::from_min_size(inner.min, vec2(w, inner.height())));
        inner.min.x += w + 12.;
        line(ui, inner, 6., 0.48, 11.);
        line(ui, inner, 34., 0.93, 15.);
        line(ui, inner, 61., 0.72, 13.);
    }
}
pub fn news(ui: &mut Ui, n: usize) {
    ui.columns(n, |cols| {
        for col in cols {
            cards(col, 2)
        }
    });
}
pub fn sources(ui: &mut Ui) {
    for _ in 0..3 {
        let r = block(ui, 150.);
        ui.painter().rect_filled(r, 10., ui.visuals().window_fill);
        let inner = r.shrink(16.);
        for (y, w, h) in [
            (0., 0.33, 14.),
            (30., 0.96, 12.),
            (54., 0.58, 11.),
            (85., 0.48, 32.),
        ] {
            line(ui, inner, y, w, h);
        }
    }
}

pub fn discovery_card(ui: &mut Ui, w: f32) {
    let r = ui.allocate_exact_size(vec2(w, 128.), Sense::hover()).0;
    ui.painter().rect_filled(r, 12., ui.visuals().window_fill);
    let mut b = r.shrink(10.);
    let image = b.width().min(144.) * 0.5;
    tile(ui, Rect::from_min_size(b.min, vec2(image, 108.)));
    b.min.x += image + 14.;
    line(ui, b, 6., 0.36, 12.);
    line(ui, b, 32., 0.76, 17.);
    line(ui, b, 91., 0.28, 11.);
}
pub fn compact(ui: &mut Ui, n: usize) {
    for _ in 0..n {
        let r = block(ui, 78.);
        ui.painter().rect_filled(r, 8., ui.visuals().window_fill);
        let mut b = r.shrink(6.);
        let w = 116_f32.min(b.width() * 0.44);
        tile(ui, Rect::from_min_size(b.min, vec2(w, 66.)));
        b.min.x += w + 12.;
        line(ui, b, 9., 0.72, 15.);
        line(ui, b, 38., 0.42, 11.);
    }
}
pub fn episodes(ui: &mut Ui) {
    ui.add_space(8.);
    ui.heading("Episodes");
    let row = block(ui, 34.);
    for i in 0..((row.width() / 58.) as usize).min(8) {
        tile(
            ui,
            Rect::from_min_size(row.min + vec2(58. * i as f32, 0.), vec2(48., 34.)),
        );
    }
    let info = block(ui, 53.);
    line(ui, info, 0., 0.21, 13.);
    line(ui, info, 22., 0.38, 31.);
    let n = ((ui.available_width() + 10.) / 360.).floor().clamp(1., 3.) as usize;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 10.;
        ui.columns(n, |cols| {
            for col in cols {
                compact(col, 3)
            }
        });
    });
}
pub fn forum(ui: &mut Ui, sidebar: bool) {
    let w = ui.available_width();
    let feed = |ui: &mut Ui| {
        for _ in 0..2 {
            let r = block(ui, 176.);
            ui.painter().rect_filled(r, 12., ui.visuals().window_fill);
            let b = r.shrink(16.);
            tile(ui, Rect::from_min_size(b.min, vec2(28., 36.)));
            line(
                ui,
                Rect::from_min_max(b.min + vec2(42., 0.), b.max),
                10.,
                0.5,
                13.,
            );
            line(ui, b, 48., 0.65, 19.);
            line(ui, b, 79., 0.91, 13.);
            for i in 0..((b.width() / 110.) as usize).min(4) {
                tile(
                    ui,
                    Rect::from_min_size(b.min + vec2(i as f32 * 110., 111.), vec2(98., 32.)),
                );
            }
        }
    };
    if sidebar && w > 820. {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w - 280.);
                feed(ui);
            });
            ui.vertical(|ui| {
                ui.set_width(250.);
                compact(ui, 4);
            });
        });
    } else {
        feed(ui);
    }
}

#[test]
fn responsive_loading_layouts() {
    for width in [360., 760., 960., 1366., 1920.] {
        let ctx = Context::default();
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 3000.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let mut art = crate::posters::Posters::default();
                    let pair = [&serde_json::Value::Null, &serde_json::Value::Null];
                    let title = serde_json::json!({"id":"tt1","name":"Title"});
                    let mut measure = |items: &[&serde_json::Value]| {
                        let y = ui.next_widget_position().y;
                        crate::design::discovery_row(
                            ui,
                            &mut art,
                            std::slice::from_ref(&&title),
                            items,
                            &mut false,
                        );
                        ui.next_widget_position().y - y
                    };
                    assert_eq!(measure(&pair), measure(&[&title, &title]));
                    episodes(ui);
                    forum(ui, true);
                    shelf(ui, true);
                    assert!(
                        ui.min_rect().right() <= width + 1.,
                        "{width} {:?}",
                        ui.min_rect()
                    );
                });
            },
        );
    }
}
