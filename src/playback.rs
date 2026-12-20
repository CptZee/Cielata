use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Timing {
    start: u32,
    length: u32,
    tail: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Playback {
    pub extras: crate::extras::Extras,
    pub quick_resume: bool,
    pub disk_resume: bool,
    pub hover_trailers: bool,
    pub home_news: bool,
    pub thumbnails: bool,
    pub buffer_network_text: bool,
    pub browse_mini: bool,
    pub failover: bool,
    pub recap: bool,
    pub adaptive: bool,
    pub tv_mode: bool,
    pub large_text: bool,
    pub high_contrast: bool,
    pub reduce_motion: bool,
    pub cache_mb: usize,
    pub artwork_tint: bool,
    pub floating_chat: bool,
    pub autoplay: bool,
    pub low_data: bool,
    pub speed: f64,
    pub sub_size: f64,
    pub sub_language: String,
    pub sub_service: Option<u64>,
    pub sharp_subtitles: bool,
    pub sub_color: String,
    pub sub_border: f64,
    pub buffer: u32,
    pub(crate) intro: bool,
    pub(crate) outro: bool,
    pub(crate) segments: BTreeMap<String, [Option<[u32; 2]>; 2]>,
    timings: BTreeMap<String, Timing>,
}
impl Default for Playback {
    fn default() -> Self {
        Self {
            extras: Default::default(),
            quick_resume: true,
            disk_resume: true,
            hover_trailers: true,
            home_news: true,
            thumbnails: true,
            buffer_network_text: false,
            browse_mini: true,
            failover: true,
            recap: false,
            adaptive: true,
            tv_mode: false,
            large_text: false,
            high_contrast: false,
            reduce_motion: false,
            cache_mb: 96,
            artwork_tint: true,
            floating_chat: true,
            autoplay: true,
            low_data: false,
            speed: 1.,
            sub_size: 1.,
            sub_language: String::new(),
            sub_service: None,
            sharp_subtitles: true,
            sub_color: "white".into(),
            sub_border: 2.,
            buffer: 20,
            intro: true,
            outro: true,
            segments: Default::default(),
            timings: Default::default(),
        }
    }
}

impl Playback {
    pub fn controls(&mut self, ui: &mut egui::Ui, m: &Value) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
            if m["type"] == "series" {
                controls::toggle(ui, "Play next episode", &mut self.autoplay);
            }
            controls::toggle(ui, "Low data", &mut self.low_data);
            controls::toggle(ui, "Auto-skip intro", &mut self.intro);
            controls::toggle(ui, "Auto-skip outro", &mut self.outro);
        });
        if self.intro || self.outro {
            let id = field(m, "id");
            let mut timing = self.timings.get(id).copied().unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().interact_size = egui::vec2(68., 34.);
                ui.spacing_mut().item_spacing = egui::vec2(12., 6.);
                for (enabled, name, value) in [
                    (self.intro, "Intro starts", &mut timing.start),
                    (self.intro, "Intro length", &mut timing.length),
                    (self.outro, "Final credits", &mut timing.tail),
                ] {
                    if enabled {
                        ui.allocate_ui_with_layout(
                            egui::vec2(176., 34.),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 6.;
                                ui.add_sized(
                                    [100., 34.],
                                    egui::Label::new(name).halign(egui::Align::Min),
                                );
                                ui.push_id((id, name), |ui| {
                                    ui.add_sized(
                                        [68., 34.],
                                        egui::DragValue::new(value).range(0..=7200).suffix(" s"),
                                    )
                                    .on_hover_text("Zero uses chapter markers");
                                });
                            },
                        );
                    }
                }
                if ui.add(controls::action("Reset")).clicked() {
                    if self.intro {
                        timing.start = 0;
                        timing.length = 0;
                    }
                    if self.outro {
                        timing.tail = 0;
                    }
                }
            });
            if timing.length == 0 && timing.tail == 0 && timing.start == 0 {
                self.timings.remove(id);
            } else {
                self.timings.insert(id.to_owned(), timing);
            }
        }
    }
    pub(crate) fn legacy(&self, key: &str, d: u32) -> [Option<[u32; 2]>; 2] {
        let t = self
            .timings
            .get(key.split(':').next().unwrap_or(key))
            .copied()
            .unwrap_or_default();
        let end = t.start.saturating_add(t.length);
        let intro = t.length > 0 && end < d;
        [
            intro.then_some([t.start, end]),
            (t.tail > 0 && t.tail < d && (!intro || d - t.tail >= end)).then(|| [d - t.tail, d]),
        ]
    }
    pub fn script(&self, _title: &str, party: Option<&party::Bridge>) -> String {
        // Scope script settings to this handle. No process-global environment changes.
        let mut lua = String::from("local settings={}\n");
        for (key, value) in [
            ("HOST", u8::from(party.is_some_and(|p| p.host)).to_string()),
            (
                "BRIDGE",
                party
                    .map(|p| p.dir.to_string_lossy().to_string())
                    .unwrap_or_default(),
            ),
        ] {
            let escaped = value
                .as_bytes()
                .iter()
                .map(|b| format!("\\{b:03}"))
                .collect::<String>();
            lua.push_str(&format!("settings.CIELATA_{key}=\"{escaped}\"\n"));
        }
        lua.push_str("local function setting(k) return settings[k] end\n");
        lua.push_str(&include_str!("autoskip.lua").replace("os.getenv(", "setting("));
        lua
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_per_title_settings() {
        let mut playback = Playback::default();
        assert!(playback.intro && playback.outro);
        playback.outro = false;
        playback.timings.insert(
            "tt123".into(),
            Timing {
                start: 75,
                length: 90,
                tail: 0,
            },
        );
        let mut storage = Memory(None);
        eframe::set_value(&mut storage, "playback", &playback);
        let restored: Playback = eframe::get_value(&storage, "playback").unwrap();
        assert!(restored.intro && !restored.outro);
        assert_eq!(restored.timings["tt123"].length, 90);
        assert!(!restored.timings.contains_key("tt456"));
    }
    struct Memory(Option<String>);
    impl eframe::Storage for Memory {
        fn get_string(&self, _: &str) -> Option<String> {
            self.0.clone()
        }
        fn set_string(&mut self, _: &str, v: String) {
            self.0 = Some(v)
        }
        fn flush(&mut self) {}
    }
}

#[test]
fn feature_preferences_round_trip() {
    let mut p: Playback = serde_json::from_str("{}").unwrap();
    assert!(p.quick_resume && p.disk_resume && p.hover_trailers && p.thumbnails && p.home_news);
    p.quick_resume = false;
    p.disk_resume = false;
    p.home_news = false;
    p.hover_trailers = false;
    p.thumbnails = false;
    assert!(!p.buffer_network_text);
    p.buffer_network_text = true;
    let saved: Playback = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert!(
        saved.buffer_network_text
            && !saved.quick_resume
            && !saved.disk_resume
            && !saved.home_news
            && !saved.hover_trailers
            && !saved.thumbnails
    );
}
