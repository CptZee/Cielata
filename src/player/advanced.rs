use super::{Cmd, State};
use crate::{Job, extras::Extras};
use eframe::egui;

#[derive(Default)]
pub(super) struct Session {
    label: String,
    consent: Option<(String, String)>,
    job: Option<Job>,
    cue: String,
    translated: String,
    failed: bool,
}
fn endpoint(server: &str, target: &str) -> Option<String> {
    let mut u = url::Url::parse(server.trim()).ok()?;
    if !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || !(u.scheme() == "https"
            || (u.scheme() == "http"
                && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))))
        || !(2..=12).contains(&target.len())
        || !target.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
    {
        return None;
    }
    if !u.path().ends_with("/translate") {
        u.set_path(&format!("{}/translate", u.path().trim_end_matches('/')));
    }
    Some(u.into())
}
impl Session {
    pub(super) fn controls(
        &mut self,
        ui: &mut egui::Ui,
        e: &mut Extras,
        key: &str,
        s: &State,
        allowed: bool,
        send: &impl Fn(Cmd),
    ) {
        if e.bookmarks && !key.is_empty() {
            super::panel::card(ui, "Bookmarks", |ui| {
                if !allowed {
                    ui.weak("Unavailable in private mode or watch parties.");
                    return;
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.label)
                        .hint_text("Optional label")
                        .char_limit(60),
                );
                let at = s.position.max(0.) as u64;
                if ui
                    .add_enabled(s.duration > 0., egui::Button::new("Save current time"))
                    .clicked()
                {
                    let list = e.marks.entry(key.into()).or_default();
                    list.retain(|v| v.0 != at);
                    list.push((at, std::mem::take(&mut self.label)));
                    list.sort_by_key(|v| v.0);
                }
                if let Some(list) = e.marks.get_mut(key) {
                    list.retain(|(t, label)| {
                        let mut keep = true;
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button(format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60))
                                .clicked()
                            {
                                send(Cmd::Seek(*t as f64));
                            }
                            ui.label(label);
                            keep = !ui.button("Remove").clicked();
                        });
                        keep
                    });
                    if list.is_empty() {
                        e.marks.remove(key);
                    }
                }
            });
        }
        if e.translate
            && allowed
            && let Some(url) = endpoint(&e.server, &e.target)
        {
            ui.label(format!(
                "Send plain text subtitles to {url} for translation to {} for this video?",
                e.target
            ));
            if self.failed {
                ui.weak("Translation unavailable. Showing original captions.");
            }
            if self.consent.is_some() {
                if ui.button("Stop translation").clicked() {
                    self.stop();
                }
            } else if ui.button("Allow for this video").clicked() {
                self.consent = Some((url, e.target.clone()));
                self.failed = false;
            }
        } else if e.translate {
            ui.weak("Set a valid server and language in Extras. Translation is unavailable in private mode or parties.");
        }
    }
    pub(super) fn stop(&mut self) {
        self.consent = None;
        self.job = None;
        self.cue.clear();
        self.translated.clear();
    }
    pub(super) fn line<'a>(
        &'a mut self,
        ctx: &egui::Context,
        e: &Extras,
        text: &'a str,
        allowed: bool,
    ) -> &'a str {
        let Some((server, target)) = &self.consent else {
            return text;
        };
        if !allowed
            || !e.translate
            || &e.target != target
            || endpoint(&e.server, target).as_ref() != Some(server)
        {
            self.stop();
            return text;
        }
        if let Some(result) = self.job.as_mut().and_then(Job::poll) {
            if let Some(t) = result
                .as_ref()
                .ok()
                .and_then(|v| v["translatedText"].as_str())
                .filter(|s| !s.trim().is_empty() && s.len() < 8192)
            {
                self.translated = t.into();
                self.job = None;
            } else {
                self.stop();
                self.failed = true;
                return text;
            }
        }
        if self.cue != text && self.job.is_none() && !text.trim().is_empty() {
            self.cue = text.into();
            self.translated.clear();
            let body =
                serde_json::json!({"source":"auto","target":target,"q":text,"format":"text"})
                    .to_string();
            let url = server.clone();
            self.job = Some(Job::run(ctx, move || {
                use std::io::Read;
                let res = ureq::AgentBuilder::new()
                    .redirects(0)
                    .timeout(std::time::Duration::from_secs(4))
                    .build()
                    .post(&url)
                    .set("Content-Type", "application/json")
                    .send_string(&body)
                    .map_err(|_| "Translation failed")?;
                serde_json::from_reader(res.into_reader().take(65536))
                    .map_err(|_| "Invalid translation".into())
            }));
        }
        if text == self.cue && !self.translated.is_empty() {
            &self.translated
        } else {
            text
        }
    }
}
#[test]
fn server_rules() {
    assert_eq!(
        endpoint("http://localhost:5000", "es").as_deref(),
        Some("http://localhost:5000/translate")
    );
    assert!(endpoint("http://remote.example", "es").is_none());
    assert!(endpoint("https://example.com", "").is_none());
    assert!(endpoint("https://user:pass@example.com", "de").is_none());
}
#[test]
fn filter_chain() {
    let mut e = Extras::default();
    assert_eq!(super::audio_filter(&e), "");
    e.dialogue = true;
    e.normalize = true;
    e.equalizer = true;
    e.bands = [1, 2, 3, 4, 5];
    let chain = super::audio_filter(&e);
    assert_eq!(chain.matches("equalizer=").count(), 6);
    assert!(chain.contains("dynaudnorm"));
}

#[derive(Default)]
pub(super) struct Quality {
    buffering: bool,
    last: Option<std::time::Instant>,
    pub(super) offered: bool,
    candidate: Option<(crate::sources::Choice, &'static str)>,
}
impl Quality {
    fn repeated(&mut self, now: std::time::Instant, buffering: bool) -> bool {
        let rising = buffering && !self.buffering;
        self.buffering = buffering;
        rising
            && self
                .last
                .replace(now)
                .is_some_and(|old| now.duration_since(old).as_secs() < 90)
    }
}
impl super::Player {
    pub(crate) fn quality_prompt(
        &mut self,
        ctx: &egui::Context,
        filter: &crate::sources::Filter,
        jobs: &mut [(String, Job)],
    ) -> bool {
        if !self.prefs.extras.adjust_quality || !self.catalog || self.explorer || self.mini() {
            self.quality = Default::default();
            return false;
        }
        let Some(live) = &self.live else { return false };
        let buffering = {
            let s = live.shared.lock().unwrap();
            if s.ended || s.error.is_some() {
                self.quality.candidate = None;
                return false;
            }
            !s.paused && s.position > 2. && s.buffering
        };
        let q = &mut self.quality;
        if !q.offered && q.repeated(std::time::Instant::now(), buffering) {
            q.candidate = filter.preferred(&self.prefs).lower(
                jobs,
                &self.current,
                &self.language,
                &self.tried,
                self.prefs.low_data,
            );
            q.offered = q.candidate.is_some();
        }
        let Some((choice, resolution)) = &q.candidate else {
            return false;
        };
        let mut accept = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("quality_prompt")).show(ctx, |ui| {
            ui.set_max_width(310.);
            ui.heading("Frequent buffering");
            ui.label(format!(
                "Switch to {resolution} from {} and resume here?",
                choice.provider
            ));
            ui.horizontal_wrapped(|ui| {
                cancel = ui.button("Keep current").clicked();
                accept = ui.button("Switch quality").clicked();
            });
        });
        if accept {
            let (c, _) = q.candidate.take().unwrap();
            self.provider = c.provider;
            self.switch(ctx, c.url);
        } else if cancel || modal.should_close() {
            q.candidate = None;
        }
        true
    }
}
#[test]
fn separate_stalls() {
    let mut q = Quality::default();
    let now = std::time::Instant::now();
    assert!(!q.repeated(now, true));
    assert!(!q.repeated(now, true));
    assert!(!q.repeated(now, false));
    assert!(q.repeated(now, true));
    q.repeated(now, false);
    assert!(!q.repeated(now + std::time::Duration::from_secs(100), true));
}

#[test]
fn translation_requires_consent() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let mut e = Extras::default();
    e.translate = true;
    e.server = format!("http://{}", server.local_addr().unwrap());
    e.target = "es".into();
    let ctx = egui::Context::default();
    let mut s = Session::default();
    assert_eq!(s.line(&ctx, &e, "Hello", true), "Hello");
    assert!(s.job.is_none());
    s.consent = Some((endpoint(&e.server, "es").unwrap(), "es".into()));
    s.line(&ctx, &e, "Hello", true);
    for _ in 0..200 {
        if let Ok((mut stream, _)) = server.accept() {
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            let mut buf = [0; 2048];
            let mut req = String::new();
            while !req.contains("Hello") {
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0);
                req.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
            assert!(req.starts_with("POST /translate "));
            let data = r#"{"translatedText":"Hola"}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                data.len(),
                data
            )
            .unwrap();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for _ in 0..100 {
        if s.line(&ctx, &e, "Hello", true) == "Hola" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.translated, "Hola");
    assert_eq!(s.line(&ctx, &e, "Next", false), "Next");
    assert!(s.consent.is_none());
}
