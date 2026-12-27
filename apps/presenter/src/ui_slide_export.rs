//! A single exporter serves the File menu and library context menu. A run writes
//! into a new directory; an error removes only the unpublished staging directory.
use super::*;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(super) struct ExportDraft {
    pub target: String,
    stem: String,
    directory: PathBuf,
    transparent: bool,
    media: bool,
    error: Option<String>,
}
#[derive(Default)]
pub(crate) struct SlideExport {
    draft: Option<ExportDraft>,
    job: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}
impl SlideExport {
    pub fn active(&self) -> bool {
        self.draft.is_some()
    }
}
fn clean_stem(name: &str) -> String {
    let safe = name
        .chars()
        .filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c))
        .take(48)
        .collect::<String>();
    let safe = safe.trim_matches(['.', ' ']);
    if safe.is_empty() {
        "Slides".into()
    } else {
        safe.into()
    }
}
fn render_slide(
    renderer: &mut Renderer,
    s: &Slide,
    width: u32,
    height: u32,
    transparent: bool,
    include: bool,
) -> anyhow::Result<RgbaImage> {
    anyhow::ensure!(
        width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 16_777_216,
        "Invalid slide dimensions"
    );
    let mut out = RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([0, 0, 0, if transparent { 0 } else { 255 }]),
    );
    let mut foreground = None;
    if let Some(m) = s
        .media
        .as_ref()
        .filter(|m| include && m.kind != MediaKind::Audio)
    {
        let original = if m.kind == MediaKind::Video {
            DynamicImage::ImageRgba8(crate::thumbnails::still(
                Path::new(&m.path),
                true,
                m.presentation.in_ms,
            )?)
        } else {
            let mut decoder = image::ImageReader::open(&m.path)?.with_guessed_format()?;
            let mut limits = image::Limits::default();
            limits.max_image_height = Some(16384);
            limits.max_image_width = Some(16384);
            limits.max_alloc = Some(128 * 1024 * 1024);
            decoder.limits(limits);
            decoder.decode()?
        };
        let frame = original.into_rgba8();
        if m.presentation.foreground {
            foreground = Some((frame, m.presentation));
        } else {
            crate::media_surface::overlay(&mut out, &frame, m.presentation);
        }
    }
    let mut s = s.clone();
    if transparent {
        s.background = [0; 4];
    }
    let pixels = renderer.export_slide(&s, width, height)?;
    image::imageops::overlay(&mut out, &pixels, 0, 0);
    if let Some((frame, settings)) = foreground {
        crate::media_surface::overlay(&mut out, &frame, settings);
    }
    Ok(out)
}
pub(super) fn print_image(
    renderer: &mut Renderer,
    s: &Slide,
    width: u32,
    height: u32,
) -> anyhow::Result<RgbaImage> {
    render_slide(
        renderer,
        s,
        width,
        height,
        false,
        s.media.as_ref().is_some_and(|m| m.kind == MediaKind::Image),
    )
}
fn export(doc: &Presentation, job: &ExportDraft, fonts: WorkspaceFonts) -> anyhow::Result<PathBuf> {
    let name = clean_stem(&job.stem);
    anyhow::ensure!(
        !doc.slides.is_empty() && job.directory.is_dir(),
        "Choose a local folder and a nonempty presentation"
    );
    let dir = tempfile::Builder::new()
        .prefix(&format!("{name}-"))
        .tempdir_in(&job.directory)?;
    let mut renderer = Renderer::default();
    renderer.set_workspace_fonts(fonts);
    for (i, s) in doc.slides.iter().enumerate() {
        let frame = render_slide(
            &mut renderer,
            s,
            s.width.round() as u32,
            s.height.round() as u32,
            job.transparent,
            job.media,
        )?;
        let (image, format, ext) = if job.transparent {
            (DynamicImage::ImageRgba8(frame), ImageFormat::Png, "png")
        } else {
            (
                DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(frame).into_rgb8()),
                ImageFormat::Jpeg,
                "jpg",
            )
        };
        let file =
            std::fs::File::create_new(dir.path().join(format!("{name}-{:03}.{ext}", i + 1)))?;
        let mut writer = std::io::BufWriter::new(file);
        image.write_to(&mut writer, format)?;
        writer.flush()?;
    }
    Ok(dir.keep())
}
impl App {
    pub(crate) fn start_export_images(&mut self) {
        if self.ui_state.export_images.job.is_some() {
            return;
        }
        let Some(p) = self.selected() else {
            return;
        };
        let directory = directories::UserDirs::new()
            .map(|d| {
                d.picture_dir()
                    .filter(|p| p.is_dir())
                    .unwrap_or(d.home_dir())
                    .to_owned()
            })
            .unwrap_or_else(|| self.data_dir.clone());
        self.ui_state.export_images.draft = Some(ExportDraft {
            target: p.id.clone(),
            stem: clean_stem(&p.name),
            directory,
            media: false,
            transparent: false,
            error: None,
        });
    }
    pub(super) fn export_images_dialog(&mut self, ctx: &egui::Context) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        if let Some(rx) = self.ui_state.export_images.job.as_ref() {
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err(tr("Image export stopped", "Экспорт прерван").into())),
            };
            if let Some(r) = result {
                self.ui_state.export_images.job = None;
                match r {
                    Ok(path) => self.notify(
                        format!("{}  {}", tr("Saved", "Сохранено"), path.display()),
                        false,
                    ),
                    Err(e) => self.notify(e, true),
                }
            }
        }
        let Some(mut d) = self.ui_state.export_images.draft.take() else {
            return;
        };
        let mut ok = false;
        let mut cancel = false;
        let res = egui::Modal::new(egui::Id::new("desktop-image-export"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(HEADER)
                    .corner_radius(7.)
                    .inner_margin(12),
            )
            .show(ctx, |ui| {
                ui.set_width(314.);
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Button, egui::FontId::proportional(12.));
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(12.));
                ui.spacing_mut().item_spacing = Vec2::new(6., 7.);
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(108);
                ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(tr(
                            "Export slide images",
                            "Экспорт изображений слайдов",
                        ))
                        .size(13.),
                    )
                });
                ui.separator();
                egui::Grid::new("image-export-fields")
                    .num_columns(2)
                    .min_col_width(68.)
                    .spacing([5., 7.])
                    .show(ui, |ui| {
                        ui.label(tr("Name", "Имя файла"));
                        ui.add_sized(
                            [232., 22.],
                            egui::TextEdit::singleline(&mut d.stem).char_limit(48),
                        );
                        ui.end_row();
                        ui.label(tr("Save to", "Каталог"));
                        ui.horizontal(|ui| {
                            let title = d
                                .directory
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy();
                            ui.add_sized([187., 22.], egui::Label::new(&*title).truncate())
                                .on_hover_text(d.directory.display().to_string());
                            if ui.add_sized([34., 22.], egui::Button::new("…")).clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .set_directory(&d.directory)
                                    .pick_folder()
                            {
                                d.directory = path;
                            }
                        });
                        ui.end_row();
                        ui.label(tr("Format", "Формат"));
                        let jpg = tr("JPEG with background", "JPEG с фоном");
                        let png = tr("PNG with transparency", "PNG с прозрачностью");
                        egui::ComboBox::from_id_salt("export-kind")
                            .selected_text(if d.transparent { png } else { jpg })
                            .width(232.)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut d.transparent, false, jpg);
                                ui.selectable_value(&mut d.transparent, true, png);
                            });
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut d.media, tr("Include media", "Включить мультимедиа"))
                            .on_hover_text(tr(
                                "Use the first video frame",
                                "Для видео берётся первый кадр",
                            ));
                        ui.end_row();
                    });
                if let Some(e) = &d.error {
                    ui.colored_label(Color32::LIGHT_RED, e);
                }
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ok = ui
                        .add_enabled(
                            !d.stem.trim().is_empty() && d.directory.is_dir(),
                            egui::Button::new(tr("Export", "Экспортировать"))
                                .min_size(Vec2::new(115., 22.))
                                .stroke(Stroke::new(1., BLUE)),
                        )
                        .clicked();
                    cancel = ui
                        .add_sized([98., 22.], egui::Button::new(tr("Cancel", "Отмена")))
                        .clicked();
                });
            });
        if cancel || res.should_close() {
            return;
        }
        if ok {
            let Some(p) = self
                .workspace
                .presentations
                .iter()
                .find(|p| p.id == d.target)
                .cloned()
            else {
                return;
            };
            let (tx, rx) = mpsc::channel();
            self.ui_state.export_images.job = Some(rx);
            self.notify(
                tr("Exporting images…", "Экспорт изображений…").into(),
                false,
            );
            let fonts = self.renderer.workspace_fonts();
            std::thread::spawn(move || {
                let _ = tx.send(export(&p, &d, fonts).map_err(|e| e.to_string()));
            });
        } else {
            self.ui_state.export_images.draft = Some(d);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_png_jpeg_and_existing_exports_are_isolated() {
        let d = tempfile::tempdir().unwrap();
        let mut p = Workspace::demo().presentations.remove(0);
        p.slides = vec![Slide::text("A", "", "")];
        p.slides[0].background = [12, 140, 255, 255];
        p.slides[0].width = 320.;
        p.slides[0].height = 180.;
        let mut job = ExportDraft {
            target: p.id.clone(),
            stem: "../sample".into(),
            directory: d.path().to_owned(),
            media: false,
            transparent: true,
            error: None,
        };
        let a = export(&p, &job, Default::default()).unwrap();
        assert!(a.starts_with(d.path()));
        assert_eq!(
            image::open(a.join("sample-001.png"))
                .unwrap()
                .to_rgba8()
                .get_pixel(5, 5)
                .0[3],
            0
        );
        job.transparent = false;
        let b = export(&p, &job, Default::default()).unwrap();
        assert_ne!(a, b);
        assert!(
            image::open(b.join("sample-001.jpg"))
                .unwrap()
                .to_rgb8()
                .get_pixel(50, 20)
                .0[2]
                > 240
        );
        p.slides[0].media = Some(MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: String::new(),
            kind: MediaKind::Image,
            path: "missing-file".into(),
            muted: false,
            looping: false,
        });
        job.media = true;
        assert!(export(&p, &job, Default::default()).is_err());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }
}
