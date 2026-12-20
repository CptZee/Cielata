use super::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
type Shelves = Vec<(&'static str, Vec<usize>)>;
pub struct HomeIndex {
    revision: u64,
    counts: (usize, usize, usize, usize),
    choices: (bool, bool, usize, usize),
    rx: Receiver<Shelves>,
    result: Option<Shelves>,
}
impl HomeIndex {
    pub fn load(
        ctx: &egui::Context,
        profile: &Profile,
        lib: &library::Library,
        rows: &[Value],
        category: String,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let choices = lib.choices.key();
        let (personal, double, mood, offset) = choices;
        let owner = profile;
        let mut profile = Profile {
            hidden: profile.hidden.clone(),
            order: profile.order.clone(),
            ..Default::default()
        };
        if personal {
            profile.interests = owner.interests.clone();
            profile.region = owner.region.clone();
            profile.ratings = owner.ratings.clone();
            profile.rated_genres = owner.rated_genres.clone();
            if let Some((_, genres)) = crate::privacy::MOODS.get(mood)
                && !genres.is_empty()
            {
                profile.interests.push(',');
                profile.interests.push_str(genres);
            }
        }
        let counts = if personal || double {
            lib.ranking_counts()
        } else {
            Default::default()
        };
        let snapshot = if personal {
            lib.ranking_snapshot()
        } else {
            Default::default()
        };
        let exclude = if double {
            lib.started_ids()
        } else {
            Default::default()
        };
        let reasons: Vec<_> = (0..2)
            .filter_map(|i| {
                lib.inspiration(i)
                    .map(|m| (i, m["genres"].clone(), field(m, "id").to_owned()))
            })
            .collect();
        let follows = if personal {
            rows.iter()
                .enumerate()
                .filter(|(_, m)| lib.explore.visible(m) && lib.explore.follows(m))
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let input: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_,m)|!personal||lib.explore.visible(m)).map(|(index,m)| json!({"index":index,"id":m["id"],"type":m["type"],"imdbRating":m["imdbRating"],"genres":m["genres"],"country":m["country"],"cast":m["cast"],"director":m["director"]}))
            .collect();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut result: Shelves = profile
                .home(&input, &snapshot, &category)
                .into_iter()
                .filter(|(key, items)| *key == "For you" || items.len() >= 4)
                .map(|(name, items)| {
                    (
                        name,
                        items
                            .into_iter()
                            .map(|v| v["index"].as_u64().unwrap() as usize)
                            .collect(),
                    )
                })
                .collect();
            let mut suggested = BTreeSet::new();
            for (i, genres, seed) in reasons {
                if profile.ratings.get(&seed).is_some_and(|r| *r <= 2) {
                    continue;
                }
                let key = if i == 0 {
                    "Because you watched"
                } else {
                    "Also because you watched"
                };
                if profile.hidden.contains(key) {
                    continue;
                }
                let mut matches: Vec<_> = input
                    .iter()
                    .filter_map(|m| {
                        let id = field(m, "id");
                        if snapshot.seen(id)
                            || profile.ratings.contains_key(id)
                            || suggested.contains(id)
                        {
                            return None;
                        }
                        let shared = m["genres"]
                            .as_array()?
                            .iter()
                            .filter(|g| genres.as_array().is_some_and(|a| a.contains(g)))
                            .count();
                        (shared > 0).then_some((shared, m["index"].as_u64()? as usize, id))
                    })
                    .collect();
                matches.sort_by_key(|x| std::cmp::Reverse(x.0));
                let picks: Vec<_> = matches
                    .into_iter()
                    .take(8)
                    .map(|(_, idx, id)| {
                        suggested.insert(id);
                        idx
                    })
                    .collect();
                if !picks.is_empty() {
                    result.push((key, picks));
                }
            }
            if !follows.is_empty() {
                result.insert(0, ("Following", follows));
            }
            result.retain(|(k, _)| !profile.hidden.contains(*k));
            result.sort_by_key(|(k, _)| {
                profile
                    .order
                    .iter()
                    .position(|s| s == k)
                    .unwrap_or(usize::MAX)
            });
            if double && let Some(pair) = crate::privacy::pair(&input, &exclude, offset) {
                result.insert(
                    0,
                    (
                        "Double Feature",
                        pair.map(|i| input[i]["index"].as_u64().unwrap() as usize)
                            .to_vec(),
                    ),
                );
            }
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        Self {
            revision: lib.explore.revision,
            counts,
            choices,
            rx,
            result: None,
        }
    }
    pub fn stale(&self, lib: &library::Library) -> bool {
        self.revision != lib.explore.revision
            || self.choices != lib.choices.key()
            || ((self.choices.0 || self.choices.1) && self.counts != lib.ranking_counts())
    }
    pub fn poll(&mut self) -> Option<&Shelves> {
        if self.result.is_none() {
            self.result = match self.rx.try_recv() {
                Ok(s) => Some(s),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(vec![]),
            };
        }
        self.result.as_ref()
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    presets: presets::Presets,
    pub devices: Option<Devices>,
    rated_genres: BTreeMap<String, Vec<String>>,
    name: String,
    avatar: usize,
    photo: avatars::Photo,
    pin: String,
    pub kid: bool,
    library: String,
    #[serde(skip)]
    runtime: Option<Box<library::Library>>,
    pub language: String,
    pub locale: String,
    pub region: String,
    pub catalog: String,
    ratings: BTreeMap<String, u8>,
    interests: String,
    order: Vec<String>,
    hidden: BTreeSet<String>,
    aliases: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
pub struct Devices {
    pub theme: controls::Theme,
    pub providers: Vec<Provider>,
    pub filter: sources::Filter,
    pub playback: playback::Playback,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct House {
    rows_swapped: bool,
    #[serde(skip)]
    setup: Setup,
    users: Vec<Profile>,
    active: usize,
    pub approved: Vec<Value>,
    #[serde(skip)]
    pub locked: bool,
    #[serde(skip)]
    pin: String,
    #[serde(skip)]
    error: String,
    #[serde(skip)]
    pending: Option<Job>,
    #[serde(skip)]
    desired: usize,
    #[serde(skip)]
    creating: Option<String>,
    #[serde(skip)]
    draft: presets::Draft,
}
#[derive(Default, PartialEq)]
enum Setup {
    #[default]
    Ready,
    Profile,
    Account,
    Credentials,
}
pub fn field_input(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value).margin(egui::Margin::symmetric(10, 8))
}
fn verify(hash: &str, pin: &str) -> bool {
    hash.is_empty()
        || PasswordHash::new(hash).is_ok_and(|h| {
            Argon2::default()
                .verify_password(pin.as_bytes(), &h)
                .is_ok()
        })
}
fn hash(pin: &str) -> Reply {
    let mut bytes = [0; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| "Randomness unavailable")?;
    let salt = SaltString::encode_b64(&bytes).map_err(|_| "Cannot set PIN")?;
    Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map(|v| json!(v.to_string()))
        .map_err(|_| "Cannot set PIN".into())
}
impl House {
    pub fn presets(&mut self) -> &mut presets::Presets {
        &mut self.users[self.active].presets
    }
    pub fn preferences(&mut self, ui: &mut egui::Ui, filter: &crate::settings_search::Filter) {
        self.users[self.active].preferences(ui, filter);
    }
    pub fn rating_history(&self, ui: &mut egui::Ui) {
        let ratings = &self.user().ratings;
        if ratings.is_empty() {
            return;
        }
        title::section(ui, "Your ratings", |ui| {
            for stars in (1..=5).rev() {
                let n = ratings.values().filter(|&&v| v == stars).count();
                ui.add(
                    egui::ProgressBar::new(n as f32 / ratings.len() as f32)
                        .desired_width(360.)
                        .text(format!("{stars} / 5     ·     {n} titles")),
                );
            }
        });
    }
    fn swap_home_rows_once(&mut self) {
        if self.rows_swapped {
            return;
        }
        for profile in &mut self.users {
            let order = &mut profile.order;
            if let (Some(a), Some(b)) = (
                order.iter().position(|s| s == "Popular"),
                order.iter().position(|s| s == "For you"),
            ) {
                order.swap(a, b);
            }
        }
        self.rows_swapped = true;
    }
    pub fn load(s: Option<&dyn eframe::Storage>) -> Self {
        let mut h: Self = s
            .and_then(|s| s.get_string("household"))
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        if h.users.is_empty() {
            h.users.push(Profile::default());
            h.setup = Setup::Profile;
        }
        h.swap_home_rows_once();
        h.active = h.active.min(h.users.len() - 1);
        h.locked = true;
        h.desired = h.active;
        h
    }
    pub fn user(&self) -> &Profile {
        &self.users[self.active]
    }
    pub fn swap_settings(&mut self, previous: usize, old: Devices) -> Option<Devices> {
        self.users[previous].devices = Some(old);
        self.users[self.active].devices.take()
    }
    pub fn index(&self) -> usize {
        self.active
    }
    pub fn save(&mut self, s: &mut dyn eframe::Storage, library: &library::Library) {
        if self.setup == Setup::Profile {
            return;
        }
        self.users[self.active].library = serde_json::to_string(library).unwrap_or_default();
        if let Ok(data) = serde_json::to_string(self) {
            s.set_string("household", data);
        }
    }
    pub fn lock(&mut self) {
        self.setup = Setup::Ready;
        self.locked = true;
        self.desired = self.active;
        self.creating = None;
        self.draft = Default::default();
        self.pin.clear();
        self.error.clear();
        self.pending = None;
    }
    fn create_profile(&mut self) {
        let p = &mut self.users[self.active];
        let name = p.name.trim();
        if !name.is_empty() {
            p.name = name.to_owned();
            p.presets = presets::Presets::new(std::mem::take(&mut self.draft));
            self.setup = Setup::Account;
        }
    }
    fn welcome(&mut self, ctx: &egui::Context, library: &mut library::Library) -> bool {
        if self.setup == Setup::Credentials {
            library.sync_tick(ctx);
        }
        let mut finish = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            crate::navigation::page_scroll(ui, ("welcome", std::mem::discriminant(&self.setup)))
                .follow(ui, |ui| {
                    let comparing = self.setup == Setup::Account;
                    let credentials = self.setup == Setup::Credentials && !library.signed_in();
                    let height = if comparing {
                        610.
                    } else if credentials {
                        520.
                    } else {
                        490.
                    };
                    ui.add_space(
                        ((ctx.screen_rect().height() - height)
                            * if credentials { 0.48 } else { 0.36 })
                        .max(12.),
                    );
                    ui.vertical_centered(|ui| {
                        ui.set_width(ui.available_width().min(if comparing {
                            800.
                        } else if credentials {
                            456.
                        } else {
                            580.
                        }));
                        ui.colored_label(
                            ui.visuals().hyperlink_color,
                            RichText::new("C I E L A T A").size(16.).strong(),
                        );
                        ui.add_space(14.);
                        let title = match self.setup {
                            Setup::Profile => "Create your profile",
                            Setup::Account => "Choose how to watch",
                            _ if library.signed_in() => "You’re signed in",
                            _ => "Create an account or sign in",
                        };
                        ui.label(RichText::new(title).size(30.).strong());
                        ui.add_space(8.);
                        let primary = |ui: &mut egui::Ui, label: &str, enabled: bool| {
                            let width = ui.available_width().min(310.);
                            ui.add_enabled(
                                enabled,
                                egui::Button::new(
                                    RichText::new(label).strong().color(Color32::WHITE),
                                )
                                .fill(ui.visuals().selection.bg_fill)
                                .corner_radius(8.)
                                .min_size(egui::vec2(width, 42.)),
                            )
                            .clicked()
                        };
                        match self.setup {
                            Setup::Profile => {
                                ui.label(
                                "Choose a name and avatar for this device. No account required.",
                            );
                                ui.add_space(16.);
                                let p = &mut self.users[self.active];
                                p.photo.choose(ui, &mut p.avatar);
                                ui.add_space(12.);
                                let field = ui.add(
                                    egui::TextEdit::singleline(&mut p.name)
                                        .hint_text("Profile name")
                                        .desired_width(286.)
                                        .char_limit(18)
                                        .margin(egui::Margin::symmetric(12, 10)),
                                );
                                let valid_name = !p.name.trim().is_empty();
                                let valid = self.draft.setup(ui) && valid_name;
                                ui.add_space(8.);
                                if primary(ui, "Create profile", valid)
                                    || (valid
                                        && field.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                {
                                    self.create_profile();
                                }
                            }
                            Setup::Account => {
                                ui.label(format!(
                                    "{}, both options are free. An account is optional.",
                                    self.user().name
                                ));
                                ui.add_space(10.);
                                match comparison(ui) {
                                    Some(true) => self.setup = Setup::Credentials,
                                    Some(false) => finish = true,
                                    None => {}
                                }
                                ui.label("You can sign in later from Profile.");
                            }
                            Setup::Credentials if library.signed_in() => {
                                ui.label(
                                "Your local library is unchanged. Manage cloud sync from Profile.",
                            );
                                if primary(ui, "Go to Home", true) {
                                    finish = true;
                                }
                            }
                            Setup::Credentials => {
                                ui.label("Accounts are free and optional.");
                                ui.add_space(12.);
                                library.cloud_ui(ui);
                                ui.add_space(12.);
                                if ui
                                    .add_sized(
                                        [ui.available_width().min(456.), 40.],
                                        egui::Button::new("Continue without an account")
                                            .corner_radius(8.),
                                    )
                                    .clicked()
                                {
                                    library.clear_login_draft();
                                    finish = true;
                                }
                                if ui.link("Back to comparison").clicked() {
                                    crate::navigation::back(ctx);
                                    library.clear_login_draft();
                                    self.setup = Setup::Account;
                                }
                            }
                            Setup::Ready => {}
                        }
                        if matches!(self.setup, Setup::Account | Setup::Profile) {
                            ui.add_space(12.);
                            crate::privacy::link(ui);
                        }
                    });
                });
        });
        if finish {
            self.setup = Setup::Ready;
            self.locked = false;
        }
        finish
    }
    pub fn picker(&mut self, ctx: &egui::Context, library: &mut library::Library) -> bool {
        if self.setup != Setup::Ready {
            return self.welcome(ctx, library);
        }
        let mut unlocked = false;
        if let Some(reply) = self.pending.as_mut().and_then(Job::poll).cloned() {
            self.pending = None;
            if reply.is_ok() {
                if let Some(name) = self.creating.take() {
                    if self.users.len() >= 6 || name.trim().is_empty() {
                        return false;
                    }
                    self.desired = self.users.len();
                    let kid = self.users.iter().any(|p| p.kid);
                    self.users.push(Profile {
                        name: name.trim().to_owned(),
                        presets: presets::Presets::new(std::mem::take(&mut self.draft)),
                        kid,
                        avatar: self.desired,
                        ..Default::default()
                    });
                    if !kid {
                        self.setup = Setup::Account;
                    }
                }
                if self.active != self.desired {
                    let old = &mut self.users[self.active];
                    old.library = serde_json::to_string(library).unwrap_or_default();
                    library.clear_login_draft();
                    old.runtime = Some(Box::new(std::mem::take(library)));
                    self.active = self.desired;
                    let next = &mut self.users[self.active];
                    *library =
                        next.runtime.take().map(|v| *v).unwrap_or_else(|| {
                            serde_json::from_str(&next.library).unwrap_or_default()
                        });
                }
                self.locked = self.setup != Setup::Ready;
                unlocked = true;
            } else {
                self.error = "Incorrect PIN".into();
            }
        }
        if unlocked {
            return true;
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            crate::navigation::page_scroll(ui, "profile-picker").follow(ui, |ui| {
                ui.add_space((ctx.screen_rect().height() * 0.18).clamp(24., 160.));
                ui.vertical_centered(|ui| {
                    ui.colored_label(
                        ui.visuals().hyperlink_color,
                        RichText::new("C I E L A T A").strong().size(15.),
                    );
                    ui.add_space(10.);
                    ui.label(RichText::new("Who’s watching?").size(36.).strong());
                    ui.add_space(24.);
                    ui.add_enabled_ui(self.pending.is_none(), |ui| {
                        let mut submit = false;
                        let kids = self.users.iter().any(|p| p.kid);
                        let can_add = self.users.len() < 6;
                        let cols = (self.users.len() + usize::from(can_add))
                            .min(3)
                            .min(((ui.available_width() + 14.) / 152.).floor().max(1.) as usize);
                        ui.set_width(cols as f32 * 152. - 14.);
                        egui::Grid::new("viewers")
                            .num_columns(cols)
                            .spacing([14., 14.])
                            .show(ui, |ui| {
                                for (i, p) in self.users.iter().enumerate() {
                                    let bg = avatars::color(p.avatar);
                                    let (rect, r) = ui.allocate_exact_size(
                                        egui::vec2(138., 116.),
                                        egui::Sense::click(),
                                    );
                                    if i == self.desired {
                                        crate::television::focus_start(&r);
                                    }
                                    let painter = ui.painter();
                                    painter.rect_filled(rect, 10., bg);
                                    r.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            true,
                                            &p.name,
                                        )
                                    });
                                    let r = r
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(&p.name);
                                    if self.desired == i || r.hovered() || r.has_focus() {
                                        painter.rect_stroke(
                                            rect,
                                            10.,
                                            (2., Color32::WHITE),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    p.paint_avatar(
                                        ui,
                                        egui::Rect::from_center_size(
                                            rect.center() - egui::vec2(0., 20.),
                                            egui::Vec2::splat(64.),
                                        ),
                                    );
                                    painter.text(
                                        rect.center() + egui::vec2(0., 23.),
                                        egui::Align2::CENTER_CENTER,
                                        p.name.chars().take(14).collect::<String>(),
                                        egui::FontId::proportional(16.),
                                        Color32::WHITE,
                                    );
                                    painter.text(
                                        rect.center() + egui::vec2(0., 43.),
                                        egui::Align2::CENTER_CENTER,
                                        if p.kid {
                                            "Kids"
                                        } else if p.pin.is_empty() {
                                            "Viewer"
                                        } else {
                                            "PIN required"
                                        },
                                        egui::FontId::proportional(12.),
                                        Color32::WHITE,
                                    );
                                    if r.clicked() {
                                        self.desired = i;
                                        self.creating = None;
                                        self.pin.clear();
                                        self.error.clear();
                                        submit = p.pin.is_empty();
                                    }
                                    if (i + 1) % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                                if can_add
                                    && ui
                                        .add_sized(
                                            [138., 116.],
                                            egui::Button::new(
                                                RichText::new(if kids {
                                                    "+  Kids profile"
                                                } else {
                                                    "+  Create profile"
                                                })
                                                .strong(),
                                            )
                                            .corner_radius(10.)
                                            .stroke((1., ui.visuals().hyperlink_color)),
                                        )
                                        .clicked()
                                {
                                    self.draft = Default::default();
                                    self.creating = Some(String::new());
                                    self.pin.clear();
                                    self.error.clear();
                                    self.desired = self
                                        .users
                                        .iter()
                                        .position(|p| !p.kid && !p.pin.is_empty())
                                        .or_else(|| self.users.iter().position(|p| !p.kid))
                                        .unwrap_or(0);
                                }
                            });
                        let h = self.users[self.desired].pin.clone();
                        if let Some(name) = &mut self.creating {
                            ui.add_space(16.);
                            ui.strong(if kids {
                                "New kids profile"
                            } else {
                                "New viewer"
                            });
                            ui.add(
                                field_input(name)
                                    .hint_text("Profile name")
                                    .char_limit(24)
                                    .desired_width(210.),
                            );
                            if !h.is_empty() {
                                ui.label(format!(
                                    "Approve with {}’s PIN",
                                    self.users[self.desired].name
                                ));
                                ui.add(
                                    field_input(&mut self.pin)
                                        .password(true)
                                        .hint_text("Profile PIN")
                                        .char_limit(8)
                                        .desired_width(210.),
                                );
                            }
                            let duplicate = self
                                .users
                                .iter()
                                .any(|p| p.name.to_lowercase() == name.trim().to_lowercase());
                            if duplicate && !name.trim().is_empty() {
                                ui.label("Choose a different profile name.");
                            }
                            let valid =
                                self.draft.setup(ui) && !name.trim().is_empty() && !duplicate;
                            submit = ui
                                .add_enabled(
                                    valid && (h.is_empty() || !self.pin.is_empty()),
                                    egui::Button::new("Create profile")
                                        .min_size(egui::vec2(210., 36.)),
                                )
                                .clicked();
                            if ui.link("Cancel").clicked() {
                                self.creating = None;
                                self.pin.clear();
                                self.error.clear();
                            }
                        } else if !h.is_empty() {
                            ui.add_space(12.);
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.pin)
                                    .desired_width(180.)
                                    .password(true)
                                    .hint_text("Profile PIN")
                                    .char_limit(8),
                            );
                            submit = ui.button("Unlock").clicked()
                                || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        }
                        if submit {
                            let pin = std::mem::take(&mut self.pin);
                            self.pending = Some(Job::run(ctx, move || {
                                if verify(&h, &pin) {
                                    Ok(Value::Null)
                                } else {
                                    Err("Incorrect PIN".into())
                                }
                            }));
                        }
                    });
                    if self.pending.is_some() {
                        crate::skeleton::inline(ui);
                    }
                    ui.label(&self.error);
                });
            });
        });
        false
    }
    pub fn dashboard(&mut self, ui: &mut egui::Ui, lib: &library::Library, tab: &mut &'static str) {
        egui::Frame::NONE
            .fill(ui.visuals().window_fill)
            .corner_radius(12.)
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let p = self.user();
                    let (r, _) = ui.allocate_exact_size(egui::vec2(54., 54.), egui::Sense::hover());
                    p.paint_avatar(ui, r);
                    ui.add_space(6.);
                    let profile_name = p.name.clone();
                    let wide = ui.available_width() > 420.;
                    let text_width = (ui.available_width() - if wide { 158. } else { 0. }).max(80.);
                    ui.vertical(|ui| {
                        ui.set_width(text_width);
                        ui.add(
                            egui::Label::new(RichText::new(&profile_name).size(24.).strong())
                                .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(lib.account_summary())
                                    .color(ui.visuals().hyperlink_color),
                            )
                            .wrap(),
                        );
                        if !wide && ui.button("Switch or lock").clicked() {
                            self.lock();
                        }
                    });
                    if wide {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Switch or lock").clicked() {
                                self.lock();
                            }
                        });
                    }
                });
            });
        if self.user().kid {
            *tab = "Library";
            return;
        }
        if *tab == "Community" && !lib.signed_in() {
            *tab = "Account";
        }
        ui.horizontal_wrapped(|ui| {
            for name in [
                "Library",
                "Account",
                "Household",
                "Preferences",
                "Privacy",
                "Community",
            ] {
                if name == "Community" && !lib.signed_in() {
                    continue;
                }
                let color = if *tab == name {
                    ui.visuals().selection.bg_fill
                } else {
                    Color32::TRANSPARENT
                };
                if ui
                    .add(
                        egui::Button::new(name)
                            .min_size(egui::vec2(104., 36.))
                            .corner_radius(8.)
                            .fill(color),
                    )
                    .clicked()
                {
                    *tab = name;
                }
            }
        });
        ui.separator();
        if *tab != "Household" {
            return;
        }
        if self.user().kid {
            return;
        }
        if let Some(reply) = self.pending.as_mut().and_then(Job::poll).cloned() {
            self.pending = None;
            match reply {
                Ok(v) => {
                    self.users[self.active].pin = v.as_str().unwrap_or_default().to_owned();
                    self.error = "PIN saved".into()
                }
                Err(e) => self.error = e,
            }
        }
        let kids = self.users.iter().any(|p| p.kid);
        let all_locked = self.users.iter().all(|p| p.kid || !p.pin.is_empty());
        let count = self.users.len();
        let p = &mut self.users[self.active];
        let mut add = None;
        title::section(ui, "Profile details", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    profiles::field_input(&mut p.name)
                        .char_limit(18)
                        .hint_text("Profile name"),
                );
            });
            ui.label("Avatar");
            p.photo.choose(ui, &mut p.avatar);
        });
        title::section(ui, "Profile PIN", |ui| {
            ui.weak(
                "A PIN protects profile switching on this device. Local files remain accessible.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    profiles::field_input(&mut self.pin)
                        .password(true)
                        .hint_text("New PIN (4–8 digits)")
                        .char_limit(8),
                );
                if ui
                    .add_enabled(
                        self.pending.is_none()
                            && self.pin.len() >= 4
                            && self.pin.bytes().all(|b| b.is_ascii_digit()),
                        egui::Button::new("Set PIN"),
                    )
                    .clicked()
                {
                    let pin = std::mem::take(&mut self.pin);
                    self.pending = Some(Job::run(ui.ctx(), move || hash(&pin)));
                }
                if !kids && !p.pin.is_empty() && ui.button("Remove PIN").clicked() {
                    p.pin.clear();
                    self.error.clear();
                }
            });
            if !self.error.is_empty() {
                ui.label(&self.error);
            }
        });
        title::section(
            ui,
            &format!("Household   ·   {count} of 6 profiles"),
            |ui| {
                if count < 6 {
                    let valid = self.draft.setup(ui);
                    ui.add_enabled_ui(valid, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if !kids && ui.button("Add viewer").clicked() {
                                add = Some(false);
                            }
                            if ui
                                .add_enabled(all_locked, egui::Button::new("Add kids profile"))
                                .clicked()
                            {
                                add = Some(true);
                            }
                        })
                    });
                    ui.weak("Set PINs for all viewers before adding kids. Approve titles on the details page. Add adult viewers before enabling kids mode.");
                }
            },
        );
        for (i, child) in self.users.iter_mut().enumerate().filter(|(_, p)| p.kid) {
            ui.push_id(("kid_avatar", i), |ui| {
                title::section(ui, &format!("{} · Avatar", child.name), |ui| {
                    child.photo.choose(ui, &mut child.avatar);
                });
            });
        }
        if let Some(kid) = add {
            self.users.push(Profile {
                name: if kid {
                    format!("Kids {count}")
                } else {
                    format!("Viewer {}", count + 1)
                },
                kid,
                avatar: count,
                presets: presets::Presets::new(std::mem::take(&mut self.draft)),
                ..Default::default()
            });
            self.lock();
        }
    }
    pub fn rate(&mut self, ui: &mut egui::Ui, m: &Value) {
        let id = field(m, "id");
        let p = &mut self.users[self.active];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x=4.;
            ui.spacing_mut().interact_size.y=32.;
            ui.add_sized([76.,32.],egui::Label::new(egui::RichText::new("My rating").strong()));
            let current=p.ratings.get(id).copied().unwrap_or(0);
            let selected=rating_stars(ui,current);
            if selected!=current {
                if selected==0 {p.ratings.remove(id);p.rated_genres.remove(id);}
                else{
                    p.ratings.insert(id.into(),selected);
                    p.rated_genres.insert(id.into(),m["genres"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect());
                }
            }
 if !p.pin.is_empty(){
 let approved=self.approved.iter().any(|v|v["id"]==id);
 if ui.button(if approved{"Remove from Kids"}else{"Approve for Kids"}).clicked(){
 self.approved.retain(|v|v["id"]!=id);
 if !approved{self.approved.push(json!({"id":id,"type":m["type"],"name":m["name"],"poster":m["poster"],"background":m["background"]}));}
 }
 }
 });
    }
}
fn comparison(ui: &mut egui::Ui) -> Option<bool> {
    use egui::{Align2, FontId, Rect, Sense, StrokeKind, vec2};
    let features = [
        ("Movies and TV shows", true),
        ("Offline downloads", true),
        ("Saved titles and progress", true),
        ("Personalized picks", true),
        ("Optional cloud sync", false),
        ("Watch parties", false),
        ("Reviews and comments", false),
        ("Timeline chat", false),
        ("Share skip timings", false),
    ];
    let width = ui.available_width();
    let compact = width < 640.;
    let gap = if compact { 10. } else { 20. };
    let pad = if compact { 12. } else { 22. };
    let card_width = (width - gap) / 2.;
    let row = if compact { 29. } else { 31. };
    let height = 94. + row * features.len() as f32 + 78.;
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let accent = ui.visuals().hyperlink_color;
    let mut choice = None;
    for account in [false, true] {
        let origin = area.min + vec2(if account { card_width + gap } else { 0. }, 0.);
        let card = Rect::from_min_size(origin, vec2(card_width, height));
        let p = ui.painter();
        let bg = ui.visuals().window_fill;
        p.rect_filled(
            card,
            16.,
            if account {
                bg.lerp_to_gamma(accent, 0.045)
            } else {
                bg
            },
        );
        p.rect_stroke(
            card,
            16.,
            (1., accent.gamma_multiply(if account { 0.68 } else { 0.28 })),
            StrokeKind::Inside,
        );
        let left = origin.x + pad;
        let center = card.center().x;
        let heading = if account {
            "With a free account"
        } else {
            "Without an account"
        };
        p.text(
            egui::pos2(center, origin.y + 30.),
            Align2::CENTER_CENTER,
            heading,
            FontId::proportional(if compact { 19. } else { 23. }),
            Color32::WHITE,
        );
        p.text(
            egui::pos2(center, origin.y + 60.),
            Align2::CENTER_CENTER,
            if account {
                "Free  ·  Across devices"
            } else {
                "Free  ·  On this device"
            },
            FontId::proportional(15.),
            accent,
        );
        p.hline(
            left..=card.right() - pad,
            origin.y + 85.,
            (1., accent.gamma_multiply(0.24)),
        );
        for (index, (label, local)) in features.iter().enumerate() {
            let y = origin.y + 94. + row * (index as f32 + 0.5);
            let icon = egui::pos2(left + 9., y);
            let included = account || *local;
            let muted = Color32::from_gray(162);
            if included {
                controls::icon(p, icon, "Watched", accent);
            } else {
                p.line_segment([icon - vec2(6., 0.), icon + vec2(6., 0.)], (1.6, muted));
            }
            p.text(
                egui::pos2(left + 30., y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(if compact { 14. } else { 16. }),
                if included {
                    ui.visuals().text_color()
                } else {
                    muted
                },
            );
        }
        let button = Rect::from_min_size(
            egui::pos2(left, card.bottom() - 60.),
            vec2(card_width - 2. * pad, 42.),
        );
        let label = if account {
            "Create account or sign in"
        } else {
            "Continue without an account"
        };
        let response = ui.interact(
            button,
            ui.id().with(("account_choice", account)),
            Sense::click(),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        let button = controls::feedback(ui, &response, button, 8.);
        let fill = if account {
            ui.visuals().selection.bg_fill
        } else {
            bg.lerp_to_gamma(accent, 0.18)
        };
        p.rect_filled(
            button,
            8.,
            if response.hovered() || response.has_focus() {
                fill.lerp_to_gamma(accent, 0.25)
            } else {
                fill
            },
        );
        p.text(
            button.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if compact { 13. } else { 15. }),
            Color32::WHITE,
        );
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            choice = Some(account);
        }
    }
    choice
}
impl Profile {
    pub(super) fn paint_avatar(&self, ui: &egui::Ui, r: egui::Rect) {
        self.photo.paint(ui, r, self.avatar);
    }
    pub(super) fn nav_avatar(&self) -> (&str, &Profile) {
        (&self.name, self)
    }
    fn preferences(&mut self, ui: &mut egui::Ui, filter: &crate::settings_search::Filter) {
        filter.section(ui, "Catalog", |ui| {
            ui.label("Cinemeta catalog");
            ui.horizontal_wrapped(|ui| {
                for (id, label) in [("", "Popular"), ("year", "New"), ("imdbRating", "Featured")] {
                    ui.selectable_value(&mut self.catalog, id.into(), label);
                }
            });
        });
        filter.section(ui, "Language and region", |ui| {
            ui.label("Audio language");
            ui.add(
                profiles::field_input(&mut self.language)
                    .hint_text("English, Japanese or eng,jpn")
                    .char_limit(48),
            );
            ui.weak(
                "List languages in order of preference. Audio defaults to English when left blank.",
            );
            ui.label("Translated catalog titles from Wikidata");
            ui.add(
                profiles::field_input(&mut self.locale)
                    .hint_text("Language code, e.g. tl, es, fr, ja")
                    .char_limit(8),
            );
            ui.weak("Region and favorite genres apply when Personalized picks is on in Profile > Privacy.");
            ui.label("Region");
            ui.add(
                profiles::field_input(&mut self.region)
                    .hint_text("Country for regional row, e.g. Philippines")
                    .char_limit(48),
            );
            ui.label("Favorite genres");
            ui.add(
                profiles::field_input(&mut self.interests)
                    .hint_text("Favorite genres, comma separated")
                    .char_limit(120),
            );
        });
        filter.section(ui, "Homepage rows", |ui| {
            ui.weak("Drag or use Up and Down to reorder. Switch off a row to hide it.");
            for key in [
                "Following",
                "Because you watched",
                "Also because you watched",
                "Popular",
                "For you",
                "From your region",
            ]
            .into_iter()
            .chain(credits::GENRES.iter().copied())
            {
                if !self.order.iter().any(|s| s == key) {
                    self.order.push(key.into());
                }
            }
            let mut change = None;
            for (i, key) in self.order.iter().enumerate() {
                let row = ui
                    .push_id(key, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.dnd_drag_source(ui.id().with("drag"), i, |ui| ui.label("Drag"));
                            let mut show = !self.hidden.contains(key);
                            let label = if key == "For you" {
                                "Recommended"
                            } else {
                                key.as_str()
                            };
                            if crate::player::panel::switch(ui, label, &mut show) {
                                if show {
                                    self.hidden.remove(key);
                                } else {
                                    self.hidden.insert(key.clone());
                                }
                            }
                            ui.add(
                                profiles::field_input(self.aliases.entry(key.clone()).or_default())
                                    .desired_width(135.)
                                    .hint_text("Display name")
                                    .char_limit(24),
                            );
                            if ui
                                .add_enabled(
                                    i > 0,
                                    egui::Button::new("Up").min_size(egui::vec2(68., 34.)),
                                )
                                .clicked()
                            {
                                change = Some((i, i - 1));
                            }
                            if ui
                                .add_enabled(
                                    i + 1 < self.order.len(),
                                    egui::Button::new("Down").min_size(egui::vec2(68., 34.)),
                                )
                                .clicked()
                            {
                                change = Some((i, i + 1));
                            }
                        })
                    })
                    .response;
                if let Some(from) = row.dnd_release_payload::<usize>()
                    && *from < self.order.len()
                {
                    change = Some((*from, i));
                }
            }
            if let Some((a, b)) = change {
                let item = self.order.remove(a);
                self.order.insert(b, item);
            }
            if ui.button("Reset rows").clicked() {
                self.aliases.clear();
                self.hidden.clear();
                self.order.clear();
            }
        });
    }
    pub fn home<'a>(
        &self,
        rows: &'a [Value],
        lib: &library::Library,
        current: &str,
    ) -> Vec<(&'static str, Vec<&'a Value>)> {
        let mut groups = credits::groups(rows, current);
        let mut weights = BTreeMap::<String, i32>::new();
        for term in self
            .interests
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            weights.insert(term.to_lowercase(), 8);
        }
        for (id, genres) in &self.rated_genres {
            if let Some(rating) = self.ratings.get(id) {
                for g in genres {
                    *weights.entry(g.to_lowercase()).or_default() += (*rating as i32 - 3) * 2;
                }
            }
        }
        let mut used = BTreeSet::new();
        let activity = lib.viewing_signals();
        let mut formats = [0i32; 2];
        let mut people = BTreeMap::<String, i32>::new();
        for m in lib.titles.iter().chain(rows) {
            let id = field(m, "id");
            if !m["genres"].is_array() || !used.insert(id) {
                continue;
            }
            let interest = activity.get(id).copied().unwrap_or_default();
            let score = if self.ratings.get(id).is_some_and(|r| *r <= 2) {
                0
            } else {
                interest
                    + if lib.seen(id) {
                        2
                    } else if lib.saved.contains(id) {
                        1
                    } else {
                        0
                    }
            };
            let rating = self.ratings.get(id).map_or(0, |r| *r as i32 - 3);
            if matches!(field(m, "type"), "movie" | "series") {
                formats[usize::from(m["type"] == "series")] += score + rating * 2;
            }
            for name in contributors(m) {
                *people.entry(name.to_lowercase()).or_default() += score + rating * 2;
            }
            for g in m["genres"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                *weights.entry(g.to_lowercase()).or_default() += score;
            }
        }
        let mut picks: Vec<_> = rows
            .iter()
            .filter(|m| {
                !lib.seen(field(m, "id"))
                    && !activity.contains_key(field(m, "id"))
                    && !self.ratings.contains_key(field(m, "id"))
            })
            .map(|m| {
                let score = m["genres"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|g| weights.get(&g.to_lowercase()))
                    .sum::<i32>();
                let rating = m["imdbRating"]
                    .as_f64()
                    .or_else(|| field(m, "imdbRating").parse().ok())
                    .unwrap_or_default();
                let affinity = contributors(m)
                    .filter_map(|p| people.get(&p.to_lowercase()))
                    .sum::<i32>()
                    .clamp(-12, 12);
                ((score + affinity, (rating * 100.) as i32), m)
            })
            .collect();
        picks.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        let (movies, series): (Vec<_>, Vec<_>) = picks
            .into_iter()
            .map(|(_, m)| m)
            .partition(|m| m["type"] != "series");
        // Lead with the preferred format while keeping both formats represented.
        let recommended = if formats[1] > formats[0] {
            discovery::alternate(series, movies).take(20).collect()
        } else {
            discovery::alternate(movies, series).take(20).collect()
        };
        groups.insert(0, ("For you", recommended));
        groups.insert(0, ("Popular", rows.iter().collect()));
        if !self.region.trim().is_empty() {
            groups.insert(
                2,
                (
                    "From your region",
                    rows.iter()
                        .filter(|m| {
                            field(m, "country")
                                .to_lowercase()
                                .contains(&self.region.trim().to_lowercase())
                        })
                        .collect(),
                ),
            );
        }
        groups.retain(|(k, v)| !v.is_empty() && !self.hidden.contains(*k));
        groups.sort_by_key(|(k, _)| self.order.iter().position(|v| v == k).unwrap_or(usize::MAX));
        groups
    }
    pub fn include_genres(&self, shelves: &mut Vec<(&'static str, Vec<&Value>)>, series: bool) {
        for &genre in credits::GENRES
            .iter()
            .take(if series { credits::GENRES.len() } else { 19 })
        {
            if !self.hidden.contains(genre) && !shelves.iter().any(|(k, _)| *k == genre) {
                shelves.push((genre, vec![]));
            }
        }
        shelves.sort_by_key(|(k, _)| self.order.iter().position(|v| v == k).unwrap_or(usize::MAX));
    }
    pub fn custom_label<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.aliases
            .get(key)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback)
    }
    pub fn label<'a>(&'a self, key: &'a str, base: &'a str) -> &'a str {
        self.aliases
            .get(key)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(match key {
                "Popular" => base,
                "For you" => "Recommended",
                _ => key,
            })
    }
}
fn contributors(m: &Value) -> impl Iterator<Item = &str> {
    ["director", "cast"].into_iter().flat_map(move |key| {
        m[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .chain(field(m, key).split(','))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(5)
    })
}
#[test]
fn recommendations_for_new_and_returning_viewers() {
    let rows = vec![
        json!({"type":"movie","id":"tt1","imdbRating":"7","genres":["Comedy"]}),
        json!({"type":"movie","id":"tt2","imdbRating":"9","genres":["Drama"]}),
        json!({"type":"series","id":"tt3","imdbRating":"8","genres":["Drama"]}),
    ];
    let mut profile = Profile::default();
    let lib = library::Library::default();
    let ranked = |p: &Profile| {
        p.home(&rows, &lib, "")
            .into_iter()
            .find(|(k, _)| *k == "For you")
            .unwrap()
            .1
            .into_iter()
            .map(|m| field(m, "id").to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ranked(&profile), ["tt2", "tt3", "tt1"]);
    profile.interests = "Comedy".into();
    assert_eq!(ranked(&profile), ["tt1", "tt3", "tt2"]);
    profile.ratings.insert("tt1".into(), 4);
    assert_eq!(ranked(&profile), ["tt2", "tt3"]);
    profile.ratings.insert("tt1".into(), 1);
    assert_eq!(ranked(&profile), ["tt3", "tt2"]);
}
#[test]
fn indexed_categories_have_four_matches() {
    let rows: Vec<_> = (0..6)
        .map(|i| json!({"id":format!("tt{i}"),"genres":[if i<4{"Action"}else{"Comedy"}]}))
        .collect();
    let mut index = HomeIndex::load(
        &egui::Context::default(),
        &Profile::default(),
        &library::Library::default(),
        &rows,
        String::new(),
    );
    let result = index
        .rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    assert!(result.iter().all(|(_, v)| v.len() >= 4));
    assert!(result.contains(&("Action", vec![0, 1, 2, 3])));
    index.result = Some(result);
    assert!(index.poll().is_some());
}
#[test]
fn first_run_and_single_profile_restart() {
    #[derive(Default)]
    struct Store(Option<String>);
    impl eframe::Storage for Store {
        fn get_string(&self, key: &str) -> Option<String> {
            assert_eq!(key, "household");
            self.0.clone()
        }
        fn set_string(&mut self, key: &str, value: String) {
            assert_eq!(key, "household");
            self.0 = Some(value);
        }
        fn flush(&mut self) {}
    }
    let mut storage = Store::default();
    let mut lib = library::Library::default();
    let mut house = House::load(None);
    assert!(house.locked && house.setup == Setup::Profile);
    house.users[0].name = "   ".into();
    house.create_profile();
    house.save(&mut storage, &lib);
    assert!(storage.0.is_none());
    house.users[0].name = "  Alex  ".into();
    house.users[0].avatar = 4;
    house.create_profile();
    assert!(house.setup == Setup::Account);
    let ctx = egui::Context::default();
    ctx.style_mut(design::theme);
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720., 650.),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                house.picker(ctx, &mut lib);
            },
        )
    };
    let out = frame(vec![]);
    let label = |name: &str| {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.size() / 2.)
                }
                _ => None,
            })
            .expect(name)
    };
    let local = label("Without an account");
    let account = label("With a free account");
    assert!(local.x < account.x && (local.y - account.y).abs() < 1.);
    let pos = label("Continue without an account");
    let signup = label("Create account or sign in");
    assert!(
        pos.x < signup.x && (pos.y - signup.y).abs() < 1.,
        "{pos:?} {signup:?}"
    );
    frame(vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(vec![egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        }]);
    }
    assert!(!house.locked && !lib.signed_in());
    house.save(&mut storage, &lib);
    let restored = House::load(Some(&storage));
    assert!(restored.locked && restored.setup == Setup::Ready);
    assert_eq!(restored.user().name, "Alex");
    assert_eq!(restored.user().avatar, 4);
}
#[test]
fn comparison_fits_window() {
    for w in [432., 540., 1320.] {
        let ctx = egui::Context::default();
        ctx.style_mut(design::theme);
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, 820.),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.set_width(ui.available_width().min(800.));
                        comparison(ui);
                    });
                });
            },
        );
        let mut buttons = vec![];
        for shape in out.shapes {
            if let egui::Shape::Text(t) = shape.shape {
                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                assert!(
                    rect.left() >= 0.
                        && rect.right() <= w
                        && (rect.right() < w / 2. || rect.left() > w / 2.),
                    "{} {rect:?}",
                    t.galley.text()
                );
                if t.galley.text().starts_with("Continue") || t.galley.text().starts_with("Create")
                {
                    buttons.push(rect.center());
                }
            }
        }
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0].y, buttons[1].y);
    }
}
#[test]
fn account_card_alignment() {
    for (w, h) in [(540., 420.), (1318., 850.)] {
        let ctx = egui::Context::default();
        ctx.style_mut(design::theme);
        let mut house = House::load(None);
        house.setup = Setup::Credentials;
        let mut library = library::Library::default();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            },
            |ctx| {
                house.picker(ctx, &mut library);
            },
        );
        let text = |name: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == name => {
                        Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .expect(name)
        };
        let email = text("Email address");
        let password = text("Password");
        let sign = text("Sign in").center();
        let create = text("Create account").center();
        assert!((email.left() - password.left()).abs() < 1. && email.bottom() < password.top());
        assert!(sign.y > password.bottom() && (sign.y - create.y).abs() < 1.);
        assert!(
            (sign.x + create.x - w).abs() < 18.,
            "{sign:?} {create:?} {w}"
        );
    }
}
#[test]
fn isolated_profiles() {
    let mut house = House::load(None);
    house.users.push(Profile {
        kid: true,
        ..Default::default()
    });
    let mut lib = library::Library::default();
    lib.saved.insert("tt123".into());
    house.users[0].interests = "comedy".into();
    house.users[0].region = "Philippines".into();
    let movies = [json!({"name":"A","id":"tt345","genres":["Comedy"],"country":"Philippines"})];
    let groups = house.user().home(&movies, &lib, "");
    assert!(groups.iter().any(|(k, _)| *k == "For you"));
    assert!(groups.iter().any(|(k, _)| *k == "From your region"));
    let ctx = egui::Context::default();
    lib.simulate_login();
    for index in [0, 1, 0] {
        house.lock();
        house.desired = index;
        house.pending = Some(Job::run(&ctx, || Ok(Value::Null)));
        for _ in 0..100 {
            let _ = ctx.run(Default::default(), |ctx| {
                house.picker(ctx, &mut lib);
            });
            if !house.locked {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(house.index(), index);
        assert_eq!(lib.saved.contains("tt123"), index == 0);
        assert_eq!(lib.signed_in(), index == 0);
        assert!(
            !serde_json::to_string(&house)
                .unwrap()
                .contains("test-only-session")
        );
    }
}
#[test]
fn pins() {
    let h = hash("123456").unwrap();
    let s = h.as_str().unwrap();
    assert!(verify(s, "123456"));
    assert!(!verify(s, "9999"));
}

use crate::television::FollowFocus;

pub fn rating_stars(ui: &mut egui::Ui, mut current: u8) -> u8 {
    let mut preview = None;
    let mut stars = Vec::with_capacity(5);
    for n in 1..=5 {
        let (rect, r) = ui.allocate_exact_size(egui::vec2(28., 32.), egui::Sense::click());
        stars.push((n, rect.center()));
        let label = format!("{n} of 5 stars");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        if r.hovered() || r.has_focus() {
            preview = Some(n);
        }
        if r.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if current == n {
                "Clear rating".to_owned()
            } else {
                label
            })
            .clicked()
        {
            current = if current == n { 0 } else { n };
            preview = None;
        }
    }
    for (n, center) in stars {
        let filled = n <= preview.unwrap_or(current);
        let color = if !filled {
            ui.visuals().text_color().gamma_multiply(0.7)
        } else if preview.is_some() {
            ui.visuals().hyperlink_color
        } else {
            Color32::from_rgb(255, 204, 80)
        };
        let points: Vec<_> = (0..10)
            .map(|index| {
                let a = index as f32 * std::f32::consts::PI / 5. - std::f32::consts::FRAC_PI_2;
                center + egui::Vec2::angled(a) * if index % 2 == 0 { 11. } else { 5. }
            })
            .collect();
        if filled {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(center, color);
            for point in &points {
                mesh.colored_vertex(*point, color);
            }
            for i in 1..=10 {
                mesh.add_triangle(0, i, i % 10 + 1);
            }
            ui.painter().add(mesh);
        }
        ui.painter()
            .add(egui::Shape::closed_line(points, (1.6, color)));
    }
    if current > 0 {
        ui.strong(format!("{current}/5"));
    }

    current
}

#[test]
fn swap_saved_home_rows_only_once() {
    let mut house: House =
        serde_json::from_str(r#"{"users":[{"order":["Action","Popular","Comedy","For you"]}]}"#)
            .unwrap();
    house.swap_home_rows_once();
    let mut restored: House =
        serde_json::from_str(&serde_json::to_string(&house).unwrap()).unwrap();
    restored.swap_home_rows_once();
    assert_eq!(
        restored.user().order,
        ["Action", "For you", "Comedy", "Popular"]
    );
}

#[test]
fn picker_new_profile_is_isolated() {
    let mut h = House::load(None);
    h.users[0].name = "First".into();
    h.lock();
    let mut lib = library::Library::default();
    lib.choices.personal = true;
    lib.saved.insert("tt100".into());
    h.creating = Some(" Second ".into());
    let ctx = egui::Context::default();
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(Value::Null)).unwrap();
    h.pending = Some(Job {
        _interest: None,
        rx,
        result: None,
    });
    let _ = ctx.run(Default::default(), |ctx| {
        h.picker(ctx, &mut lib);
    });
    assert_eq!(h.index(), 1);
    assert_eq!(h.user().name, "Second");
    assert!(h.locked && h.setup == Setup::Account);
    assert!(!lib.choices.personal && lib.saved.is_empty());
    assert!(h.users[0].runtime.as_ref().unwrap().choices.personal);
}
#[test]
fn discovery_uses_activity_only_after_consent() {
    let mut lib = library::Library::default();
    lib.watched.insert("tt1".into());
    let rows = vec![
        json!({"id":"tt1","genres":["Drama"],"imdbRating":"9"}),
        json!({"id":"tt2","genres":["Drama"],"imdbRating":"7"}),
        json!({"id":"tt3","genres":["Drama"],"imdbRating":"6"}),
    ];
    for enabled in [false, true, false] {
        lib.choices.personal = enabled;
        lib.choices.double = enabled;
        let index = HomeIndex::load(
            &egui::Context::default(),
            &Profile::default(),
            &lib,
            &rows,
            String::new(),
        );
        let result = index.rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let picks = &result.iter().find(|p| p.0 == "For you").unwrap().1;
        assert_eq!(picks.contains(&0), !enabled);
        assert_eq!(result.contains(&("Double Feature", vec![1, 2])), enabled);
    }
}

#[test]
fn two_reasons_respect_profile_order_and_consent() {
    let mut lib = library::Library::default();
    for (id, g) in [("tt1", "Drama"), ("tt2", "Comedy")] {
        lib.watched.insert(id.into());
        lib.titles.push(json!({"id":id,"genres":[g]}));
    }
    let mut p = Profile::default();
    p.order = vec![
        "Also because you watched".into(),
        "Because you watched".into(),
    ];
    let rows = vec![
        json!({"id":"tt3","genres":["Drama"]}),
        json!({"id":"tt4","genres":["Comedy"]}),
    ];
    let load = |p: &Profile, lib: &library::Library| {
        HomeIndex::load(&egui::Context::default(), p, lib, &rows, String::new())
            .rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .into_iter()
            .filter(|(key, _)| key.contains("you watched"))
            .collect::<Vec<_>>()
    };
    assert!(load(&p, &lib).is_empty());
    lib.choices.personal = true;
    assert_eq!(
        load(&p, &lib),
        vec![
            ("Also because you watched", vec![1]),
            ("Because you watched", vec![0])
        ]
    );
    p.ratings.insert("tt1".into(), 1);
    assert_eq!(load(&p, &lib).len(), 1);
}

impl House {
    pub(crate) fn personal_export(&self) -> Value {
        let p = self.user();
        json!({"name":p.name,"ratings":p.ratings,"language":p.language,"region":p.region,"interests":p.interests,"rows":p.order,"hidden":p.hidden,"aliases":p.aliases})
    }
    pub(crate) fn reset_personal(&mut self) {
        let p = &mut self.users[self.active];
        *p = Profile {
            name: p.name.clone(),
            pin: p.pin.clone(),
            kid: p.kid,
            ..Default::default()
        };
    }
}
