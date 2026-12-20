use super::{Browse, Job, Value, controls, design, egui, field, localize, path, posters::Posters};

pub struct Group {
    pub kind: &'static str,
    url: String,
    lookup: bool,
    job: Job,
    labels: Option<Job>,
}

fn endpoint(kind: &str, query: &str) -> Option<(String, bool)> {
    let id = query
        .strip_prefix("tt")
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .map(|_| query.to_owned());
    let lookup = id.is_some();
    let route = path(Browse {
        kind: kind.into(),
        q: Some(query.into()),
        id,
    })?;
    Some((format!("https://v3-cinemeta.strem.io/{route}"), lookup))
}

pub fn groups(ctx: &egui::Context, query: &str) -> Vec<Group> {
    if !crate::cinemeta(ctx) {
        return vec![];
    }
    ["movie", "series"]
        .into_iter()
        .filter_map(|kind| {
            let (url, lookup) = endpoint(kind, query)?;
            Some(Group {
                kind,
                job: Job::start(ctx, url.clone()),
                url,
                lookup,
                labels: None,
            })
        })
        .collect()
}

fn matches<'a>(data: &'a Value, kind: &str) -> Vec<&'a Value> {
    data["metas"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(data.get("meta"))
        .filter(|m| field(m, "type") == kind && !field(m, "id").is_empty())
        .collect()
}

impl Group {
    pub fn show(&mut self, ui: &mut egui::Ui, art: &mut Posters, locale: &str) -> Option<Value> {
        self.filtered(ui, art, locale, None)
    }
    pub fn filtered(
        &mut self,
        ui: &mut egui::Ui,
        art: &mut Posters,
        locale: &str,
        filters: Option<&Filters>,
    ) -> Option<Value> {
        let heading = if self.kind == "movie" {
            "Movies"
        } else {
            "TV Series"
        };
        localize(
            ui.ctx(),
            &mut self.job,
            &mut self.labels,
            locale.trim().to_lowercase(),
        );
        match self.job.poll() {
            None => {
                crate::skeleton::shelf(ui, false);
            }
            Some(Ok(data)) => {
                let mut rows = matches(data, self.kind);
                if let Some(f) = filters {
                    rows.retain(|m| f.matches(m));
                }
                if !rows.is_empty() {
                    return design::shelf(ui, art, heading, &rows, false);
                }
                crate::presentation::state(
                    ui,
                    heading,
                    "No results here. Try a shorter title or an IMDb ID.",
                );
            }
            Some(Err(err)) if self.lookup && err == "Provider returned HTTP 404" => {
                crate::presentation::state(
                    ui,
                    heading,
                    "No results here. Try a shorter title or an IMDb ID.",
                );
            }
            Some(Err(err)) => {
                crate::presentation::state(ui, &format!("Couldn’t load {heading}"), err);
                if ui.add(controls::action("Retry")).clicked() {
                    self.labels = None;
                    self.job = Job::start(ui.ctx(), self.url.clone());
                }
            }
        }
        ui.add_space(12.);
        None
    }
}

#[test]
fn separates_search_and_imdb_results() {
    let mixed =
        serde_json::json!({"metas":[{"id":"tt1","type":"movie"},{"id":"tt2","type":"series"}]});
    for (kind, id) in [("movie", "tt1"), ("series", "tt2")] {
        assert!(
            endpoint(kind, "A & B")
                .unwrap()
                .0
                .ends_with(&format!("/catalog/{kind}/top/search=A%20%26%20B.json"))
        );
        assert!(
            endpoint(kind, id)
                .unwrap()
                .0
                .ends_with(&format!("/meta/{kind}/{id}.json"))
        );
        let rows = matches(&mixed, kind);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], id);
    }
    let single = serde_json::json!({"meta":{"id":"tt2","type":"series"}});
    assert!(matches(&single, "movie").is_empty());
    assert_eq!(matches(&single, "series").len(), 1);
}

#[derive(Default)]
pub struct Filters {
    year: String,
    genre: String,
    rating: u8,
}
impl Filters {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.year)
                    .hint_text("Year")
                    .char_limit(4)
                    .desired_width(74.),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.genre)
                    .hint_text("Genre")
                    .desired_width(150.),
            );
            ui.add(egui::Slider::new(&mut self.rating, 0..=10).text("Minimum IMDb"));
            if ui.button("Clear filters").clicked() {
                *self = Self::default();
            }
        });
    }
    fn matches(&self, m: &Value) -> bool {
        let year = self.year.trim();
        let genre = self.genre.trim().to_lowercase();
        (year.is_empty()
            || field(m, "releaseInfo").starts_with(year)
            || field(m, "released").starts_with(year)
            || m["year"].to_string() == year)
            && (genre.is_empty() || m["genres"].to_string().to_lowercase().contains(&genre))
            && (self.rating == 0
                || m["imdbRating"]
                    .as_f64()
                    .or_else(|| field(m, "imdbRating").parse().ok())
                    .is_some_and(|v| v >= self.rating as f64))
    }
}
#[derive(Default)]
pub struct Suggestions {
    key: (String, bool, bool),
    deadline: f64,
    jobs: Vec<Group>,
    started: bool,
}
impl Suggestions {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        q: &str,
        recent: &[String],
        online: bool,
        public: bool,
    ) -> Option<String> {
        let now = ui.input(|i| i.time);
        let key = (
            q.trim().to_lowercase(),
            online && crate::cinemeta(ui.ctx()),
            online && public,
        );
        if self.key != key {
            *self = Self {
                key,
                deadline: now + 0.35,
                ..Self::default()
            };
        }
        let (term, cinema, domain) = &self.key;
        if !self.started && (*cinema || *domain) && term.chars().count() >= 3 {
            if now >= self.deadline {
                self.started = true;
                if *cinema {
                    self.jobs = groups(ui.ctx(), q.trim());
                }
                if *domain {
                    let url = format!(
                        "{}/catalog/movie/publicdomainmovies/search={}.json",
                        crate::OFFICIAL[2].1,
                        crate::encode(q.trim())
                    );
                    self.jobs.push(Group {
                        kind: "movie",
                        job: Job::start(ui.ctx(), url.clone()),
                        url,
                        lookup: false,
                        labels: None,
                    });
                }
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(360));
            }
        }
        let mut suggestions: Vec<_> = recent
            .iter()
            .filter(|s| s.to_lowercase().contains(term))
            .take(3)
            .cloned()
            .collect();
        for g in &mut self.jobs {
            if let Some(Ok(data)) = g.job.poll() {
                for m in matches(data, g.kind).into_iter().take(2) {
                    let name = field(m, "name");
                    if !name.is_empty() && !suggestions.iter().any(|s| s.eq_ignore_ascii_case(name))
                    {
                        suggestions.push(name.into());
                    }
                }
            }
        }
        let mut pick = None;
        if !suggestions.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.weak(if term.is_empty() {
                    "Recent searches"
                } else {
                    "Suggestions"
                });
                for s in suggestions.into_iter().take(6) {
                    if ui.button(&s).clicked() {
                        pick = Some(s);
                    }
                }
            });
        }
        pick
    }
}

#[test]
fn combined_filters() {
    let f = Filters {
        year: "2020".into(),
        genre: "DRAMA".into(),
        rating: 7,
    };
    let mut m =
        serde_json::json!({"genres":["Drama"],"releaseInfo":"2020–2024","imdbRating":"7.2"});
    assert!(f.matches(&m));
    m["imdbRating"] = 6.into();
    assert!(!f.matches(&m));
    assert!(Filters::default().matches(&m));
}
