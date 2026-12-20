use std::{path::Path, time::Duration};

const NOTICE: &str = "Help measure usage? If enabled, each launch sends the platform and previous reporting day (or first report), even in private mode. We keep daily totals for 730 days and a lifetime total while the service runs. No account ID, device ID or viewing history is sent. The host receives your IP. You can change this choice in settings.";
const CHOICE: &str = "analytics-v2";
const DAY: &str = "analytics-last-day";

fn choose(root: &Path) -> bool {
    let enabled = rfd::MessageDialog::new()
        .set_title("Cielata | Optional analytics")
        .set_description(NOTICE)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes;
    std::fs::write(root.join(CHOICE), if enabled { "yes" } else { "no" }).is_ok() && enabled
}

pub fn settings(ui: &mut eframe::egui::Ui) {
    let Ok(root) = crate::storage::root() else {
        return;
    };
    let enabled = std::fs::read_to_string(root.join(CHOICE)).as_deref().ok() == Some("yes");
    ui.weak(NOTICE);
    if enabled {
        if ui.button("Turn off usage analytics").clicked()
            && std::fs::write(root.join(CHOICE), "no").is_err()
        {
            rfd::MessageDialog::new()
                .set_description("Could not save your choice. Check Data folder permissions.")
                .show();
        }
    } else if ui.button("Review optional usage analytics").clicked() {
        choose(&root);
    }
}

pub fn endpoint() -> Option<&'static str> {
    option_env!("CIELATA_METRICS_URL")
        .filter(|url| url.starts_with("https://") && url.ends_with("/analytics/v2/desktop"))
}

pub fn start(root: &Path) {
    let Some(url) = endpoint() else { return };
    match std::fs::read_to_string(root.join(CHOICE)).as_deref() {
        Ok("yes") => (),
        Ok(_) => return,
        Err(_) if choose(root) => (),
        Err(_) => return,
    }
    let path = root.join(DAY);
    std::thread::spawn(move || {
        let previous = std::fs::read_to_string(&path).unwrap_or_else(|_| "0".into());
        let Ok(previous) = previous.parse::<u32>() else {
            return;
        };
        let result = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(5))
            .build()
            .post(url)
            .set("Content-Type", "text/plain")
            .send_string(&previous.to_string());
        if let Ok(response) = result {
            if let Ok(day) = response.into_string() {
                if day.parse::<u32>().is_ok() {
                    let _ = std::fs::write(path, day);
                }
            }
        }
    });
}
