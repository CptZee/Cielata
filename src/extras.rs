use super::*;
use player::panel::switch;

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Extras {
    pub prebuffer: bool,
    pub seamless: bool,
    #[serde(rename = "remember_with_consent")]
    pub remember: bool,
    #[serde(skip)]
    pub review_source: bool,
    pub source_approved: bool,
    pub normalize: bool,
    pub equalizer: bool,
    pub bands: [i8; 5],
    pub dialogue: bool,
    pub remember_window: bool,
    pub window: Option<[f32; 4]>,
    pub bookmarks: bool,
    pub marks: std::collections::BTreeMap<String, Vec<(u64, String)>>,
    pub adjust_quality: bool,
    pub retry_once: bool,
    pub reliable: bool,
    pub translate: bool,
    pub server: String,
    pub target: String,
    pub crop: bool,
    pub gestures: bool,
    pub styled: bool,
    pub mono: bool,
    pub background: u8,
    pub lift: u8,
    pub learned: Option<sources::Preference>,
    presets: [Option<Style>; 2],
    pub sleep: bool,
    pub minutes: u16,
    #[serde(skip)]
    pub started: Option<std::time::Instant>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Style {
    mono: bool,
    background: u8,
    lift: u8,
    color: String,
    size: f64,
    border: f64,
}
impl Extras {
    pub fn due(&mut self, ended: bool) -> bool {
        if !self.sleep {
            return false;
        }
        let elapsed = self
            .started
            .get_or_insert_with(std::time::Instant::now)
            .elapsed();
        if (self.minutes == 0 && ended)
            || (self.minutes > 0 && elapsed >= Duration::from_secs(self.minutes as u64 * 60))
        {
            self.sleep = false;
            self.started = None;
            return true;
        }
        false
    }
    pub fn preference(&self) -> Option<&sources::Preference> {
        self.learned.as_ref().filter(|_| self.remember)
    }
}
pub fn settings(ui: &mut egui::Ui, p: &mut playback::Playback) -> bool {
    let e = &mut p.extras;
    let before = e.clone();
    let old = (p.sub_size, p.sub_border, p.sub_color.clone());
    switch(
        ui,
        "Remember mini-player size and position",
        &mut e.remember_window,
    );
    switch(ui, "Playback bookmarks", &mut e.bookmarks);
    switch(ui, "Prefer reliable sources", &mut e.reliable);
    switch(ui, "Retry interrupted streams once", &mut e.retry_once);
    if e.retry_once {
        ui.weak("Reconnect to the same source before trying alternatives. Skips local files and watch parties.");
    }
    switch(
        ui,
        "Suggest lower quality after repeated stalls",
        &mut e.adjust_quality,
    );
    switch(ui, "Subtitle translation", &mut e.translate);
    if e.translate {
        ui.weak("LibreTranslate receives text captions only after you approve this video. Use HTTPS or localhost. No API key required by the app.");
        ui.add(
            egui::TextEdit::singleline(&mut e.server)
                .hint_text("Server URL · http://localhost:5000")
                .desired_width(ui.available_width()),
        );
        ui.add(
            egui::TextEdit::singleline(&mut e.target).hint_text("Target language code, e.g. es"),
        );
    }
    ui.separator();
    switch(ui, "Smart prebuffering", &mut e.prebuffer);
    if e.prebuffer {
        ui.weak("Prepare one episode near the end. Uses extra data and may connect to torrent peers. Paused in Low data mode and parties.");
    }
    switch(ui, "Seamless episode transitions", &mut e.seamless);
    if e.seamless {
        ui.weak(if p.autoplay {
            "Skip the countdown when the episode ends."
        } else {
            "Turn on Play next episode for automatic transitions."
        });
    }
    if crate::privacy::consent(
        ui,
        "Remember source preferences",
        "Use the provider, resolution, codec and release group of your manual selections on this device for Smart Play. Turning off clears the preference.",
        &mut e.remember,
        &mut e.review_source,
        &mut e.source_approved,
    ) {
        e.learned = None;
    }
    if e.remember {
        ui.weak("Smart Play favors your last manual provider, quality, codec and release group.");
        if e.learned.is_some() && ui.button("Forget source preferences").clicked() {
            e.learned = None;
        }
    }
    switch(ui, "Audio normalization", &mut e.normalize);
    switch(ui, "Dialogue boost", &mut e.dialogue);
    switch(ui, "Five-band equalizer", &mut e.equalizer);
    if e.equalizer {
        for (label, gain) in ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"]
            .into_iter()
            .zip(&mut e.bands)
        {
            ui.add(egui::Slider::new(gain, -10..=10).suffix(" dB").text(label));
        }
        if ui.button("Reset bands").clicked() {
            e.bands = [0; 5];
        }
    }
    switch(ui, "Smart crop", &mut e.crop);
    if e.crop {
        ui.weak("Fill the player by cropping the edges of wide or tall video.");
    }
    switch(ui, "Playback gestures", &mut e.gestures);
    if e.gestures {
        ui.weak("Double-click the sides to seek 10 seconds or the center for fullscreen. Scroll for volume. Hold Shift for 2× speed.");
    }
    if switch(ui, "Sleep timer", &mut e.sleep) {
        e.started = None;
    }
    if e.sleep {
        ui.horizontal_wrapped(|ui| {
            for (minutes, label) in [
                (0, "End of video"),
                (15, "15 min"),
                (30, "30 min"),
                (60, "60 min"),
                (90, "90 min"),
            ] {
                if ui
                    .selectable_value(&mut e.minutes, minutes, label)
                    .changed()
                {
                    e.started = None;
                }
            }
        });
        ui.weak("Stops playback once. The countdown starts with playback and includes pauses. Unavailable during parties.");
    }
    switch(ui, "Subtitle presets", &mut e.styled);
    if e.styled {
        ui.weak("For text subtitles. Image-based subtitles keep their original styling.");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut e.mono, false, "Sans serif");
            ui.selectable_value(&mut e.mono, true, "Monospace");
        });
        ui.label("Background opacity");
        ui.add(egui::Slider::new(&mut e.background, 0..=100).suffix("%"));
        ui.label("Height above bottom");
        ui.add(egui::Slider::new(&mut e.lift, 0..=35).suffix("%"));
        ui.horizontal_wrapped(|ui| {
            for (color, c) in [
                ("white", Color32::WHITE),
                ("yellow", Color32::YELLOW),
                ("cyan", Color32::CYAN),
                ("green", Color32::GREEN),
            ] {
                if ui
                    .selectable_label(p.sub_color == color, RichText::new(color).color(c))
                    .clicked()
                {
                    p.sub_color = color.into();
                }
            }
        });
        ui.add(egui::Slider::new(&mut p.sub_size, 0.5..=2.5).text("Size"));
        ui.add(egui::Slider::new(&mut p.sub_border, 0.0..=5.).text("Outline"));
        for i in 0..2 {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Preset {}", i + 1));
                if ui.button("Save").clicked() {
                    e.presets[i] = Some(Style {
                        mono: e.mono,
                        background: e.background,
                        lift: e.lift,
                        color: p.sub_color.clone(),
                        size: p.sub_size,
                        border: p.sub_border,
                    });
                }
                if ui
                    .add_enabled(e.presets[i].is_some(), egui::Button::new("Apply"))
                    .clicked()
                    && let Some(style) = &e.presets[i]
                {
                    e.mono = style.mono;
                    e.background = style.background;
                    e.lift = style.lift;
                    p.sub_color = style.color.clone();
                    p.sub_size = style.size;
                    p.sub_border = style.border;
                }
            });
        }
    }
    *e != before || old != (p.sub_size, p.sub_border, p.sub_color.clone())
}
#[test]
fn opt_in_and_timer() {
    let mut p: playback::Playback = serde_json::from_str("{}").unwrap();
    assert!(p.extras == Extras::default());
    p.extras.sleep = true;
    assert!(!p.extras.due(false));
    assert!(p.extras.due(true));
    assert!(!p.extras.due(true));
    p.extras.sleep = true;
    p.extras.minutes = 15;
    p.extras.started = Some(std::time::Instant::now() - Duration::from_secs(901));
    assert!(p.extras.due(false));
}
