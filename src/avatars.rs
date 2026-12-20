use eframe::egui::*;
use std::io::{Cursor, Read};

pub const NAMES: [&str; 8] = [
    "Luna · Cat",
    "Pip · Penguin",
    "Mochi · Bunny",
    "Sprout · Frog",
    "Ember · Fox",
    "Sunny · Bear",
    "Echo · Owl",
    "Orbit · Robot",
];
pub fn color(i: usize) -> Color32 {
    let n = [
        0x7651c4, 0x2474ab, 0x9a468b, 0x22755a, 0xb44339, 0x946819, 0x35458c, 0x13777e,
    ][i % 8];
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn portrait(ui: &Ui, r: Rect, i: usize) {
    let p = ui.painter();
    let s = r.width() / 100.;
    let at = |x, y| r.min + vec2(x * s, y * s);
    let dot = |x, y, a, c| {
        p.circle_filled(at(x, y), a * s, c);
    };
    let tri = |a, b, c, col| {
        p.add(Shape::convex_polygon(vec![a, b, c], col, Stroke::NONE));
    };
    let ink = Color32::from_rgb(32, 25, 56);
    let milk = Color32::from_rgb(255, 244, 222);
    let rose = Color32::from_rgb(255, 148, 157);
    let gold = Color32::from_rgb(255, 189, 66);
    let fur = [
        Color32::from_rgb(194, 166, 255),
        ink,
        milk,
        Color32::from_rgb(149, 229, 137),
        Color32::from_rgb(255, 133, 45),
        gold,
        Color32::from_rgb(139, 164, 255),
        Color32::from_rgb(159, 246, 234),
    ][i];
    p.rect_filled(r, (18. * s) as u8, color(i));
    dot(50., 50., 44., Color32::from_white_alpha(22));
    for x in [29., 71.] {
        match i {
            0 | 4 | 6 => {
                let t = at(if x < 50. { 16. } else { 84. }, 15.);
                tri(t, at(x - 13., 49.), at(x + 13., 49.), fur);
                tri(
                    t + vec2(if x < 50. { 6. } else { -6. }, 10.) * s,
                    at(x - 7., 45.),
                    at(x + 7., 45.),
                    rose,
                );
            }
            2 => {
                for (w, c) in [(15., fur), (6., rose)] {
                    p.rect_filled(
                        Rect::from_center_size(
                            at(x, 30.),
                            vec2(w, if w > 10. { 42. } else { 28. }) * s,
                        ),
                        (w * s) as u8,
                        c,
                    );
                }
            }
            3 | 5 => {
                dot(x, 32., 15., fur);
                dot(x, 32., 9., if i == 3 { milk } else { rose });
            }
            7 => dot(if x < 50. { 13. } else { 87. }, 56., 8., gold),
            _ => {}
        }
    }
    if i == 7 {
        p.line_segment([at(50., 18.), at(50., 33.)], (4. * s, milk));
        dot(50., 16., 6., gold);
        p.rect_filled(
            Rect::from_center_size(at(50., 56.), vec2(72., 54.) * s),
            (15. * s) as u8,
            fur,
        );
        p.rect_filled(
            Rect::from_center_size(at(50., 54.), vec2(58., 31.) * s),
            (10. * s) as u8,
            ink,
        );
    } else {
        dot(50., 56., 34., fur);
    }
    if i == 5 {
        dot(50., 69., 13., milk);
    }
    for x in [35., 65.] {
        if matches!(i, 1 | 4 | 6) {
            dot(
                x,
                if i == 4 { 65. } else { 56. },
                if i == 1 { 18. } else { 15. },
                milk,
            );
        }
        let y = if i == 3 { 33. } else { 53. };
        dot(
            x,
            y,
            if i == 6 { 8. } else { 5. },
            if i == 7 { fur } else { ink },
        );
        dot(x - 1., y - 1., 1.6, Color32::WHITE);
        if i != 7 {
            dot(if x < 50. { 27. } else { 73. }, 63., 4., rose);
        }
    }
    match i {
        1 | 6 => tri(at(42., 62.), at(58., 62.), at(50., 72.), gold),
        3 => {
            p.add(Shape::line(
                vec![at(36., 57.), at(43., 63.), at(57., 63.), at(64., 57.)],
                (3. * s, ink),
            ));
        }
        7 => {}
        _ => {
            dot(50., 65., 4., if i == 2 { rose } else { ink });
            p.add(Shape::line(
                vec![at(43., 71.), at(50., 74.), at(57., 71.)],
                (2. * s, ink),
            ));
        }
    }
}

fn decode(data: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    Some(img)
}
fn crop(data: &[u8]) -> Option<Vec<u8>> {
    let img = decode(data)?;
    let side = img.width().min(img.height());
    let img = img
        .crop_imm(
            (img.width() - side) / 2,
            (img.height() - side) / 2,
            side,
            side,
        )
        .thumbnail_exact(192, 192);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Photo {
    bytes: Vec<u8>,
    #[serde(skip)]
    texture: std::cell::OnceCell<Option<TextureHandle>>,
    #[serde(skip)]
    error: bool,
}
impl Photo {
    pub fn paint(&self, ui: &Ui, r: Rect, i: usize) {
        if !self.bytes.is_empty()
            && let Some(t) = self.texture.get_or_init(|| {
                let img = decode(&self.bytes)?.into_rgba8();
                if img.dimensions() != (192, 192) {
                    return None;
                }
                Some(ui.ctx().load_texture(
                    "profile",
                    ColorImage::from_rgba_unmultiplied([192, 192], &img),
                    TextureOptions::LINEAR,
                ))
            })
        {
            Image::new(t)
                .corner_radius((r.width() * 0.18) as u8)
                .paint_at(ui, r);
        } else {
            portrait(ui, r, i % 8);
        }
    }
    pub fn choose(&mut self, ui: &mut Ui, index: &mut usize) {
        let side = ((ui.available_width() - 56.) / 8.).clamp(38., 60.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            for (i, name) in NAMES.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
                let selected = self.bytes.is_empty() && *index == i;
                res.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, *name));
                let res = res
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(*name);
                portrait(ui, r.shrink(3.), i);
                if selected || res.hovered() || res.has_focus() {
                    ui.painter().rect_stroke(
                        r,
                        11.,
                        (
                            2.,
                            if selected {
                                Color32::WHITE
                            } else {
                                ui.visuals().hyperlink_color
                            },
                        ),
                        StrokeKind::Inside,
                    );
                }
                if res.clicked() {
                    *index = i;
                    *self = Self::default();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if !self.bytes.is_empty() {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(46.), Sense::hover());
                self.paint(ui, r, *index);
            }
            if ui
                .button(if self.bytes.is_empty() {
                    "Upload photo"
                } else {
                    "Change photo"
                })
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Profile image", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
            {
                let mut b = Vec::new();
                let limit = 16 << 20;
                let result = std::fs::File::open(path)
                    .ok()
                    .and_then(|f| f.take(limit + 1).read_to_end(&mut b).ok())
                    .filter(|&n| n <= limit as usize)
                    .and_then(|_| crop(&b));
                if let Some(bytes) = result {
                    *self = Self {
                        bytes,
                        ..Default::default()
                    };
                } else {
                    self.error = true;
                }
            }
            if !self.bytes.is_empty() && ui.button("Remove photo").clicked() {
                *self = Self::default();
            }
        });
        if self.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Cannot open image. Try a smaller PNG, JPEG or WebP (up to 16 MB).",
            );
        }
    }
}

#[test]
fn photo_round_trip() {
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(400, 200)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    let photo = Photo {
        bytes: crop(buf.get_ref()).unwrap(),
        ..Default::default()
    };
    let saved: Photo = serde_json::from_str(&serde_json::to_string(&photo).unwrap()).unwrap();
    assert_eq!(
        decode(&saved.bytes).unwrap().into_rgba8().dimensions(),
        (192, 192)
    );
    assert!(crop(b"corrupt").is_none());
}
