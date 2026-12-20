use crate::{library::Library, playback::Playback, player::panel::switch};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
enum Kind {
    Saver,
    Privacy,
    #[default]
    Essentials,
    Full,
    Custom,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Saver => "Data Saver",
            Self::Privacy => "Privacy",
            Self::Essentials => "Essentials",
            Self::Full => "Full Features",
            Self::Custom => "Custom",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::Saver => {
                "Hides 1080p and 4K sources. Pauses trailers, news, autoplay, thumbnail previews and preloading."
            }
            Self::Privacy => {
                "Starts in Private mode. Pauses history and activity sharing. Turns off library sync, source learning, trailers, news and Quick Resume. Existing data remains."
            }
            Self::Essentials => {
                "News, mini player, automatic failover and intro skipping. Start each episode yourself. No hover trailers or preloading."
            }
            Self::Full => {
                "Adds trailers, timeline previews, autoplay, recap skipping, preloading, seamless playback, gestures and floating comments."
            }
            Self::Custom => {
                "Name your own combination of playback and browsing settings. Saved on this device for this profile."
            }
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Options {
    saver: bool,
    private: bool,
    trailers: bool,
    news: bool,
    thumbs: bool,
    mini: bool,
    autoplay: bool,
    resume: bool,
    failover: bool,
    adaptive: bool,
    intro: bool,
    outro: bool,
    recap: bool,
    comments: bool,
    tint: bool,
    prebuffer: bool,
    seamless: bool,
    gestures: bool,
}
impl Options {
    fn capture(p: &Playback, private: bool) -> Self {
        Self {
            saver: p.low_data,
            private,
            trailers: p.hover_trailers,
            news: p.home_news,
            thumbs: p.thumbnails,
            mini: p.browse_mini,
            autoplay: p.autoplay,
            resume: p.quick_resume,
            failover: p.failover,
            adaptive: p.adaptive,
            intro: p.intro,
            outro: p.outro,
            recap: p.recap,
            comments: p.floating_chat,
            tint: p.artwork_tint,
            prebuffer: p.extras.prebuffer,
            seamless: p.extras.seamless,
            gestures: p.extras.gestures,
        }
    }
    fn builtin(k: Kind) -> Self {
        let full = k == Kind::Full;
        Self {
            saver: k == Kind::Saver,
            private: k == Kind::Privacy,
            trailers: full,
            news: full || k == Kind::Essentials,
            thumbs: full,
            mini: true,
            autoplay: full,
            resume: k != Kind::Privacy,
            failover: true,
            adaptive: true,
            intro: true,
            outro: true,
            recap: full,
            comments: full,
            tint: true,
            prebuffer: full,
            seamless: full,
            gestures: full,
        }
    }
    fn apply(&self, p: &mut Playback, l: &mut Library) {
        p.low_data = self.saver;
        p.hover_trailers = self.trailers;
        p.home_news = self.news;
        p.thumbnails = self.thumbs;
        p.browse_mini = self.mini;
        p.autoplay = self.autoplay;
        p.quick_resume = self.resume;
        p.failover = self.failover;
        p.adaptive = self.adaptive;
        p.intro = self.intro;
        p.outro = self.outro;
        p.recap = self.recap;
        p.floating_chat = self.comments;
        p.artwork_tint = self.tint;
        p.extras.prebuffer = self.prebuffer;
        p.extras.seamless = self.seamless;
        p.extras.gestures = self.gestures;
        l.private = self.private;
        if self.private {
            p.extras.remember = false;
            l.pause_sync();
        }
    }
    fn editor(&mut self, ui: &mut Ui) {
        let mut rows = [
            ("Start in Private mode", &mut self.private),
            ("Low data", &mut self.saver),
            ("News on Home", &mut self.news),
            ("Hover trailers", &mut self.trailers),
            ("Artwork tint", &mut self.tint),
            ("Mini player", &mut self.mini),
            ("Quick Resume", &mut self.resume),
            ("Timeline previews", &mut self.thumbs),
            ("Next episode", &mut self.autoplay),
            ("Automatic failover", &mut self.failover),
            ("Adaptive buffering", &mut self.adaptive),
            ("Skip intro", &mut self.intro),
            ("Skip outro", &mut self.outro),
            ("Skip recap", &mut self.recap),
            ("Floating comments", &mut self.comments),
            ("Preload next episode", &mut self.prebuffer),
            ("Seamless playback", &mut self.seamless),
            ("Gestures", &mut self.gestures),
        ];
        let n = if ui.available_width() >= 520. { 2 } else { 1 };
        for group in rows.chunks_mut(n) {
            ui.columns(n, |cols| {
                for (col, (label, v)) in cols.iter_mut().zip(group) {
                    switch(col, label, v);
                }
            });
        }
        if self.private {
            ui.weak("Private mode also turns off library sync and source learning. Quick Resume stays paused while private.");
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    kind: Kind,
    name: String,
    options: Options,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            kind: Kind::Essentials,
            name: "My preset".into(),
            options: Options::builtin(Kind::Essentials),
        }
    }
}
impl Draft {
    fn label(&self) -> &str {
        if self.kind == Kind::Custom {
            self.name.trim()
        } else {
            self.kind.label()
        }
    }
    fn values(&self) -> Options {
        if self.kind == Kind::Custom {
            self.options.clone()
        } else {
            Options::builtin(self.kind)
        }
    }
    fn valid(&self) -> bool {
        self.kind != Kind::Custom
            || (!self.name.trim().is_empty()
                && ![
                    Kind::Saver,
                    Kind::Privacy,
                    Kind::Essentials,
                    Kind::Full,
                    Kind::Custom,
                ]
                .iter()
                .any(|k| self.name.trim().eq_ignore_ascii_case(k.label())))
    }
    pub fn setup(&mut self, ui: &mut Ui) -> bool {
        let width = ui.available_width().min(600.);
        ui.allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.strong("Profile preset");
            self.choose(ui);
            ui.weak("Change later in Profile > Preferences. Sharing requires separate consent.");
        });
        self.valid()
    }
    fn choose(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            for k in [
                Kind::Saver,
                Kind::Privacy,
                Kind::Essentials,
                Kind::Full,
                Kind::Custom,
            ] {
                if ui
                    .add(
                        Button::new(k.label())
                            .selected(self.kind == k)
                            .min_size(vec2(0., 34.))
                            .corner_radius(9.),
                    )
                    .clicked()
                {
                    self.kind = k;
                }
            }
        });
        ui.add(Label::new(RichText::new(self.kind.description()).line_height(Some(20.))).wrap());
        if self.kind == Kind::Custom {
            ui.add(
                crate::profiles::field_input(&mut self.name)
                    .hint_text("Preset name")
                    .char_limit(32),
            );
            if !self.valid() {
                ui.weak("Choose a name different from the built-in presets.");
            }
            self.options.editor(ui);
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Presets {
    active: Option<Draft>,
    saved: BTreeMap<String, Options>,
    pending: bool,
    #[serde(skip)]
    editor: Option<Draft>,
}
impl Presets {
    pub fn new(d: Draft) -> Self {
        Self {
            active: Some(d),
            pending: true,
            ..Default::default()
        }
    }
    fn apply(&mut self, mut d: Draft, p: &mut Playback, l: &mut Library) {
        if !d.valid() {
            return;
        }
        let values = d.values();
        if d.kind == Kind::Custom {
            d.name = d.name.trim().to_owned();
            self.saved.insert(d.name.clone(), values.clone());
        }
        values.apply(p, l);
        self.active = Some(d);
        self.pending = false;
        self.editor = None;
    }
    pub fn activate(&mut self, p: &mut Playback, l: &mut Library) {
        if let Some(d) = self.active.clone() {
            if self.pending {
                self.apply(d, p, l);
            } else if d.values().private {
                l.private = true;
                l.pause_sync();
                p.extras.remember = false;
            }
        }
    }
    pub fn settings(&mut self, ui: &mut Ui, p: &mut Playback, l: &mut Library) -> bool {
        let mut changed = false;
        crate::title::section(ui, "Profile presets", |ui| {
            let current = Options::capture(p, l.private);
            ui.horizontal_wrapped(|ui| {
                let status = match &self.active {
                    Some(d) if d.values() == current => d.label().to_string(),
                    Some(d) => format!("{} · Modified", d.label()),
                    None => "Current settings".into(),
                };
                ui.colored_label(ui.visuals().hyperlink_color, status);
                if ui.button("Change preset").clicked() {
                    self.editor = Some(self.active.clone().unwrap_or_default());
                }
                if ui.button("Save current as custom").clicked() {
                    self.editor = Some(Draft {
                        kind: Kind::Custom,
                        name: String::new(),
                        options: current,
                    });
                }
            });
            if let Some(d) = &mut self.editor {
                if !self.saved.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Saved presets");
                        for (name, opt) in &self.saved {
                            if ui
                                .selectable_label(d.kind == Kind::Custom && d.name == *name, name)
                                .clicked()
                            {
                                *d = Draft {
                                    kind: Kind::Custom,
                                    name: name.clone(),
                                    options: opt.clone(),
                                };
                            }
                        }
                    });
                }
                d.choose(ui);
                ui.weak("Language, subtitles, accessibility, add-ons and theme stay unchanged. Presets never grant sharing permissions.");
                if l.private && !d.values().private {
                    ui.label("Applying this preset ends Private mode. Previously enabled activity sharing may resume.");
                }
                let exists = self.saved.contains_key(d.name.trim());
                let label = if d.kind != Kind::Custom {
                    "Apply preset"
                } else if self.saved.get(d.name.trim()) == Some(&d.options) {
                    "Apply preset"
                } else if exists {
                    "Update and apply"
                } else {
                    "Save and apply"
                };
                let mut cancel = false;
                ui.horizontal_wrapped(|ui| {
                    changed = ui
                        .add_enabled(
                            d.valid(),
                            Button::new(label)
                                .fill(ui.visuals().selection.bg_fill)
                                .min_size(vec2(130., 36.)),
                        )
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
                if changed {
                    let next = d.clone();
                    self.apply(next, p, l);
                } else if cancel {
                    self.editor = None;
                }
            }
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn named(name: &str) -> Draft {
        Draft {
            kind: Kind::Custom,
            name: name.into(),
            options: Options::builtin(Kind::Saver),
        }
    }
    #[test]
    fn custom_profile_round_trip() {
        let mut p = Playback::default();
        let mut l = Library::default();
        let mut presets = Presets::new(named(" Travel "));
        presets.activate(&mut p, &mut l);
        assert!(p.low_data && !p.hover_trailers);
        presets.apply(
            Draft {
                kind: Kind::Full,
                ..Default::default()
            },
            &mut p,
            &mut l,
        );
        assert!(!p.low_data && p.extras.prebuffer && p.hover_trailers);
        let mut loaded: Presets =
            serde_json::from_str(&serde_json::to_string(&presets).unwrap()).unwrap();
        assert!(loaded.saved["Travel"].saver);
        p.hover_trailers = false;
        loaded.activate(&mut p, &mut l);
        assert!(!p.hover_trailers);
        assert!(Presets::default().saved.is_empty());
        assert!(!named(" privacy ").valid() && !named(" ").valid());
    }
    #[test]
    fn legacy_and_permission_boundaries() {
        let mut p = Playback::default();
        let mut l = Library::default();
        p.tv_mode = true;
        p.sub_language = "eng".into();
        p.reduce_motion = true;
        let before = serde_json::to_value(&p).unwrap();
        Presets::default().activate(&mut p, &mut l);
        assert_eq!(before, serde_json::to_value(&p).unwrap());
        let sharing = serde_json::to_value(&l.sharing).unwrap();
        for k in [Kind::Saver, Kind::Privacy, Kind::Essentials, Kind::Full] {
            let opts = Options::builtin(k);
            opts.apply(&mut p, &mut l);
            assert!(opts == Options::capture(&p, l.private));
            assert!(p.tv_mode && p.reduce_motion && p.sub_language == "eng");
            assert!(!l.choices.personal && !l.choices.insights && !p.extras.remember);
            assert_eq!(sharing, serde_json::to_value(&l.sharing).unwrap());
        }
    }
    #[test]
    fn privacy_resumes_on_unlock() {
        let mut p = Playback::default();
        let mut l = Library::default();
        let mut presets = Presets::new(Draft {
            kind: Kind::Privacy,
            ..Default::default()
        });
        presets.activate(&mut p, &mut l);
        assert!(l.private && !p.quick_resume && !p.hover_trailers);
        l.private = false;
        presets.activate(&mut p, &mut l);
        assert!(l.private);
    }
    #[test]
    fn preset_picker_fits() {
        for w in [360., 520., 600., 1280.] {
            let ctx = Context::default();
            let mut d = named("Travel");
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 1100.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            assert!(d.setup(ui));
                            assert!(ui.min_rect().right() <= w, "{w} {:?}", ui.min_rect());
                        });
                    });
                },
            );
        }
    }
}
