use super::{Job, Provider, Value};
use eframe::egui::*;
use std::io::Read;

#[derive(Default)]
pub struct Import {
    pairing: Pairing,
    backup: Option<Value>,
    export: Option<Job>,
    export_status: String,
    from_file: bool,
    file: Option<Job>,
    paste: String,
    entries: Vec<Entry>,
    running: bool,
    message: String,
}
struct Entry {
    base: String,
    selected: bool,
    status: String,
    job: Option<Job>,
}

fn links(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => {
            for item in a {
                links(item, out)
            }
        }
        Value::Object(m) => {
            if let Some(url) = m
                .get("transportUrl")
                .or_else(|| m.get("manifestUrl"))
                .or_else(|| m.get("url"))
                .and_then(Value::as_str)
            {
                out.push(url.into());
            } else {
                for k in [
                    "addons",
                    "addonsCollection",
                    "addOns",
                    "addonsCollectionGet",
                    "collection",
                    "result",
                    "installed",
                    "items",
                ] {
                    if let Some(child) = m.get(k) {
                        links(child, out);
                    }
                }
            }
        }
        _ => {}
    }
}
pub fn manifest_base(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let url = if let Some(path) = raw.strip_prefix("stremio://") {
        format!("https://{path}")
    } else {
        raw.to_owned()
    };
    if !url.starts_with("https://") || url.contains(['\\', '\n', '\r', '\t']) {
        return None;
    }
    let u = url::Url::parse(&url).ok()?;
    if !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || !u.has_host()
    {
        return None;
    }
    u.as_str().strip_suffix("/manifest.json").map(str::to_owned)
}
fn parse(input: &str, existing: &[Provider]) -> (Vec<Entry>, usize) {
    let mut urls = vec![];
    let s = input.trim_start_matches('\u{feff}').trim();
    if let Ok(data) = serde_json::from_str::<Value>(s) {
        links(&data, &mut urls)
    } else if !s.starts_with(['[', '{']) {
        urls.extend(
            s.lines()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned),
        );
    }
    let mut entries = Vec::new();
    let mut seen: std::collections::HashSet<_> = existing.iter().map(|p| p.base.clone()).collect();
    let total = urls.len();
    for url in urls {
        if let Some(base) = manifest_base(&url)
            && seen.insert(base.clone())
        {
            entries.push(Entry {
                base,
                selected: true,
                status: String::new(),
                job: None,
            });
        }
    }
    let skipped = total - entries.len();
    (entries, skipped)
}
impl Import {
    fn preview(&mut self, s: &str, providers: &[Provider]) {
        let (entries, skipped) = parse(s, providers);
        self.message = if entries.is_empty() {
            "No new manifest links found. Choose an add-on collection or paste one link per line."
                .into()
        } else {
            format!(
                "{} new   ·   {skipped} invalid or already installed",
                entries.len()
            )
        };
        self.entries = entries;
    }
    pub fn busy(&self) -> bool {
        self.running || self.file.is_some() || self.export.is_some()
    }
    pub fn ui(&mut self, ui: &mut Ui, providers: &mut Vec<Provider>) {
        if self.backup.is_none() && !self.running && self.file.is_none() && self.entries.is_empty()
        {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_value(&mut self.from_file, false, "Stremio account")
                    .clicked()
                    || ui
                        .selectable_value(&mut self.from_file, true, "File or links")
                        .clicked()
                {
                    self.pairing = Default::default();
                    self.message.clear();
                }
            });
            if !self.from_file {
                if let Some(data) = self.pairing.show(ui) {
                    self.preview(&data.to_string(), providers);
                    self.backup = Some(data);
                    if self.entries.is_empty() {
                        self.message = "No new compatible add-ons to install.".into();
                    }
                }
                if self.entries.is_empty() {
                    if !self.message.is_empty() {
                        ui.weak(&self.message);
                    }
                    return;
                }
            }
        }
        if let Some(backup) = &self.backup {
            if let Some(result) = self.export.as_mut().and_then(Job::poll).cloned() {
                self.export = None;
                self.export_status = match result {
                    Ok(Value::Null) => "Export canceled.".into(),
                    Ok(_) => "Add-ons saved as JSON.".into(),
                    Err(e) => e,
                };
            }
            let count = backup["addons"].as_array().map_or(0, Vec::len);
            ui.strong(format!("{count} Stremio add-on links"));
            ui.label("Export includes all links, even those already installed. Configured links can contain private API keys. Keep the file private.");
            if ui
                .add_enabled(
                    count > 0 && !self.busy(),
                    Button::new("Export Stremio Add-ons")
                        .corner_radius(18.)
                        .fill(ui.visuals().selection.bg_fill),
                )
                .clicked()
            {
                let data = backup.clone();
                self.export_status.clear();
                self.export = Some(Job::run(ui.ctx(), move || {
                    let Some(mut path) = rfd::FileDialog::new()
                        .set_title("Export Stremio Add-ons")
                        .set_file_name("stremio-addons.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    else {
                        return Ok(Value::Null);
                    };
                    if path.extension().is_none() {
                        path.set_extension("json");
                    }
                    save_backup(&path, &data).map_err(|_| {
                        "Could not save the backup. Choose a writable JSON file.".to_string()
                    })?;
                    Ok(Value::Bool(true))
                }));
            }
            if !self.export_status.is_empty() {
                ui.label(&self.export_status);
            }
            if self.export.is_some() {
                crate::skeleton::inline(ui);
                return;
            }
            if self.entries.is_empty() && ui.link("Disconnect").clicked() {
                *self = Self::default();
                return;
            }
            ui.separator();
        }
        if self.from_file && self.entries.is_empty() {
            ui.label("Choose a Stremio add-on collection (.json) or a text file of manifest links. You can also paste links below.");
        }
        if let Some(job) = &mut self.file {
            if let Some(r) = job.poll().cloned() {
                self.file = None;
                match r {
                    Ok(Value::String(s)) => self.preview(&s, providers),
                    Err(e) => self.message = e,
                    _ => {}
                }
            } else {
                crate::skeleton::inline(ui);
                return;
            }
        }
        if self.running {
            for e in &mut self.entries {
                if let Some(job) = &mut e.job
                    && let Some(result) = job.poll()
                {
                    match result
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|v| Provider::parse(e.base.clone(), v))
                    {
                        Ok(p) => {
                            e.status = format!("Installed  ·  {}", p.name);
                            if !providers.iter().any(|old| old.base == p.base) {
                                providers.push(p);
                            } else {
                                e.status = "Already installed".into();
                            }
                        }
                        Err(err) => e.status = err,
                    }
                    e.selected = false;
                    e.job = None;
                }
            }
            let running = self.entries.iter().filter(|e| e.job.is_some()).count();
            for e in self
                .entries
                .iter_mut()
                .filter(|e| e.selected && e.job.is_none())
                .take(3usize.saturating_sub(running))
            {
                if providers.iter().any(|p| p.base == e.base) {
                    e.status = "Already installed".into();
                    e.selected = false;
                } else {
                    e.job = Some(Job::start(ui.ctx(), format!("{}/manifest.json", e.base)));
                }
            }
            self.running = self.entries.iter().any(|e| e.selected);
            if !self.running {
                self.message = "Import complete. Check each provider below.".into();
            }
        }
        if self.from_file && self.entries.is_empty() {
            ui.add_enabled_ui(!self.running, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Choose file").clicked() {
                        self.file = Some(Job::run(ui.ctx(), || {
                            let Some(path) = rfd::FileDialog::new()
                                .add_filter("Stremio collection", &["json", "txt"])
                                .pick_file()
                            else {
                                return Ok(Value::Null);
                            };
                            let mut s = String::new();
                            std::fs::File::open(path)
                                .and_then(|f| f.take(4_000_001).read_to_string(&mut s))
                                .map_err(|_| "Cannot read file as UTF-8")?;
                            if s.len() > 4_000_000 {
                                return Err("Choose a file under 4 MB.".into());
                            }
                            Ok(Value::String(s))
                        }));
                    }
                });
                ui.add(
                    TextEdit::multiline(&mut self.paste)
                        .password(true)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Paste collection JSON or one manifest link per line")
                        .char_limit(4_000_000),
                );
                if ui
                    .add_enabled(!self.paste.trim().is_empty(), Button::new("Review links"))
                    .clicked()
                {
                    let input = std::mem::take(&mut self.paste);
                    self.preview(&input, providers);
                }
            });
        }
        if !self.message.is_empty() {
            ui.weak(&self.message);
        }
        if !self.entries.is_empty() {
            ui.label("Only import providers you trust. Configuration paths are hidden.");
            if !self.running && ui.link("Clear list").clicked() {
                *self = Self::default();
                return;
            }
            for (i, e) in self.entries.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    let host = url::Url::parse(&e.base).unwrap();
                    let label = format!("{}   ·   {}", i + 1, host.host_str().unwrap_or_default());
                    ui.add_enabled(
                        !self.running && e.status.is_empty(),
                        Checkbox::new(&mut e.selected, label),
                    );
                    if e.job.is_some() {
                        crate::skeleton::inline(ui);
                    }
                    ui.label(&e.status);
                });
            }
            let count = self.entries.iter().filter(|e| e.selected).count();
            if ui
                .add_enabled(
                    count > 0 && !self.running,
                    Button::new(format!("Import selected ({count})"))
                        .fill(ui.visuals().selection.bg_fill),
                )
                .clicked()
            {
                self.running = true;
                ui.ctx().request_repaint();
            }
        }
    }
}
#[test]
fn stremio_collection() {
    let (rows, n) = parse(
        r#"{"result":{"addons":[{"transportUrl":"stremio://example.org/config/manifest.json"},{"transportUrl":"https://example.org/config/manifest.json"},{"transportUrl":"http://insecure.test/manifest.json"}]}}"#,
        &[],
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].base, "https://example.org/config");
    assert_eq!(n, 2);
    assert_eq!(
        parse(
            "stremio://a.test/manifest.json\nhttps://b.test/manifest.json",
            &[]
        )
        .0
        .len(),
        2
    );
    assert!(manifest_base("https://user:pass@a.test/manifest.json").is_none());
}

#[test]
fn legacy_default_is_distinct_from_installed_manifests() {
    let mut p = Provider::parse(
        crate::TORRENTIO.into(),
        &serde_json::json!({"name":"Provider","types":["movie"],"resources":["stream"]}),
    )
    .unwrap();
    assert!(!p.bundled_legacy());
    assert!(
        parse(
            &format!("{}/manifest.json", p.base),
            std::slice::from_ref(&p)
        )
        .0
        .is_empty()
    );
    p.resources.clear();
    assert!(p.bundled_legacy());
    p.base.push_str("/custom");
    assert!(!p.bundled_legacy());
}

const LINK: &str = "https://link.stremio.com/api/v2";
fn api(request: ureq::Request, body: Option<Value>) -> super::Reply {
    let result = match body {
        Some(body) => request
            .set("Content-Type", "application/json")
            .send_string(&body.to_string()),
        None => request.call(),
    }
    .map_err(|_| "Could not reach Stremio. Try again.")?;
    serde_json::from_reader(result.into_reader().take(4_000_000))
        .map_err(|_| "Could not read Stremio's response.".into())
}
fn client() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout(std::time::Duration::from_secs(12))
        .build()
}
fn create_link() -> super::Reply {
    let data = api(client().get(&format!("{LINK}/create?type=Create")), None)?;
    let code = data["result"]["code"]
        .as_str()
        .filter(|s| (4..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or("Could not create a Stremio link.")?;
    Ok(Value::String(code.to_owned()))
}
fn collection(code: String) -> super::Reply {
    let agent = client();
    let data = api(
        agent
            .get(&format!("{LINK}/read?type=Read"))
            .query("code", &code),
        None,
    )?;
    if data["error"]["code"] == 101 {
        return Ok(Value::Null);
    }
    // Keep the pairing credential within this worker and only send it to Stremio.
    let key = data["result"]["authKey"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("Link expired or declined. Please connect again.")?;
    let data = api(
        agent.post("https://api.strem.io/api/addonCollectionGet"),
        Some(serde_json::json!({"type":"AddonCollectionGet","authKey":key,"update":false})),
    )?;
    let rows = data["result"]["addons"]
        .as_array()
        .or_else(|| data["result"].as_array())
        .ok_or("Could not retrieve your add-ons. Reconnect or use an export.")?;
    Ok(backup_data(rows))
}
fn backup_data(rows: &[Value]) -> Value {
    let addons: Vec<_> = rows
        .iter()
        .filter_map(|r| r["transportUrl"].as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| serde_json::json!({"transportUrl":s}))
        .collect();
    serde_json::json!({"addons":addons})
}
fn save_backup(path: &std::path::Path, data: &Value) -> std::io::Result<()> {
    use std::io::Write;
    let mut temp = tempfile::NamedTempFile::new_in(
        path.parent().unwrap_or_else(|| std::path::Path::new(".")),
    )?;
    serde_json::to_writer(&mut temp, data)?;
    temp.flush()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
#[derive(Default)]
struct Pairing {
    job: Option<Job>,
    code: String,
    start: Option<std::time::Instant>,
    next: Option<std::time::Instant>,
    error: String,
}
impl Pairing {
    fn show(&mut self, ui: &mut Ui) -> Option<Value> {
        use std::time::{Duration, Instant};
        if self
            .start
            .is_some_and(|t| t.elapsed() > Duration::from_secs(180))
        {
            *self = Self::default();
            self.error = "Pairing timed out. Connect again to get a new code.".into();
        }
        if let Some(reply) = self.job.as_mut().and_then(Job::poll).cloned() {
            self.job = None;
            match reply {
                Ok(Value::String(code)) => {
                    self.code = code;
                    self.start = Some(Instant::now());
                    self.next = Some(Instant::now() + Duration::from_secs(3));
                    let _ = open::that_detached(format!("https://link.stremio.com/{}", self.code));
                }
                Ok(Value::Null) => self.next = Some(Instant::now() + Duration::from_secs(3)),
                Ok(data) => {
                    *self = Self::default();
                    return Some(data);
                }
                Err(e) => {
                    *self = Self::default();
                    self.error = e;
                }
            }
        }
        if self.job.is_none() && self.code.is_empty() {
            ui.label("Approve the connection in your browser. Then export your add-ons as JSON or select which to import. Cielata discards the account key.");
            if ui
                .add(
                    Button::new("Connect to Stremio")
                        .fill(ui.visuals().selection.bg_fill)
                        .corner_radius(18.),
                )
                .clicked()
            {
                self.error.clear();
                self.job = Some(Job::run(ui.ctx(), create_link));
            }
            if !self.error.is_empty() {
                ui.label(&self.error);
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                crate::skeleton::inline(ui);
                if self.code.is_empty() {
                    ui.label("Creating link…");
                } else {
                    ui.strong(format!("Pairing code   {}", self.code));
                    ui.hyperlink_to(
                        "Open Stremio",
                        format!("https://link.stremio.com/{}", self.code),
                    );
                    ui.label("Waiting for approval…");
                }
                if ui.button("Cancel").clicked() {
                    *self = Self::default();
                }
            });
            if self.next.is_some_and(|t| t <= Instant::now()) {
                self.next = None;
                let code = self.code.clone();
                self.job = Some(Job::run(ui.ctx(), move || collection(code)));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        None
    }
}
#[test]
#[ignore = "requires Stremio pairing service"]
fn stremio_link_pending() {
    let link = create_link().unwrap();
    assert!(collection(link.as_str().unwrap().into()).unwrap().is_null());
}

#[test]
fn backup_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("backup.json");
    let data = backup_data(&[
        serde_json::json!({"transportUrl":"https://example.org/custom/manifest.json","authKey":"secret"}),
        serde_json::json!({"transportUrl":"stremio://second.example/manifest.json"}),
        serde_json::json!({"authKey":"secret"}),
    ]);
    save_backup(&path, &data).unwrap();
    let json = std::fs::read_to_string(path).unwrap();
    assert!(!json.contains("secret"));
    let (entries, skipped) = parse(&json, &[]);
    assert_eq!(skipped, 0);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].base, "https://example.org/custom");
    assert_eq!(entries[1].base, "https://second.example");
}
