use super::*;
use std::collections::VecDeque;

pub fn alternate<T>(movies: Vec<T>, series: Vec<T>) -> impl Iterator<Item = T> {
    let mut movies = movies.into_iter();
    let mut series = series.into_iter();
    let mut movie = false;
    std::iter::from_fn(move || {
        movie = !movie;
        if movie {
            movies.next().or_else(|| series.next())
        } else {
            series.next().or_else(|| movies.next())
        }
    })
}

pub fn mixed_home(source: &str) -> Reply {
    let source = match source {
        "year" | "imdbRating" => source,
        _ => "top",
    };
    let load = |kind: &str| -> Result<Vec<Value>, String> {
        let mut data = fetch(&format!(
            "https://v3-cinemeta.strem.io/catalog/{kind}/{source}.json"
        ))?;
        Ok(data["metas"]
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default())
    };
    let (movies, shows) = std::thread::scope(|scope| {
        let movies = scope.spawn(|| load("movie"));
        let shows = load("series");
        (
            movies
                .join()
                .unwrap_or_else(|_| Err("Movie catalog unavailable".into())),
            shows,
        )
    });
    if let (Err(e), Err(_)) = (&movies, &shows) {
        return Err(e.clone());
    }
    let rows = alternate(movies.unwrap_or_default(), shows.unwrap_or_default()).collect();
    let mut data = Value::Object(Default::default());
    data["metas"] = Value::Array(rows);
    Ok(data)
}
#[derive(Default)]
struct Related {
    job: Option<Job>,
    rows: Option<Vec<Value>>,
}
impl Related {
    fn update(&mut self, ui: &mut egui::Ui, m: &Value, kind: &'static str, label: &str) {
        if self.rows.is_some() {
            return;
        }
        if self.job.is_none() {
            let available = if kind == "movie" {
                &credits::GENRES[..19]
            } else {
                credits::GENRES
            };
            let suffix = m["genres"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find(|g| available.contains(g))
                .map(|g| format!("/genre={}", encode(g)))
                .unwrap_or_default();
            let url = format!("https://v3-cinemeta.strem.io/catalog/{kind}/top{suffix}.json");
            self.job = Some(Job::start(ui.ctx(), url));
        }
        match self.job.as_mut().and_then(Job::poll) {
            None => {
                crate::skeleton::inline(ui);
            }
            Some(Err(_)) => {
                ui.horizontal(|ui| {
                    ui.label(label);
                    if ui.add(controls::action("Retry")).clicked() {
                        self.job = None;
                    }
                });
            }
            Some(Ok(data)) => {
                let mut rows: Vec<_> = data["metas"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|v| v["id"] != m["id"] && v["type"] == kind)
                    .collect();
                rows.sort_by_cached_key(|v| std::cmp::Reverse(score(m, v)));
                self.rows = Some(rows.into_iter().take(20).cloned().collect());
                self.job = None;
                ui.ctx().request_repaint();
            }
        }
    }
}

#[derive(Default)]
pub struct Discovery {
    related: [Related; 2],
    person: String,
    role: String,
    crew_projects: Option<Job>,
    searches: Vec<Job>,
    queue: VecDeque<String>,
    checks: Vec<Job>,
    projects: Vec<Value>,
    failures: bool,
}
fn score(m: &Value, c: &Value) -> usize {
    [("genres", 3), ("cast", 4), ("director", 5)]
        .into_iter()
        .map(|(k, weight)| {
            m[k].as_array()
                .into_iter()
                .flatten()
                .filter(|v| c[k].as_array().is_some_and(|list| list.contains(v)))
                .count()
                * weight
        })
        .sum()
}
fn matches_credit(v: &Value, role: &str, name: &str) -> bool {
    v[role].as_array().is_some_and(|a| {
        a.iter()
            .any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(name)))
    })
}
impl Discovery {
    pub fn person(&mut self, ctx: &egui::Context, name: String, role: String, qid: Option<String>) {
        self.role = role.clone();
        self.searches.clear();
        self.crew_projects = None;
        self.person = name;
        self.projects.clear();
        self.checks.clear();
        self.queue.clear();
        self.failures = false;
        if let Some(id) = qid {
            self.crew_projects = Some(Job::run(ctx, move || credits::projects(&id, &role)));
            return;
        }
        self.searches = ["movie", "series"]
            .iter()
            .map(|kind| {
                Job::start(
                    ctx,
                    format!(
                        "https://v3-cinemeta.strem.io/catalog/{kind}/top/search={}.json",
                        encode(&self.person)
                    ),
                )
            })
            .collect();
    }
    fn filmography(
        &mut self,
        ui: &mut egui::Ui,
        m: &Value,
        art: &mut posters::Posters,
    ) -> Option<Value> {
        if self.person.is_empty() {
            return None;
        }
        if let Some(reply) = self.crew_projects.as_mut().and_then(Job::poll) {
            match reply {
                Ok(Value::Array(rows)) => {
                    self.projects = rows
                        .iter()
                        .filter(|v| v["id"] != m["id"])
                        .cloned()
                        .collect()
                }
                _ => self.failures = true,
            }
            self.crew_projects = None;
        }
        self.searches.retain_mut(|j| {
            let Some(reply) = j.poll() else { return true };
            if let Ok(data) = reply {
                for candidate in data["metas"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|v| v["id"] != m["id"])
                    .take(10)
                {
                    if let Some(p) = path(Browse {
                        kind: field(candidate, "type").into(),
                        id: Some(field(candidate, "id").into()),
                        q: None,
                    }) {
                        self.queue.push_back(p)
                    }
                }
            } else {
                self.failures = true
            }
            false
        });
        self.checks.retain_mut(|j| {
            let Some(reply) = j.poll() else { return true };
            if let Ok(d) = reply {
                let v = &d["meta"];
                if matches_credit(v, &self.role, &self.person)
                    && v["id"] != m["id"]
                    && !self.projects.iter().any(|a| a["id"] == v["id"])
                {
                    let mut title = v.clone();
                    title.as_object_mut().unwrap().remove("videos");
                    self.projects.push(title);
                }
            } else {
                self.failures = true
            }
            false
        });
        while self.checks.len() < 3 {
            let Some(path) = self.queue.pop_front() else {
                break;
            };
            self.checks.push(Job::start(
                ui.ctx(),
                format!("https://v3-cinemeta.strem.io/{path}"),
            ));
        }
        let loading =
            self.crew_projects.is_some() || !self.checks.is_empty() || !self.searches.is_empty();
        ui.horizontal_wrapped(|ui| {
            let prefix = match self.role.as_str() {
                "P57" | "director" => "Directed by",
                "P58" | "writer" => "Written by",
                "P162" => "Produced by",
                "P1431" => "Executive producer",
                "P170" => "Created by",
                "P86" => "Music by",
                "P344" => "Cinematography by",
                "P1040" => "Edited by",
                _ => "More with",
            };
            ui.strong(format!("{prefix} {}", self.person));
            if loading {
                crate::skeleton::inline(ui);
            }
            if ui.link("Close").clicked() {
                self.person.clear();
                self.crew_projects = None;
                self.searches.clear();
                self.checks.clear();
                self.queue.clear();
            }
        });
        if self.person.is_empty() {
            return None;
        }
        if self.failures {
            ui.weak("Some credits could not be checked.");
        }
        if self.projects.is_empty() {
            if !loading {
                ui.weak("No other matching credits found in the available results.");
            }
            return None;
        }
        let list: Vec<_> = self.projects.iter().collect();
        ui.push_id((&self.person, &self.role), |ui| {
            design::shelf(ui, art, "Movies and series", &list, false)
        })
        .inner
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        m: &Value,
        art: &mut posters::Posters,
    ) -> Option<Value> {
        let pick = self.filmography(ui, m, art);
        for (feed, (kind, label)) in self.related.iter_mut().zip([
            ("movie", "Recommended movies"),
            ("series", "Recommended TV shows"),
        ]) {
            ui.push_id((field(m, "id"), kind), |ui| feed.update(ui, m, kind, label));
        }
        let [movies, shows] = self
            .related
            .each_ref()
            .map(|feed| feed.rows.iter().flatten().collect());
        let items: Vec<_> = alternate(movies, shows).collect();
        if items.is_empty() {
            return pick;
        }
        pick.or(ui
            .push_id(field(m, "id"), |ui| {
                design::shelf(ui, art, "Recommended", &items, false)
            })
            .inner)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    #[ignore = "requires both live catalogs"]
    fn live_mixed_home() {
        let home = mixed_home("top").unwrap();
        assert_eq!(home["metas"][0]["type"], "movie");
        assert_eq!(home["metas"][1]["type"], "series");
    }
    #[test]
    fn ranks_shared_credits() {
        let v = json!({"cast":["A"],"genres":["Drama","Action"],"director":["B"]});
        assert!(matches_credit(&v, "cast", "A"));
        assert!(!matches_credit(&json!({"name":"A"}), "cast", "A"));
        assert!(score(&v, &v) > score(&v, &json!({"genres":["Action"]})));
    }

    #[test]
    #[ignore = "requires live catalog"]
    fn live_discovery() {
        let title = fetch("https://v3-cinemeta.strem.io/meta/movie/tt0133093.json").unwrap();
        let m = &title["meta"];
        assert!(matches_credit(m, "cast", "Keanu Reeves"));
        let genre = encode(m["genres"][0].as_str().unwrap());
        let results = fetch(&format!(
            "https://v3-cinemeta.strem.io/catalog/movie/top/genre={genre}.json"
        ))
        .unwrap();
        assert!(
            results["metas"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["id"] != m["id"] && score(m, v) > 0)
        );
    }
}
