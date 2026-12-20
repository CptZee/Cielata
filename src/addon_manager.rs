use super::{Provider, controls, encode, posters::Posters};
use eframe::egui::*;
#[derive(Default, PartialEq, Copy, Clone)]
pub enum View {
    #[default]
    Installed,
    Add,
    Migrate,
}
#[derive(Default)]
pub struct Manager {
    pub view: View,
    query: String,
    status: usize,
    kind: usize,
}
fn pill(ui: &mut Ui, label: &str, enabled: bool, primary: bool) -> Response {
    let color = if primary {
        ui.visuals().selection.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if primary {
        Stroke::NONE
    } else {
        Stroke::new(1_f32, Color32::from_white_alpha(85))
    };
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).strong())
            .min_size(vec2(112., 36.))
            .fill(color)
            .stroke(stroke)
            .corner_radius(20.),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}
fn filter(ui: &mut Ui, id: &str, labels: &[&str], value: &mut usize) {
    ComboBox::from_id_salt(id)
        .width(132.)
        .height(250.)
        .selected_text(labels[*value])
        .show_ui(ui, |ui| {
            for (i, label) in labels.iter().enumerate() {
                ui.selectable_value(value, i, *label);
            }
        });
}
impl Manager {
    pub fn toolbar(&mut self, ui: &mut Ui, count: usize, busy: bool) {
        ui.spacing_mut().interact_size.y = 34.;
        ui.spacing_mut().button_padding = vec2(14., 8.);
        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(16);
        ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(16);
        ui.visuals_mut().widgets.active.corner_radius = CornerRadius::same(16);
        ui.horizontal_wrapped(|ui| {
            ui.heading("Add-ons");
            ui.weak(format!("{count} installed"));
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            if self.view == View::Installed {
                filter(
                    ui,
                    "addon_status",
                    &["Installed", "Enabled", "Disabled"],
                    &mut self.status,
                );
                filter(
                    ui,
                    "addon_kind",
                    &[
                        "All types",
                        "Movies",
                        "Series",
                        "Subtitles",
                        "Streams",
                        "Catalogs",
                    ],
                    &mut self.kind,
                );
                if ui.available_width() > 620. {
                    ui.add_space(ui.available_width() - 580.);
                }
                if pill(ui, "Migrate from Stremio", true, false).clicked() {
                    self.view = View::Migrate;
                }
                if pill(ui, "+  Add add-on", true, true).clicked() {
                    self.view = View::Add;
                }
                ui.add(
                    TextEdit::singleline(&mut self.query)
                        .margin(Margin::symmetric(14, 9))
                        .desired_width(200.)
                        .hint_text("Search add-ons")
                        .char_limit(80),
                );
            } else if pill(ui, "Installed add-ons", !busy, false).clicked() {
                self.view = View::Installed;
            }
        });
        ui.add_space(8.);
    }
    fn matches(&self, p: &Provider) -> bool {
        let state = match self.status {
            1 => p.enabled,
            2 => !p.enabled,
            _ => true,
        };
        let kind = match self.kind {
            1 => p.types.iter().any(|v| v == "movie"),
            2 => p.types.iter().any(|v| v == "series"),
            3 => p.resources.iter().any(|v| v == "subtitles"),
            4 => p.resources.iter().any(|v| v == "stream"),
            5 => !p.catalogs.is_empty(),
            _ => true,
        };
        let q = self.query.trim().to_lowercase();
        state
            && kind
            && (q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.description.to_lowercase().contains(&q))
    }
    pub fn list(
        &mut self,
        ui: &mut Ui,
        providers: &mut Vec<Provider>,
        art: &mut Posters,
    ) -> Option<(String, String, String)> {
        let mut chosen = None;
        let mut count = 0;
        providers.retain_mut(|p| {
            if !self.matches(p) {
                return true;
            }
            count += 1;
            let mut keep = true;
            ui.push_id(Id::new(&p.base), |ui| {
                Frame::NONE
                    .fill(ui.visuals().window_fill)
                    .corner_radius(14.)
                    .inner_margin(20)
                    .show(ui, |ui| {
                        let w = ui.available_width();
                        ui.set_width(w);
                        let wide = w >= 590.;
                        let logo = if wide { 80. } else { 44. };
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(logo), Sense::hover());
                            let accent = ui.visuals().hyperlink_color;
                            ui.painter().rect_filled(
                                r,
                                12.,
                                ui.visuals().panel_fill.lerp_to_gamma(accent, 0.12),
                            );
                            controls::icon(ui.painter(), r.center(), "Add-ons", accent);
                            if p.permits("logo") && !p.logo.is_empty() {
                                art.paint(ui, &p.logo, r);
                            }
                            let width =
                                (ui.available_width() - if wide { 164. } else { 0. }).max(100.);
                            ui.allocate_ui_with_layout(
                                vec2(width, 0.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    ui.spacing_mut().item_spacing.y = 6.;
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(&p.name).strong().size(22.));
                                        if !p.version.is_empty() {
                                            ui.weak(format!("v{}", p.version));
                                        }
                                    });
                                    let kinds = p
                                        .types
                                        .iter()
                                        .map(|s| match s.as_str() {
                                            "movie" => "Movies",
                                            "series" => "Series",
                                            s => s,
                                        })
                                        .collect::<Vec<_>>()
                                        .join(" & ");
                                    ui.label(
                                        RichText::new(format!(
                                            "{kinds}   ·   {}",
                                            p.resources.join(" / ")
                                        ))
                                        .color(Color32::from_gray(184)),
                                    );
                                    if p.description.is_empty() {
                                        if let Ok(base) = url::Url::parse(&p.base) {
                                            ui.weak(base.host_str().unwrap_or_default());
                                        }
                                    } else {
                                        ui.add(
                                            Label::new(
                                                RichText::new(&p.description)
                                                    .line_height(Some(21.)),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if !p.base.starts_with("https://"){ui.weak("Link unavailable for this Windows user. Reinstall the manifest.");}
                                    else{
                                        if let Ok(url)=url::Url::parse(&p.base){ui.weak(format!("Host · {}",url.host_str().unwrap_or_default()));}
                                        ui.horizontal_wrapped(|ui|{
                                            for (key,label) in [("catalog","Catalog"),("meta","Details"),("stream","Sources"),("subtitles","Subtitles"),("logo","Logo")]{
                                                if key=="meta" && p.base.trim_end_matches('/')==crate::OFFICIAL[0].1 {continue;}
                                                if key=="logo" && p.logo.is_empty() || key!="logo" && !p.resources.iter().any(|s|s==key) && !(key=="stream" && p.resources.is_empty()){continue;}
                                                let mut on=!p.denied.contains(key);
                                                if crate::player::panel::switch(ui,label,&mut on){
                                                    if on{p.denied.remove(key);}else{p.denied.insert(key.into());}
                                                }
                                            }
                                        });
                                    }
                                    if p.catalog_active() && !p.catalogs.is_empty() {
                                        ui.horizontal_wrapped(|ui| {
                                            for (kind, id, name) in &p.catalogs {
                                                let label = if name.is_empty() { id } else { name };
                                                if ui.link(format!("{label} · {kind}")).clicked() {
                                                    chosen = Some((
                                                        kind.clone(),
                                                        label.clone(),
                                                        format!(
                                                            "{}/catalog/{}/{}.json",
                                                            p.base,
                                                            kind,
                                                            encode(id)
                                                        ),
                                                    ));
                                                }
                                            }
                                        });
                                    }
                                },
                            );
                            if wide {
                                ui.allocate_ui_with_layout(
                                    vec2(146., 0.),
                                    Layout::top_down(Align::Center),
                                    |ui| {
                                        keep = actions(ui, p);
                                    },
                                );
                            }
                        });
                        if !wide {
                            ui.horizontal_wrapped(|ui| {
                                keep = actions(ui, p);
                            });
                        }
                    });
            });
            ui.add_space(6.);
            keep
        });
        if count == 0 {
            crate::title::section(
                ui,
                if providers.is_empty() {
                    "Your add-ons will appear here"
                } else {
                    "No matching add-ons"
                },
                |ui| {
                    if providers.is_empty() {
                        ui.label("Migrate your Stremio collection or add a manifest link to get started.");
                    } else if ui.link("Clear filters").clicked() {
                        *self = Self::default();
                    }
                },
            );
        }
        chosen
    }
}
fn actions(ui: &mut Ui, p: &mut Provider) -> bool {
    if pill(
        ui,
        if p.enabled { "Enabled" } else { "Disabled" },
        true,
        p.enabled,
    )
    .on_hover_text("Toggle this add-on")
    .clicked()
    {
        p.enabled = !p.enabled;
    }
    let clicked = pill(ui, "Uninstall", true, false).clicked();
    let keep = !crate::presentation::confirm(
        ui,
        ("uninstall", &p.base),
        clicked,
        "Uninstall add-on?",
        &format!(
            "Remove {} from this profile? You’ll need its manifest to reinstall it.",
            p.name
        ),
        "Uninstall",
    );
    if !keep {
        crate::presentation::notify(ui.ctx(), "Add-on uninstalled.");
    }
    let copy = p.base.starts_with("https://")
        && ui
            .link("Copy manifest")
            .on_hover_text("This link can contain private configuration. Keep it private.")
            .clicked();
    if crate::presentation::confirm(
        ui,
        ("copy", &p.base),
        copy,
        "Copy private configuration?",
        "The full manifest may include access keys. Clipboard history or sync may keep a copy.",
        "Copy link",
    ) {
        ui.ctx().copy_text(format!("{}/manifest.json", p.base));
        crate::presentation::notify(
            ui.ctx(),
            "Manifest copied. Keep private configuration links confidential.",
        );
    }
    keep
}

#[test]
fn responsive_addons() {
    let mut manager = Manager::default();
    let mut art = Posters::default();
    let mut rows=vec![Provider::parse("https://example.org/custom".into(),&serde_json::json!({"name":"Cinema stream","version":"1.2","types":["movie","series"],"resources":["stream"],"description":"Sample provider with a longer description to test wrapping in smaller windows."})).unwrap()];
    let ctx = Context::default();
    ctx.style_mut(crate::design::theme);
    for width in [360., 432., 540., 720., 920., 1120., 1800.] {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 850.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    manager.toolbar(ui, rows.len(), false);
                    manager.list(ui, &mut rows, &mut art);
                    assert!(
                        ui.min_rect().right() <= width + 1.,
                        "{width} {:?}",
                        ui.min_rect()
                    );
                });
            },
        );
    }
    manager.query = "CINEMA".into();
    assert!(manager.matches(&rows[0]));
    manager.kind = 3;
    assert!(!manager.matches(&rows[0]));
    manager.kind = 4;
    assert!(manager.matches(&rows[0]));
    manager.status = 2;
    assert!(!manager.matches(&rows[0]));
}
