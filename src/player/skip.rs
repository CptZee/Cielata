use super::{Cmd, Engine, Player, State, clock};
use crate::{Job, library::Library, playback::Playback};
use eframe::egui::*;
use serde_json::json;

type Range = [u32; 2];
const TYPES: [&str; 2] = ["intro", "outro"];
#[derive(Default)]
pub(super) struct Skip {
    key: String,
    storage: String,
    duration: u32,
    drafts: [Range; 2],
    auto_done: [bool; 3],
    pending: Option<(usize, f64)>,
    shared: [Option<(Range, u64)>; 2],
    request: Option<Job>,
    saving: Option<&'static str>,
    action: Option<(&'static str, usize)>,
    message: String,
    signed: bool,
    kind: usize,
}
fn valid(i: usize, [start, end]: Range, d: u32) -> bool {
    start < end && end <= d && end - start < d && (i == 1 || end < d)
}
fn chapter_kind(title: &str) -> Option<usize> {
    match title
        .trim()
        .trim_start_matches(|c: char| c.is_ascii_digit() || " .:-".contains(c))
        .to_ascii_lowercase()
        .as_str()
    {
        "intro" | "opening" | "op" | "opening credits" | "opening theme" | "title sequence"
        | "main titles" => Some(0),
        "outro" | "ending" | "ed" | "credits" | "end credits" | "closing credits"
        | "ending theme" => Some(1),
        "recap" | "previously" | "previously on" | "previous episode" => Some(2),
        v if v.starts_with("previously on ")
            || v.starts_with("previously on:")
            || v.starts_with("recap: ")
            || v.starts_with("recap - ")
            || v.ends_with(" episode recap") =>
        {
            Some(2)
        }
        _ => None,
    }
}
pub(super) fn chapters(engine: &Engine, count: u32, d: u32) -> [Option<Range>; 3] {
    let mut result = [None; 3];
    let time = |n| {
        engine
            .string(&format!("chapter-list/{n}/time"))
            .parse::<f64>()
            .ok()
            .map(|n| n.round() as u32)
    };
    for n in 0..count {
        let Some(i) = chapter_kind(&engine.string(&format!("chapter-list/{n}/title"))) else {
            continue;
        };
        if let Some(a) = time(n)
            && let Some(b) = time(n + 1).or_else(|| (i == 1).then_some(d))
            && valid(i, [a, b], d)
        {
            result[i] = Some([a, b]);
        }
    }
    result
}
impl Player {
    pub fn sync_timings(&mut self, ctx: &Context, library: &Library) {
        if !self.can_seek() {
            return;
        }
        let Some((_, len, _)) = self.progress() else {
            return;
        };
        let d = len.round() as u32;
        if !(2..=604800).contains(&d) {
            return;
        }
        let signed = self.catalog && library.signed_in() && self.key.starts_with("tt");
        let skip = &mut self.skip;
        if skip.duration != d || skip.signed != signed {
            let key = if self.key.is_empty() {
                format!("local-{:x}", Id::new(&self.current).value())
            } else {
                self.key.clone()
            };
            let storage = format!("{key}/{d}");
            let saved = self
                .prefs
                .segments
                .get(&storage)
                .copied()
                .unwrap_or_default();
            *skip = Skip {
                key,
                storage,
                duration: d,
                signed,
                drafts: [saved[0].unwrap_or([0, 0]), saved[1].unwrap_or([0, d])],
                action: signed.then_some(("list", 0)),
                ..Default::default()
            };
        }
        if let Some((action, i)) = skip.action.take() {
            let [start, end] = skip.drafts[i];
            skip.saving = Some(action);
            skip.request = Some(library.timings(
                ctx,
                json!({
                    "action":action,"media":skip.key,"runtime":d,"kind":TYPES[i],
                    "start":start,"end":end
                }),
            ));
            skip.message = match action {
                "submit" => "Submitting…",
                "remove" => "Removing…",
                _ => "Checking shared timings…",
            }
            .into();
        }
        if let Some(result) = skip.request.as_mut().and_then(Job::poll) {
            match result {
                Ok(data) => {
                    skip.shared = [None; 2];
                    for v in data["segments"].as_array().into_iter().flatten() {
                        if let Some(i) = TYPES.iter().position(|k| v["kind"] == *k)
                            && let Ok(range) =
                                serde_json::from_value::<Range>(json!([v["start"], v["end"]]))
                            && valid(i, range, d)
                        {
                            skip.shared[i] = Some((range, v["votes"].as_u64().unwrap_or_default()));
                        }
                    }
                    skip.message = match skip.saving {
                        Some("submit") => "Timing submitted.",
                        Some("remove") => "Your submission was removed.",
                        _ => "",
                    }
                    .into();
                }
                Err(err) => skip.message = format!("Shared timings unavailable. {err}"),
            }
            skip.request = None;
        }
    }
}
impl Skip {
    fn range(&self, i: usize, s: &State, p: &Playback) -> Option<(Range, &'static str)> {
        let saved = p.segments.get(&self.storage).and_then(|v| v[i]);
        let shared = self.shared[i]
            .filter(|(_, votes)| *votes >= 2)
            .map(|(r, _)| r);
        [
            (saved, "Private"),
            (p.legacy(&self.key, self.duration)[i], "Title settings"),
            (s.chapters[i], "Chapter"),
            (shared, "Community"),
        ]
        .into_iter()
        .find_map(|(r, label)| {
            r.filter(|r| valid(i, *r, self.duration))
                .map(|r| (r, label))
        })
    }
    pub(super) fn overlay(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        s: &State,
        p: &Playback,
        send: &impl Fn(Cmd),
    ) {
        let Some((i, [_, end])) = (0..3).find_map(|i| {
            let r = if i == 2 {
                s.recap?
            } else {
                self.range(i, s, p)?.0
            };
            (s.position >= r[0] as f64 && s.position < r[1] as f64).then_some((i, r))
        }) else {
            self.pending = None;
            return;
        };
        let auto = [p.intro, p.outro, p.recap][i] && !self.auto_done[i] && !s.paused;
        let now = ui.input(|i| i.time);
        if !auto {
            self.pending = None;
        }
        let deadline = if auto {
            if self.pending.map(|v| v.0) != Some(i) {
                self.pending = Some((i, now + 2.));
            }
            self.pending.unwrap().1
        } else {
            f64::INFINITY
        };
        let mut text = format!("Skip {}", ["intro", "outro", "recap"][i]);
        if auto {
            text.push_str(&format!("  ·  {}s", (deadline - now).ceil().max(0.) as u32));
        }
        let target = Rect::from_min_size(rect.right_bottom() - vec2(190., 166.), vec2(162., 42.));
        let click = ui
            .put(
                target,
                Button::new(RichText::new(text).strong().color(Color32::WHITE))
                    .fill(ui.visuals().selection.bg_fill)
                    .corner_radius(8.),
            )
            .clicked();
        if auto
            && ui
                .put(
                    target.translate(vec2(-144., 0.)),
                    Button::new("Keep watching"),
                )
                .clicked()
        {
            self.auto_done[i] = true;
            self.pending = None;
        } else if click || now >= deadline {
            self.auto_done[i] = true;
            self.pending = None;
            send(Cmd::Skip((end as f64).min(s.duration - 0.08)));
        }
    }
    pub(super) fn editor(&mut self, ui: &mut Ui, s: &State, p: &mut Playback, catalog: bool) {
        if self.duration == 0 {
            ui.weak("Waiting for video duration…");
            return;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.kind, 0, "Intro");
            ui.selectable_value(&mut self.kind, 1, "Outro");
        });
        let i = self.kind;
        let active = self.range(i, s, p);
        if let Some(([a, b], source)) = active {
            ui.label(format!(
                "{source}  ·  {} – {}",
                clock(a as f64),
                clock(b as f64)
            ));
        } else {
            ui.label("No timing available. Mark the start and end below.");
        }
        if let Some(([a, b], votes)) = self.shared[i] {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{} – {}  ·  {votes} votes",
                    clock(a as f64),
                    clock(b as f64)
                ));
                if ui.button("Use suggestion").clicked() {
                    self.drafts[i] = [a, b];
                }
            });
        }
        for (j, label) in ["Start", "End"].iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.add_sized([46., 30.], Label::new(*label));
                let value = &mut self.drafts[i][j];
                ui.add(DragValue::new(value).range(0..=self.duration).suffix(" s"));
                ui.monospace(clock(*value as f64));
                if ui.button("Set to now").clicked() {
                    *value = (s.position.round() as u32).min(self.duration);
                }
            });
        }
        let r = self.drafts[i];
        let ok = valid(i, r, self.duration)
            && self.range(1 - i, s, p).is_none_or(|(other, _)| {
                if i == 0 {
                    r[1] <= other[0]
                } else {
                    r[0] >= other[1]
                }
            });
        if !ok {
            ui.weak("Choose a valid range that doesn’t overlap the other segment.");
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(ok, Button::new("Save privately")).clicked() {
                p.segments.entry(self.storage.clone()).or_default()[i] = Some(r);
                self.auto_done[i] = false;
                self.message = "Saved on this device.".into();
            }
            if let Some(saved) = p.segments.get_mut(&self.storage)
                && saved[i].is_some()
                && ui.button("Clear private timing").clicked()
            {
                saved[i] = None;
                self.message = "Private timing cleared.".into();
            }
        });
        if self.signed {
            ui.weak("Shared timings apply to this video and runtime. Two matching votes enable automatic skips.");
            ui.add_enabled_ui(self.request.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(ok, Button::new("Save & submit to community"))
                        .clicked()
                    {
                        p.segments.entry(self.storage.clone()).or_default()[i] = Some(r);
                        self.auto_done[i] = false;
                        self.action = Some(("submit", i));
                    }
                    if ui.button("Withdraw mine").clicked() {
                        self.action = Some(("remove", i));
                    }
                    if ui.button("Refresh").clicked() {
                        self.action = Some(("list", i));
                    }
                });
            });
        } else if catalog {
            ui.weak("Sign in from Profile to share timings.");
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
    }
}
#[test]
fn manual_and_automatic_skip() {
    for manual in [true, false] {
        let ctx = Context::default();
        let mut skip = Skip {
            duration: 120,
            ..Default::default()
        };
        let mut p = Playback::default();
        p.intro = !manual;
        let s = State {
            duration: 120.,
            position: 10.,
            chapters: [Some([5, 30]), None],
            ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let pos = pos2(530., 215.);
        for frame in 0..5 {
            let mut events = vec![Event::PointerMoved(pos)];
            if manual && (frame == 1 || frame == 2) {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: frame == 1,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(
                RawInput {
                    time: Some(frame as f64 * if manual { 0.05 } else { 1. }),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        skip.overlay(
                            ui,
                            Rect::from_min_size(Pos2::ZERO, vec2(640., 360.)),
                            &s,
                            &p,
                            &|cmd| tx.send(cmd).unwrap(),
                        );
                    });
                },
            );
        }
        assert!(matches!(rx.try_recv(),Ok(Cmd::Skip(t)) if t==30.));
        assert!(rx.try_recv().is_err());
    }
}
#[test]
fn segment_priority_and_validation() {
    let mut skip = Skip {
        duration: 100,
        storage: "tt1:1:2/100".into(),
        ..Default::default()
    };
    let mut p = Playback::default();
    let mut s = State::default();
    assert!(!valid(0, [0, 100], 100));
    assert!(!valid(1, [20, 19], 100));
    assert!(valid(1, [80, 100], 100));
    assert_eq!(chapter_kind("02. Opening Credits"), Some(0));
    assert_eq!(chapter_kind("Ending Theme"), Some(1));
    assert_eq!(chapter_kind("Previously on Dexter"), Some(2));
    assert_eq!(chapter_kind("Chapter 2"), None);
    skip.shared[0] = Some(([5, 25], 1));
    assert!(skip.range(0, &s, &p).is_none());
    skip.shared[0] = Some(([5, 25], 2));
    assert_eq!(skip.range(0, &s, &p).unwrap().0, [5, 25]);
    s.chapters[0] = Some([5, 22]);
    assert_eq!(skip.range(0, &s, &p).unwrap().0, [5, 22]);
    p.segments
        .insert(skip.storage.clone(), [Some([6, 21]), None]);
    assert_eq!(skip.range(0, &s, &p).unwrap().0, [6, 21]);
    skip.storage = "tt1:1:3/100".into();
    assert_eq!(skip.range(0, &s, &p).unwrap().0, [5, 22]);
}

#[test]
fn descriptive_recap_markers() {
    for name in [
        "01. Previously on: Example",
        "RECAP - Season 1",
        "Recap: last week",
        "Previous episode recap",
    ] {
        assert_eq!(chapter_kind(name), Some(2));
    }
    assert_eq!(chapter_kind("A recap of our plans"), None);
}
