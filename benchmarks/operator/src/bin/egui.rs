use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Rect, TextureHandle, TextureOptions, pos2, vec2,
};
use ekkya_operator_bench::*;
struct Operator {
    scene: Scene,
    images: Vec<TextureHandle>,
    preview: Option<TextureHandle>,
}
fn pixels(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}
impl eframe::App for Operator {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let (selected, new, position_px) =
            self.scene.tick(ui.available_width(), ui.available_height());
        if let Some(image) = new {
            if let Some(t) = &mut self.preview {
                t.set(pixels(&image), TextureOptions::LINEAR);
            } else {
                self.preview = Some(ui.ctx().load_texture(
                    "video",
                    pixels(&image),
                    TextureOptions::LINEAR,
                ));
            }
        }
        let p = ui.painter();
        let area = |x, y, w, h| Rect::from_min_size(pos2(x, y), vec2(w, h));
        let fill = |x, y, w, h, c: u32| {
            p.rect_filled(
                area(x, y, w, h),
                0.,
                Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8),
            );
        };
        let text = |x, y, name: &str| {
            p.text(
                pos2(x, y),
                Align2::LEFT_TOP,
                name,
                FontId::proportional(13.),
                Color32::WHITE,
            );
        };
        let image = |x, y, width, height, t: &TextureHandle| {
            p.image(
                t.id(),
                area(x, y, width, height),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            )
        };
        fill(0., 0., W, H, 0x202020);
        fill(0., 0., W, 60., 0x414141);
        for (i, name) in LABELS.iter().enumerate() {
            text(20. + i as f32 * 150., 20., name);
        }
        fill(0., 60., 180., 820., 0x333333);
        fill(1020., 60., 480., 820., 0x323232);
        for i in 0..CARDS {
            let title = caption(i);
            let bg = if selected == i { 0x2b73ce } else { 0x493b65 };
            fill(
                0.,
                81. + i as f32 * 26.,
                180.,
                24.,
                if selected == i { bg } else { 0x333333 },
            );
            text(10., 85. + i as f32 * 26., &title);
            let (x, y) = position(i);
            image(x, y, 192., 108., &self.images[i % 6]);
            fill(x, y + 108., 192., 22., bg);
            text(x + 6., y + 111., &title);
        }
        fill(1036., 84., 448., 252., 0);
        if let Some(t) = &self.preview {
            image(1036., 84., 448., 252., t);
        }
        text(1036., 351., &caption(selected));
        fill(1036., 340., position_px, 3., 0x5146e6);
        if fast() {
            ui.ctx().request_repaint();
        } else {
            ui.ctx().request_repaint_after(period());
        }
    }
}
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([W, H])
            .with_decorations(false)
            .with_resizable(false),
        renderer: eframe::Renderer::Wgpu,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Ekkya bench",
        options,
        Box::new(|cc| {
            let images = assets()
                .into_iter()
                .enumerate()
                .map(|(i, img)| {
                    cc.egui_ctx.load_texture(
                        format!("poster-{i}"),
                        pixels(&img),
                        TextureOptions::LINEAR,
                    )
                })
                .collect();
            Ok(Box::new(Operator {
                scene: Scene::start(),
                images,
                preview: None,
            }))
        }),
    )
}
