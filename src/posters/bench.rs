use super::*;
#[test]

fn scrolling_artwork() {
    let ctx = egui::Context::default();
    ctx.style_mut(crate::design::theme);
    let mut art = Posters::default();
    let rows:Vec<_>=(0..160).map(|i|serde_json::json!({"id":format!("tt{i}"),"name":"Sample title","background":format!("fixture{i}")})).collect();
    let mut frames = vec![];
    let mut uploads = 0;
    let mut biggest = 0;
    let image = ColorImage::new([384, 216], egui::Color32::LIGHT_BLUE);
    art.cache_mb = 64;
    for frame in 0..80 {
        for i in 0..2 {
            let (tx, rx) = mpsc::channel();
            tx.send(Some(Artwork::prepare(image.clone()))).unwrap();
            art.pending.insert(
                format!("fixture{}", frame * 2 + i),
                (rx, std::sync::Arc::new(())),
            );
        }
        let t = Instant::now();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1920., 1000.),
                )),
                ..Default::default()
            },
            |ctx| {
                art.scrolling = true;
                art.poll(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .vertical_scroll_offset(frame as f32 * 45.)
                        .show(ui, |ui| {
                            for (index, chunk) in rows.chunks(8).enumerate() {
                                crate::design::rail(
                                    ui,
                                    &mut art,
                                    &format!("Category {index}"),
                                    &chunk.iter().collect::<Vec<_>>(),
                                    &mut None,
                                );
                            }
                        });
                });
            },
        );
        let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
        frames.push(t.elapsed());
        let bytes: usize = output
            .textures_delta
            .set
            .iter()
            .filter(|(id, _)| *id != egui::TextureId::default())
            .map(|(_, tex)| tex.image.width() * tex.image.height() * 4)
            .sum();
        uploads += bytes;
        biggest = biggest.max(bytes);
    }
    frames.sort();
    assert!(biggest <= 384 * 216 * 4);
    let scrolling_bytes = uploads;
    while !art.pending.is_empty() {
        let out = ctx.run(Default::default(), |ctx| {
            art.scrolling = false;
            art.poll(ctx);
        });
        uploads += out
            .textures_delta
            .set
            .iter()
            .filter(|(id, _)| *id != egui::TextureId::default())
            .map(|(_, tex)| tex.image.width() * tex.image.height() * 4)
            .sum::<usize>();
    }
    assert_eq!(art.cache.len(), 160);
    eprintln!(
        "CPU median {:?}, p95 {:?}, peak upload {biggest}, scrolling {scrolling_bytes}, total {uploads}",
        frames[40], frames[75]
    );
}
