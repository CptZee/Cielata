use super::*;
const AUTH: &str = match option_env!("CIELATA_AUTH_URL") { Some(s)=>s,None=>"" };
const API: &str = match option_env!("CIELATA_API_URL") { Some(s)=>s,None=>"" };
const COOKIE: &str = "__Secure-neon-auth.session_token=";

#[derive(Default)]
pub(super) struct Cloud {
    auto: bool,
    allowed: bool,
    review: bool,
    auto_review: bool,

    next: f64,
    email: String,
    password: String,
    token: String,
    remote: Value,
    job: Option<Job>,
    status: String,
    confirm: bool,
    deletion_password: String,
    deletion: Option<Job>,
}

fn request(
    method: &str,
    url: &str,
    token: &str,
    body: Option<Value>,
) -> Result<ureq::Response, String> {
    if !AUTH.starts_with("https://") || !API.starts_with("https://") || !API.ends_with('/') {
        return Err("Account services are not configured for this build.".into());
    }
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .https_only(true)
        .timeout(std::time::Duration::from_secs(20))
        .build();
    let mut req = agent.request(method, url);
    if url.starts_with(API) {
        req = req.set("Authorization", &format!("Bearer {token}"))
    } else {
        req = req.set("Origin", AUTH.split("/neondb").next().unwrap());
        if !token.is_empty() {
            req = req.set("Cookie", &format!("{COOKIE}{token}"))
        }
    }
    let guarded = url.starts_with(API)
        && body.as_ref().is_some_and(|b| {
            !matches!(b["action"].as_str(), Some("list" | "presence"))
                && (b["action"] != "tick" || b["text"].as_str().is_some_and(|s| !s.is_empty()))
        });
    let mut bytes = [0u8; 16];
    let key = if guarded {
        getrandom::getrandom(&mut bytes).map_err(|_| "Request ID unavailable")?;
        let key = format!("{:032x}", u128::from_be_bytes(bytes));
        req = req.set("Idempotency-Key", &key);
        key
    } else {
        String::new()
    };
    match body {
        Some(b) => {
            let payload = b.to_string();
            let first = req
                .set("Content-Type", "application/json")
                .send_string(&payload);
            if guarded
                && matches!(
                    &first,
                    Err(ureq::Error::Transport(_)) | Err(ureq::Error::Status(502..=504, _))
                )
            {
                // Older servers cannot process the retry route, so they never repeat the write.
                let retry = format!("{API}retry/{}", &url[API.len()..]);
                let retry_result = agent
                    .request(method, &retry)
                    .set("Authorization", &format!("Bearer {token}"))
                    .set("Idempotency-Key", &key)
                    .set("Content-Type", "application/json")
                    .send_string(&payload);
                if matches!(
                    &retry_result,
                    Err(ureq::Error::Status(404, _))
                        | Err(ureq::Error::Transport(_))
                        | Err(ureq::Error::Status(500..=599, _))
                ) {
                    return Err("Could not confirm the change. Refresh before trying again.".into());
                }
                retry_result
            } else {
                first
            }
        }
        None => req.call(),
    }
    .map_err(|e| {
        match e {
            ureq::Error::Status(404, _) if url.ends_with("/community") => "Member not found.",
            ureq::Error::Status(409, _) if url.ends_with("/community") => "That handle is taken.",
            ureq::Error::Status(400, _) if url.ends_with("/community") => {
                "Check your handle, message or friendship status."
            }
            ureq::Error::Status(404, _) if url.ends_with("/room") => "Room unavailable or expired.",
            ureq::Error::Status(409, _) if url.ends_with("/room") => "Room is full.",
            ureq::Error::Status(429, _) => "Please wait a few seconds before posting again.",
            ureq::Error::Status(401, _)
                if url.starts_with(API) || url.ends_with("/get-session") =>
            {
                "Session expired. Please sign in again."
            }
            ureq::Error::Status(400, _) if url.ends_with("/discussion") => {
                "Check the message length or rating."
            }
            ureq::Error::Status(409, _) if url == API => {
                "Cloud copy changed. Refresh and merge before uploading."
            }
            ureq::Error::Status(400 | 413, _) if url == API => {
                "The library is invalid or too large to upload."
            }
            ureq::Error::Status(400..=499, _) => {
                "Account request failed. Check your email and password."
            }
            _ => "Cloud unavailable. Check your connection and try again.",
        }
        .to_owned()
    })
}
fn sync(token: String, upload: Option<Value>) -> Reply {
    let res = request(
        if upload.is_some() { "PUT" } else { "GET" },
        API,
        &token,
        upload.clone(),
    )?;
    let mut data: Value =
        serde_json::from_str(&res.into_string().map_err(|_| "Cloud read failed")?)
            .map_err(|_| "Invalid cloud response")?;
    if !data["revision"].is_u64() {
        return Err("Missing cloud revision".into());
    }
    if let Some(mut body) = upload {
        data["snapshot"] = body["snapshot"].take();
        data["uploaded"] = json!(true)
    }
    data["token"] = json!(token);
    Ok(data)
}
fn login_card(ui: &mut egui::Ui, c: &mut Cloud) {
    use egui::{Align, Button, Frame, Layout, TextEdit, vec2};
    let width = ui.available_width().min(456.);
    let accent = ui.visuals().hyperlink_color;
    Frame::NONE
        .fill(ui.visuals().window_fill)
        .stroke((1., accent.gamma_multiply(0.24)))
        .corner_radius(16.)
        .inner_margin(23)
        .show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let inner = width - 48.;
                ui.set_width(inner);
                ui.spacing_mut().item_spacing = vec2(12., 8.);
                let busy = c.job.is_some();
                ui.add_enabled_ui(!busy, |ui| {
                    ui.strong("Email address");
                    let email = ui.add(
                        TextEdit::singleline(&mut c.email)
                            .hint_text("you@example.com")
                            .desired_width(inner - 26.)
                            .margin(egui::Margin::symmetric(12, 12)),
                    );
                    ui.add_space(6.);
                    ui.strong("Password");
                    let password = ui.add(
                        TextEdit::singleline(&mut c.password)
                            .password(true)
                            .hint_text("At least 8 characters")
                            .desired_width(inner - 26.)
                            .margin(egui::Margin::symmetric(12, 12)),
                    );
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter && email.lost_focus() {
                        password.request_focus();
                    }
                    if email.changed() || password.changed() {
                        c.status.clear();
                    }
                    ui.add_space(12.);
                    ui.horizontal(|ui| {
                        let size = vec2((inner - 12.) / 2., 44.);
                        let sign_in = ui
                            .add_sized(
                                size,
                                Button::new(
                                    RichText::new("Sign in").strong().color(Color32::WHITE),
                                )
                                .fill(ui.visuals().selection.bg_fill)
                                .corner_radius(8.),
                            )
                            .clicked()
                            || (enter && password.lost_focus());
                        let create = ui
                            .add_sized(
                                size,
                                Button::new("Create account")
                                    .corner_radius(8.)
                                    .stroke((1., accent.gamma_multiply(0.5))),
                            )
                            .clicked();
                        if sign_in || create {
                            let email = c.email.trim().to_owned();
                            if email.is_empty() || c.password.is_empty() {
                                c.status = "Enter your email address and password.".into();
                            } else if create && c.password.chars().count() < 8 {
                                c.status = "Use at least 8 characters for your password.".into();
                            } else {
                                c.status.clear();
                                let password = std::mem::take(&mut c.password);
                                c.job = Some(Job::run(ui.ctx(), move || {
                                    login(create, email, password)
                                }));
                            }
                        }
                    });
                });
                if c.job.is_some() {
                    ui.horizontal(|ui| {
                        crate::skeleton::inline(ui);
                        ui.label("Connecting…");
                    });
                } else if !c.status.is_empty() {
                    ui.add(egui::Label::new(&c.status).wrap());
                }
            });
        });
}

fn login(create: bool, email: String, password: String) -> Reply {
    let path = if create { "sign-up" } else { "sign-in" };
    let res = request(
        "POST",
        &format!("{AUTH}/{path}/email"),
        "",
        Some(json!({"name":"Cielata viewer","email":email,"password":password})),
    )?;
    let token = res
        .all("set-cookie")
        .iter()
        .find_map(|s| s.split(';').next()?.strip_prefix(COOKIE))
        .ok_or("No session returned. Try signing in again.")?;
    Ok(json!({"token":token}))
}
impl Library {
    pub fn community(&self, ctx: &egui::Context, body: Value) -> Job {
        let token = self.cloud.token.clone();
        Job::run(ctx, move || {
            let res = request("POST", &format!("{API}community"), &token, Some(body))?;
            serde_json::from_reader(res.into_reader()).map_err(|_| "Invalid response".into())
        })
    }
    pub fn account_key(&self) -> Option<u64> {
        self.signed_in()
            .then(|| crate::sources::fingerprint(&self.cloud.email.trim().to_lowercase()))
    }
    pub fn presence_call(token: &str, activity: Option<String>) -> Reply {
        let res = request(
            "POST",
            &format!("{API}community"),
            token,
            Some(json!({"action":"presence","activity":activity})),
        )?;
        serde_json::from_reader(res.into_reader()).map_err(|_| "Invalid presence response".into())
    }
    pub fn room_token(&self) -> Option<String> {
        self.signed_in().then(|| self.cloud.token.clone())
    }
    pub fn room_call(token: &str, body: Value) -> Reply {
        let res = request("POST", &format!("{API}room"), token, Some(body))?;
        serde_json::from_reader(res.into_reader()).map_err(|_| "Invalid room response".into())
    }
    pub fn signed_in(&self) -> bool {
        !self.cloud.token.is_empty()
    }
    pub fn timings(&self, ctx: &egui::Context, body: Value) -> Job {
        let token = self.cloud.token.clone();
        Job::run(ctx, move || {
            let res = request("POST", &format!("{API}timings"), &token, Some(body))?;
            serde_json::from_reader(res.into_reader()).map_err(|_| "Invalid timing response".into())
        })
    }
    pub fn discussion(&self, ctx: &egui::Context, body: Value) -> Job {
        let token = self.cloud.token.clone();
        Job::run(ctx, move || {
            let res = request("POST", &format!("{API}discussion"), &token, Some(body))?;
            serde_json::from_reader(res.into_reader())
                .map_err(|_| "Invalid discussion response".into())
        })
    }
    fn snapshot(&self) -> Value {
        let titles: Vec<_> = self
            .titles
            .iter()
            .map(|v| json!({"id":v["id"],"type":v["type"],"name":v["name"]}))
            .collect();
        json!({"titles":titles,"saved":self.saved,"watched":self.watched,"progress":self.progress})
    }
    fn merge_cloud(&mut self) {
        let remote = &self.cloud.remote["snapshot"];
        if let Ok(marks) = serde_json::from_value::<
            std::collections::BTreeMap<String, progress::Mark>,
        >(remote["progress"].clone())
        {
            for (k, p) in marks {
                if self.progress.get(&k).is_none_or(|v| v.updated < p.updated) {
                    self.progress.insert(k, p);
                    self.resume_cards = None;
                }
            }
        }
        for (key, set) in [("saved", &mut self.saved), ("watched", &mut self.watched)] {
            set.extend(
                remote[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(String::from),
            );
        }
        let mut known: BTreeSet<_> = self
            .titles
            .iter()
            .map(|v| field(v, "id").to_owned())
            .collect();
        for item in remote["titles"].as_array().into_iter().flatten() {
            let id = field(item, "id");
            if valid(id) && known.insert(id.to_owned()) {
                let mut v = item.clone();
                v["poster"] = json!(format!(
                    "https://images.metahub.space/poster/small/{id}/img"
                ));
                v["background"] = json!(format!(
                    "https://images.metahub.space/background/medium/{id}/img"
                ));
                self.titles.push(v);
                self.resume_cards = None;
            }
        }
    }
    pub fn restore_session(&mut self, ctx: &egui::Context) {
        if self.signed_in() || self.session.is_empty() || self.cloud.job.is_some() {
            return;
        }
        if let Some((email, token)) = session::open(&self.session) {
            self.cloud.email = email;
            self.cloud.job = Some(Job::run(ctx, move || {
                let res = request("GET", &format!("{AUTH}/get-session"), &token, None)?;
                let data: Value = serde_json::from_reader(res.into_reader())
                    .map_err(|_| "Invalid session response")?;
                if field(&data["user"], "id").is_empty() {
                    return Err("Session expired. Please sign in again.".into());
                }
                Ok(json!({"token":token}))
            }));
        } else {
            self.session.clear();
            self.cloud.status = "Couldn’t restore this session. Please sign in again.".into();
        }
    }
    pub fn account_summary(&self) -> String {
        if self.signed_in() {
            format!("Signed in as {}", self.cloud.email)
        } else if self.cloud.job.is_some() {
            "Checking account…".into()
        } else if !self.session.is_empty() {
            "Offline · Retry from Account".into()
        } else {
            "Local profile".into()
        }
    }
    #[cfg(test)]
    pub fn simulate_login(&mut self) {
        self.cloud.token = "test-only-session".into();
    }
    pub fn sync_tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let c = &mut self.cloud;
        if let Some(job) = c.deletion.as_mut() {
            if let Some(result) = job.poll() {
                let message = match result {
                    Ok(data) if data["success"] == true && data["message"] == "User deleted" => {
                        self.session.clear();
                        self.sync_approvals.clear();
                        *c = Cloud::default();
                        "Cloud account deleted. Local data remains on this device."
                    }
                    Ok(data) if data["success"] == true => {
                        "Deletion requested. Check your email for verification."
                    }
                    _ => {
                        "Deletion was not confirmed. Verify your password or contact ajmission28@gmail.com."
                    }
                };
                c.deletion = None;
                crate::presentation::notify(ctx, message);
            }
            return;
        }
        let mut merge = false;
        if let Some(result) = c.job.as_mut().and_then(Job::poll).cloned() {
            c.job = None;
            c.confirm = false;
            match result {
                Err(msg) => {
                    if msg.starts_with("Session expired.") {
                        self.session.clear();
                        *c = Cloud::default();
                    }
                    c.next = now + 25.;
                    c.status = msg;
                }
                Ok(Value::Null) => c.status = "Signed out".into(),
                Ok(mut data) => {
                    let token = field(&data, "token");
                    if c.token != token {
                        self.session = session::seal(&c.email, token);
                    }
                    c.token = token.to_owned();
                    data["token"].take();
                    c.status = if !c.allowed {
                        "Signed in · Library sync is off"
                    } else if data["uploaded"] == true {
                        "Upload complete"
                    } else {
                        "Cloud copy loaded"
                    }
                    .into();
                    c.remote = data;
                    merge = c.allowed && c.auto && c.remote["uploaded"] != true;
                    c.next = now + 20.;
                }
            }
        }
        if merge {
            self.merge_cloud();
            let snapshot = self.snapshot();
            let c = &mut self.cloud;
            let remote = &c.remote["snapshot"];
            if ["saved", "watched", "progress"]
                .iter()
                .any(|&k| snapshot[k] != remote[k])
                || snapshot["titles"].as_array().map(Vec::len)
                    != remote["titles"].as_array().map(Vec::len)
            {
                let body = json!({"revision":c.remote["revision"],"snapshot":snapshot});
                let token = c.token.clone();
                c.job = Some(Job::run(ctx, move || sync(token, Some(body))));
            }
        }
        let c = &mut self.cloud;
        if c.allowed && c.auto && c.job.is_none() && !c.token.is_empty() {
            if now >= c.next {
                let token = c.token.clone();
                c.job = Some(Job::run(ctx, move || sync(token, None)));
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(c.next - now));
            }
        }
    }
    pub(crate) fn clear_login_draft(&mut self) {
        if !self.signed_in() {
            self.cloud = Cloud::default();
        }
    }
    pub(crate) fn cloud_ui(&mut self, ui: &mut egui::Ui) {
        if !self.signed_in() && !self.session.is_empty() {
            if self.cloud.job.is_some() {
                crate::skeleton::inline(ui);
                ui.label("Restoring your session…");
            } else {
                ui.label(&self.cloud.status);
                if ui.button("Retry connection").clicked() {
                    self.restore_session(ui.ctx());
                }
                if ui.link("Forget saved session").clicked() {
                    self.session.clear();
                    self.clear_login_draft();
                }
            }
            return;
        }
        let c = &mut self.cloud;
        if c.token.is_empty() {
            login_card(ui, c);
            ui.weak("Signing in uses Neon for authentication. Library sync is optional.");
            crate::privacy::link(ui);
            return;
        }
        let mut merge = false;
        let mut upload = false;
        ui.vertical(|ui| {
ui.horizontal_wrapped(|ui| {
 ui.strong(&c.email);
 if ui.button("Sign out").clicked() {
 let token = c.token.clone();
 self.session.clear();
 *c = Cloud::default();
 c.job = Some(Job::run(ui.ctx(), move || {
 request("POST", &format!("{AUTH}/sign-out"), &token, Some(json!({})))
 .map_err(|_| "Signed out locally. Could not revoke the remote session.")?;
 Ok(Value::Null)
 }));
 }
});
if c.token.is_empty() {return;}
let account=crate::sources::fingerprint(&format!("{:?}/{}",crate::storage::root().ok(),c.email.trim().to_lowercase())).to_string();
let grants=self.sync_approvals.entry(account).or_default();
ui.weak("Saved titles and history stay on this device after sign-out.");
ui.separator();
if crate::privacy::consent(
 ui, "Library sync",
 "Allow this session to exchange title IDs, names, saved and watched lists, episode progress and timestamps with Neon and other devices on this account. Enabling fetches the cloud copy. Uploads require a manual action or automatic merge. Turning off leaves prior copies intact.",
 &mut c.allowed, &mut c.review,&mut grants[0],
) {
 if !grants[0]{grants[1]=false;}
 c.auto = false;
 c.auto_review = false;
 c.confirm = false;
 c.remote = Value::Null;
 c.job = None;
 c.status.clear();
 if c.allowed {
 let token=c.token.clone();
 c.job=Some(Job::run(ui.ctx(),move||sync(token,None)));
 }
}
if !c.allowed {return;}
if c.remote["revision"].is_u64() && crate::privacy::consent(
 ui, "Automatic merge",
 "Periodically exchange saved titles, watched lists, episode progress and timestamps through Neon with other devices on this account. Removals stay local.",
 &mut c.auto, &mut c.auto_review,&mut grants[1],
) {c.next=0.;}
if c.job.is_some() {crate::skeleton::inline(ui);return;}
if !c.remote["revision"].is_u64(){
 ui.label(&c.status);
 if ui.button("Retry cloud connection").clicked(){
 let token=c.token.clone();
 c.job=Some(Job::run(ui.ctx(),move||sync(token,None)));
 }
 return;
}
{
 ui.strong("Cloud backup");
                ui.weak("Sync combines saved and watched titles. Removals stay local. The latest playback timestamp wins.");
                let s = &c.remote["snapshot"];
                ui.label(format!(
                    "{}  ·  {} saved  ·  {} watched in cloud",
                    c.email,
                    s["saved"].as_array().map_or(0, Vec::len),
                    s["watched"].as_array().map_or(0, Vec::len)
                ));
                ui.horizontal_wrapped(|ui| {
                    let token = c.token.clone();
                    if ui.button("Refresh").clicked() {
                        c.job = Some(Job::run(ui.ctx(), move || sync(token, None)))
                    } else if ui.button("Merge into device").clicked() {
                        merge = true;
                        c.confirm = false;
                        c.status = "Merged locally. Upload to update the cloud copy.".into()
                    } else if ui.button("Upload device library").clicked(){
                        if c.remote["revision"]!=0 {c.confirm=true;}else{upload=true;}
                    }
                });
                let clicked=std::mem::take(&mut c.confirm);
                if crate::presentation::confirm(ui,("replace-cloud",&c.email,c.remote["revision"].as_u64()),clicked,"Replace cloud library?","This replaces saved titles, watch history and progress in the cloud with this device’s library. Merge into device first to keep titles from both copies.","Replace cloud copy"){upload=true;}
            }
            ui.label(&c.status);
        });
        if upload {
            let token = c.token.clone();
            let rev = c.remote["revision"].clone();
            let body = json!({"revision":rev,"snapshot":self.snapshot()});
            self.cloud.job = Some(Job::run(ui.ctx(), move || sync(token, Some(body))));
        }
        if merge {
            self.merge_cloud()
        }
    }
}
#[test]
fn cloud_merge_preserves_local_and_excludes_secrets() {
    let mut lib = Library::default();
    lib.cloud.token = "secret".into();
    lib.tools.history.push("secret search".into());
    lib.tools.notified.insert("secret follow".into());
    lib.remember(&json!({"id":"tt1"}));
    lib.saved.insert("tt1".into());
    lib.remember(&json!({"id":"tt1","name":"Local","type":"movie","poster":"secret"}));
    lib.cloud.remote = json!({"snapshot":{"titles":[{"id":"tt2","name":"Show","type":"series"}],"saved":["tt2"],"watched":["tt2:1:2"]}});
    lib.merge_cloud();
    lib.merge_cloud();
    assert_eq!(lib.titles.len(), 2);
    assert_eq!(lib.saved.len(), 2);
    assert!(lib.watched.contains("tt2:1:2"));
    assert!(!lib.snapshot().to_string().contains("secret"));
    assert!(serde_json::to_value(lib).unwrap().get("cloud").is_none());
}

#[cfg(all(test, windows))]
#[test]
fn session_is_local_and_expiry_clears_it() {
    let ctx = egui::Context::default();
    let mut lib = Library::default();
    lib.cloud.email = "viewer@example.test".into();
    for response in [
        Ok(json!({"token":"mock-secret","revision":0})),
        Err("Offline".to_string()),
        Err("Session expired. Please sign in again.".to_string()),
    ] {
        let expired = matches!(&response,Err(msg) if msg.starts_with("Session expired."));
        lib.cloud.job = Some(Job::run(&ctx, move || response));
        for _ in 0..100 {
            lib.sync_tick(&ctx);
            if lib.cloud.job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(lib.cloud.job.is_none());
        assert_eq!(lib.session.is_empty(), expired);
        let saved = serde_json::to_string(&lib).unwrap();
        assert!(!saved.contains("mock-secret"));
        assert!(lib.snapshot().get("session").is_none());
        lib = serde_json::from_str(&saved).unwrap();
        if !expired {
            assert_eq!(session::open(&lib.session).unwrap().1, "mock-secret");
        }
    }
}

#[test]
fn library_permission_is_session_only_and_private() {
    let mut lib = Library::default();
    lib.cloud.allowed = true;
    lib.cloud.auto = true;
    lib.choices.insights = true;
    lib.choices.personal = true;
    lib.choices.double = true;
    assert!(lib.snapshot().get("choices").is_none());
    let restored: Library = serde_json::from_value(serde_json::to_value(lib).unwrap()).unwrap();
    assert!(!restored.cloud.allowed && !restored.cloud.auto);
    assert!(restored.choices.personal && restored.choices.double && restored.choices.insights);
}

impl Library {
    pub fn pause_sync(&mut self) {
        let c = &mut self.cloud;
        if c.allowed {
            c.job = None;
            c.remote = Value::Null;
            c.status.clear();
        }
        c.allowed = false;
        c.review = false;
        c.auto = false;
        c.auto_review = false;
        c.confirm = false;
    }
}

impl Library {
    pub(crate) fn cloud_delete_ui(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cloud;
        if c.token.is_empty() {
            ui.weak("Sign in to manage cloud deletion.");
            return;
        }
        if c.deletion.is_some() {
            ui.label("Waiting for account service…");
            return;
        }
        ui.label(format!("Delete cloud account for {}", c.email));
        ui.weak("This removes your account and linked cloud library and community records. Local files remain. Email verification may be required.");
        ui.add(
            egui::TextEdit::singleline(&mut c.deletion_password)
                .password(true)
                .hint_text("Current account password"),
        );
        let ready = c.job.is_none() && !c.deletion_password.is_empty();
        let click = ui
            .add_enabled(ready, egui::Button::new("Delete cloud account"))
            .clicked();
        if crate::presentation::confirm(
            ui,
            ("delete_cloud", &c.email),
            click,
            "Permanently delete this cloud account?",
            "This affects all devices and cannot be undone. Saved data on this device is separate.",
            "Delete account",
        ) && ready
        {
            c.auto = false;
            c.allowed = false;
            let token = c.token.clone();
            let password = std::mem::take(&mut c.deletion_password);
            c.deletion = Some(Job::run(ui.ctx(), move || {
                use std::io::Read;
                let response = request(
                    "POST",
                    &format!("{AUTH}/delete-user"),
                    &token,
                    Some(json!({"password":password})),
                )?;
                serde_json::from_reader(response.into_reader().take(65536))
                    .map_err(|_| "Unconfirmed deletion".into())
            }));
        }
    }
    pub(crate) fn deleting(&self) -> bool {
        self.cloud.deletion.is_some()
    }
}
