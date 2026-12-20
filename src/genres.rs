use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Feed {
    jobs: HashMap<(String, &'static str), Job>,
}
fn titles(data: Value, genre: &str) -> Value {
    let mut seen = HashSet::new();
    Value::Array(
        data["metas"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| {
                let id = field(m, "id");
                !id.is_empty()
                    && m["genres"]
                        .as_array()
                        .is_none_or(|gs| gs.is_empty() || gs.iter().any(|g| g == genre))
                    && seen.insert(id)
            })
            .take(20)
            .cloned()
            .collect(),
    )
}
impl Feed {
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        kind: &str,
        keys: impl Iterator<Item = &'static str>,
    ) {
        let mut active = self
            .jobs
            .values_mut()
            .filter_map(|job| job.poll().is_none().then_some(()))
            .count();
        for genre in keys.filter(|k| credits::GENRES.contains(k)) {
            if active >= 3 {
                break;
            }
            let key = (kind.to_owned(), genre);
            if self.jobs.contains_key(&key) {
                continue;
            }
            let url = format!(
                "https://v3-cinemeta.strem.io/catalog/{kind}/top/genre={}.json",
                encode(genre)
            );
            self.jobs.insert(
                key,
                Job::run(ctx, move || fetch(&url).map(|v| titles(v, genre))),
            );
            active += 1;
        }
    }
    pub fn row(&self, kind: &str, genre: &'static str) -> Option<&[Value]> {
        self.jobs
            .get(&(kind.into(), genre))?
            .result
            .as_ref()?
            .as_ref()
            .ok()?
            .as_array()
            .map(Vec::as_slice)
    }
}
#[test]
fn genre_filter() {
    let rows:Vec<_>=(0..60).map(|i|serde_json::json!({"id":format!("tt{}",i/2),"genres":[if i<10{"Comedy"}else{"Fantasy"}]})).collect();
    let out = titles(serde_json::json!({"metas":rows}), "Fantasy");
    assert_eq!(out.as_array().unwrap().len(), 20);
    assert_eq!(out[0]["id"], "tt5");
    assert_eq!(out[19]["id"], "tt24");
}
#[test]
#[ignore = "live Cinemeta"]
fn live_fantasy() {
    for kind in ["movie", "series"] {
        let data = fetch(&format!(
            "https://v3-cinemeta.strem.io/catalog/{kind}/top/genre=Fantasy.json"
        ))
        .unwrap();
        assert!(titles(data, "Fantasy").as_array().unwrap().len() >= 8);
    }
}
