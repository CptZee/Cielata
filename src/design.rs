use super::{field, posters::Posters};
use eframe::egui::{self, *};
use serde_json::Value;

pub fn theme(style: &mut Style) {
    style.visuals = Visuals::dark();
    style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(218);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(15.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(15.));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(24.));
    style.spacing.item_spacing = vec2(14., 9.);
    style.spacing.button_padding = vec2(15., 8.);
    style.visuals.interact_cursor = Some(CursorIcon::PointingHand);
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(9);
    }
}
pub fn app_icon() -> IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/cielata.png"))
        .expect("Cielata icon")
}
pub fn brand(ui: &mut Ui) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(141., 36.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Cielata Home"));
    let r = crate::controls::feedback(ui, &response, r, 6.);
    let logo = logo(ui);
    Image::new(&logo).paint_at(
        ui,
        Rect::from_center_size(r.left_center() + vec2(15., 0.), vec2(31., 31.)),
    );
    ui.painter().text(
        r.left_center() + vec2(38., 0.),
        Align2::LEFT_CENTER,
        "CIELATA",
        FontId::proportional(24.),
        Color32::WHITE,
    );
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
pub(crate) fn themed_icon(accent: Option<Color32>) -> IconData {
    let mut icon = app_icon();
    if let Some(color) = accent {
        let hue = ecolor::Hsva::from(color).h;
        for px in icon.rgba.chunks_exact_mut(4) {
            let mut hsv = ecolor::Hsva::from(Color32::from_rgb(px[0], px[1], px[2]));
            hsv.h = hue;
            px[..3].copy_from_slice(&Color32::from(hsv).to_array()[..3]);
        }
    }
    icon
}
pub fn install_icon(ctx: &Context, accent: Option<Color32>) {
    let icon = themed_icon(accent);
    let img =
        ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let texture = ctx.load_texture("Cielata", img, TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(Id::new("cielata-logo"), texture));
    ctx.send_viewport_cmd(ViewportCommand::Icon(Some(std::sync::Arc::new(icon))));
}
#[test]
fn icon_preserves_alpha() {
    let base = themed_icon(None);
    assert_eq!(base.rgba, app_icon().rgba);
    for color in [Color32::RED, Color32::BLUE, Color32::GREEN] {
        let icon = themed_icon(Some(color));
        assert_ne!(base.rgba, icon.rgba);
        assert!(
            base.rgba
                .iter()
                .skip(3)
                .step_by(4)
                .eq(icon.rgba.iter().skip(3).step_by(4))
        );
    }
}
pub fn logo(ui: &Ui) -> TextureHandle {
    let logo = ui
        .ctx()
        .data_mut(|data| data.get_temp::<TextureHandle>(Id::new("cielata-logo")));
    logo.unwrap_or_else(|| {
        let icon = app_icon();
        let img = ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        let texture = ui
            .ctx()
            .load_texture("Cielata", img, TextureOptions::LINEAR);
        ui.ctx()
            .data_mut(|data| data.insert_temp(Id::new("cielata-logo"), texture.clone()));
        texture
    })
}
fn shade_banner(ui: &Ui, r: Rect, narrow: bool, tint: Color32) {
    let mut mesh = Mesh::default();
    for (i, (fraction, alpha)) in [
        (0., 240),
        (0.32, 226),
        (0.57, if narrow { 198 } else { 150 }),
        (1., if narrow { 92 } else { 10 }),
    ]
    .into_iter()
    .enumerate()
    {
        for y in [0., 1.] {
            mesh.colored_vertex(
                r.lerp_inside(vec2(fraction, y)),
                Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), alpha),
            );
        }
        if i > 0 {
            let n = i as u32 * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n + 1, n);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}
pub fn feature(
    ui: &mut Ui,
    art: &mut Posters,
    m: &Value,
    slide: Option<&mut usize>,
    total: usize,
) -> bool {
    let width = ui.available_width();
    let featured = slide.is_some();
    let narrow = width < 680.;
    let media_height = (width * 0.5625).clamp(
        210.,
        if featured {
            (ui.ctx().screen_rect().height() * 0.56).clamp(255., 650.)
        } else {
            330.
        },
    );
    let height = if featured {
        media_height.max(370.)
    } else if narrow {
        media_height + 320.
    } else {
        (width * 0.34).clamp(370., 490.)
    };
    let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if art.menu.is_none()
        && art.mini.is_none()
        && ui.rect_contains_pointer(r)
        && ui.input(|i| i.pointer.secondary_clicked())
    {
        crate::library::CardMenu::open(
            art,
            ui.input(|i| i.pointer.interact_pos()).unwrap_or(r.center()),
            m,
            None,
        );
    }
    let mut bg = r;
    if !featured && narrow {
        bg.max.y = r.top() + media_height;
    } else if !featured {
        bg.min.x = r.left() + width * 0.43;
    }
    let artwork = format!("banner:{}", field(m, "background"));
    art.paint(ui, &artwork, bg);
    let quality = if art.low_data {
        crate::preview::Quality::Poster
    } else {
        crate::preview::Quality::Banner
    };
    let scrolling = art.scrolling;
    if !featured && !scrolling && (ui.rect_contains_pointer(r) || art.preview.over_child(ui, bg)) {
        art.preview.show(ui, bg, m, quality);
    }
    let mut body = r.shrink2(vec2(18., 16.));
    if featured {
        let fade = ui.ctx().animate_bool_with_time(
            ui.id().with(&artwork),
            true,
            if art.reduce_motion { 0. } else { 0.25 },
        );
        if fade < 1. {
            ui.painter()
                .rect_filled(r, 5., Color32::from_black_alpha(((1. - fade) * 120.) as u8));
        }
        let target = art.tint(&artwork);
        let id = ui.id().with("featured_tint");
        let [red, green, blue] =
            [(0, target.r()), (1, target.g()), (2, target.b())].map(|(i, c)| {
                ui.ctx()
                    .animate_value_with_time(
                        id.with(i),
                        c as f32,
                        if art.reduce_motion { 0. } else { 0.35 },
                    )
                    .round() as u8
            });
        shade_banner(ui, r, narrow, Color32::from_rgb(red, green, blue));
        let pad = (width * 0.03).clamp(22., 54.);
        body.min.x = r.left() + pad;
        body.max.x = body.left()
            + if narrow {
                width - pad * 2.
            } else {
                (width * 0.57).min(760.)
            };
        body.min.y = r.bottom() - if narrow { 320. } else { 344. };
    } else if narrow {
        body.min.y = bg.bottom() + 12.;
    } else {
        body.max.x = bg.left() - 16.;
    }
    let mut clicked = false;
    // The banner already owns its entire rectangle. Its children must not
    // move the parent cursor back up to the text or carousel controls.
    {
        let ui = &mut ui.new_child(
            UiBuilder::new()
                .max_rect(body)
                .layout(Layout::top_down(Align::Min)),
        );
        ui.spacing_mut().item_spacing.y = if featured { 10. } else { 12. };
        ui.add_space((body.height() - 320.).max(0.) * 0.35);
        ui.colored_label(
            ui.visuals().hyperlink_color,
            RichText::new(if slide.is_some() {
                if m["type"] == "series" {
                    "FEATURED  ·  TV SERIES"
                } else {
                    "FEATURED  ·  MOVIE"
                }
            } else if m["type"] == "series" {
                "S E R I E S"
            } else {
                "M O V I E"
            })
            .strong()
            .size(13.),
        );
        let title = field(m, "name");
        let size = if featured {
            (width * 0.044).clamp(24., if title.chars().count() > 30 { 38. } else { 46. })
        } else {
            (width * 0.052)
                .clamp(31., 58.)
                .min(if title.chars().count() > 24 { 38. } else { 58. })
        };
        let mut job = egui::text::LayoutJob::simple(
            title.into(),
            FontId::proportional(size),
            Color32::WHITE,
            body.width(),
        );
        job.wrap.max_rows = 2;
        ui.add(Label::new(job).wrap());
        let genre = m["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(2)
            .collect::<Vec<_>>()
            .join("  /  ");
        let meta = [field(m, "releaseInfo"), field(m, "runtime"), &genre]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("    •    ");
        ui.add(Label::new(RichText::new(meta).strong().color(Color32::WHITE)).truncate());
        {
            let mut job = egui::text::LayoutJob::simple(
                crate::preview::summary(ui.ctx(), m, false),
                FontId::proportional(16.),
                Color32::from_gray(232),
                body.width(),
            );
            job.wrap.max_rows = 3;
            ui.add(Label::new(job).wrap());
        }
        if featured {
            clicked = ui
                .add(crate::controls::action(if m["type"] == "series" {
                    "View episodes"
                } else {
                    "View sources"
                }))
                .clicked();
        }
    }
    if let Some(index) = slide {
        let rect = Rect::from_min_size(r.right_bottom() - vec2(108., 64.), vec2(90., 40.));
        let ui = &mut ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        ui.spacing_mut().item_spacing.x = 6.;
        for (label, delta) in [("←", total - 1), ("→", 1)] {
            if arrow(ui, label == "→", true) {
                *index = (*index + delta) % total;
            }
        }
    }
    ui.add_space(12.);
    clicked
}
#[test]
fn featured_details_do_not_open_a_preview() {
    let ctx = Context::default();
    let mut art = Posters::default();
    let m = serde_json::json!({"id":"fixture","name":"Featured title","description":"Synopsis"});
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.))),
            events: vec![Event::PointerMoved(pos2(300., 200.))],
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                feature(ui, &mut art, &m, Some(&mut 0), 1);
            });
        },
    );
    assert!(art.mini.is_none() && !art.preview.active_last_frame());
}
#[test]
fn rows_start_below_the_entire_banner() {
    for width in [540., 850., 1320., 1920.] {
        let ctx = Context::default();
        ctx.style_mut(theme);
        let mut art = Posters::default();
        let title = serde_json::json!({"name":"A long featured title that wraps onto two lines","description":"An extended description. ".repeat(15)});
        let _=ctx.run(RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(width,950.))),..Default::default()},|ctx|{
            CentralPanel::default().show(ctx,|ui|{
                for with_arrows in [true,false] {
                    let ui=&mut ui.new_child(UiBuilder::new().max_rect(ui.available_rect_before_wrap()).layout(Layout::top_down(Align::Min)));
                    let top=ui.next_widget_position().y;
                    let mut slide=0;
                    feature(ui,&mut art,&title,with_arrows.then_some(&mut slide),3);
                    let bottom=ui.min_rect().bottom();
                    let next=ui.label("Popular movies").rect;
                    assert!(next.top()>=bottom && next.top()-top>=370.,"width {width}, arrows {with_arrows}, banner bottom {bottom}, row starts at {}",next.top());
                }
            });
        });
    }
}
pub fn shelf(
    ui: &mut Ui,
    art: &mut Posters,
    label: &str,
    items: &[&Value],
    grid: bool,
) -> Option<Value> {
    shelf_inner(ui, art, label, items, grid, None)
}
pub fn rail(
    ui: &mut Ui,
    art: &mut Posters,
    label: &str,
    items: &[&Value],
    explore: &mut Option<String>,
) -> Option<Value> {
    shelf_inner(ui, art, label, items, false, Some(explore))
}
pub(crate) fn columns(width: f32, wide: bool) -> (usize, usize) {
    let fit = (((width + 14.) / 216.).floor() as usize).clamp(1, 10);
    if !wide {
        return (fit, fit);
    }
    let cols = if width >= 1430. {
        8
    } else if width >= 810. {
        4
    } else {
        2
    };
    (cols, 8)
}
#[test]
fn skipped_shelves_preserve_height() {
    let ctx = Context::default();
    ctx.style_mut(theme);
    let title = serde_json::json!({"name":"Sample title"});
    let mut art = Posters::default();
    for width in [540., 1100., 1920.] {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1400.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let mut heights = Vec::new();
                    for offscreen in [false, true] {
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .max_rect(ui.available_rect_before_wrap())
                                .layout(Layout::top_down(Align::Min)),
                        );
                        if offscreen {
                            child.set_clip_rect(Rect::from_min_size(
                                pos2(0., 2000.),
                                vec2(width, 100.),
                            ));
                        }
                        let start = child.next_widget_position().y;
                        rail(&mut child, &mut art, "Sample", &[&title; 8], &mut None);
                        heights.push(child.next_widget_position().y - start);
                    }
                    assert!(
                        (heights[0] - heights[1]).abs() < 0.1,
                        "width {width}: {heights:?}"
                    );
                });
            },
        );
    }
}
#[test]
fn category_page_sizes() {
    for w in [476., 786., 850., 1100., 1280., 1856.] {
        let (cols, page) = columns(w, true);
        assert!(page == 8 && page % cols == 0 && (w + 14.) / cols as f32 - 14. >= 150.);
    }
}
fn shelf_inner(
    ui: &mut Ui,
    art: &mut Posters,
    label: &str,
    items: &[&Value],
    grid: bool,
    explore: Option<&mut Option<String>>,
) -> Option<Value> {
    let wide = explore.is_some();
    let mixed =
        items.iter().any(|v| v["type"] == "series") && items.iter().any(|v| v["type"] == "movie");
    let (cols, page) = columns(ui.available_width(), wide);
    let w = ((ui.available_width() + 14.) / cols as f32).floor() - 14.;
    let id = ui.id().with(label);
    let mut start = ui
        .data(|d| d.get_temp::<usize>(id))
        .unwrap_or(0)
        .min(items.len().saturating_sub(page));
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .color(Color32::WHITE)
                .size(22.)
                .strong(),
        );
        if let Some(target) = explore {
            if ui.link("Explore all  ›").clicked() {
                *target = Some(label.into())
            }
        }
        if !grid && items.len() > page {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if arrow(ui, true, start + page < items.len()) {
                    start = (start + page).min(items.len() - page)
                }
                if arrow(ui, false, start > 0) {
                    start = start.saturating_sub(page)
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(id, start));
    let mut pick = None;
    let visible = if grid {
        items
    } else {
        &items[start..(start + page).min(items.len())]
    };
    let size = vec2(w, if wide { w * 0.5625 } else { w * 1.5 });
    let row_height = size.y + 5. + ui.text_style_height(&TextStyle::Body).ceil() + 2.;
    for chunk in visible.chunks(cols) {
        let top = ui.next_widget_position().y;
        if top + row_height < ui.clip_rect().top() - row_height - 40.
            || top > ui.clip_rect().bottom() + row_height.max(320.)
        {
            ui.allocate_space(vec2(w, row_height));
            ui.add_space(12.);
            continue;
        }
        ui.push_id((id, field(chunk[0], "id")), |ui| {
            ui.horizontal_top(|ui| {
                ui.set_min_height(row_height);
                for &m in chunk {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.y = 5.;
                        let image = if wide && !field(m, "background").is_empty() {
                            "background"
                        } else {
                            "poster"
                        };
                        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                        if response.gained_focus() {
                            response.scroll_to_me(None);
                        }
                        response.widget_info(|| {
                            WidgetInfo::labeled(WidgetType::Button, true, field(m, "name"))
                        });
                        art.paint(ui, field(m, image), rect);
                        if mixed && ui.is_rect_visible(rect) {
                            let series = m["type"] == "series";
                            let badge = Rect::from_min_size(
                                rect.min + vec2(8., 8.),
                                vec2(if series { 66. } else { 51. }, 21.),
                            );
                            ui.painter()
                                .rect_filled(badge, 5., Color32::from_black_alpha(195));
                            ui.painter().text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                if series { "TV SERIES" } else { "MOVIE" },
                                FontId::proportional(11.),
                                Color32::WHITE,
                            );
                        }
                        let title = m["resume_label"].as_str().unwrap_or(field(m, "name"));
                        let caption = ui.add(
                            Label::new(RichText::new(title).color(Color32::WHITE))
                                .truncate()
                                .sense(Sense::click()),
                        );
                        let anchor = rect.union(caption.rect);
                        let key = response.id.with(field(m, "id"));
                        if art.menu.is_none() && (menu_key(&response) || menu_key(&caption)) {
                            crate::library::CardMenu::open(art, anchor.center(), m, None);
                        }
                        if hover_details(ui, art, m, key, anchor) {
                            pick = Some(m.clone());
                        }
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            pick = Some(m.clone())
                        }
                        if caption.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            pick = Some(m.clone())
                        }
                    });
                }
            })
        });
        ui.add_space(12.);
    }
    pick
}
fn menu_key(r: &Response) -> bool {
    r.has_focus()
        && r.ctx
            .input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10))
}

fn hover_details(ui: &Ui, art: &mut Posters, m: &Value, key: Id, anchor: Rect) -> bool {
    hover_panel(ui, art, m, key, anchor, false)
}
pub(crate) fn hover_panel(
    ui: &Ui,
    art: &mut Posters,
    m: &Value,
    key: Id,
    anchor: Rect,
    news: bool,
) -> bool {
    if art.menu.is_some() {
        return false;
    }
    let owns = art.mini.is_some_and(|(id, _)| id == key);
    let hover = ui.rect_contains_pointer(anchor);
    let t = reveal(
        ui,
        key,
        !art.scrolling && (owns || (hover && art.mini.is_none())),
        art.reduce_motion,
    );
    if hover || owns {
        ui.painter().rect_stroke(
            anchor.expand(2.),
            6.,
            (2., ui.visuals().hyperlink_color),
            StrokeKind::Outside,
        );
    }
    if art.scrolling || (!owns && (art.mini.is_some() || !hover)) {
        return false;
    }
    let screen = ui.ctx().screen_rect();
    let panel = mini_rect(anchor, screen);
    let player = preview_media(panel);
    let inside = ui.input(|i| i.pointer.hover_pos().is_some_and(|p| panel.contains(p)));
    if hover || inside || (!news && art.preview.over_child(ui, player)) {
        if !news && ui.input(|i| i.pointer.secondary_clicked()) && (hover || (owns && inside)) {
            crate::library::CardMenu::open(
                art,
                ui.input(|i| i.pointer.interact_pos())
                    .unwrap_or(anchor.center()),
                m,
                None,
            );
            return false;
        }
        art.mini = Some((key, panel));
        mini_details(ui.ctx(), art, m, panel, key, t, news)
    } else {
        art.mini = None;
        false
    }
}
fn preview_media(panel: Rect) -> Rect {
    if panel.aspect_ratio() > 1.55 {
        let w = (panel.width() * 0.54).min(panel.height() * 16. / 9.);
        Rect::from_center_size(
            pos2(panel.left() + w / 2., panel.center().y),
            vec2(w, w * 9. / 16.),
        )
    } else {
        Rect::from_min_size(
            panel.min,
            vec2(panel.width(), (panel.width() * 0.5625).max(200.)),
        )
    }
}
fn mini_rect(anchor: Rect, screen: Rect) -> Rect {
    let safe = screen.shrink(10.);
    let landscape = anchor.aspect_ratio() >= 1.9 && safe.width() >= 680. && safe.height() >= 230.;
    let w = if landscape {
        anchor.width().clamp(680., 920.).min(safe.width())
    } else {
        safe.width().min(412.)
    };
    let h = if landscape {
        (w * 0.54 * 9. / 16.).max(230.)
    } else {
        (w * 0.5625).max(200.) + 201.
    }
    .min(safe.height());
    let x = (anchor.center().x - w / 2.).clamp(safe.left(), (safe.right() - w).max(safe.left()));
    let y = (anchor.center().y - h / 2.).clamp(safe.top(), (safe.bottom() - h).max(safe.top()));
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
#[test]
fn hover_opens_details_and_starts_inline_preview() {
    for size in [vec2(540., 420.), vec2(1280., 720.), vec2(1920., 1080.)] {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let m = serde_json::json!({"id":"fixture","name":"Test","trailerStreams":[{"ytId":"EXeTwQWrcwY"}]});
        let mut art = Posters::default();
        for point in [
            pos2(45., 80.),
            pos2(120., 280.),
            pos2(size.x - 1., size.y - 1.),
        ] {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    events: vec![Event::PointerMoved(point)],
                    ..Default::default()
                },
                |ctx| {
                    art.begin_frame(ctx);
                    art.preview.tick();
                    CentralPanel::default().show(ctx, |ui| {
                        rail(ui, &mut art, "Fantasy", &[&m; 8], &mut None);
                    });
                },
            );
            if point.x < 150. {
                let (_, bounds) = art.mini.expect("hover card");
                assert!(screen.contains_rect(bounds) && art.preview.active_last_frame());
            } else {
                assert!(art.mini.is_none());
            }
        }
    }
}
fn mini_details(
    ctx: &Context,
    art: &mut Posters,
    m: &Value,
    panel: Rect,
    key: Id,
    t: f32,
    news: bool,
) -> bool {
    let mut open = false;
    Area::new(key.with("mini"))
        .order(Order::Foreground)
        .fixed_pos(panel.min)
        .default_size(panel.size())
        .movable(false)
        .fade_in(false)
        .show(ctx, |ui| {
            let rect = Rect::from_min_size(ui.min_rect().min, panel.size());
            ui.set_min_size(rect.size());
            ui.set_opacity(0.12 + 0.88 * t);
            ui.painter()
                .rect_filled(rect.expand(5.), 14., Color32::from_black_alpha(90));
            ui.painter()
                .rect_filled(rect.expand(1.5), 11., ui.visuals().hyperlink_color);
            ui.painter().rect_filled(rect, 9., ui.visuals().window_fill);
            let media = preview_media(rect);
            if !news {
                art.paint(ui, field(m, "background"), media);
                art.preview
                    .show(ui, media, m, crate::preview::Quality::Poster);
                art.preview.revealing = t < 1.;
            }
            let body = Rect::from_min_max(
                if rect.aspect_ratio() > 1.55 {
                    pos2(media.right() + 18., rect.top() + 18.)
                } else {
                    media.left_bottom() + vec2(16., 10. + 12. * (1. - t))
                },
                rect.max - vec2(16., 10.),
            );
            if news {
                open = crate::news::preview(ui, art, m, rect, media, body);
                return;
            }
            let ui = &mut ui.new_child(
                UiBuilder::new()
                    .max_rect(body)
                    .layout(Layout::top_down(Align::Min)),
            );
            ui.spacing_mut().item_spacing.y = 6.;
            ui.add(Label::new(RichText::new(field(m, "name")).size(21.).strong()).truncate());
            let genres = m["genres"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(2)
                .collect::<Vec<_>>()
                .join(" / ");
            let rating = field(m, "imdbRating");
            let score = if rating.is_empty() {
                String::new()
            } else {
                format!("IMDb {rating}")
            };
            let meta = [
                field(m, "releaseInfo"),
                field(m, "runtime"),
                &score,
                &genres,
            ]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join("   ·   ");
            ui.add(
                Label::new(
                    RichText::new(meta)
                        .size(14.)
                        .color(ui.visuals().hyperlink_color),
                )
                .truncate(),
            );
            let mut summary = egui::text::LayoutJob::simple(
                crate::preview::summary(ui.ctx(), m, true),
                FontId::proportional(14.),
                ui.visuals().text_color(),
                body.width(),
            );
            summary.wrap.max_rows = if body.height() < 160. { 1 } else { 3 };
            ui.add(Label::new(summary).wrap());
            open = ui
                .add(crate::controls::action(if m["type"] == "series" {
                    "View episodes"
                } else {
                    "View sources"
                }))
                .clicked();
        });
    open
}
pub(crate) fn arrow(ui: &mut Ui, right: bool, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(36., 36.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            enabled,
            if right { "Next" } else { "Previous" },
        )
    });
    let rect = if enabled {
        crate::controls::feedback(ui, &resp, rect, 20.)
    } else {
        rect
    };
    let c = rect.center();
    ui.painter().circle_filled(
        c,
        rect.width() * 0.47,
        if enabled && (resp.hovered() || resp.has_focus()) {
            ui.visuals().selection.bg_fill
        } else {
            ui.visuals().extreme_bg_color
        },
    );
    let x = if right { 1. } else { -1. };
    let color = if enabled {
        Color32::WHITE
    } else {
        Color32::from_gray(86)
    };
    ui.painter().add(Shape::line(
        vec![
            c + vec2(-2. * x, -6.),
            c + vec2(4. * x, 0.),
            c + vec2(-2. * x, 6.),
        ],
        Stroke::new(2.0_f32, color),
    ));
    enabled
        && resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if right { "Next" } else { "Previous" })
            .clicked()
}

fn reveal(ui: &Ui, key: Id, show: bool, reduced: bool) -> f32 {
    if reduced {
        return if show { 1. } else { 0. };
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(key.with("preview-motion"), show, 0.19);
    t * t * (3. - 2. * t)
}

fn episode_rect(screen: Rect, anchor: Rect) -> Option<Rect> {
    let safe = screen.shrink(14.);
    let width = safe.width().min(354.);
    let height = (width * 0.5625 + 126.).min(safe.height());
    if width < 210. || height < 150. {
        return None;
    }
    let top = (anchor.center().y - height / 2.)
        .clamp(safe.top(), (safe.bottom() - height).max(safe.top()));
    let right = anchor.right() + 12.;
    let left = anchor.left() - 12. - width;
    if right + width <= safe.right() || left >= safe.left() {
        return Some(Rect::from_min_size(
            pos2(if left >= safe.left() { left } else { right }, top),
            vec2(width, height),
        ));
    }
    let above = anchor.top() - safe.top() - 12.;
    let below = safe.bottom() - anchor.bottom() - 12.;
    let h = height.min(above.max(below));
    if h < 144. {
        return None;
    }
    let x = (anchor.center().x - width / 2.)
        .clamp(safe.left(), (safe.right() - width).max(safe.left()));
    let y = if above > below {
        anchor.top() - 12. - h
    } else {
        anchor.bottom() + 12.
    };
    Some(Rect::from_min_size(pos2(x, y), vec2(width, h)))
}

pub(super) fn episode_preview(
    ui: &mut Ui,
    art: &mut Posters,
    m: &Value,
    v: &Value,
    response: &Response,
) -> f32 {
    if art.menu.is_none() && (response.secondary_clicked() || menu_key(response)) {
        crate::library::CardMenu::open(
            art,
            response
                .interact_pointer_pos()
                .unwrap_or(response.rect.center()),
            m,
            Some(v),
        );
    }
    if art.menu.is_some() {
        return 0.;
    }
    let key = response.id.with(field(v, "id"));
    let show =
        (response.hovered() || response.has_focus()) && !art.scrolling && !response.clicked();
    let t = reveal(ui, key, show, art.reduce_motion);
    if !show || t <= 0. {
        return t;
    }
    let Some(panel) = episode_rect(ui.ctx().screen_rect(), response.rect) else {
        return t;
    };
    let panel = panel.translate(vec2(0., 8. * (1. - t)));
    // A paint-only layer leaves pointer and keyboard focus on the original episode.
    let mut overlay = ui.new_child(
        UiBuilder::new()
            .max_rect(panel)
            .layer_id(LayerId::new(Order::Tooltip, key)),
    );
    overlay.set_clip_rect(panel.expand(8.));
    overlay.set_opacity(t);
    let p = overlay.painter();
    let accent = ui.visuals().hyperlink_color;
    p.rect_filled(panel.expand(3.), 16., Color32::from_black_alpha(100));
    p.rect_filled(panel, 14., ui.visuals().window_fill);
    p.rect_stroke(
        panel,
        14.,
        (1., accent.gamma_multiply(0.6)),
        StrokeKind::Inside,
    );
    let still = Rect::from_min_size(
        panel.min + vec2(8., 8.),
        vec2(panel.width() - 16., panel.height() - 124.),
    );
    let image = field(v, "thumbnail");
    art.paint(
        &overlay,
        if image.is_empty() {
            field(m, "background")
        } else {
            image
        },
        still,
    );
    let x = panel.left() + 14.;
    let mut y = still.bottom() + 8.;
    let mut line = |text: String, size, color, rows| {
        let mut job = egui::text::LayoutJob::simple(
            text,
            FontId::proportional(size),
            color,
            panel.width() - 28.,
        );
        job.wrap.max_rows = rows;
        let g = p.layout_job(job);
        let height = g.size().y;
        p.galley(pos2(x, y), g, color);
        y += height + 4.;
    };
    let num = |k: &str| {
        v[k].as_u64()
            .or_else(|| field(v, k).parse().ok())
            .unwrap_or(0)
    };
    line(
        format!(
            "S{}  ·  E{}    {}",
            num("season"),
            num("episode"),
            field(v, "released").get(..10).unwrap_or("")
        ),
        13.,
        accent,
        1,
    );
    let name = field(v, "name");
    line(
        if name.is_empty() {
            field(m, "name")
        } else {
            name
        }
        .to_owned(),
        17.,
        Color32::WHITE,
        1,
    );
    line(
        crate::preview::description(v).to_owned(),
        14.,
        ui.visuals().text_color(),
        3,
    );
    t
}

#[test]
fn episode_previews_leave_the_anchor_clickable() {
    for size in [vec2(540., 420.), vec2(1280., 720.), vec2(1920., 1080.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        for pos in [pos2(18., 24.), pos2(size.x - 364., size.y - 120.)] {
            let anchor = Rect::from_min_size(pos, vec2(340., 86.));
            let preview = episode_rect(screen, anchor).unwrap();
            assert!(screen.contains_rect(preview) && !preview.intersects(anchor));
        }
    }
}

#[test]
fn right_click_episode_and_choose_watched() {
    let ctx = Context::default();
    let mut art = Posters::default();
    let mut lib = crate::library::Library::default();
    let m = serde_json::json!({"id":"tt123","type":"series"});
    let v = serde_json::json!({"id":"tt123:1:2","title":"Episode"});
    let at = pos2(60., 40.);
    let action = at + vec2(124., 57.);
    let click = |pos, button, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for events in [
        vec![Event::PointerMoved(at)],
        vec![click(at, PointerButton::Secondary, true)],
        vec![click(at, PointerButton::Secondary, false)],
        vec![Event::PointerMoved(action)],
        vec![click(action, PointerButton::Primary, true)],
        vec![click(action, PointerButton::Primary, false)],
    ] {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let (_, r) = ui.allocate_exact_size(vec2(340., 100.), Sense::click());
                    episode_preview(ui, &mut art, &m, &v, &r);
                    assert!(!r.clicked(), "must not switch episode");
                });
                if art
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.show(ctx, &mut lib))
                {
                    art.menu = None;
                }
            },
        );
    }
    assert!(lib.seen("tt123:1:2"));
    assert!(art.menu.is_none());
}

pub fn discovery_row(
    ui: &mut Ui,
    art: &mut Posters,
    resume: &[&Value],
    pair: &[&Value],
    shuffle: &mut bool,
) -> Option<Value> {
    let mut pick = None;
    let width = ui.available_width();
    let paired = pair.len() == 2;
    let together = paired && !resume.is_empty() && width >= 910.;
    let count = if together {
        if width >= 1340. { 2 } else { 1 }
    } else {
        (width / 345.).floor().max(1.) as usize
    }
    .min(resume.len());
    let columns = if together {
        count + 2
    } else {
        count.max(if paired { 2 } else { 1 })
    };
    let gap = 14.;
    let unit = (width + gap) / columns.max(1) as f32 - gap;
    let mut group = |ui: &mut Ui, items: &[&Value], slots: usize, second: bool| {
        if slots == 0 {
            return;
        }
        let heading = if second {
            "Double Feature"
        } else {
            "Continue watching"
        };
        ui.push_id(heading, |ui| {
            let id = ui.id().with("offset");
            let mut start = ui
                .data(|d| d.get_temp::<usize>(id))
                .unwrap_or_default()
                .min(items.len() - slots);
            ui.horizontal(|ui| {
                ui.set_height(36.);
                ui.label(RichText::new(heading).size(21.).strong());
                if second && !items[0].is_null() {
                    *shuffle = ui
                        .add(crate::controls::action("Shuffle"))
                        .on_hover_text("Shuffle pair")
                        .clicked();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !second && items.len() > slots {
                        if arrow(ui, true, start + slots < items.len()) {
                            start = (start + slots).min(items.len() - slots);
                        }
                        if arrow(ui, false, start > 0) {
                            start = start.saturating_sub(slots);
                        }
                    }
                });
            });
            ui.data_mut(|d| d.insert_temp(id, start));
            let card_width = (ui.available_width() + gap) / slots as f32 - gap;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (n, &m) in items[start..start + slots].iter().enumerate() {
                    if m.is_null() {
                        crate::skeleton::discovery_card(ui, card_width);
                        continue;
                    }
                    let (rect, r) = ui.allocate_exact_size(vec2(card_width, 128.), Sense::click());
                    let name = field(m, "name");
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                    let accent = ui.visuals().hyperlink_color;
                    ui.painter().rect_filled(
                        rect,
                        12.,
                        if r.hovered() || r.has_focus() {
                            ui.visuals().window_fill.lerp_to_gamma(accent, 0.15)
                        } else {
                            ui.visuals().window_fill
                        },
                    );
                    let poster = Rect::from_min_size(rect.min + vec2(10., 10.), vec2(72., 108.));
                    art.paint(ui, field(m, "poster"), poster);
                    let text = Rect::from_min_max(
                        pos2(poster.right() + 14., rect.top() + 15.),
                        rect.max - vec2(14., 14.),
                    );
                    let p = ui.painter().with_clip_rect(text.intersect(ui.clip_rect()));
                    let fraction = m["fraction"].as_f64().unwrap_or(0.) as f32;
                    let sub = if second {
                        if n == 0 {
                            "01   /   Start with".into()
                        } else {
                            "02   /   Then try".into()
                        }
                    } else {
                        format!("{:.0}% watched", fraction * 100.)
                    };
                    p.text(
                        text.min,
                        Align2::LEFT_TOP,
                        sub,
                        FontId::proportional(14.),
                        accent,
                    );
                    let mut job = egui::text::LayoutJob::simple(
                        name.into(),
                        FontId::proportional(18.),
                        ui.visuals().text_color(),
                        text.width().max(1.),
                    );
                    job.wrap.max_rows = 2;
                    p.galley(text.min + vec2(0., 24.), p.layout_job(job), Color32::WHITE);
                    if second {
                        p.text(
                            text.left_bottom(),
                            Align2::LEFT_BOTTOM,
                            if m["type"] == "series" {
                                "TV series"
                            } else {
                                "Movie"
                            },
                            FontId::proportional(14.),
                            ui.visuals().weak_text_color(),
                        );
                    } else {
                        let mut bar = Rect::from_min_size(
                            text.left_bottom() - vec2(0., 6.),
                            vec2(text.width(), 5.),
                        );
                        p.rect_filled(bar, 3., Color32::from_white_alpha(55));
                        bar.set_width(bar.width() * fraction);
                        p.rect_filled(bar, 3., accent);
                    }
                    if art.menu.is_none() && (menu_key(&r) || r.secondary_clicked()) {
                        crate::library::CardMenu::open(art, rect.center(), m, None);
                    }
                    if hover_details(ui, art, m, r.id.with(field(m, "id")), rect)
                        || r.on_hover_cursor(CursorIcon::PointingHand).clicked()
                    {
                        pick = Some(m.clone());
                    }
                }
            });
        });
    };
    let cards = resume;
    if together {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| {
                ui.set_width((unit + gap) * count as f32 - gap);
                group(ui, &cards, count, false);
            });
            ui.vertical(|ui| {
                ui.set_width(unit * 2. + gap);
                group(ui, pair, 2, true);
            });
        });
    } else {
        if count > 0 {
            ui.vertical(|ui| {
                ui.set_width(width.min(740. * count as f32));
                group(ui, cards, count, false);
            });
        }
        if paired {
            group(ui, pair, 2, true);
        }
    }
    pick
}

#[test]
fn discovery_bounds_and_mood_alignment() {
    let ctx = Context::default();
    ctx.style_mut(theme);
    let m = serde_json::json!({"id":"tt1","name":"An extraordinarily long title for the first card","fraction":0.28});
    let mut art = Posters::default();
    let mut choices = crate::privacy::Choices::default();
    choices.personal = true;
    for width in [460., 980., 1366., 1912.] {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    discovery_row(ui, &mut art, &[&m], &[&m, &m], &mut false);
                    choices.picker(ui);
                    assert!(
                        ui.min_rect().right() <= width,
                        "{width}: {:?}",
                        ui.min_rect()
                    );
                });
            },
        );
        let y = |name: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == name => {
                        Some(t.pos.y + t.galley.size().y / 2.)
                    }
                    _ => None,
                })
                .expect(name)
        };
        assert!(
            (y("In the mood for") - y("All moods")).abs() < 2.,
            "{width} {} {}",
            y("In the mood for"),
            y("All moods")
        );
    }
}

#[test]
fn wide_cards_use_side_by_side_preview() {
    let anchor = Rect::from_min_size(pos2(1210., 300.), vec2(612., 128.));
    for w in [720., 1366., 1920.] {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, 720.));
        let r = mini_rect(anchor, screen);
        assert!(screen.contains_rect(r) && r.aspect_ratio() > 2.);
        assert!(preview_media(r).right() < r.right() - 260.);
    }
}
