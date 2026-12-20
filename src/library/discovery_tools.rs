use super::*;
use std::collections::BTreeMap;
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    pub news_first: bool,
    pub priorities: bool,
    pub smart: bool,
    pub surprise: bool,
    pub recent: bool,
    pub online: bool,
    pub releases: bool,
    pub advanced: bool,
    approved: [bool; 4],
    #[serde(skip)]
    pending: [bool; 4],
    pub history: Vec<String>,
    ranks: BTreeMap<String, usize>,
    pub notified: BTreeSet<String>,
    #[serde(skip)]
    pub filters: crate::search::Filters,
    #[serde(skip)]
    pub suggestions: crate::search::Suggestions,
    #[serde(skip)]
    saved_pool: bool,
    #[serde(skip)]
    collection: usize,
}
const LEVELS: [&str; 3] = ["Up next", "Normal", "Later"];
impl Tools {
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        title::section(ui, "Discovery tools", |ui| {
            use crate::player::panel::switch;
            switch(
                ui,
                "Place news above Continue watching",
                &mut self.news_first,
            );
            switch(ui, "Advanced search filters", &mut self.advanced);
            switch(
                ui,
                "Watchlist priorities and progress",
                &mut self.priorities,
            );
            for (i,(name,desc,on)) in [
                ("Recent searches","Keep the last ten submitted searches in this profile on this device.",&mut self.recent),
                ("Online autocomplete","After a short pause, send partial searches of three or more characters to enabled search providers. Suggestions may reveal your interests.",&mut self.online),
                ("Release notifications","Check the enabled Cinemeta catalog and request followed series by ID while browsing. Match people and franchises locally and remember alerts on this device.",&mut self.releases),
                ("Smart collections and Surprise me","Use local saved titles and viewing progress to group your library and suggest unseen titles. Requires Personalized picks.",&mut self.smart)
            ].into_iter().enumerate(){
                crate::privacy::consent(ui,name,desc,on,&mut self.pending[i],&mut self.approved[i]);
            }
            if self.smart {
                switch(ui, "Show Surprise me on Home", &mut self.surprise);
            }
            if !self.history.is_empty() && ui.button("Clear recent searches").clicked() {
                self.history.clear();
            }
            ui.weak(
                "Follow alerts and smart collections also require Personalized picks in Privacy.",
            );
        });
    }
    pub fn record(&mut self, q: &str) {
        if self.recent && !q.is_empty() {
            self.history.retain(|s| !s.eq_ignore_ascii_case(q));
            self.history.insert(0, q.into());
            self.history.truncate(10);
        }
    }
    pub fn rank(&self, id: &str) -> usize {
        self.ranks.get(id).copied().unwrap_or(1).min(2)
    }
    pub fn priority(&mut self, ui: &mut egui::Ui, id: &str) {
        ui.weak("Priority");
        for (i, name) in LEVELS.iter().enumerate() {
            if ui.selectable_label(self.rank(id) == i, *name).clicked() {
                self.ranks.insert(id.into(), i);
            }
        }
    }
}
impl Library {
    pub fn surprise(&mut self, ui: &mut egui::Ui, rows: &[Value]) -> Option<Value> {
        if self.private || !self.choices.personal || !self.tools.smart || !self.tools.surprise {
            return None;
        }
        let mut clicked = false;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tools.saved_pool, false, "Unseen titles");
            ui.selectable_value(&mut self.tools.saved_pool, true, "My watchlist");
            clicked = ui.add(controls::action("Surprise me")).clicked();
        });
        if !clicked {
            return None;
        }
        let saved = self.tools.saved_pool;
        let pool = if saved { self.titles.as_slice() } else { rows };
        let started = self.started_ids();
        let available: Vec<_> = pool
            .iter()
            .filter(|m| {
                let id = field(m, "id");
                self.explore.visible(m)
                    && if saved {
                        self.saved.contains(id)
                    } else {
                        !started.contains(id)
                    }
            })
            .collect();
        if available.is_empty() {
            presentation::notify(ui.ctx(), "No eligible titles in this selection.");
            return None;
        }
        let mut bytes = [0; 4];
        getrandom::getrandom(&mut bytes).ok()?;
        Some(available[u32::from_ne_bytes(bytes) as usize % available.len()].clone())
    }
    pub fn organized(&mut self, ui: &mut egui::Ui) -> Option<Value> {
        if self.saved.is_empty() || self.private {
            return None;
        }
        let smart = self.tools.smart && self.choices.personal;
        if !smart && !self.tools.priorities {
            return None;
        }
        let mut chosen = None;
        title::section(ui, "Watchlist", |ui| {
            let mut rows: Vec<_> = self
                .titles
                .iter()
                .filter(|m| self.saved.contains(field(m, "id")))
                .collect();
            if smart {
                ui.horizontal_wrapped(|ui| {
                    for (i, n) in ["All", "Unstarted", "In progress", "Movies", "Series"]
                        .iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut self.tools.collection, i, *n);
                    }
                });
                let started = self.started_ids();
                rows.retain(|m| {
                    let id = field(m, "id");
                    match self.tools.collection {
                        1 => !started.contains(id),
                        2 => self.latest(id).is_some(),
                        3 => m["type"] == "movie",
                        4 => m["type"] == "series",
                        _ => true,
                    }
                });
            }
            if self.tools.priorities {
                rows.sort_by_key(|m| self.tools.rank(field(m, "id")));
            }
            if rows.is_empty() {
                ui.weak("No saved titles match this collection.");
            }
            let rows: Vec<_> = rows
                .into_iter()
                .map(|m| {
                    let id = field(m, "id");
                    (m, self.latest(id).map(str::to_owned), self.seen(id))
                })
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("watchlist_progress")
                .max_height(260.)
                .show(ui, |ui| {
                    for (m, latest, seen) in rows {
                        let id = field(m, "id");
                        ui.push_id(id, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button(field(m, "name")).clicked() {
                                    chosen = Some(m.clone());
                                }
                                if self.tools.priorities {
                                    self.tools.priority(ui, id);
                                }
                            });
                            if let Some(k) = latest.as_deref()
                                && let Some(p) = self.progress.get(k)
                            {
                                let mut label = String::new();
                                if let Some((_, ep)) = k.split_once(':')
                                    && let Some((season, n)) = ep.split_once(':')
                                {
                                    label = format!("S{season} E{n} · ");
                                }
                                ui.add(
                                    egui::ProgressBar::new(p.at as f32 / p.length.max(1) as f32)
                                        .text(format!("{label}{} min played", p.at / 60)),
                                );
                            } else {
                                ui.weak(if seen { "Watched" } else { "Not started" });
                            }
                        });
                    }
                });
        });

        chosen
    }
}

#[test]
fn profile_tools_are_local_and_optional() {
    let mut t: Tools = serde_json::from_str("{}").unwrap();
    t.record("ignored");
    assert!(t.history.is_empty() && !t.online && !t.smart && !t.releases && !t.priorities);
    t.recent = true;
    for i in 0..15 {
        t.record(&format!("Title {i}"));
    }
    t.record("TITLE 9");
    assert_eq!(t.history.len(), 10);
    assert_eq!(t.history[0], "TITLE 9");
    t.ranks.insert("tt1".into(), 0);
    let restored: Tools = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
    assert_eq!(restored.rank("tt1"), 0);
    assert_eq!(Tools::default().rank("tt1"), 1);
}
