use eframe::egui::*;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.trim_start_matches('v').split('.');
    let v = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(v)
}

fn repository() -> Option<String> {
    let repo = std::env::var("CIELATA_UPDATE_REPO").ok().or_else(|| {
        option_env!("CIELATA_UPDATE_REPO")
            .or(option_env!("GITHUB_REPOSITORY"))
            .map(str::to_owned)
    })?;
    let (owner, name) = repo.split_once('/')?;
    [owner, name]
        .iter()
        .all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
        .then_some(repo)
}

struct Release {
    repo: String,
    tag: String,
    digest: Option<String>,
    failed: bool,
}

fn portable_digest(data: &serde_json::Value) -> Option<String> {
    let asset = data["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == "Cielata-Portable-x64.zip")?;
    let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_owned())
}

fn release(repo: &str, data: &serde_json::Value, trusted: Option<&str>) -> Option<Release> {
    let tag = data["tag_name"].as_str()?;
    if data["draft"] != false
        || data["prerelease"] != false
        || !tag
            .strip_prefix('v')
            .unwrap_or(tag)
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.')
        || version(tag)? <= version(env!("CARGO_PKG_VERSION"))?
    {
        return None;
    }
    Some(Release {
        repo: repo.into(),
        tag: tag.into(),
        digest: trusted
            .filter(|r| *r == repo)
            .and_then(|_| portable_digest(data)),
        failed: false,
    })
}

fn check(repo: &str) -> Option<Release> {
    let response = ureq::get(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))
    .set("User-Agent", "Cielata")
    .timeout(Duration::from_secs(10))
    .call()
    .ok()?;
    let data: serde_json::Value = serde_json::from_str(&response.into_string().ok()?).ok()?;
    release(repo, &data, option_env!("CIELATA_UPDATE_REPO"))
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn install(release: &Release, digest: &str) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe()?;
    let shell = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or(std::io::ErrorKind::NotFound)?,
    )
    .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    std::process::Command::new(shell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../restart-update.ps1"),
        ])
        .env("CIELATA_INSTALLER", include_str!("../update-portable.ps1"))
        .env("CIELATA_PARENT", std::process::id().to_string())
        .env(
            "CIELATA_FOLDER",
            exe.parent().ok_or(std::io::ErrorKind::NotFound)?,
        )
        .env("CIELATA_HASH", digest)
        .env(
            "CIELATA_DOWNLOAD",
            format!(
                "https://github.com/{}/releases/download/{}/Cielata-Portable-x64.zip",
                release.repo, release.tag
            ),
        )
        .creation_flags(0x08000000)
        .spawn()
        .map(|_| ())
}

pub struct Splash {
    start: Option<Instant>,
    pending: Option<mpsc::Receiver<Option<Release>>>,
    update: Option<Release>,
}
impl Splash {
    pub fn new() -> Self {
        let pending = repository().map(|repo| {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(check(&repo));
            });
            rx
        });
        Self {
            start: None,
            pending,
            update: None,
        }
    }
    pub fn finished(&self) -> bool {
        self.pending.is_none() && self.update.is_none()
    }

    pub fn prompt(&mut self, ctx: &Context) {
        let Some(update) = &mut self.update else {
            return;
        };
        let modal = Modal::new(Id::new("available-update")).show(ctx, |ui| {
            ui.set_max_width((ctx.screen_rect().width() - 64.).clamp(160., 360.));
            ui.heading(format!("Cielata {} is available", update.tag));
            #[cfg(all(target_os="windows", target_arch="x86_64"))]
            if let Some(hash) = &update.digest
                && std::env::current_exe().is_ok_and(|path| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("cielata.exe"))) {
                ui.label("Cielata will close, download the update and restart. Your data stays in place.");
                if ui.button("Update & restart").clicked() {
                    if install(update, hash).is_ok() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        return true;
                    }
                    update.failed = true;
                }
                if update.failed { ui.label("Could not start the updater. Try the release page."); }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("View release").clicked() {
                    let _ = open::that_detached(format!("https://github.com/{}/releases/tag/{}", update.repo, update.tag));
                }
                ui.button("Later").clicked()
            }).inner
        });
        if modal.inner || modal.should_close() {
            self.update = None;
        }
    }
    pub fn show(&mut self, ctx: &Context, reduced: bool) -> bool {
        let t = self
            .start
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(tag) => {
                    self.update = tag;
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100))
                }
                _ => self.pending = None,
            }
        }
        if t >= 0.45 || ctx.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter)) {
            if t < 0.45 {
                self.start = Some(Instant::now() - Duration::from_secs(1));
            }
            return false;
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                let center = screen.center();
                let accent = ui.visuals().hyperlink_color;
                let origin = center - vec2(0., 48.);
                let response =
                    ui.interact(screen.shrink(42.), Id::new("splash_drag"), Sense::drag());
                if response.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                crate::chrome::buttons(
                    ui,
                    Rect::from_min_max(
                        screen.right_top() + vec2(-140., 5.),
                        screen.right_top() + vec2(-5., 36.),
                    ),
                );
                let p = ui.painter();
                let phase = if reduced { 0. } else { t * 4. };
                for i in 1..=18 {
                    p.circle_filled(
                        origin,
                        46. + i as f32 * 4. + phase.sin() * 3.,
                        accent.gamma_multiply(0.009),
                    );
                }
                Image::new(&crate::design::logo(ui))
                    .paint_at(ui, Rect::from_center_size(origin, Vec2::splat(82.)));
                p.text(
                    center + vec2(0., 22.),
                    Align2::CENTER_CENTER,
                    "C I E L A T A",
                    FontId::proportional(23.),
                    Color32::WHITE,
                );
                let status: String = if self.pending.is_some() {
                    "Checking for updates…".into()
                } else {
                    "Starting Cielata…".into()
                };
                p.text(
                    center + vec2(0., 60.),
                    Align2::CENTER_CENTER,
                    status,
                    FontId::proportional(15.),
                    ui.visuals().text_color(),
                );
                {
                    for i in 0..3 {
                        let k = if reduced {
                            1.
                        } else {
                            0.65 + 0.35 * (phase * 2. - i as f32).cos()
                        };
                        p.circle_filled(
                            center + vec2((i as f32 - 1.) * 14., 92.),
                            3.5,
                            accent.gamma_multiply(k),
                        );
                    }
                    ctx.request_repaint_after(Duration::from_millis(if reduced { 70 } else { 16 }));
                }
            });
        true
    }
}

#[test]
fn startup_versions() {
    assert!(version("v0.10.0").unwrap() > version("0.9.9").unwrap());
    assert!(version("v1.2.3-beta").is_none());
    assert!(version("1.2.3.4").is_none());
}
#[test]
fn pending_check_cannot_block_startup() {
    let (_tx, rx) = mpsc::channel();
    let mut splash = Splash {
        start: Some(Instant::now() - Duration::from_millis(850)),
        pending: Some(rx),
        update: None,
    };
    assert!(!splash.show(&Context::default(), false));
    assert!(!splash.finished());
    _tx.send(None).unwrap();
    assert!(!splash.show(&Context::default(), false));
    assert!(splash.finished());
}

#[test]
fn only_trusted_stable_portable_releases_can_install() {
    let mut data = serde_json::json!({"tag_name":"v99.0.0","draft":false,"prerelease":false,
        "assets":[{"name":"Cielata-Portable-x64.zip","digest":format!("sha256:{}", "a".repeat(64))}]});
    let parse = |v: &serde_json::Value| release("a/b", v, Some("a/b"));
    assert!(parse(&data).unwrap().digest.is_some());
    assert!(
        release("a/b", &data, Some("other/repo"))
            .unwrap()
            .digest
            .is_none()
    );
    data["assets"][0]["digest"] = "sha256:bad".into();
    assert!(parse(&data).unwrap().digest.is_none());
    data["prerelease"] = true.into();
    assert!(parse(&data).is_none());
    data["prerelease"] = false.into();
    data["tag_name"] = env!("CARGO_PKG_VERSION").into();
    assert!(parse(&data).is_none());
}

#[test]
fn splash_paints_first_frame() {
    let ctx = Context::default();
    let mut splash = Splash {
        start: None,
        pending: None,
        update: None,
    };
    let frame = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(540., 420.))),
            ..Default::default()
        },
        |ctx| assert!(splash.show(ctx, true)),
    );
    assert!(
        frame
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()=="Starting Cielata…"))
    );
}

// winit uses ShowWindow(SW_MAXIMIZE) even for an initially hidden HWND.
// Keep the saved bounds but leave the window hidden until the renderer is ready.
#[cfg(windows)]
pub fn defer_maximize(
    mut builder: ViewportBuilder,
    pending: &std::cell::Cell<bool>,
) -> ViewportBuilder {
    pending.set(builder.maximized == Some(true) && builder.fullscreen != Some(true));
    if pending.get() {
        builder.maximized = Some(false);
    }
    builder
}

#[cfg(windows)]
#[test]
fn saved_maximize_does_not_show_an_unpainted_window() {
    for maximized in [true, false] {
        let pending = std::cell::Cell::new(false);
        let builder = ViewportBuilder::default()
            .with_maximized(maximized)
            .with_inner_size([1320., 820.])
            .with_visible(false);
        let result = defer_maximize(builder, &pending);
        assert_eq!(result.maximized, Some(false));
        assert_eq!(result.visible, Some(false));
        assert_eq!(pending.get(), maximized);
        assert_eq!(result.inner_size, Some(vec2(1320., 820.)));
    }
}

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const NOTES: &[(&str, &[(&str, &str)])] = &[
    (
        "0.4.2",
        &[
            ("Background updates", "Cielata checks for new releases without delaying startup or interrupting playback."),
            ("Update and restart", "On Windows x64, choose Update & restart to download and verify a new stable release. Cielata backs up the previous app files and keeps your data in place."),
        ],
    ),
    (
        "0.4.1",
        &[
            ("Torrent playback", "Cielata now downloads pieces around playback and seeks. Watching the entire video can still download the full file."),
            ("Cache cleanup", "Windows clears abandoned playback folders on startup. Cielata retries failed deletions and limits Quick Resume to 2 GiB for 30 minutes."),
        ],
    ),
    (
        "0.4.0",
        &[
            (
                "Your data",
                "Open Profile > Privacy for JSON export and separate local and cloud deletion controls.",
            ),
            (
                "Add-on permissions",
                "Review provider hosts and manage access in Add-ons. Windows protects saved manifest links.",
            ),
        ],
    ),
    (
        "0.3.9",
        &[
            (
                "Performance",
                "A shorter splash screen, shared provider requests and fewer background jobs when navigating quickly.",
            ),
            (
                "Connection recovery",
                "Enable Retry interrupted streams once in Playback extras. Saved titles and cached artwork remain available when a catalog fails.",
            ),
        ],
    ),
    (
        "0.3.8",
        &[
            (
                "Discovery tools",
                "Open Profile > Preferences to configure search, watchlist priorities, Surprise me and release alerts.",
            ),
            (
                "Your Home",
                "Arrange recommendation rows and move news above Continue watching. Personalized picks can show two rows inspired by watched titles.",
            ),
            (
                "Insights",
                "Filter completed movies, episodes and viewing time by period in your library.",
            ),
        ],
    ),
    (
        "0.3.7",
        &[
            (
                "Advanced playback",
                "Open Playback extras for five-band EQ, dialogue boost, bookmarks and mini-player window memory.",
            ),
            (
                "Streaming",
                "Opt in to source reliability scoring and lower quality suggestions after repeated buffering.",
            ),
            (
                "Subtitle translation",
                "Connect a LibreTranslate server and approve each video before sharing plain text captions.",
            ),
        ],
    ),
    (
        "0.3.6",
        &[
            (
                "Navigation and feedback",
                "Pages slide and fade into place. Notifications appear at the top right. Confirm before removing downloads, add-ons or posts, or replacing the cloud library.",
            ),
            (
                "Accessibility",
                "Open Profile > Preferences for larger text, high contrast and reduced motion. Press F1 for keyboard shortcuts or Alt + 9 for Watch party.",
            ),
        ],
    ),
    (
        "0.3.5",
        &[
            (
                "Movie Night",
                "Open Filters on Home or Movies to plan one or two films around a time budget. Save the result as a collection.",
            ),
            (
                "Loading layouts",
                "Home, news, episodes and forum placeholders now follow the current page layouts.",
            ),
        ],
    ),
    (
        "0.3.4",
        &[(
            "Profile presets",
            "Choose Data Saver, Privacy, Essentials or Full Features during setup. Open Profile > Preferences to switch or save your own custom presets.",
        )],
    ),
    (
        "0.3.3",
        &[
            (
                "Forum refresh",
                "Keep reading while posts refresh. Loading more boards now preserves earlier discussions and open replies.",
            ),
            (
                "Artwork cache",
                "Cielata now clears older artwork in batches when memory is tight, keeping visible images in place.",
            ),
        ],
    ),
    (
        "0.3.2",
        &[
            (
                "Your conversations",
                "In Forum, find posts you started and threads you replied to. Search includes replies and their authors on loaded boards.",
            ),
            (
                "Manage your feed",
                "Hide a thread for this session or restore it from Hidden. This only changes your own feed.",
            ),
        ],
    ),
    (
        "0.3.1",
        &[
            (
                "Rich presence",
                "Choose Cielata friends or Discord in Profile > Privacy. Both are off until you opt in.",
            ),
            (
                "Discover more",
                "Create collections and filter by year, country, rating or runtime. Personalized picks adds follows, hidden titles and recommendations based on what you watched.",
            ),
            (
                "Private browsing",
                "Pause history and activity sharing for this session with Private mode.",
            ),
            (
                "Wider previews",
                "Hover over news, Continue watching or Double Feature to see more details without leaving Home.",
            ),
            (
                "Settings",
                "On and off switches now share the same design across settings and filters.",
            ),
        ],
    ),
];
pub struct Notes(pub String);
impl Notes {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let seen = storage
            .and_then(|s| {
                s.get_string("release_seen")
                    .or_else(|| s.get_string("playback").map(|_| "0.3.0".into()))
            })
            .unwrap_or_else(|| CURRENT.into());
        Self(seen)
    }
    fn includes(&self, tag: &str) -> bool {
        matches!((version(&self.0),version(tag),version(CURRENT)),(Some(old),Some(note),Some(now)) if old<note && note<=now)
    }
    pub fn show(&mut self, ctx: &Context) {
        if self.0 == CURRENT || !NOTES.iter().any(|(tag, _)| self.includes(tag)) {
            return;
        }
        let modal = Modal::new(Id::new("release-notes")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 70.).clamp(210., 510.));
            ui.spacing_mut().item_spacing.y = 10.;
            ui.colored_label(
                ui.visuals().hyperlink_color,
                format!("CIELATA    /    {CURRENT}"),
            );
            ui.heading("What’s new");
            ui.weak(format!("Changes since version {}", self.0));
            ui.separator();
            ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 240.).clamp(90., 440.))
                .show(ui, |ui| {
                    for &(tag, entries) in NOTES {
                        if !self.includes(tag) {
                            continue;
                        }
                        ui.colored_label(ui.visuals().hyperlink_color, format!("Version {tag}"));
                        for &(name, detail) in entries {
                            ui.strong(name);
                            ui.add(Label::new(RichText::new(detail).line_height(Some(21.))).wrap());
                        }
                    }
                });
            ui.separator();
            ui.add_sized(
                [ui.available_width(), 38.],
                Button::new("Got it").fill(ui.visuals().selection.bg_fill),
            )
            .clicked()
        });
        if modal.inner || modal.should_close() {
            self.0 = CURRENT.into();
        }
    }
}
#[test]
fn release_range_omits_seen_and_future_notes() {
    let old = Notes("0.3.0".into());
    assert!(old.includes("0.3.1"));
    assert!(!old.includes("0.3.0"));
    assert!(!old.includes("0.10.0"));
    assert!(!Notes(CURRENT.into()).includes(CURRENT));
    assert_eq!(Notes::load(None).0, CURRENT);
}
