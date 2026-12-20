use eframe::egui::{Context, Event, Key, RawInput};

#[cfg(windows)]
fn buttons() -> Option<u16> {
    use libloading::os::windows::Library;
    use std::sync::OnceLock;
    static DLL: OnceLock<Option<Library>> = OnceLock::new();
    let lib = DLL
        .get_or_init(|| {
            ["xinput1_4.dll", "xinput9_1_0.dll", "xinput1_3.dll"]
                .into_iter()
                .find_map(|name| unsafe { Library::load_with_flags(name, 0x800).ok() })
        })
        .as_ref()?;
    type GetState = unsafe extern "system" fn(u32, *mut u32) -> u32;
    let read = unsafe { lib.get::<GetState>(b"XInputGetState\0").ok()? };
    let mut all = None;
    for slot in 0..4 {
        let mut state = [0u32; 4];
        // XINPUT_STATE has four bytes of packet number followed by XINPUT_GAMEPAD.
        if unsafe { read(slot, state.as_mut_ptr()) } == 0 {
            let x = state[2] as i16;
            let y = (state[2] >> 16) as i16;
            let mut held = state[1] as u16;
            if x.unsigned_abs() > y.unsigned_abs() {
                if x > 16000 {
                    held |= 8;
                } else if x < -16000 {
                    held |= 4;
                }
            } else if y > 16000 {
                held |= 1;
            } else if y < -16000 {
                held |= 2;
            }
            all = Some(all.unwrap_or(0) | held);
        }
    }
    all
}

#[cfg(windows)]
fn poll(ctx: &Context) -> u16 {
    use std::sync::{
        Arc, OnceLock,
        atomic::{AtomicU16, Ordering},
    };
    static PRESSES: OnceLock<Arc<AtomicU16>> = OnceLock::new();
    let presses = PRESSES.get_or_init(|| {
        let queue = Arc::new(AtomicU16::new(0));
        let pending = queue.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            use std::time::{Duration, Instant};
            let mut last = 0;
            let mut next = Instant::now();
            loop {
                let reading = buttons();
                let connected = reading.is_some();
                let held = reading.unwrap_or_default();
                let mut pressed = held & !last;
                if held != last {
                    next = Instant::now() + Duration::from_millis(380);
                } else if held & 15 != 0 && Instant::now() >= next {
                    pressed |= held & 15;
                    next = Instant::now() + Duration::from_millis(115);
                }
                let changed = CONNECTED.swap(connected, Ordering::Relaxed) != connected;
                if pressed != 0 {
                    pending.fetch_or(pressed, Ordering::Relaxed);
                }
                HELD.store(held, Ordering::Relaxed);
                if changed || pressed != 0 || last != held {
                    ctx.request_repaint();
                }
                last = held;
                std::thread::sleep(Duration::from_millis(if connected { 16 } else { 750 }));
            }
        });
        queue
    });
    presses.swap(0, Ordering::Relaxed)
}
#[cfg(windows)]
static CONNECTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static HELD: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
pub fn controller_feedback(ui: &mut eframe::egui::Ui) {
    ui.weak(status());
    #[cfg(windows)]
    if CONNECTED.load(std::sync::atomic::Ordering::Relaxed) {
        let held = HELD.load(std::sync::atomic::Ordering::Relaxed);
        ui.horizontal_wrapped(|ui| {
            for (bit, name) in [
                (1, "Up"),
                (2, "Down"),
                (4, "Left"),
                (8, "Right"),
                (256, "LB"),
                (512, "RB"),
                (4096, "A"),
                (8192, "B"),
                (16384, "X"),
                (32768, "Y"),
            ] {
                let color = if held & bit != 0 {
                    ui.visuals().hyperlink_color
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.colored_label(color, name);
            }
        });
    }
}
pub fn status() -> &'static str {
    #[cfg(windows)]
    if CONNECTED.load(std::sync::atomic::Ordering::Relaxed) {
        return "Controller connected  ·  A selects, B goes back";
    }
    #[cfg(windows)]
    return "No XInput controller detected  ·  TV mode is optional";
    #[cfg(not(windows))]
    "Use Tab and Shift+Tab to navigate, Enter to select"
}

pub fn input(ctx: &Context, raw: &mut RawInput, enabled: bool, large: bool, playing: bool) {
    let id = Id::new("display-scale");
    let multiplier = if enabled {
        1.25_f32
    } else if large {
        1.2
    } else {
        1.
    };
    let before = ctx.data(|d| d.get_temp::<f32>(id).unwrap_or(1.));
    if before != multiplier {
        ctx.set_zoom_factor(ctx.zoom_factor() / before * multiplier);
        ctx.data_mut(|d| d.insert_temp(id, multiplier));
    }
    #[cfg(windows)]
    let pressed = poll(ctx);
    #[cfg(not(windows))]
    let pressed = 0;
    if !raw.focused {
        return;
    }
    let focused = ctx.memory(|m| m.focused()).is_some();
    keys(
        raw,
        pressed,
        playing && !focused && !crate::presentation::modal(ctx),
    );
    // Directional navigation needs a focused starting widget.
    let entering = !focused
        && !playing
        && raw.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    pressed: true,
                    key: Key::ArrowUp | Key::ArrowDown | Key::ArrowRight | Key::ArrowLeft,
                    ..
                }
            )
        });
    ctx.data_mut(|d| d.insert_temp(eframe::egui::Id::new("directional-entry"), entering));
    if entering {
        // Supply a complete Tab tap. Keep the original physical key and its release paired.
        keys(raw, 16384, false);
    }
}

pub fn highlight(ctx: &Context) {
    let id = eframe::egui::Id::new("focus-ring");
    let (nav, pointer) = ctx.input(|i| {
        (
            i.events
                .iter()
                .any(|e| matches!(e, Event::Key { pressed: true, .. })),
            i.pointer.any_pressed(),
        )
    });
    let show = ctx.data_mut(|d| {
        if nav || pointer {
            d.insert_temp(id, nav);
        }
        d.get_temp::<bool>(id).unwrap_or(false)
    });
    let current = ctx.memory(|m| m.focused());
    ctx.data_mut(|d| {
        let id = Id::new("last-focus");
        if let Some(key) = current {
            d.insert_temp(id, key);
        } else {
            d.remove::<Id>(id);
        }
    });
    if nav {
        ctx.request_repaint();
    }
    if show
        && let Some(key) = current
        && let Some(r) = ctx.read_response(key)
    {
        let rect = r.interact_rect.intersect(ctx.screen_rect());
        if rect.is_positive() && rect.area() < ctx.screen_rect().area() * 0.85 {
            ctx.debug_painter().rect_stroke(
                rect.expand(3.),
                8.,
                (5., Color32::BLACK),
                eframe::egui::StrokeKind::Outside,
            );
            ctx.debug_painter().rect_stroke(
                rect.expand(2.),
                7.,
                (2., ctx.style().visuals.hyperlink_color),
                eframe::egui::StrokeKind::Outside,
            );
        }
    }
}

fn keys(raw: &mut RawInput, pressed: u16, playing: bool) {
    for (mask, key) in [
        (1, if playing { Key::G } else { Key::ArrowUp }),
        (2, if playing { Key::S } else { Key::ArrowDown }),
        (4, Key::ArrowLeft),
        (8, Key::ArrowRight),
        (16, if playing { Key::G } else { Key::Enter }),
        (32, Key::Escape),
        (16384, Key::Tab),
        (256, Key::PageUp),
        (512, Key::PageDown),
        (4096, if playing { Key::Space } else { Key::Enter }),
        (8192, Key::Escape),
    ] {
        if pressed & mask != 0 {
            for down in [true, false] {
                raw.events.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed: down,
                    repeat: false,
                    modifiers: Default::default(),
                });
            }
        }
    }
}

#[test]
fn confirm_changes_during_playback() {
    for (playing, expected) in [(false, Key::Enter), (true, Key::Space)] {
        let mut raw = RawInput::default();
        keys(&mut raw, 4096, playing);
        assert!(matches!(raw.events[0],Event::Key{key,pressed:true,..} if key==expected));
        assert_eq!(raw.events.len(), 2);
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires a connected XInput device"]
fn detects_connected_controller() {
    assert!(buttons().is_some(), "No controller connected");
}

#[test]
fn controller_menu_confirms_a_switch() {
    use eframe::egui::*;
    let ctx = Context::default();
    let mut enabled = false;
    let mut draw = |mask| {
        let mut raw = RawInput::default();
        keys(&mut raw, mask, false);
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                crate::player::panel::switch(ui, "Test", &mut enabled);
            });
        });
        enabled
    };
    assert!(!draw(0));
    assert!(!draw(16384));
    assert!(!draw(0));
    assert!(draw(4096));
}

pub fn focus_start(r: &eframe::egui::Response) {
    let id = eframe::egui::Id::new("directional-entry");
    if r.ctx
        .data_mut(|d| d.remove_temp::<bool>(id))
        .unwrap_or(false)
    {
        r.request_focus();
    }
}

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Rect, RichText, ScrollArea, Sense, Ui, Vec2, vec2,
};

/// Arrow focus is committed at the end of an egui pass. Compare the actual id
/// across passes and issue the request before the owning scroll area closes.
pub trait FollowFocus {
    fn follow<T>(
        self,
        ui: &mut Ui,
        draw: impl FnOnce(&mut Ui) -> T,
    ) -> egui::scroll_area::ScrollAreaOutput<T>;
}
impl FollowFocus for ScrollArea {
    fn follow<T>(
        self,
        ui: &mut Ui,
        draw: impl FnOnce(&mut Ui) -> T,
    ) -> egui::scroll_area::ScrollAreaOutput<T> {
        self.show(ui, |ui| {
            let result = draw(ui);
            follow_focus(ui);
            result
        })
    }
}

fn follow_focus(ui: &Ui) {
    let Some(id) = ui.memory(|m| m.focused()) else {
        return;
    };
    if ui.data(|d| d.get_temp::<Id>(Id::new("last-focus"))) == Some(id) {
        return;
    }
    let Some(r) = ui.ctx().read_response(id) else {
        return;
    };
    if r.layer_id != ui.layer_id() || !ui.min_rect().expand(1.).contains(r.rect.center()) {
        return;
    }
    let clip = ui.clip_rect();
    // A sibling pane clips to a different horizontal range.
    if !clip.x_range().intersects(r.rect.x_range()) && !clip.y_range().intersects(r.rect.y_range())
    {
        return;
    }
    let mut target = r.rect.expand(6.);
    if target.height() > clip.height() {
        target.max.y = target.min.y + clip.height().max(1.) - 1.;
    }
    if !clip.contains_rect(target) {
        ui.scroll_to_rect(target, None);
    }
}

#[test]
fn arrow_focus_scrolls_only_its_pane() {
    let ctx = Context::default();
    let frame = |step: usize, key: Option<Key>| {
        let events = key
            .into_iter()
            .flat_map(|key| {
                [true, false].map(|pressed| Event::Key {
                    key,
                    pressed,
                    physical_key: None,
                    repeat: false,
                    modifiers: Default::default(),
                })
            })
            .collect();
        let mut offsets = [0.; 2];
        let mut shown = false;
        let _ = ctx.run(
            RawInput {
                time: Some(step as f64 * 0.18),
                screen_rect: Some(Rect::from_min_size(Default::default(), vec2(700., 240.))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.columns(2, |cols| {
                        for (i, col) in cols.iter_mut().enumerate() {
                            offsets[i] = ScrollArea::vertical()
                                .id_salt(i)
                                .follow(col, |ui| {
                                    for row in 0..30 {
                                        let r = ui.add_sized(
                                            [190., 38.],
                                            egui::Button::new(format!("Item {row}")),
                                        );
                                        if step == 0 && row == 0 && i == 1 {
                                            r.request_focus();
                                        }
                                        if i == 1 && r.has_focus() {
                                            shown = ui.clip_rect().contains_rect(r.rect);
                                        }
                                    }
                                })
                                .state
                                .offset
                                .y;
                        }
                    });
                });
                highlight(ctx);
            },
        );
        assert_eq!(offsets[0], 0.);
        (offsets[1], shown)
    };
    frame(0, None);
    for step in 1..=14 {
        frame(step, Some(Key::ArrowDown));
    }
    for step in 15..19 {
        frame(step, None);
    }
    let (offset, shown) = frame(19, None);
    assert!(offset > 200. && shown, "offset {offset}, visible {shown}");
    for step in 20..34 {
        frame(step, Some(Key::ArrowUp));
    }
    for step in 34..38 {
        frame(step, None);
    }
    assert_eq!(frame(38, None), (0., true));
}

pub fn shortcuts(ctx: &Context, playing: bool, mini: bool) -> bool {
    let id = Id::new("keyboard-guide");
    let mut open = ctx.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
    let previous = open;
    if !open && crate::presentation::modal(ctx) {
        return false;
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F1)) {
        open = !open;
    }
    if open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        open = false;
    }
    if !open && !mini && !playing {
        let screen = ctx.screen_rect();
        egui::Area::new(id.with("fab"))
            .order(egui::Order::Foreground)
            .default_size(Vec2::splat(44.))
            .fixed_pos(screen.right_bottom() - vec2(68., 64.))
            .movable(false)
            .show(ctx, |ui| {
                let (r, response) = ui.allocate_exact_size(Vec2::splat(44.), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        "Keyboard shortcuts (F1)",
                    )
                });
                let t = if crate::presentation::reduced(ctx) {
                    if response.hovered() { 1. } else { 0. }
                } else {
                    ctx.animate_bool_with_time(id.with("hover"), response.hovered(), 0.13)
                };
                let p = ui.painter();
                let c = r.center();
                let accent = ui.visuals().hyperlink_color;
                p.circle_filled(
                    c,
                    21.,
                    Color32::from_rgba_unmultiplied(18, 15, 30, (132. + 95. * t) as u8),
                );
                p.circle_stroke(c, 21., (1.3, accent.gamma_multiply(0.62 + 0.38 * t)));
                let ink = Color32::from_white_alpha((195. + 60. * t) as u8);
                p.rect_stroke(
                    Rect::from_center_size(c, vec2(24., 16.)),
                    4.,
                    (1.5, ink),
                    egui::StrokeKind::Inside,
                );
                for x in -2..=2 {
                    for y in [-3.5, 0.] {
                        p.circle_filled(c + vec2(4. * x as f32, y), 0.95, ink);
                    }
                }
                p.line_segment([c + vec2(-5., 4.), c + vec2(5., 4.)], (1.5, ink));
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Keyboard shortcuts   ·   F1")
                    .clicked()
                {
                    open = true;
                }
            });
    }
    if open {
        let result = egui::Modal::new(id)
            .frame(
                egui::Frame::NONE
                    .fill(ctx.style().visuals.panel_fill)
                    .corner_radius(18.)
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 72.).clamp(180., 440.));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Keyboard shortcuts").size(21.).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            open = false;
                        }
                    });
                });
                ui.add_space(8.);
                let browse = (
                    "Browse",
                    &[
                        ("Ctrl + K", "Search"),
                        ("Alt + T", "Toggle TV mode while browsing"),
                        ("Alt + 1 / 2 / 3", "Home, Movies, Series"),
                        ("Alt + 4 / 5 / 6", "Downloads, Calendar, Profile"),
                        ("Alt + 7 / 8 / 9", "News, Forum, Watch party"),
                    ][..],
                );
                let player = (
                    "Player",
                    &[
                        ("Space", "Play or pause"),
                        ("Left / Right", "Seek 10 seconds"),
                        ("M", "Mute or unmute"),
                        ("F / P", "Fullscreen or mini player"),
                        ("G / D", "Settings or statistics"),
                        ("S / A", "Subtitles or audio"),
                        ("E / V / C", "Episodes, sources or chat"),
                    ][..],
                );
                let navigation = (
                    "Navigation",
                    &[
                        ("Arrow keys", "Move focus"),
                        ("Tab / Shift + Tab", "Next or previous control"),
                        ("Enter", "Select"),
                        ("Esc", "Close or go back"),
                        ("Shift + F10", "Open card actions"),
                        ("F1", "Toggle this guide"),
                    ][..],
                );
                ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 124.).max(72.))
                    .follow(ui, |ui| {
                        for (title, rows) in if playing {
                            [player, navigation, browse]
                        } else {
                            [navigation, browse, player]
                        } {
                            crate::player::panel::card(ui, title, |ui| {
                                for (shortcut, label) in rows {
                                    ui.horizontal_wrapped(|ui| {
                                        let (rect, _) =
                                            ui.allocate_exact_size(vec2(146., 25.), Sense::hover());
                                        ui.painter().rect_filled(
                                            rect,
                                            6.,
                                            ui.visuals().extreme_bg_color,
                                        );
                                        ui.painter().text(
                                            rect.center(),
                                            Align2::CENTER_CENTER,
                                            *shortcut,
                                            FontId::monospace(13.),
                                            Color32::WHITE,
                                        );
                                        ui.label(*label);
                                    });
                                }
                            });
                            ui.add_space(6.);
                        }
                    });
            });
        if result.should_close() {
            open = false;
        }
    }
    if previous != open {
        ctx.data_mut(|d| d.insert_temp(id, open));
        ctx.request_repaint();
    }
    open
}

#[test]
fn f1_opens_and_escape_closes_guide() {
    let ctx = egui::Context::default();
    for (key, expected) in [(egui::Key::F1, true), (egui::Key::Escape, false)] {
        let mut open = false;
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| open = shortcuts(ctx, false, false),
        );
        assert_eq!(open, expected);
    }
}
