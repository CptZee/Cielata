use eframe::egui::{self, Ui};

// Only index setting labels. Never search field values, credentials or profile data.
const GROUPS: &[(&str, &str)] = &[
    (
        "Profile presets",
        "custom essentials full features data saver privacy create",
    ),
    (
        "Accessibility",
        "larger text controls font size high contrast reduce motion animations keyboard shortcuts guide F1",
    ),
    (
        "Discovery tools",
        "news continue watching advanced search filters watchlist priorities progress recent searches online autocomplete suggestions release notifications smart collections surprise me",
    ),
    (
        "Playback extras",
        "remember mini player size position picture in picture pip bookmarks reliable sources retry interrupted streams lower quality stalls subtitles translation captions libretranslate server language smart prebuffering seamless episode transitions remember source preferences audio normalization dialogue boost five band equalizer eq smart crop gestures sleep timer subtitle presets",
    ),
    (
        "Quick Resume",
        "keep last session ready 5 minutes reuse torrent data restart clear cache disk",
    ),
    (
        "Browsing features",
        "continue mini player picture in picture pip trailers hover news home",
    ),
    (
        "Player features",
        "timeline thumbnail previews buffer network text p2p speed automatically switch failed sources failover low data 1080p 4k adaptive buffering autoplay next episode auto skip intro recap outro floating comments chat",
    ),
    (
        "Display and performance",
        "tv mode controller tint featured banners colors artwork cache memory budget clear posters",
    ),
    ("Catalog", "cinemeta popular new featured"),
    (
        "Language and region",
        "audio language translated catalog titles wikidata country favorite genres",
    ),
    (
        "Homepage rows",
        "home page reorder hide move rename following because watched recommended popular",
    ),
];

pub struct Filter(Vec<String>);
impl Filter {
    fn new(text: &str) -> Self {
        Self(
            text.to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }
    pub fn matches(&self, name: &str) -> bool {
        if self.0.is_empty() {
            return true;
        }
        let tags = GROUPS.iter().find(|g| g.0 == name).map_or("", |g| g.1);
        let key = format!("{} {tags}", name.to_lowercase());
        self.0.iter().all(|part| key.contains(part))
    }
    pub fn section(&self, ui: &mut Ui, name: &str, body: impl FnOnce(&mut Ui)) {
        if self.matches(name) {
            crate::title::section(ui, name, body);
        }
    }
}

pub fn search(ui: &mut Ui, query: &mut String) -> Filter {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 94.).clamp(80., 560.);
        let field = ui.add(
            egui::TextEdit::singleline(query)
                .id_salt("preferences-search")
                .hint_text("Search settings")
                .char_limit(80)
                .desired_width(width)
                .margin(egui::Margin::symmetric(10, 8)),
        );
        if !query.is_empty()
            && (ui.button("Clear").clicked()
                || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))))
        {
            query.clear();
            field.request_focus();
        }
    });
    let filter = Filter::new(query);
    if !filter.0.is_empty() {
        let n = GROUPS.iter().filter(|g| filter.matches(g.0)).count();
        match n {
            0 => ui.label("No matching preferences. Try “audio”, “cache” or “motion”."),
            1 => ui.weak("1 matching section"),
            _ => ui.weak(format!("{n} matching sections")),
        };
    }
    filter
}

#[test]
fn settings_filter_uses_labels_and_aliases() {
    for (group, _) in GROUPS {
        assert!(Filter::new("").matches(group));
        assert!(Filter::new(group).matches(group));
    }
    assert!(Filter::new("  SKIP auto-intro ").matches("Player features"));
    assert!(Filter::new("PiP").matches("Browsing features"));
    assert!(!Filter::new("PiP").matches("Accessibility"));
    assert!(Filter::new("reduce motion").matches("Accessibility"));
    assert!(
        GROUPS
            .iter()
            .all(|g| !Filter::new("missing-setting").matches(g.0))
    );
}
