use super::*;
use serde_json::json;
use std::collections::BTreeSet;

pub const GENRES: &[&str] = &[
    "Action",
    "Adventure",
    "Animation",
    "Biography",
    "Comedy",
    "Crime",
    "Documentary",
    "Drama",
    "Family",
    "Fantasy",
    "History",
    "Horror",
    "Mystery",
    "Romance",
    "Sci-Fi",
    "Sport",
    "Thriller",
    "War",
    "Western",
    "Reality-TV",
    "Talk-Show",
    "Game-Show",
];
pub fn genre_list(ui: &mut egui::Ui, series: bool, current: &str) -> Option<&'static str> {
    let mut choice = None;
    ui.set_width(346.);
    let height = (ui.ctx().screen_rect().height() - 190.).clamp(150., 350.);
    egui::ScrollArea::vertical()
        .max_height(height)
        .follow(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4., 3.);
            ui.spacing_mut().button_padding = egui::vec2(6., 3.);
            ui.spacing_mut().interact_size.y = 23.;
            let genres = &GENRES[..if series { GENRES.len() } else { 19 }];
            egui::Grid::new(("genre_menu", series))
                .min_col_width(104.)
                .show(ui, |ui| {
                    for (i, name) in std::iter::once("")
                        .chain(genres.iter().copied())
                        .enumerate()
                    {
                        if ui
                            .selectable_label(
                                current == name,
                                if name.is_empty() { "All genres" } else { name },
                            )
                            .clicked()
                        {
                            choice = Some(name);
                        }
                        if i % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
        });
    choice
}

pub fn groups<'a>(rows: &'a [Value], current: &str) -> Vec<(&'static str, Vec<&'a Value>)> {
    let mut groups: Vec<_> = GENRES
        .iter()
        .copied()
        .filter(|g| *g != current)
        .filter_map(|g| {
            let items: Vec<_> = rows
                .iter()
                .filter(|m| {
                    m["genres"]
                        .as_array()
                        .is_some_and(|gs| gs.iter().any(|v| v == g))
                })
                .collect();
            (items.len() >= 4).then_some((g, items))
        })
        .collect();
    groups.sort_by_key(|(_, items)| std::cmp::Reverse(items.len()));
    groups
}

const ROLES: [(&str, &str); 8] = [
    ("P57", "Directed by"),
    ("P58", "Written by"),
    ("P162", "Produced by"),
    ("P1431", "Executive producers"),
    ("P170", "Created by"),
    ("P86", "Music by"),
    ("P344", "Cinematography"),
    ("P1040", "Edited by"),
];
fn numeric(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|v| v.is_ascii_digit()))
}
fn query(s: String) -> Reply {
    let url = format!(
        "https://query.wikidata.org/sparql?format=json&query={}",
        encode(&s)
    );
    let mut data = fetch(&url)?;
    if !data["results"]["bindings"].is_array() {
        return Err("No credits returned".into());
    }
    Ok(data["results"]["bindings"].take())
}
pub fn crew(id: &str) -> Reply {
    if !numeric(id, "tt") {
        return Err("Invalid title".into());
    }
    let properties = ROLES
        .iter()
        .map(|(p, _)| format!("wdt:{p}"))
        .collect::<Vec<_>>()
        .join(" ");
    query(format!(
        r#"SELECT DISTINCT ?role ?person ?personLabel WHERE {{
 VALUES ?role {{ {properties} }}
 ?title wdt:P345 "{id}" ; ?role ?person .
 ?person wdt:P31 wd:Q5 .
 SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en". }}
 }} LIMIT 60"#
    ))
}
fn value<'a>(row: &'a Value, k: &str) -> &'a str {
    field(&row[k], "value")
}
pub fn localized(ids: Vec<String>, lang: &str) -> Reply {
    if !(2..=8).contains(&lang.len()) || !lang.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
    {
        return Err("Invalid locale".into());
    }
    let ids = ids
        .iter()
        .filter(|s| numeric(s, "tt"))
        .take(60)
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(" ");
    if ids.is_empty() {
        return Ok(json!({}));
    }
    let rows = query(format!(
        r#"SELECT ?id ?name WHERE {{ VALUES ?id {{ {ids} }} ?movie wdt:P345 ?id ; rdfs:label ?name . FILTER(LANG(?name)="{lang}") }}"#
    ))?;
    let mut labels = json!({});
    for row in rows.as_array().into_iter().flatten() {
        labels[value(row, "id")] = json!(value(row, "name"));
    }
    Ok(labels)
}
#[test]
#[ignore = "requires Wikidata"]
fn live_translation() {
    let names = localized(vec!["tt0133093".into()], "ja").unwrap();
    assert!(!field(&names, "tt0133093").is_empty());
}
fn key(p: &str) -> &str {
    match p {
        "P57" => "director",
        "P58" => "writer",
        _ => "",
    }
}
pub fn person(rows: &Value, field: &str, name: &str) -> Option<(String, String, Option<String>)> {
    for (p, _) in ROLES {
        if key(p) != field {
            continue;
        }
        let row = rows.as_array()?.iter().find(|r| {
            value(r, "role").rsplit('/').next() == Some(p)
                && value(r, "personLabel").eq_ignore_ascii_case(name)
        })?;
        return Some((
            name.into(),
            p.into(),
            Some(value(row, "person").rsplit('/').next()?.into()),
        ));
    }
    None
}
pub fn crew_links(ui: &mut egui::Ui, rows: &Value, m: &Value) -> Option<(String, String, String)> {
    let mut choice = None;
    for (property, label) in ROLES {
        if m[key(property)]
            .as_array()
            .is_some_and(|names| !names.is_empty())
        {
            continue;
        }

        let names: Vec<_> = rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| value(r, "role").rsplit('/').next() == Some(property))
            .collect();
        if names.is_empty() {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                eframe::egui::RichText::new(label)
                    .color(eframe::egui::Color32::from_gray(184))
                    .strong(),
            );
            for r in names {
                let name = value(r, "personLabel");
                let id = value(r, "person").rsplit('/').next().unwrap_or_default();
                if !name.is_empty() && name != id && ui.link(name).clicked() {
                    choice = Some((name.into(), property.into(), id.into()))
                }
            }
        });
    }
    choice
}

pub fn projects(id: &str, role: &str) -> Reply {
    if !numeric(id, "Q") || !ROLES.iter().any(|(p, _)| *p == role) {
        return Err("Invalid credit".into());
    }
    let data = query(format!(
        r#"SELECT DISTINCT ?imdb ?titleLabel ?type WHERE {{
 ?title wdt:{role} wd:{id} ; wdt:P345 ?imdb ; wdt:P31 ?type .
 VALUES ?type {{ wd:Q11424 wd:Q5398426 wd:Q1259759 wd:Q581714 wd:Q506240 wd:Q202866 wd:Q24869 wd:Q93204 }}
 SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en". }}
 }} LIMIT 80"#
    ))?;
    let mut seen = BTreeSet::new();
    let mut rows = vec![];
    for r in data.as_array().into_iter().flatten() {
        let imdb = value(r, "imdb");
        if !numeric(imdb, "tt") || !seen.insert(imdb) {
            continue;
        }
        let kind = match value(r, "type").rsplit('/').next() {
            Some("Q5398426" | "Q1259759" | "Q581714") => "series",
            _ => "movie",
        };
        rows.push(json!({"id":imdb,"name":value(r,"titleLabel"),"type":kind,"poster":format!("https://images.metahub.space/poster/small/{imdb}/img"),"background":format!("https://images.metahub.space/background/medium/{imdb}/img")}));
    }
    Ok(Value::Array(rows))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_ids() {
        assert!(crew("tt1?").is_err());
        assert!(projects("Q1", "P345").is_err());
    }
    #[test]
    #[ignore = "requires Wikidata"]
    fn live_producer() {
        let data = crew("tt0133093").unwrap();
        assert!(
            data.as_array()
                .unwrap()
                .iter()
                .any(|r| value(r, "personLabel") == "Joel Silver")
        );
        assert!(person(&data, "director", "Lana Wachowski").is_some());
        let data = projects("Q539718", "P162").unwrap();
        assert!(
            data.as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] != "tt0133093")
        );
    }
}

use crate::television::FollowFocus;
