use super::{App, controls, design};
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Movies,
    Series,
    Profile,
    Downloads,
    Calendar,
    News,
    Forum,
    Genre(bool, &'static str),
    Addons,
    Party,
}
use Page::*;
const ITEMS: [(Page, &str); 10] = [
    (Home, "Home"),
    (Movies, "Movies"),
    (Series, "Series"),
    (News, "News"),
    (Forum, "Forum"),
    (Party, "Watch party"),
    (Calendar, "Calendar"),
    (Downloads, "Downloads"),
    (Profile, "Profile"),
    (Addons, "Add-ons"),
];

fn toggle(ui: &mut Ui, close: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(38., 38.), Sense::click());
    let rect = controls::feedback(ui, &r, rect, 20.);
    let label = if close { "Close menu" } else { "Open menu" };
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let p = ui.painter();
    if r.hovered() || r.has_focus() {
        p.circle_filled(rect.center(), 19., ui.visuals().extreme_bg_color);
    }
    let stroke = (
        2.,
        if r.hovered() {
            ui.visuals().hyperlink_color
        } else {
            Color32::WHITE
        },
    );
    let center = rect.center();
    if close {
        for x in [-7., 7.] {
            let d = vec2(x, 7.);
            p.line_segment([center - d, center + d], stroke);
        }
    } else {
        for y in [-6., 0., 6.] {
            p.line_segment([center + vec2(-10., y), center + vec2(10., y)], stroke);
        }
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}

fn row(ui: &mut Ui, label: &str, active: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    let rect = controls::feedback(ui, &r, rect, 7.);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let p = ui.painter();
    let accent = ui.visuals().hyperlink_color;
    let color = if active { accent } else { Color32::WHITE };
    if active || r.hovered() || r.has_focus() {
        p.rect_filled(
            rect,
            7.,
            if active {
                ui.visuals().extreme_bg_color
            } else {
                ui.visuals().window_fill
            },
        );
    }
    if active {
        p.vline(rect.left() + 1., rect.y_range().shrink(9.), (3., accent));
    }
    controls::icon(p, rect.left_center() + vec2(23., 0.), label, color);
    p.text(
        rect.left_center() + vec2(48., 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(17.),
        color,
    );
    r.on_hover_cursor(CursorIcon::PointingHand)
}

fn genre_hover(
    ctx: &Context,
    page: Page,
    r: &Response,
    side: bool,
    current: &str,
    target: &mut Option<Page>,
) {
    if !matches!(page, Movies | Series) {
        return;
    }
    let series = page == Series;
    let id = Id::new(("hover_categories", side));
    if r.hovered() {
        ctx.data_mut(|d| d.insert_temp(id, series));
    }
    if ctx.data(|d| d.get_temp::<bool>(id)) != Some(series) {
        return;
    }
    let pos = if side {
        r.rect.right_top() + vec2(10., 0.)
    } else {
        r.rect.left_bottom() + vec2(0., 6.)
    };
    let popup = Area::new(id.with(series))
        .fixed_pos(pos)
        .order(Order::Foreground)
        .default_size(vec2(370., 320.))
        .show(ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                ui.strong(if series {
                    "Series categories"
                } else {
                    "Movie categories"
                });
                if let Some(g) = crate::credits::genre_list(ui, series, current) {
                    *target = Some(Genre(series, g));
                }
            });
        });
    let inside = ctx.pointer_hover_pos().is_some_and(|p| {
        r.rect.expand(6.).contains(p) || popup.response.rect.expand(6.).contains(p)
    });
    if !inside || target.is_some() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        ctx.data_mut(|d| d.remove::<bool>(id));
        ctx.request_repaint();
    }
}
fn tabs(ui: &mut Ui, current: Page, category: &str, target: &mut Option<Page>) {
    let compact = ui.available_width() < 465.;
    for &(page, label) in &ITEMS[..5] {
        let r = if compact {
            let (rect, r) = ui.allocate_exact_size(vec2(51., 34.), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            let rect = controls::feedback(ui, &r, rect, 7.);
            let accent = ui.visuals().hyperlink_color;
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(14.),
                if page == current {
                    accent
                } else {
                    Color32::WHITE
                },
            );
            if page == current {
                crate::motion::tab(ui, r.rect);
            }
            r.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            controls::tab(ui, label, page == current)
        };
        if page == current {
            crate::television::focus_start(&r);
        }
        if r.clicked() {
            *target = Some(page);
        }
        genre_hover(
            ui.ctx(),
            page,
            &r,
            false,
            if page == current { category } else { "-" },
            target,
        );
    }
}
fn avatar(ui: &mut Ui, name: &str, profile: &crate::profiles::Profile, active: bool) -> Response {
    let (bounds, r) = ui.allocate_exact_size(vec2(38., 38.), Sense::click());
    let label = format!("Profile · {name}");
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
    let rect = controls::feedback(ui, &r, bounds, 12.).shrink(2.);
    let p = ui.painter();
    profile.paint_avatar(ui, rect);
    if active || r.hovered() || r.has_focus() {
        p.rect_stroke(
            rect.expand(2.),
            12.,
            (1.6, ui.visuals().hyperlink_color),
            StrokeKind::Outside,
        );
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn utilities(ui: &mut Ui, current: Page, target: &mut Option<Page>) {
    for &(page, label) in ITEMS[5..8].iter().rev() {
        let (rect, r) = ui.allocate_exact_size(vec2(34., 36.), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        let rect = controls::feedback(ui, &r, rect, 9.);
        let color = if page == current {
            ui.visuals().hyperlink_color
        } else if r.hovered() || r.has_focus() {
            Color32::WHITE
        } else {
            Color32::from_gray(205)
        };
        if page == current {
            ui.painter().rect_filled(rect, 9., ui.visuals().window_fill);
        }
        controls::icon(ui.painter(), rect.center(), label, color);
        if r.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(label)
            .clicked()
        {
            *target = Some(page);
        }
    }
}
fn tv_toggle(ui: &mut Ui, on: &mut bool, compact: bool) {
    let (bounds, mut r) =
        ui.allocate_exact_size(vec2(if compact { 38. } else { 104. }, 36.), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
        ui.ctx().request_repaint();
    }
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, "TV mode"));
    let rect = controls::feedback(ui, &r, bounds, 10.);
    let accent = ui.visuals().hyperlink_color;
    let p = ui.painter();
    let fg = if *on { Color32::WHITE } else { accent };
    p.rect_filled(
        rect,
        10.,
        if *on {
            ui.visuals().selection.bg_fill
        } else {
            accent.gamma_multiply(0.12)
        },
    );
    p.rect_stroke(
        rect,
        10.,
        (if r.has_focus() || r.hovered() { 2. } else { 1. }, accent),
        StrokeKind::Inside,
    );
    controls::icon(p, rect.left_center() + vec2(19., 0.), "TV mode", fg);
    if !compact {
        p.text(
            rect.left_center() + vec2(35., 0.),
            Align2::LEFT_CENTER,
            "TV mode",
            FontId::proportional(14.),
            Color32::WHITE,
        );
    }
    if *on {
        p.circle_filled(rect.right_top() + vec2(-5., 5.), 3., Color32::WHITE);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if *on {
            "Exit TV mode  ·  Alt + T"
        } else {
            "TV mode  ·  Enlarge interface by 25%  ·  Alt + T"
        });
}
pub(super) fn search_focused(ctx: &Context) -> bool {
    ctx.memory(|m| m.has_focus(Id::new("catalog_query")))
}

fn header(
    ui: &mut Ui,
    current: Page,
    category: &str,
    query: &mut String,
    profile: (&str, &crate::profiles::Profile),
    menu: &mut bool,
    target: &mut Option<Page>,
    tv_mode: &mut bool,
) -> bool {
    let wide = ui.available_width() >= 1180.;
    let compact_tv = ui.available_width() < 640.;
    let narrow = ui.available_width() < 510.;
    let mut submit = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = if wide { 12. } else { 6. };
        if toggle(ui, false) {
            *menu = true;
        }
        if design::brand(ui) {
            *target = Some(Home);
        }
        if wide {
            tabs(ui, current, category, target);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if avatar(ui, profile.0, profile.1, current == Profile).clicked() {
                *target = Some(Profile);
            }
            let width = (ui.available_width()
                - if narrow {
                    46.
                } else if compact_tv {
                    188.
                } else {
                    260.
                })
            .clamp(96., 310.);
            ui.allocate_ui_with_layout(
                vec2(width, 36.),
                Layout::left_to_right(Align::Center),
                |ui| {
                    // Reserve the full slot so expansion never shifts adjacent buttons.
                    let slot = ui.max_rect();
                    let expanded = !query.is_empty()
                        || search_focused(ui.ctx())
                        || ui.rect_contains_pointer(slot);
                    let unfold = if crate::presentation::reduced(ui.ctx()) {
                        1.
                    } else {
                        ui.ctx()
                            .animate_bool_with_time(Id::new("catalog-unfold"), expanded, 0.18)
                    };
                    let frame = Frame::NONE
                        .corner_radius(12.)
                        .inner_margin(Margin::symmetric(8, 1));
                    let bg = ui.painter().add(Shape::Noop);
                    let field = frame.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        ui.visuals_mut().text_cursor.stroke =
                            Stroke::new(2_f32, ui.visuals().text_color());
                        let hint = if width > 250. {
                            "Movies, series or IMDb ID"
                        } else {
                            "Search"
                        };
                        let input = ui.add(
                            TextEdit::singleline(query)
                                .id(Id::new("catalog_query"))
                                .frame(false)
                                .desired_width((width - 58.).max(32.))
                                .margin(Margin::symmetric(2, 7))
                                .hint_text(if unfold >= 0.98 { hint } else { "" })
                                .char_limit(100),
                        );
                        if !crate::presentation::modal(ui.ctx())
                            && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K))
                        {
                            input.request_focus();
                        }
                        let (rect, r) = ui.allocate_exact_size(vec2(32., 32.), Sense::click());
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Search"));
                        let rect = controls::feedback(ui, &r, rect, 10.);
                        let color = if r.hovered() || r.has_focus() || input.has_focus() {
                            ui.visuals().hyperlink_color
                        } else {
                            ui.visuals().text_color()
                        };
                        let offset = vec2(-4. * (1. - unfold), 0.);
                        controls::icon(ui.painter(), rect.center() + offset, "Search", color);
                        let clicked = r
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Search")
                            .clicked();
                        if clicked && query.is_empty() {
                            input.request_focus();
                        }
                        submit = (clicked && !query.is_empty())
                            || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                    });
                    let mut surface = field.response.rect;
                    if query.is_empty() && !search_focused(ui.ctx()) {
                        surface.min.x += (surface.width() - 52.).max(0.) * (1. - unfold);
                    }
                    ui.painter().set(
                        bg,
                        Shape::rect_filled(surface, 12., ui.visuals().extreme_bg_color),
                    );
                    if search_focused(ui.ctx()) {
                        ui.painter().rect_stroke(
                            field.response.rect,
                            12.,
                            (1.5, ui.visuals().hyperlink_color),
                            StrokeKind::Inside,
                        );
                    }
                },
            );
            if !narrow {
                utilities(ui, current, target);
            }
            tv_toggle(ui, tv_mode, compact_tv);
        });
    });
    if !wide {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            tabs(ui, current, category, target);
            if narrow {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    utilities(ui, current, target)
                });
            }
        });
    }
    submit
}
impl App {
    fn go(&mut self, ctx: &Context, page: Page) {
        self.menu_open = false;
        forward(ctx);
        self.close_pages();
        match page {
            Home | Movies | Series => {
                self.kind = match page {
                    Home => "home",
                    Movies => "movie",
                    _ => "series",
                }
                .into();
                self.query.clear();
                self.search(ctx);
            }
            Genre(series, genre) => {
                self.kind = if series { "series" } else { "movie" }.into();
                self.settings = false;
                self.browse_category(ctx, genre.into());
            }
            Profile => {
                self.calendar.returning = false;
                self.trail.clear();
                self.profile_page = true;
                self.settings = false;
                self.selected = None;
                self.sources.clear();
                self.notice.clear();
            }
            Addons => {
                self.settings = true;
                self.notice.clear();
            }
            Party => self.party.open = true,
            Downloads => self.downloads.open = true,
            News | Forum => {
                self.posters.mini = None;
                self.hub.page = if page == News {
                    self.hub.news.story = None;
                    crate::forum::Page::News
                } else {
                    self.hub.forum = Default::default();
                    crate::forum::Page::Forum
                };
            }
            Calendar => {
                self.calendar.open = true;
                self.posters.mini = None;
            }
        }
    }
    pub(super) fn navigation(&mut self, ctx: &Context) {
        let current = if self.hub.page == crate::forum::Page::News {
            News
        } else if self.hub.page == crate::forum::Page::Forum {
            Forum
        } else if self.calendar.open {
            Calendar
        } else if self.downloads.open {
            Downloads
        } else if self.party.open {
            Party
        } else if self.settings {
            Addons
        } else if self.profile_page {
            Profile
        } else if self.kind == "home" {
            Home
        } else if self.kind == "series" {
            Series
        } else {
            Movies
        };
        let mut target = None;
        let blocked = crate::presentation::modal(ctx);
        if !blocked && ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::T)) {
            self.playback.tv_mode = !self.playback.tv_mode;
            ctx.request_repaint();
        }
        for (key, page) in [
            (Key::Num1, Home),
            (Key::Num2, Movies),
            (Key::Num3, Series),
            (Key::Num4, Downloads),
            (Key::Num5, Calendar),
            (Key::Num6, Profile),
            (Key::Num7, News),
            (Key::Num8, Forum),
            (Key::Num9, Party),
        ] {
            if !blocked && ctx.input_mut(|i| i.consume_key(Modifiers::ALT, key)) {
                target = Some(page);
            }
        }
        if !self.menu_open
            && !blocked
            && matches!(current, Profile | Addons)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            target = Some(Home);
        }
        TopBottomPanel::top("navigation")
            .frame(
                Frame::central_panel(&ctx.style()).inner_margin(Margin::symmetric(
                    if ctx.screen_rect().width() >= 1100. {
                        26
                    } else {
                        12
                    },
                    12,
                )),
            )
            .show(ctx, |ui| {
                if header(
                    ui,
                    current,
                    &self.category,
                    &mut self.query,
                    self.house.user().nav_avatar(),
                    &mut self.menu_open,
                    &mut target,
                    &mut self.playback.tv_mode,
                ) {
                    self.close_pages();
                    self.search(ctx);
                } else if !self.house.user().kid && !self.watch.private && !self.menu_open {
                    let t = &mut self.watch.tools;
                    let focus = search_focused(ctx);
                    let show = ui.id().with("suggesting");
                    let active = ui.data(|d| d.get_temp::<bool>(show)).unwrap_or(false);
                    if focus || active {
                        let public = self
                            .providers
                            .iter()
                            .any(|p| p.catalog_active() && p.base == crate::OFFICIAL[2].1);
                        let response = ui.scope(|ui| {
                            t.suggestions.show(
                                ui,
                                &self.query,
                                if t.recent { &t.history } else { &[] },
                                t.online,
                                public,
                            )
                        });
                        let keep = (focus
                            || response.response.contains_pointer()
                            || ui.memory(|m| m.focused()).is_some_and(|id| {
                                ui.ctx().read_response(id).is_some_and(|r| {
                                    response.response.rect.contains(r.rect.center())
                                })
                            }))
                            && !ui.input(|i| i.key_pressed(Key::Escape));
                        ui.data_mut(|d| d.insert_temp(show, keep && response.inner.is_none()));
                        if let Some(term) = response.inner {
                            self.query = term;
                            self.close_pages();
                            self.search(ctx);
                        }
                    }
                }
            });
        let top = ctx.available_rect().top();
        ctx.data_mut(|d| d.insert_temp(Id::new("notice-top"), top));
        let t = if crate::presentation::reduced(ctx) {
            1.
        } else {
            ctx.animate_bool_with_time(Id::new("menu_slide"), self.menu_open, 0.18)
        };
        if self.menu_open {
            let active =
                |p| p == current || (p == Party && (self.party.active() || self.party.open));
            drawer(
                ctx,
                t,
                &mut self.menu_open,
                &mut self.palette,
                (self.house.user().nav_avatar(), self.watch.signed_in()),
                active,
                &mut target,
            );
        }
        if let Some(page) = target {
            self.go(ctx, page);
        }
    }
}

fn drawer(
    ctx: &Context,
    t: f32,
    open: &mut bool,
    palette: &mut controls::Theme,
    profile: ((&str, &crate::profiles::Profile), bool),
    active: impl Fn(Page) -> bool,
    target: &mut Option<Page>,
) {
    let id = Id::new("navigation_drawer");

    let area = Modal::default_area(id)
        .anchor(Align2::LEFT_TOP, vec2(-314. * (1. - t), 0.))
        .constrain(false);
    let result = Modal::new(id)
        .area(area)
        .backdrop_color(Color32::from_black_alpha((155. * t) as u8))
        .frame(
            Frame::NONE
                .fill(ctx.style().visuals.panel_fill)
                .inner_margin(16),
        )
        .show(ctx, |ui| {
            ui.set_width(282.);
            ui.set_height(ctx.screen_rect().height() - 32.);
            ui.spacing_mut().item_spacing.y = 4.;
            ui.horizontal(|ui| {
                if toggle(ui, true) {
                    *open = false;
                }
                if design::brand(ui) {
                    *target = Some(Home);
                }
            });
            ui.add_space(9.);
            ScrollArea::vertical()
                .auto_shrink([false, true])
                .follow(ui, |ui| {
                    let ((name, viewer), signed) = profile;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::click());
                    response
                        .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Profile"));
                    let rect = controls::feedback(ui, &response, rect, 14.);
                    let accent = ui.visuals().hyperlink_color;
                    let p = ui.painter();
                    p.rect_filled(
                        rect,
                        14.,
                        ui.visuals().window_fill.lerp_to_gamma(
                            accent,
                            if active(Profile) || response.hovered() {
                                0.15
                            } else {
                                0.04
                            },
                        ),
                    );
                    let c = rect.left_center() + vec2(32., 0.);
                    viewer.paint_avatar(ui, Rect::from_center_size(c, Vec2::splat(40.)));
                    let text =
                        p.with_clip_rect(rect.shrink2(vec2(32., 0.)).intersect(ui.clip_rect()));
                    text.text(
                        c + vec2(34., -11.),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(19.),
                        Color32::WHITE,
                    );
                    text.text(
                        c + vec2(34., 12.),
                        Align2::LEFT_CENTER,
                        if signed {
                            "Profile  ·  Signed in"
                        } else {
                            "Profile  ·  On this device"
                        },
                        FontId::proportional(14.),
                        Color32::from_gray(204),
                    );
                    p.text(
                        rect.right_center() - vec2(18., 0.),
                        Align2::CENTER_CENTER,
                        "›",
                        FontId::proportional(24.),
                        accent,
                    );
                    if response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Manage profile")
                        .clicked()
                    {
                        *target = Some(Profile);
                    }
                    for (heading, pages) in [
                        ("DISCOVER", &ITEMS[..4]),
                        ("COMMUNITY", &ITEMS[4..6]),
                        ("TOOLS", &ITEMS[6..]),
                    ] {
                        ui.add_space(9.);
                        ui.label(
                            RichText::new(heading)
                                .size(12.)
                                .color(Color32::from_gray(170)),
                        );
                        for &(page, label) in pages {
                            if page == Profile {
                                continue;
                            }
                            let r = row(ui, label, active(page));
                            if r.clicked() {
                                *target = Some(page);
                            }
                            genre_hover(ctx, page, &r, true, "-", target);
                        }
                    }
                    ui.add_space(8.);
                    ui.separator();
                    if row(ui, "Legal & safety", false).clicked() {
                        *open = false;
                        crate::privacy::open(ctx);
                    }
                    ui.separator();
                    palette.picker(ui);
                });
        });
    if result.should_close() {
        *open = false;
    }
}

#[test]
fn search_accepts_typing_and_submit_after_focus_returns() {
    for shortcut in [false, true] {
        let ctx = Context::default();
        ctx.style_mut(design::theme);
        let mut query = String::new();
        let mut frame = |focused, events| {
            let mut submit = false;
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1320., 500.))),
                    focused,
                    events,
                    ..Default::default()
                },
                |ctx| {
                    TopBottomPanel::top("navigation").show(ctx, |ui| {
                        submit = header(
                            ui,
                            Home,
                            "",
                            &mut query,
                            ("Viewer", &crate::profiles::Profile::default()),
                            &mut false,
                            &mut None,
                            &mut false,
                        );
                    });
                },
            );
            (submit, output.platform_output.ime)
        };
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(true, vec![]);
        if shortcut {
            frame(true, vec![key(Key::K, Modifiers::COMMAND)]);
        } else {
            let pos = ctx
                .read_response(Id::new("catalog_query"))
                .unwrap()
                .rect
                .center();
            for pressed in [true, false] {
                frame(
                    true,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        }
        assert!(search_focused(&ctx));
        frame(false, vec![]);
        assert!(search_focused(&ctx));
        let (submit, ime) = frame(true, vec![Event::Text("Dexter".into())]);
        assert!(!submit);
        assert!(ime.unwrap().cursor_rect.height() > 0.);
        assert!(frame(true, vec![key(Key::Enter, Modifiers::NONE)]).0);
        assert_eq!(query, "Dexter");
    }
}

#[test]
fn hover_genres() {
    let ctx = Context::default();
    ctx.style_mut(design::theme);
    let frame = |pos| {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(720., 490.))),
                events: vec![Event::PointerMoved(pos)],
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| tabs(ui, Movies, "", &mut None));
                });
            },
        );
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for (x, series) in [(117., false), (219., true)] {
        let p = pos2(x, 22.);
        frame(p);
        frame(p);
        let labels = frame(p);
        assert!(labels.iter().any(|l| l == "Forum"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "Comedy"), "{labels:?}");
        assert_eq!(
            labels.iter().any(|l| l == "Talk-Show"),
            series,
            "{labels:?}"
        );
        assert!(frame(pos2(x + 32., 88.)).iter().any(|l| l == "Action"));
    }
}
#[test]
fn drawer_selects_and_dismisses() {
    for size in [vec2(540., 420.), vec2(1440., 900.)] {
        let ctx = Context::default();
        ctx.style_mut(design::theme);
        let mut palette = controls::Theme::default();
        let mut frame = |events| {
            let mut open = true;
            let mut target = None;
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    drawer(
                        ctx,
                        1.,
                        &mut open,
                        &mut palette,
                        (("Viewer", &crate::profiles::Profile::default()), true),
                        |p| p == Movies,
                        &mut target,
                    );
                },
            );
            (open, target)
        };
        frame(vec![]);
        frame(vec![]);
        let mut click = |pos| {
            frame(vec![Event::PointerMoved(pos)]);
            let event = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![event(true)]);
            frame(vec![event(false)])
        };
        assert!(click(pos2(84., 93.)).1 == Some(Profile));
        assert!(click(pos2(84., 195.)).1 == Some(Home));
        assert!(click(pos2(84., 240.)).1 == Some(Movies));
        assert!(!click(pos2(34., 34.)).0);
        assert!(!click(pos2(400., 204.)).0);
    }
}

#[test]
fn responsive_header_actions() {
    for width in [
        408., 426., 432., 480., 509., 510., 540., 640., 900., 1040., 1100., 1180., 1320., 1920.,
    ] {
        let ctx = Context::default();
        ctx.style_mut(design::theme);
        let mut query = "test".to_string();
        let mut tv = false;
        let mut frame = |events| {
            let mut target = None;
            let mut submit = false;
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 420.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    TopBottomPanel::top("navigation")
                        .frame(Frame::NONE)
                        .show(ctx, |ui| {
                            submit = header(
                                ui,
                                Home,
                                "",
                                &mut query,
                                ("Test", &crate::profiles::Profile::default()),
                                &mut false,
                                &mut target,
                                &mut tv,
                            );
                            assert!(
                                ui.min_rect().right() <= width + 1.,
                                "{width} {:?}",
                                ui.min_rect()
                            );
                        });
                },
            );
            let labels = out
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            for label in ["Home", "Movies", "Series", "News", "Forum"] {
                assert!(labels.iter().any(|v| v == label), "{width} {labels:?}");
            }
            assert!(!labels.iter().any(|v| v == "Profile"));
            if width >= 640. {
                assert!(labels.iter().any(|v| v == "TV mode"));
            }
            (target, submit, tv)
        };
        frame(vec![]);
        let mut click = |pos| {
            frame(vec![Event::PointerMoved(pos)]);
            let event = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![event(true)]);
            frame(vec![event(false)])
        };
        assert!(
            click(pos2(width - 19., 19.)).0 == Some(Profile),
            "avatar at {width}"
        );
        assert!(click(pos2(width - 72., 19.)).1, "search at {width}");
        if width >= 1320. {
            assert!(click(pos2(width - 381., 19.)).0 == Some(Downloads));
            assert!(click(pos2(width - 425., 19.)).0 == Some(Calendar));
            assert!(click(pos2(width - 472., 19.)).0 == Some(Party));
            assert!(click(pos2(width - 550., 19.)).2);
            assert!(!click(pos2(width - 550., 19.)).2);
        }
    }
}

use crate::television::FollowFocus;

// egui remembers scroll state by widget ID. Only explicit returns should reuse it.
#[derive(Clone, Copy, Default)]
struct Visit {
    current: Option<Id>,
    returning: bool,
}
fn visit_id() -> Id {
    Id::new("page_scroll_visit")
}
pub fn back(ctx: &Context) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Visit>(visit_id()).returning = true);
}
pub fn forward(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Visit>(visit_id()));
}
pub fn enter(ctx: &Context, key: Id) -> bool {
    ctx.data_mut(|d| {
        let visit = d.get_temp_mut_or_default::<Visit>(visit_id());
        let reset = visit.current != Some(key) && !visit.returning;
        visit.current = Some(key);
        visit.returning = false;
        reset
    })
}
pub fn pane(ui: &Ui, key: Id, reset: bool) -> ScrollArea {
    if reset {
        let id = ui.make_persistent_id(Id::new(key));
        scroll_area::State::default().store(ui.ctx(), id);
    }
    ScrollArea::vertical().id_salt(key)
}
pub fn page_scroll(ui: &Ui, key: impl std::hash::Hash) -> ScrollArea {
    let key = Id::new(key);
    pane(ui, key, enter(ui.ctx(), key))
}
#[test]
fn forward_visits_reset_but_back_preserves_scroll() {
    let ctx = Context::default();
    let frame = |key: &str, offset: Option<f32>| {
        let mut y = 0.;
        let _ = ctx.run(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let mut scroll = page_scroll(ui, key).max_height(180.);
                if let Some(v) = offset {
                    scroll = scroll.vertical_scroll_offset(v);
                }
                y = scroll.show(ui, |ui| ui.add_space(2000.)).state.offset.y;
            });
        });
        y
    };
    assert_eq!(frame("home", Some(350.)), 350.);
    assert_eq!(frame("details", None), 0.);
    frame("details", Some(280.));
    back(&ctx);
    assert_eq!(frame("home", None), 350.);
    assert_eq!(frame("details", None), 0.);
    assert_eq!(frame("home", None), 0.);
}
