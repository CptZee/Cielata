use super::{Job, egui};
use rust_cast::{
    CastDevice,
    channels::{
        media::{Media, StreamType},
        receiver::CastDeviceApp,
    },
};
use std::net::Ipv4Addr;

#[derive(Default)]
pub struct Outputs {
    pub source: Option<String>,
    address: String,
    job: Option<Job>,
    status: String,
}
fn receiver(address: &str) -> Option<Ipv4Addr> {
    address
        .trim()
        .parse::<Ipv4Addr>()
        .ok()
        .filter(Ipv4Addr::is_private)
}
fn cast(ip: Ipv4Addr, url: String) -> Result<(), rust_cast::errors::Error> {
    let device = CastDevice::connect_without_host_verification(ip.to_string(), 8009)?;
    device.connection.connect("receiver-0")?;
    device.heartbeat.ping()?;
    let app = device
        .receiver
        .launch_app(&CastDeviceApp::DefaultMediaReceiver)?;
    device.connection.connect(app.transport_id.clone())?;
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = if path.ends_with(".m3u8") {
        "application/x-mpegURL"
    } else if path.ends_with(".webm") {
        "video/webm"
    } else if path.ends_with(".mpd") {
        "application/dash+xml"
    } else {
        "video/mp4"
    };
    device.media.load(
        app.transport_id,
        app.session_id,
        &Media {
            content_id: url,
            content_type: mime.into(),
            stream_type: StreamType::Buffered,
            metadata: None,
            duration: None,
        },
    )?;
    Ok(())
}
impl Outputs {
    pub fn page(&mut self, ui: &mut egui::Ui) {
        let Some(url) = &self.source else { return };
        let ctx = ui.ctx().clone();

        ui.label("Only choose a trusted player or TV. It receives the full stream link, which may include access tokens. Cast devices are not authenticated.");
        if let Some(reply) = self.job.as_mut().and_then(Job::poll) {
            self.status = match reply {
                Ok(v) => v.as_str().unwrap_or_default().into(),
                Err(e) => e.clone(),
            };
            self.job = None;
        }
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            ui.label("Chromecast local IPv4 address");
            ui.text_edit_singleline(&mut self.address);
            let ip = receiver(&self.address);
            if ui
                .add_enabled(ip.is_some(), egui::Button::new("Cast to TV"))
                .clicked()
            {
                let url = url.clone();
                self.job = Some(Job::run(&ctx, move || {
                    cast(ip.unwrap(), url)
                        .map(|_| "Sent to TV".into())
                        .map_err(|_| "Check the TV address and stream format.".into())
                }));
            }
            ui.separator();
            if ui.button("Choose external player executable…").clicked() {
                let url = url.clone();
                self.job = Some(Job::run(&ctx, move || {
                    let picker = rfd::FileDialog::new();
                    #[cfg(windows)]
                    let picker = picker.add_filter("Media player", &["exe"]);
                    let Some(path) = picker.pick_file() else {
                        return Ok("Cancelled".into());
                    };
                    #[cfg(windows)]
                    if !path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
                    {
                        return Err("Select a player executable.".into());
                    }
                    let mut child = std::process::Command::new(path)
                        .arg(url)
                        .spawn()
                        .map_err(|_| "Could not start that player.".to_owned())?;
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    Ok("Opened external player".into())
                }));
            }
        });
        if self.job.is_some() {
            crate::skeleton::inline(ui);
        } else {
            ui.label(&self.status);
        }
    }
}
#[test]
fn local_receivers_only() {
    assert!(receiver("192.168.1.4").is_some());
    for bad in ["127.0.0.1", "8.8.8.8", "example.org", "169.254.1.1"] {
        assert!(receiver(bad).is_none());
    }
}
