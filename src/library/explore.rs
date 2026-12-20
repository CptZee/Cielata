use super::*;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Explore {
    ignored: BTreeMap<String, String>,
    follows: BTreeSet<String>,
    lists: BTreeMap<String, Vec<Value>>,
    #[serde(skip)]
    draft: String,
    #[serde(skip)]
    franchise: String,
    #[serde(skip)]
    filters: Filters,
    #[serde(skip)]
    night: Night,
    #[serde(skip)]
    pub revision: u64,
}
#[derive(Default)]
struct Filters {
    open: bool,
    year: String,
    country: String,
    minutes: String,
    rating: String,
}
fn runtime(v: &Value) -> Option<u32> {
    if let Some(n) = v.as_u64() {
        return n.try_into().ok();
    }
    let s = v.as_str()?.trim();
    let digits = |s: &str| {
        s.trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .ok()
    };
    if let Some((h, m)) = s.split_once('h') {
        digits(h)?
            .checked_mul(60)?
            .checked_add(digits(m).unwrap_or(0))
    } else {
        digits(s)
    }
}
impl Filters {
    fn matches(&self, m: &Value) -> bool {
        let year = field(m, "releaseInfo")
            .get(..4)
            .or_else(|| field(m, "released").get(..4));
        let rating = m["imdbRating"]
            .as_f64()
            .or_else(|| field(m, "imdbRating").parse().ok());
        (self.year.is_empty()
            || year == Some(self.year.as_str())
            || m["year"]
                .as_u64()
                .is_some_and(|v| v.to_string() == self.year))
            && (self.country.is_empty()
                || m["country"]
                    .to_string()
                    .to_lowercase()
                    .contains(&self.country.trim().to_lowercase()))
            && (self.minutes.is_empty()
                || self
                    .minutes
                    .parse::<u32>()
                    .ok()
                    .zip(runtime(&m["runtime"]))
                    .is_some_and(|(max, n)| n <= max))
            && (self.rating.is_empty()
                || self
                    .rating
                    .parse::<f64>()
                    .ok()
                    .zip(rating)
                    .is_some_and(|(min, r)| r >= min))
    }
}
fn names<'a>(m: &'a Value, k: &str) -> impl Iterator<Item = &'a str> {
    m[k].as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain(field(m, k).split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
impl Explore {
    pub fn empty(&self) -> bool {
        self.lists.is_empty()
    }
    pub fn visible(&self, m: &Value) -> bool {
        !self.ignored.contains_key(field(m, "id"))
    }
    pub fn dismiss(&mut self, m: &Value) {
        let id = field(m, "id").to_owned();
        if self.visible(m) {
            self.ignored.insert(id, field(m, "name").to_owned());
        } else {
            self.ignored.remove(&id);
        }
        self.revision += 1;
    }
    pub fn series_ids(&self) -> impl Iterator<Item = &str> {
        self.follows
            .iter()
            .filter_map(|s| s.strip_prefix("Series · ")?.split_once(" · ").map(|v| v.0))
    }
    pub fn has_follows(&self) -> bool {
        !self.follows.is_empty()
    }
    pub fn follows(&self, m: &Value) -> bool {
        self.follows.iter().any(|f| {
            let Some((kind, value)) = f.split_once(" · ") else {
                return false;
            };
            match kind {
                "Series" => value
                    .split_once(" · ")
                    .is_some_and(|(id, _)| id == field(m, "id")),
                "Franchise" => field(m, "name")
                    .to_lowercase()
                    .contains(&value.to_lowercase()),
                "Actor" => names(m, "cast").any(|v| v.eq_ignore_ascii_case(value)),
                "Director" => names(m, "director").any(|v| v.eq_ignore_ascii_case(value)),
                _ => false,
            }
        })
    }
    pub fn filtered(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut posters::Posters,
        rows: &[Value],
    ) -> Option<Option<Value>> {
        let f = &mut self.filters;
        if !f.open {
            return None;
        }
        let available = rows.iter().any(|m| m["type"] == "movie");
        title::section(ui, "Filter this catalog", |ui| {
            if available {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.night.open, false, "Browse");
                    ui.selectable_value(&mut self.night.open, true, "Movie Night");
                });
            }
            ui.horizontal_wrapped(|ui| {
                for (label, v, width) in [
                    ("Year", &mut f.year, 82.),
                    ("Country", &mut f.country, 146.),
                    ("Min IMDb", &mut f.rating, 108.),
                    ("Max minutes", &mut f.minutes, 132.),
                ] {
                    ui.add(
                        profiles::field_input(v)
                            .hint_text(label)
                            .desired_width(width)
                            .char_limit(42),
                    );
                }
                if ui.button("Reset").clicked() {
                    self.night = Night {
                        open: self.night.open,
                        ..Default::default()
                    };
                    *f = Filters {
                        open: true,
                        ..Default::default()
                    };
                }
            });
            ui.weak("Exact year, country name, IMDb score out of 10 and runtime in minutes. Titles missing a requested field are excluded.");
        });
        let items: Vec<_> = rows.iter().filter(|m| f.matches(m)).collect();
        if available && self.night.open {
            return Some(self.night.show(ui, art, &items, &mut self.lists));
        }
        if items.is_empty() {
            ui.label("No matches in this catalog. Try removing a filter.");
            return Some(None);
        }
        Some(design::shelf(
            ui,
            art,
            &format!("{} matches", items.len()),
            &items,
            true,
        ))
    }
    fn add_list(&mut self, m: Option<&Value>) {
        let name = self.draft.trim().to_owned();
        if name.is_empty() || self.lists.contains_key(&name) {
            return;
        }
        self.lists.insert(name.clone(), Vec::new());
        self.draft.clear();
        if let Some(m) = m {
            Self::toggle(self.lists.get_mut(&name).unwrap(), m);
        }
    }
    fn toggle(list: &mut Vec<Value>, m: &Value) {
        if list.iter().any(|v| v["id"] == m["id"]) {
            list.retain(|v| v["id"] != m["id"]);
            return;
        }
        let mut v = json!({});
        for k in [
            "id",
            "name",
            "type",
            "poster",
            "background",
            "genres",
            "releaseInfo",
            "description",
            "runtime",
            "imdbRating",
        ] {
            v[k] = m[k].clone();
        }
        list.insert(0, v);
    }
    fn create(&mut self, ui: &mut egui::Ui, m: Option<&Value>) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                profiles::field_input(&mut self.draft)
                    .hint_text("New collection name")
                    .desired_width(215.)
                    .char_limit(48),
            );
            if ui
                .add_enabled(
                    !self.draft.trim().is_empty() && !self.lists.contains_key(self.draft.trim()),
                    egui::Button::new(if m.is_some() {
                        "Create and add"
                    } else {
                        "Create collection"
                    }),
                )
                .clicked()
            {
                self.add_list(m);
            }
        });
    }
    pub fn details(&mut self, ui: &mut egui::Ui, m: &Value, personal: bool) {
        title::section(ui, "My collections", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, list) in &mut self.lists {
                    let in_list = list.iter().any(|v| v["id"] == m["id"]);
                    if ui.selectable_label(in_list, label.as_str()).clicked() {
                        Self::toggle(list, m);
                    }
                }
            });
            self.create(ui, Some(m));
            if !personal {
                ui.weak("Enable Personalized picks in Profile > Privacy to follow people and franchises or hide suggestions.");
                return;
            }
        });
        if !personal {
            return;
        }
        title::section(ui, "Follow", |ui| {
            ui.horizontal_wrapped(|ui| {
                if m["type"] == "series" {
                    let key = format!("Series · {} · {}", field(m, "id"), field(m, "name"));
                    if ui
                        .selectable_label(self.follows.contains(&key), "This series")
                        .clicked()
                    {
                        if !self.follows.remove(&key) {
                            self.follows.insert(key);
                        }
                        self.revision += 1;
                    }
                }
                for (role, k) in [("Actor", "cast"), ("Director", "director")] {
                    for name in names(m, k).take(12) {
                        let key = format!("{role} · {name}");
                        if ui
                            .selectable_label(self.follows.contains(&key), name)
                            .on_hover_text(role)
                            .clicked()
                        {
                            if !self.follows.remove(&key) {
                                self.follows.insert(key);
                            }
                            self.revision += 1;
                        }
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    profiles::field_input(&mut self.franchise)
                        .hint_text("Franchise name")
                        .desired_width(215.)
                        .char_limit(60),
                );
                if ui
                    .add_enabled(
                        !self.franchise.trim().is_empty(),
                        egui::Button::new("Follow franchise"),
                    )
                    .on_hover_text("Match this phrase in catalog titles")
                    .clicked()
                {
                    self.follows
                        .insert(format!("Franchise · {}", self.franchise.trim()));
                    self.franchise.clear();
                    self.revision += 1;
                }
                if ui
                    .button(if self.visible(m) {
                        "Not interested"
                    } else {
                        "Restore recommendations"
                    })
                    .clicked()
                {
                    self.dismiss(m);
                }
            });
        });
    }
    pub fn collections(&mut self, ui: &mut egui::Ui, art: &mut posters::Posters) -> Option<Value> {
        let mut pick = None;
        title::section(ui, "My collections", |ui| {
            self.create(ui, None);
            let mut remove = None;
            for (name, list) in &self.lists {
                if list.is_empty() {
                    ui.horizontal(|ui| {
                        ui.strong(name);
                        if ui.link("Remove empty collection").clicked() {
                            remove = Some(name.clone());
                        }
                    });
                } else if let Some(m) =
                    design::shelf(ui, art, name, &list.iter().collect::<Vec<_>>(), false)
                {
                    pick = Some(m);
                }
            }
            if let Some(name) = remove {
                self.lists.remove(&name);
            }
        });
        if !self.follows.is_empty() || !self.ignored.is_empty() {
            title::section(ui, "Following & hidden titles", |ui| {
                ui.weak("Select a follow to remove it, or restore a hidden suggestion.");
                ui.horizontal_wrapped(|ui| {
                    self.follows.retain(|key| {
                        let label = key
                            .strip_prefix("Series · ")
                            .and_then(|s| s.split_once(" · "))
                            .map_or(key.as_str(), |v| v.1);
                        let remove = ui.button(label).clicked();
                        if remove {
                            self.revision += 1;
                        }
                        !remove
                    });
                    self.ignored.retain(|_, name| {
                        let remove = ui.button(format!("Restore · {name}")).clicked();
                        if remove {
                            self.revision += 1;
                        }
                        !remove
                    });
                });
            });
        }
        pick
    }
}
impl Library {
    pub fn discovery_controls(&mut self, ui: &mut egui::Ui, moods: bool) {
        use egui::*;
        Frame::NONE
            .fill(ui.visuals().window_fill)
            .corner_radius(12.)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let wide = ui.available_width() >= 1010. && moods && self.choices.personal;
                let tools = |ui: &mut Ui, open: &mut bool, private: &mut bool| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().interact_size.y = 36.;
                        if ui
                            .add(crate::controls::action(if *open {
                                "Close filters"
                            } else {
                                "Filters"
                            }))
                            .clicked()
                        {
                            *open = !*open;
                        }
                        crate::player::panel::switch(ui, "Private mode", private);
                    });
                };
                if wide {
                    let w = ui.available_width();
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w - 320. - ui.spacing().item_spacing.x);
                            self.choices.picker(ui);
                        });
                        tools(ui, &mut self.explore.filters.open, &mut self.private);
                    });
                } else {
                    if moods {
                        self.choices.picker(ui);
                    }
                    tools(ui, &mut self.explore.filters.open, &mut self.private);
                }
            });
    }
    pub fn record_source(&mut self, key: String, value: u64) {
        if !self.private {
            self.last_sources.insert(key, value);
        }
    }
    pub fn inspiration(&self, index: usize) -> Option<&Value> {
        if !self.choices.personal {
            return None;
        }
        self.titles
            .iter()
            .filter(|m| {
                self.seen(field(m, "id"))
                    && m["genres"].as_array().is_some_and(|g| !g.is_empty())
                    && self.explore.visible(m)
            })
            .nth(index)
    }
}
#[test]
fn filters_and_collections() {
    let v = json!({"id":"tt5","name":"Film","runtime":"1h 45m","country":"Japan","imdbRating":"8.2","releaseInfo":"2012"});
    let f = Filters {
        year: "2012".into(),
        minutes: "105".into(),
        rating: "8".into(),
        country: "japan".into(),
        open: true,
    };
    assert!(f.matches(&v));
    assert!(!f.matches(&json!({})));
    let mut e = Explore::default();
    e.draft = "Weekend".into();
    e.add_list(Some(&v));
    assert_eq!(e.lists["Weekend"].len(), 1);
    e.dismiss(&v);
    assert!(!e.visible(&v));
    e.dismiss(&v);
    assert!(e.visible(&v));
}

#[test]
fn private_playback_skips_history_and_source_learning() {
    let mut lib = Library::default();
    lib.private = true;
    lib.checkpoint(
        &json!({"id":"tt1234567","name":"Film"}),
        "tt1234567",
        50.,
        100.,
        false,
    );
    lib.record_source("tt1234567".into(), 9);
    assert!(lib.progress.is_empty() && lib.last_sources.is_empty() && lib.titles.is_empty());
}

#[test]
fn discovery_layout_fits() {
    use egui::*;
    let mut lib = Library::default();
    lib.choices.personal = true;
    let mut art = posters::Posters::default();
    for width in [460., 980., 1160., 1366., 1920.] {
        let ctx = Context::default();
        lib.resume_cards = Some(vec![json!({"name":"Test","id":"tt1234567"})]);
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    lib.discovery_row(ui, &mut art, &[], "home");
                    let bottom = ui.next_widget_position().y;
                    lib.discovery_controls(ui, true);
                    assert!(ui.next_widget_position().y > bottom + 40.);
                    assert!(
                        ui.min_rect().right() <= width,
                        "{width} {:?}",
                        ui.min_rect()
                    );
                });
            },
        );
    }
}

struct Night {
    open: bool,
    double: bool,
    budget: u32,
    genre: String,
    seed: u64,
    name: String,
}
impl Default for Night {
    fn default() -> Self {
        Self {
            open: false,
            double: false,
            budget: 180,
            genre: String::new(),
            seed: 0,
            name: String::new(),
        }
    }
}
impl Night {
    fn plan<'a>(&self, items: &[&'a Value]) -> Vec<&'a Value> {
        let mut seen = BTreeSet::new();
        let mut movies = items
            .iter()
            .copied()
            .filter_map(|m| {
                let id = field(m, "id");
                if m["type"] != "movie"
                    || id.is_empty()
                    || (!self.genre.is_empty()
                        && !names(m, "genres").any(|g| g.eq_ignore_ascii_case(self.genre.trim())))
                {
                    return None;
                }
                let mins = runtime(&m["runtime"])?;
                if mins == 0 || mins > self.budget || !seen.insert(id) {
                    return None;
                }
                Some((mins, m))
            })
            .collect::<Vec<_>>();
        if movies.is_empty() {
            return vec![];
        }
        if !self.double {
            return vec![movies[self.seed as usize % movies.len()].1];
        }
        movies.sort_by_key(|v| v.0);
        // Count matching pairs without materializing the combinations.
        let mut total = 0;
        let mut spans = vec![];
        for (i, (mins, _)) in movies.iter().enumerate() {
            let end = movies.partition_point(|(n, _)| *n <= self.budget - mins);
            if end <= i + 1 {
                break;
            }
            total += end - i - 1;
            spans.push(total);
        }
        if total == 0 {
            return vec![];
        }
        let index = self.seed as usize % total;
        let i = spans.partition_point(|&end| end <= index);
        let j = i + 1 + index - if i == 0 { 0 } else { spans[i - 1] };
        vec![movies[i].1, movies[j].1]
    }
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut posters::Posters,
        items: &[&Value],
        lists: &mut BTreeMap<String, Vec<Value>>,
    ) -> Option<Value> {
        let mut pick = None;
        title::section(ui, "Movie Night", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.double, false, "One movie");
                ui.selectable_value(&mut self.double, true, "Double feature");
                ui.add(
                    egui::DragValue::new(&mut self.budget)
                        .range(15..=720)
                        .suffix(" min total"),
                );
                ui.add(
                    profiles::field_input(&mut self.genre)
                        .hint_text("Genre (optional)")
                        .desired_width(150.)
                        .char_limit(35),
                );
                if ui.add(controls::action("Shuffle")).clicked() {
                    let mut bytes = [0; 8];
                    let previous = self.plan(items);
                    let next = self.seed.wrapping_add(1);
                    self.seed = if getrandom::getrandom(&mut bytes).is_ok() {
                        u64::from_le_bytes(bytes)
                    } else {
                        next
                    };
                    if self.plan(items) == previous {
                        self.seed = next;
                    }
                }
            });
            ui.weak("The time budget covers all movies together. Max minutes above applies to each movie. Only titles with known runtimes qualify.");
            let plan = self.plan(items);
            if plan.is_empty() {
                ui.label("No plan fits. Increase the time budget or clear a filter.");
                return;
            }
            let total: u32 = plan.iter().filter_map(|m| runtime(&m["runtime"])).sum();
            ui.colored_label(
                ui.visuals().hyperlink_color,
                format!(
                    "{total} min of movies   ·   {} min left",
                    self.budget - total
                ),
            );
            for (i, m) in plan.iter().enumerate() {
                ui.horizontal(|ui| {
                    let rect = ui
                        .allocate_exact_size(egui::vec2(52., 78.), egui::Sense::hover())
                        .0;
                    art.paint(ui, field(m, "poster"), rect);
                    ui.vertical(|ui| {
                        ui.weak(format!(
                            "Movie {}   ·   {} min",
                            i + 1,
                            runtime(&m["runtime"]).unwrap_or_default()
                        ));
                        if ui
                            .link(egui::RichText::new(field(m, "name")).size(18.).strong())
                            .clicked()
                        {
                            pick = Some((*m).clone());
                        }
                    });
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    profiles::field_input(&mut self.name)
                        .hint_text("New collection name")
                        .desired_width(210.)
                        .char_limit(48),
                );
                let name = self.name.trim();
                let exists = lists.contains_key(name);
                if ui
                    .add_enabled(
                        !name.is_empty() && !exists,
                        egui::Button::new("Save as collection"),
                    )
                    .clicked()
                {
                    let mut saved = vec![];
                    for m in plan.iter().rev() {
                        Explore::toggle(&mut saved, m);
                    }
                    lists.insert(name.to_owned(), saved);
                    self.name.clear();
                } else if exists {
                    ui.weak("Choose an unused name.");
                }
            });
        });
        pick
    }
}
#[test]
fn night_budget_and_distinct_films() {
    let data = json!([{"type":"movie","id":"a","runtime":"1h 30m","genres":["Drama"]},{"type":"movie","id":"b","runtime":80},{"type":"movie","id":"b","runtime":80},{"type":"series","id":"tv","runtime":10},{"type":"movie","id":"c","runtime":95},{"type":"movie","id":"missing"}]);
    let films = data.as_array().unwrap().iter().collect::<Vec<_>>();
    let mut n = Night {
        double: true,
        budget: 169,
        ..Default::default()
    };
    assert!(n.plan(&films).is_empty());
    n.budget = 180;
    for seed in 0..4 {
        n.seed = seed;
        let p = n.plan(&films);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0]["id"], "b");
        assert_eq!(p[1]["id"], if seed % 2 == 0 { "a" } else { "c" });
    }
    n.genre = "drama".into();
    assert!(n.plan(&films).is_empty());
    n.double = false;
    assert_eq!(n.plan(&films)[0]["id"], "a");
}

#[test]
fn follow_matches_series_actor_and_franchise() {
    let mut e = Explore::default();
    e.follows.extend(
        [
            "Series · tt22 · Test",
            "Actor · Example Person",
            "Franchise · Saga",
        ]
        .map(str::to_owned),
    );
    assert!(e.follows(&json!({"id":"tt22"})));
    assert!(e.follows(&json!({"cast":["Example Person"]})));
    assert!(e.follows(&json!({"name":"Saga II"})));
    assert!(!e.follows(&json!({"name":"Other"})));
    assert_eq!(e.series_ids().collect::<Vec<_>>(), ["tt22"]);
}
