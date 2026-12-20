use super::*;
#[derive(Clone, Default)]
struct Client {
    key: String,
    access: String,
}
impl Client {
    fn request(&self, path: &str, body: Option<Value>) -> Reply {
        let host = if path.starts_with("oauth/") {
            "auth.trakt.tv"
        } else {
            "api.trakt.tv"
        };
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(16))
            .build();
        let mut req = agent
            .request(
                if body.is_some() { "POST" } else { "GET" },
                &format!("https://{host}/{path}"),
            )
            .set("trakt-api-key", &self.key)
            .set("trakt-api-version", "2")
            .set("Content-Type", "application/json");
        if !self.access.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.access));
        }
        let r = match body {
            Some(v) => req.send_string(&v.to_string()),
            None => req.call(),
        };
        match r {
            Ok(r) => serde_json::from_reader(r.into_reader())
                .map_err(|_| "Invalid Trakt response".into()),
            Err(ureq::Error::Status(400, _)) if path == "oauth/device/token" => Ok(Value::Null),
            Err(ureq::Error::Status(code, _)) => Err(format!("Trakt returned HTTP {code}.")),
            _ => Err("Cannot reach Trakt.".into()),
        }
    }
    fn exchange(&self, local: Vec<(String, bool)>) -> Reply {
        let mut rows = vec![];
        let mut known = BTreeSet::new();
        for page in 1..=100 {
            let batch = self.request(&format!("sync/watchlist?page={page}&limit=100"), None)?;
            let items = batch.as_array().ok_or("Invalid watchlist")?;
            for item in items {
                let kind = field(item, "type");
                let id = field(&item[kind]["ids"], "imdb");
                if valid(id) {
                    known.insert(id.to_owned());
                    rows.push(item.clone());
                }
            }
            if items.len() < 100 {
                break;
            }
        }
        let mut movies = vec![];
        let mut shows = vec![];
        for (id, series) in local {
            if !known.contains(&id) {
                let v = json!({"ids":{"imdb":id}});
                if series {
                    shows.push(v)
                } else {
                    movies.push(v)
                }
            }
        }
        if !movies.is_empty() || !shows.is_empty() {
            self.request(
                "sync/watchlist",
                Some(json!({"movies":movies,"shows":shows})),
            )?;
        }
        Ok(Value::Array(rows))
    }
}
#[derive(Default)]
pub(super) struct Trakt {
    client: Client,
    code: Value,
    pending: Option<Job>,
    op: String,
    notice: String,
    next: f64,
    expires: f64,
    enabled: bool,
    review: bool,
    approved: bool,
    merge_approved: bool,
    merge_review: bool,
    last: Option<(String, f64, bool)>,
    outbox: std::collections::VecDeque<(String, Value)>,
}
fn payload(key: &str, progress: f64) -> Option<Value> {
    let mut ids = key.split(':');
    let id = ids.next()?;
    if !valid(id) {
        return None;
    }
    let mut v = json!({"progress":progress.clamp(0.,100.),"app_version":env!("CARGO_PKG_VERSION")});
    if let Some(season) = ids.next() {
        v["show"] = json!({"ids":{"imdb":id}});
        v["episode"] =
            json!({"season":season.parse::<u32>().ok()?,"number":ids.next()?.parse::<u32>().ok()?});
    } else {
        v["movie"] = json!({"ids":{"imdb":id}})
    }
    Some(v)
}
impl Trakt {
    fn enqueue(&mut self, action: &str, key: &str, p: f64) {
        if let Some(data) = payload(key, p) {
            self.outbox.push_back((format!("scrobble/{action}"), data));
        }
    }
}
impl Library {
    pub fn trakt_tick(&mut self, ctx: &egui::Context, playing: Option<(&str, f64, bool)>) {
        let t = &mut self.tracking;
        let now = ctx.input(|i| i.time);
        let mut imported = None;
        if let Some(result) = t.pending.as_mut().and_then(Job::poll).cloned() {
            t.pending = None;
            match result {
                Err(e) => {
                    t.notice = e;
                    t.code = Value::Null;
                }
                Ok(data) => match t.op.as_str() {
                    "code" => {
                        t.expires = now + data["expires_in"].as_f64().unwrap_or(600.);
                        t.next = now + data["interval"].as_f64().unwrap_or(5.);
                        t.code = data;
                    }
                    "token" => {
                        if data.is_null() {
                            t.next = now + t.code["interval"].as_f64().unwrap_or(5.).max(5.);
                        } else {
                            t.client.access = field(&data, "access_token").into();
                            t.code = Value::Null;
                            t.notice = "Connected for this session".into();
                        }
                    }
                    "sync" => {
                        imported = Some(data);
                        t.notice = "Watchlists merged.".into();
                    }
                    _ => {}
                },
            }
        }
        if !t.code.is_null() {
            if now > t.expires {
                t.code = Value::Null;
                t.notice = "Code expired. Connect again.".into();
            } else if now >= t.next && t.pending.is_none() {
                let client = t.client.clone();
                let b = json!({"client_id":client.key,"code":t.code["device_code"]});
                t.op = "token".into();
                t.pending = Some(Job::run(ctx, move || {
                    client.request("oauth/device/token", Some(b))
                }));
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if t.enabled && !t.client.access.is_empty() {
            let current = playing.filter(|(key, _, _)| !key.is_empty());
            if let Some((id, p, _)) = t.last.clone()
                && current.is_none_or(|(k, _, _)| k != id)
            {
                t.enqueue("stop", &id, p);
                t.last = None;
            }
            if let Some((key, p, paused)) = current {
                if t.last.as_ref().is_none_or(|(_, _, prev)| *prev != paused) {
                    t.enqueue(if paused { "pause" } else { "start" }, key, p);
                }
                t.last = Some((key.into(), p, paused));
            }
            if t.pending.is_none()
                && let Some((path, body)) = t.outbox.pop_front()
            {
                let client = t.client.clone();
                t.op = path.clone();
                t.pending = Some(Job::run(ctx, move || client.request(&path, Some(body))));
            }
        }
        if let Some(Value::Array(items)) = imported {
            self.merge(&items);
        }
    }
    pub(super) fn trakt_panel(&mut self, ui: &mut egui::Ui) {
        let t = &mut self.tracking;
        title::section(ui, "Trakt account", |ui| {
            if t.client.access.is_empty() {
                ui.weak("Enter your Trakt app's public client ID. Credentials stay in memory.");
                ui.hyperlink_to("Trakt applications", "https://trakt.tv/oauth/applications");
                ui.add(profiles::field_input(&mut t.client.key).hint_text("Trakt client ID"));
                if ui
                    .add_enabled(
                        t.pending.is_none() && !t.client.key.trim().is_empty(),
                        egui::Button::new("Connect Trakt"),
                    )
                    .clicked()
                {
                    let client = t.client.clone();
                    t.code = Value::Null;
                    t.notice.clear();
                    t.op = "code".into();
                    t.pending = Some(Job::run(ui.ctx(), move || {
                        client.request("oauth/device/code", Some(json!({"client_id":client.key})))
                    }));
                }
                if !t.code.is_null() {
                    ui.hyperlink_to("Activate on Trakt", "https://trakt.tv/activate");
                    ui.heading(field(&t.code, "user_code"));
                }
            } else {
                if crate::privacy::consent(
                    ui,
                    "Send playback activity to Trakt",
                    "Share title and episode IDs, playback events and progress with your connected Trakt account for this session.",
                    &mut t.enabled,
                    &mut t.review,
                    &mut t.approved,
                ) && !t.enabled
                {
                    t.outbox.clear();
                    t.last = None;
                }
                ui.weak("Merge adds missing saved titles on both sides. It does not propagate removals.");
                let mut merge = false;
                ui.add_enabled_ui(t.pending.is_none(),|ui|{
 crate::privacy::consent(ui,"Merge both watchlists","Send saved title IDs and types to Trakt and import missing titles into this profile. Each click merges once. Approval lasts for this Trakt connection.",&mut merge,&mut t.merge_review,&mut t.merge_approved);
 });
                if merge {
                    let local = self
                        .titles
                        .iter()
                        .filter(|v| self.saved.contains(field(v, "id")))
                        .map(|v| (field(v, "id").to_owned(), v["type"] == "series"))
                        .collect();
                    let client = t.client.clone();
                    t.op = "sync".into();
                    t.pending = Some(Job::run(ui.ctx(), move || client.exchange(local)));
                }
            }
            if t.pending.is_some() {
                crate::skeleton::inline(ui);
            }
            ui.label(&t.notice);
            if (!t.code.is_null() || !t.client.access.is_empty())
                && ui.button("Disconnect locally").clicked()
            {
                *t = Trakt::default();
            }
        });
    }
}
#[test]
fn episode_payload() {
    assert_eq!(payload("tt42:2:10", 80.).unwrap()["episode"]["number"], 10);
    assert!(payload("bad", 15.).is_none());
}
