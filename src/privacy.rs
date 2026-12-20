use super::*;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub personal: bool,
    pub insights: bool,
    pub double: bool,
    pub mood: usize,
    #[serde(skip)]
    pub offset: usize,
    #[serde(skip)]
    pending: [bool; 3],
    approved: [bool; 3],
}

pub fn consent(
    ui: &mut egui::Ui,
    name: &str,
    explanation: &str,
    on: &mut bool,
    pending: &mut bool,
    approved: &mut bool,
) -> bool {
    let before = *on;
    ui.push_id(name, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 34.;
            let mut requested=*on;
            if crate::player::panel::switch(ui,name,&mut requested) {
                if !requested || *approved { *on=requested; *pending=false; }
                else { *pending=true; }
            }
            if *approved && ui.push_id("revoke", |ui| ui.link("Forget approval"))
                .inner.on_hover_text("Turn off and ask again next time").clicked()
            {
                *on = false;
                *approved = false;
                *pending = false;
            }
        });
        ui.weak(explanation);
        if *pending && !*on {
            let modal = egui::Modal::new(ui.id().with("approval")).show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().screen_rect().width() - 70.).clamp(200., 450.));
                ui.spacing_mut().item_spacing.y = 12.;
                ui.colored_label(ui.visuals().hyperlink_color, RichText::new("CIELATA    /    PERMISSIONS").strong());
                ui.heading(format!("Allow {name}?"));
                ui.add(egui::Label::new(RichText::new(explanation).line_height(Some(22.))).wrap());
                ui.separator();
                ui.label("This is optional. Turning it off stops future use. Choose Forget approval to require a new review.");
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::new("I agree  ·  Turn on").min_size(egui::vec2(164.,38.)).fill(ui.visuals().selection.bg_fill)).clicked() {
                        *approved = true;
                        *on = true;
                        *pending = false;
                    }
                    if ui.add_sized([100.,38.],egui::Button::new("Cancel")).clicked() {
                        *pending = false;
                    }
                });
            });
            if modal.should_close() {
                *pending = false;
            }
        }
    });
    before != *on
}
impl Choices {
    pub fn page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Privacy & permissions");
        ui.horizontal_wrapped(|ui| {
            let active = [self.personal, self.double, self.insights]
                .into_iter()
                .filter(|x| *x)
                .count();
            ui.colored_label(
                ui.visuals().hyperlink_color,
                RichText::new(format!("{active} of 3 local features on")).strong(),
            );
            ui.weak("Only for this profile   ·   Your library stays intact");
            if active > 0 && ui.button("Turn off all three").clicked() {
                self.personal = false;
                self.double = false;
                self.insights = false;
                self.mood = 0;
                self.offset = 0;
                self.pending = [false; 3];
            }
        });
        title::section(ui, "Discovery", |ui| {
            if consent(
                ui,
                "Personalized picks",
                "Rank recommendations and featured banners locally using saved titles, follows, hidden suggestions, ratings, interests, region and history. Without permission, recommendations use catalog ratings.",
                &mut self.personal,
                &mut self.pending[0],
                &mut self.approved[0],
            ) && !self.personal
            {
                self.mood = 0;
            }
            ui.separator();
            consent(
                ui,
                "Double Feature",
                "Use your watched titles and playback progress locally to pair two fresh picks from the Home catalog by genre. No automatic playback.",
                &mut self.double,
                &mut self.pending[1],
                &mut self.approved[1],
            );
            ui.separator();
            consent(
                ui,
                "Cielata Insights",
                "Summarize playback times, completed titles and dates on this device. Sharing a recap requires a separate action.",
                &mut self.insights,
                &mut self.pending[2],
                &mut self.approved[2],
            );
        });
        title::section(ui, "Sharing", |ui| {
            ui.strong("Across devices");
            ui.label("Open Account and use Library sync to share your library between devices.");
            ui.strong("On this device");
            ui.label(
                "Open Preferences and find Remember source preferences under Playback extras.",
            );
            ui.weak("Turning off a feature stops future use. It does not erase existing copies or requests already sent.");
        });
        link(ui);
    }
}
fn reader_id() -> egui::Id {
    egui::Id::new("legal_reader")
}
pub fn open(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(reader_id(), 0usize));
    ctx.request_repaint();
}
pub fn link(ui: &mut egui::Ui) {
    if ui.link("Terms, privacy and community guidelines").clicked() {
        open(ui.ctx());
    }
}
pub fn reader(ctx: &egui::Context) -> bool {
    use crate::television::FollowFocus;
    let Some(mut tab) = ctx.data(|d| d.get_temp::<usize>(reader_id())) else {
        return false;
    };
    let docs = [
        ("Terms of use", include_str!("../TERMS.txt")),
        ("Privacy", include_str!("../PRIVACY.txt")),
        ("Community & copyright", include_str!("../COMMUNITY.txt")),
        ("Credits", include_str!("../CREDITS.txt")),
    ];
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    egui::CentralPanel::default().show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            ui.set_width(ui.available_width().min(860.));
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                close |= ui.add(controls::action("Back")).clicked();
                ui.heading("Legal & safety");
                if ui.button("Copy document").clicked() {
                    ctx.copy_text(docs[tab].1.trim().to_owned());
                }
            });
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                for (i, (label, _)) in docs.iter().enumerate() {
                    ui.selectable_value(&mut tab, i, *label);
                }
            });
            ui.separator();
            let mut scroll = ScrollArea::vertical()
                .id_salt("legal-text")
                .auto_shrink([false, false]);
            let prev = ctx.data(|d| d.get_temp::<usize>(reader_id().with("last")));
            if prev != Some(tab) {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            ctx.data_mut(|d| d.insert_temp(reader_id().with("last"), tab));
            scroll.follow(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(20)
                    .corner_radius(14.)
                    .fill(ui.visuals().window_fill)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            for (i, p) in docs[tab].1.trim().split("\n\n").enumerate() {
                                ui.add_space(6.);
                                if i == 0 {
                                    ui.colored_label(
                                        ui.visuals().hyperlink_color,
                                        RichText::new(p).size(19.).strong(),
                                    );
                                } else if p.len() < 66 {
                                    ui.strong(RichText::new(p).size(18.));
                                } else {
                                    ui.add(
                                        egui::Label::new(RichText::new(p).line_height(Some(23.)))
                                            .wrap()
                                            .selectable(true),
                                    );
                                }
                            }
                            if tab == 3 {
                                ui.hyperlink_to("Visit portfolio", "https://ajmission.dev");
                            }
                        });
                    });
            });
        });
    });
    ctx.data_mut(|d| {
        if close {
            d.remove::<usize>(reader_id());
            d.remove::<usize>(reader_id().with("last"));
        } else {
            d.insert_temp(reader_id(), tab)
        }
    });
    if close {
        ctx.request_repaint();
    }
    true
}

pub const MOODS: [(&str, &str); 5] = [
    ("All moods", ""),
    ("Light", "Comedy,Family"),
    ("Thrilling", "Thriller,Action"),
    ("Curious", "Documentary,Mystery"),
    ("Escapist", "Fantasy,Adventure"),
];
impl Choices {
    pub fn key(&self) -> (bool, bool, usize, usize) {
        (
            self.personal,
            self.double,
            if self.personal { self.mood } else { 0 },
            if self.double { self.offset } else { 0 },
        )
    }
    pub fn picker(&mut self, ui: &mut egui::Ui) {
        if self.personal {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().interact_size.y = 36.;
                ui.add_sized(
                    [126., 36.],
                    egui::Label::new(RichText::new("In the mood for").strong()),
                );
                for (i, (label, _)) in MOODS.iter().enumerate() {
                    if ui
                        .add_sized(
                            [94., 36.],
                            egui::Button::new(*label)
                                .selected(self.mood == i)
                                .corner_radius(9.),
                        )
                        .clicked()
                    {
                        self.mood = i;
                    }
                }
            });
            if let Some((_, genres)) = MOODS.get(self.mood)
                && !genres.is_empty()
            {
                ui.weak(format!(
                    "Boosting {} in your recommendations",
                    genres.replace(',', " and ")
                ));
            }
        }
    }
}
pub fn pair(
    rows: &[Value],
    blocked: &std::collections::BTreeSet<String>,
    offset: usize,
) -> Option<[usize; 2]> {
    let mut first = std::collections::HashMap::new();
    let mut pairs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (i, m) in rows.iter().enumerate() {
        let id = field(m, "id");
        if id.is_empty() || blocked.contains(id) || !seen.insert(id) {
            continue;
        }
        for g in m["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|g| !g.is_empty())
        {
            if let Some(j) = first.insert(g, i) {
                pairs.push([j, i]);
                break;
            }
        }
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs[offset % pairs.len()])
    }
}

#[test]
fn approval_is_explicit_reusable_and_revocable() {
    use egui::*;
    let ctx = Context::default();
    let mut enabled = false;
    let mut pending = false;
    let mut approved = false;
    let mut run = |events| {
        let out = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    consent(
                        ui,
                        "Feature",
                        "Test",
                        &mut enabled,
                        &mut pending,
                        &mut approved,
                    );
                });
            },
        );

        (out, enabled, pending)
    };
    for (label, expected) in [
        ("Feature", (false, true)),
        ("Cancel", (false, false)),
        ("Feature", (false, true)),
        ("I agree  ·  Turn on", (true, false)),
        ("Feature", (false, false)),
        ("Feature", (true, false)),
        ("Forget approval", (false, false)),
        ("Feature", (false, true)),
    ] {
        run(vec![]);
        let (out, _, _) = run(vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.),
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing {label} {:?}",
                    out.shapes
                        .iter()
                        .filter_map(|s| if let Shape::Text(t) = &s.shape {
                            Some(t.galley.text())
                        } else {
                            None
                        })
                        .collect::<Vec<_>>()
                )
            });
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(vec![Event::PointerMoved(pos), click(true)]);
        let (_, on, review) = run(vec![click(false)]);
        assert_eq!((on, review), expected, "{label}");
    }
}
#[test]
fn old_settings_have_no_implicit_opt_ins() {
    let p: crate::extras::Extras = serde_json::from_str(r#"{"remember":true}"#).unwrap();
    assert!(!p.remember);
    let c: Choices = serde_json::from_str("{}").unwrap();
    assert!(!c.personal && !c.insights && !c.double);
}

#[test]
fn legal_reader_has_four_documents_and_closes_on_escape() {
    let ctx = egui::Context::default();
    open(&ctx);
    let frame = |events| {
        ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                assert!(reader(ctx));
            },
        )
    };
    let out = frame(vec![]);
    for name in [
        "Terms of use",
        "Privacy",
        "Community & copyright",
        "Credits",
    ] {
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==name)),
            "{name}"
        );
    }
    frame(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(!reader(&ctx));
}
#[test]
fn approvals_persist_without_turning_features_back_on() {
    let mut choices = Choices::default();
    choices.approved[0] = true;
    choices.pending[1] = true;
    let loaded: Choices = serde_json::from_value(serde_json::to_value(choices).unwrap()).unwrap();
    assert!(loaded.approved[0] && !loaded.personal && !loaded.pending[1]);
}
