//! Inspecting or scrubbing a cue never takes it live. An inspector is bound
//! to an asset ID, not a list index (sorting/filtering can happen alongside it).
use super::*;
use crate::ui::toolbar::{menu, popovers};
use crate::{media_monitor::MediaMonitor, media_surface::Surface};
use egui::{Rect as Area, pos2, vec2};
use presenter_media::transport::TransportAction;
use std::sync::{Arc, mpsc};

#[path = "ui_media_audio.rs"]
mod audio;

type Choice<T> = (T, &'static str, &'static str);
pub(super) const SCALES: [Choice<MediaScale>; 4] = [
    (MediaScale::Fit, "Scale to fit", "Масштабировать по размеру"),
    (
        MediaScale::Fill,
        "Scale to fill",
        "Масштабировать с заполнением",
    ),
    (
        MediaScale::Stretch,
        "Stretch to fill",
        "Растянуть с заполнением",
    ),
    (MediaScale::Blur, "Scale + blur", "Масштаб + размытие"),
];
pub(super) const NEXT: [Choice<MediaNext>; 4] = [
    (MediaNext::None, "None", "Нет"),
    (MediaNext::Next, "Next", "Далее"),
    (MediaNext::Random, "Random", "Случайно"),
    (MediaNext::First, "First", "Первое"),
];
const ALIGNMENTS: [Choice<MediaAlignment>; 9] = [
    (MediaAlignment::TopLeft, "Top left", "Левый верхний угол"),
    (MediaAlignment::Top, "Top center", "Верх, по центру"),
    (MediaAlignment::TopRight, "Top right", "Правый верхний угол"),
    (MediaAlignment::Left, "Middle left", "Левый край, середина"),
    (MediaAlignment::Center, "Center", "По центру"),
    (
        MediaAlignment::Right,
        "Middle right",
        "Правый край, середина",
    ),
    (
        MediaAlignment::BottomLeft,
        "Bottom left",
        "Левый нижний угол",
    ),
    (MediaAlignment::Bottom, "Bottom center", "Низ, по центру"),
    (
        MediaAlignment::BottomRight,
        "Bottom right",
        "Правый нижний угол",
    ),
];
const ENDS: [Choice<MediaEnd>; 5] = [
    (
        MediaEnd::Hold,
        "Hold last frame",
        "Удерживать последний кадр",
    ),
    (
        MediaEnd::Black,
        "Black after last frame",
        "Чёрный экран после последнего кадра",
    ),
    (
        MediaEnd::Clear,
        "Clear after last frame",
        "Очистить после последнего кадра",
    ),
    (MediaEnd::FadeBlack, "Fade to black", "Уход в чёрное"),
    (
        MediaEnd::FadeClear,
        "Fade to transparent",
        "Уход в прозрачность",
    ),
];
const PANEL: f32 = 340.;
const SIZE: [f32; 2] = [1066., 443.];
const TEXT: Color32 = Color32::from_gray(223);
const TITLE: Color32 = Color32::from_gray(66);
const INK: Color32 = Color32::from_gray(28);
const LINE: Color32 = Color32::from_gray(71);
const ACTIVE: Color32 = Color32::from_rgb(0, 125, 218);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Info,
    Properties,
    Transition,
    Effects,
    Audio,
    Markers,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect {
    Brightness,
    Contrast,
    Saturation,
    Invert,
}
struct Still {
    size: [u32; 2],
    pixels: Arc<image::RgbaImage>,
}
struct FileChange {
    path: PathBuf,
    managed: bool,
}
impl Drop for FileChange {
    fn drop(&mut self) {
        // The worker makes only uniquely named copies, never overwrites or
        // removes the original. Abandoned jobs must not leave a managed copy.
        if self.managed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
type Photo = mpsc::Receiver<Result<Still, String>>;
type Relink = mpsc::Receiver<Result<FileChange, String>>;

pub(super) struct Inspector {
    pub asset: String,
    // Preserve slide-local overrides, including slides with no matching bin entry.
    slide: Option<(String, String)>,
    tab: Tab,
    source: String,
    still: Option<Still>,
    photo: Option<Photo>,
    relink: Option<Relink>,
    monitor: MediaMonitor,
    surface: Surface,
    error: Option<String>,
    name: String,
    editing_name: bool,
    edits: Option<egui::Id>,
    effect_rows: Vec<Effect>,
    maximized: bool,
    minimized: bool,
    scrub: Option<f64>,
    marker_edit: markers::Edit,
}
impl Inspector {
    fn new(asset: &MediaAsset, tab: Tab) -> Self {
        let mut state = Self {
            asset: asset.id.clone(),
            slide: None,
            tab,
            source: String::new(),
            still: None,
            photo: None,
            relink: None,
            monitor: Default::default(),
            surface: Default::default(),
            error: None,
            name: commands::title(asset).to_owned(),
            editing_name: false,
            edits: None,
            effect_rows: vec![],
            maximized: false,
            minimized: false,
            scrub: None,
            marker_edit: Default::default(),
        };
        state.reflect_effects(asset.presentation.effects);
        state
    }
    fn attached(&self, workspace: &Workspace) -> Option<(usize, usize)> {
        let (doc, slide) = self.slide.as_ref()?;
        let pi = workspace.presentations.iter().position(|p| p.id == *doc)?;
        let si = workspace.presentations[pi]
            .slides
            .iter()
            .position(|s| s.id == *slide && s.media.as_ref().is_some_and(|m| m.id == self.asset))?;
        Some((pi, si))
    }
    fn selected<'a>(&self, workspace: &'a Workspace) -> Option<&'a MediaAsset> {
        if self.slide.is_some() {
            let (pi, si) = self.attached(workspace)?;
            workspace.presentations[pi].slides[si].media.as_ref()
        } else {
            workspace.media.iter().find(|m| m.id == self.asset)
        }
    }
    fn apply(&self, app: &mut App, edited: MediaAsset, checkpoint: bool) {
        if self.slide.is_none() {
            app.apply_media_edit(edited, checkpoint);
        } else if let Some((pi, si)) = self.attached(&app.workspace) {
            if checkpoint {
                app.checkpoint();
            } else {
                app.dirty = true;
            }
            app.workspace.presentations[pi].slides[si].media = Some(edited);
        }
    }
    fn reflect_effects(&mut self, settings: MediaEffects) {
        for effect in [
            Effect::Brightness,
            Effect::Contrast,
            Effect::Saturation,
            Effect::Invert,
        ] {
            let used = match effect {
                Effect::Brightness => settings.brightness != 0,
                Effect::Contrast => settings.contrast != 0,
                Effect::Saturation => settings.saturation != 0,
                Effect::Invert => settings.invert,
            };
            if used && !self.effect_rows.contains(&effect) {
                self.effect_rows.push(effect);
            }
        }
    }
    fn size(&self) -> Option<[u32; 2]> {
        self.still
            .as_ref()
            .map(|p| p.size)
            .or_else(|| self.monitor.size())
    }
    fn update(&mut self, ctx: &egui::Context, asset: &mut MediaAsset, mix: &AudioMix) {
        if self.source != asset.path {
            self.source.clone_from(&asset.path);
            self.still = None;
            self.photo = None;
            self.relink = None;
            self.scrub = None;
            self.error = None;
            self.surface = Surface::default();
            if asset.kind == MediaKind::Image {
                let path = asset.path.clone();
                self.photo = Some(background(ctx, move || {
                    load_still(Path::new(&path)).map_err(|err| err.to_string())
                }));
            }
        }
        self.monitor.update(ctx, asset, mix);
        if let Some(photo) = &self.photo
            && let Some(result) = receive(photo)
        {
            self.photo = None;
            match result {
                Ok(s) => self.still = Some(s),
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(relink) = &self.relink
            && let Some(result) = receive(relink)
        {
            self.relink = None;
            match result {
                Ok(mut changed) => {
                    changed.managed = false;
                    asset.path = changed.path.to_string_lossy().into_owned();
                    asset.presentation.crop = None;
                    asset.presentation.in_ms = 0;
                    asset.presentation.out_ms = None;
                    asset.presentation.poster_ms = None;
                    asset.markers.clear();
                    ctx.request_repaint();
                }
                Err(e) => self.error = Some(e),
            }
        }
        if !self.editing_name {
            self.name = commands::title(asset).to_owned();
        }
        self.reflect_effects(asset.presentation.effects);
    }
}

fn background<T: Send + 'static>(
    ctx: &egui::Context,
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> mpsc::Receiver<Result<T, String>> {
    let (tx, rx) = mpsc::sync_channel(1);
    let ctx = ctx.clone();
    let view = ctx.viewport_id();
    let _ = std::thread::Builder::new()
        .name("media-inspector-io".into())
        .spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint_of(view);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    rx
}
fn receive<T>(rx: &mpsc::Receiver<Result<T, String>>) -> Option<Result<T, String>> {
    match rx.try_recv() {
        Ok(v) => Some(v),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err("I/O".into())),
    }
}
fn load_still(path: &Path) -> anyhow::Result<Still> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?;
    let size = [image.width(), image.height()];
    let display = if image.width() > 1920 || image.height() > 1080 {
        image.thumbnail(1920, 1080)
    } else {
        image
    };
    Ok(Still {
        size,
        pixels: Arc::new(display.into_rgba8()),
    })
}

pub(super) fn text(ru: bool, en: &'static str, rus: &'static str) -> &'static str {
    if ru { rus } else { en }
}
fn caption(ui: &Ui, rect: Area, label: &str) {
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(12.),
            TEXT,
        );
}
fn at(rect: Area, x: f32, y: f32, w: f32, h: f32) -> Area {
    Area::from_min_size(rect.min + vec2(x, y), vec2(w, h))
}
fn label_row(ui: &mut Ui, label: &str, height: f32, draw: impl FnOnce(&mut Ui)) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let left = (r.width() - 191.).max(74.);
    let title = at(r, 0., 0., left - 9., height);
    if !label.is_empty() {
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(12.), TEXT);
        if galley.size().x > title.width() {
            ui.place(
                title,
                egui::Label::new(RichText::new(label).size(11.5)).truncate(),
            )
            .on_hover_text(label);
        } else {
            caption(ui, title, label);
        }
    }
    let dest = Area::from_min_max(r.min + vec2(left, 0.), r.max);
    let mut region = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(label)
            .max_rect(dest)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    region.set_clip_rect(ui.clip_rect().intersect(dest));
    draw(&mut region);
}
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    choices: &[Choice<T>],
    ru: bool,
) {
    label_row(ui, label, 23., |ui| {
        let selected = choices
            .iter()
            .find(|v| v.0 == *value)
            .map(|v| text(ru, v.1, v.2))
            .unwrap_or_default();
        let width = ui.available_width();
        let (field, hit) = ui.allocate_exact_size(vec2(width, 21.), Sense::click());
        ui.painter().rect_filled(
            field,
            0.,
            if hit.hovered() {
                Color32::from_gray(122)
            } else {
                Color32::from_gray(109)
            },
        );
        let text_rect = Area::from_min_max(field.min + vec2(5., 0.), field.max - vec2(20., 0.));
        let mut job = egui::text::LayoutJob::simple_singleline(
            selected.to_owned(),
            FontId::proportional(12.),
            TEXT,
        );
        job.wrap.max_width = text_rect.width();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            text_rect.left_center() - vec2(0., galley.size().y * 0.5),
            galley,
            TEXT,
        );
        let center = field.right_center() - vec2(10., 0.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                center - vec2(5., 2.),
                center + vec2(5., -2.),
                center + vec2(0., 3.),
            ],
            TEXT,
            Stroke::NONE,
        ));
        let hit = hit.on_hover_text(selected);
        let popup_width = choices
            .iter()
            .map(|row| {
                ui.painter()
                    .layout_no_wrap(
                        text(ru, row.1, row.2).into(),
                        FontId::proportional(12.),
                        TEXT,
                    )
                    .size()
                    .x
                    + 16.
            })
            .fold(width, f32::max)
            .min(311.);
        egui::Popup::menu(&hit)
            .width(popup_width - 2.)
            .gap(0.)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(42))
                    .stroke(Stroke::new(1., Color32::from_gray(88))),
            )
            .show(|ui| {
                ui.set_width(popup_width - 2.);
                ui.spacing_mut().item_spacing.y = 0.;
                for (item, en, rus) in choices {
                    let (r, hit) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 21.), Sense::click());
                    if hit.hovered() || *value == *item {
                        ui.painter().rect_filled(
                            r,
                            0.,
                            if hit.hovered() {
                                Color32::from_rgb(58, 112, 174)
                            } else {
                                Color32::from_rgb(39, 82, 136)
                            },
                        );
                    }
                    ui.painter().text(
                        r.left_center() + vec2(5., 0.),
                        Align2::LEFT_CENTER,
                        text(ru, en, rus),
                        FontId::proportional(12.),
                        TEXT,
                    );
                    if hit.clicked() {
                        *value = *item;
                        ui.close();
                    }
                }
            });
    });
}
fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    ui.push_id(label, |ui| {
        label_row(ui, "", 16., |ui| {
            let (area, hit) =
                ui.allocate_exact_size(vec2(ui.available_width(), 16.), Sense::click());
            let hit = hit.on_hover_text(label);
            if hit.clicked() {
                *value = !*value;
            }
            hit.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    ui.is_enabled(),
                    *value,
                    label,
                )
            });
            let mark = Area::from_center_size(area.left_center() + vec2(7., 0.), Vec2::splat(13.));
            ui.painter().rect_filled(
                mark,
                0.,
                if *value {
                    Color32::from_rgb(40, 80, 130)
                } else {
                    Color32::from_gray(32)
                },
            );
            ui.painter().rect_stroke(
                mark,
                0.,
                Stroke::new(
                    1.,
                    if hit.hovered() {
                        ACTIVE
                    } else {
                        Color32::from_gray(81)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            let c = mark.center();
            if *value {
                ui.painter().add(egui::Shape::line(
                    vec![c + vec2(-4., 0.), c + vec2(-1., 3.), c + vec2(4., -3.)],
                    Stroke::new(1.4, TEXT),
                ));
            }
            ui.painter().text(
                area.left_center() + vec2(19., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(12.),
                TEXT,
            );
        })
    });
}
pub(super) fn timecode(ms: u32) -> String {
    let frames = (u64::from(ms) * 30 + 500) / 1000;
    format!(
        "{:02}:{:02}:{:02};{:02}",
        frames / 108000,
        frames / 1800 % 60,
        frames / 30 % 60,
        frames % 30
    )
}
pub(super) fn parse_timecode(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let (time, frames) = match s.split_once(';') {
        Some((t, f)) => (t, f.parse::<u32>().ok()?),
        None => (s.as_str(), 0),
    };
    if frames >= 30 {
        return None;
    }
    let mut it = time.rsplit(':');
    let sec = it.next()?.parse::<f64>().ok()?;
    let min = it.next().map(str::parse::<u32>).transpose().ok()?;
    let hour = it.next().map(str::parse::<u32>).transpose().ok()?;
    if it.next().is_some()
        || !sec.is_finite()
        || sec < 0.
        || (min.is_some() && sec >= 60.)
        || (hour.is_some() && min? >= 60)
    {
        return None;
    }
    let total = 3600. * f64::from(hour.unwrap_or_default())
        + 60. * f64::from(min.unwrap_or_default())
        + sec
        + f64::from(frames) / 30.;
    (total <= 86400.).then_some((total * 1000.).round())
}
fn time_row(ui: &mut Ui, label: &str, ms: &mut u32) {
    label_row(ui, label, 23., |ui| {
        let id = ui.id().with("timecode");
        let draft_id = id.with("draft");
        let mut draft = ui
            .data(|d| d.get_temp::<String>(draft_id))
            .unwrap_or_else(|| timecode(*ms));
        let bad = parse_timecode(&draft).is_none();
        let edit = ui.add_sized(
            [ui.available_width(), 22.],
            egui::TextEdit::singleline(&mut draft)
                .id(id)
                .horizontal_align(Align::Max)
                .char_limit(20)
                .font(FontId::proportional(12.))
                .text_color(if bad { Color32::LIGHT_RED } else { TEXT })
                .frame(
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(3, 2))
                        .fill(Color32::from_gray(32))
                        .stroke(Stroke::new(1., Color32::from_gray(69))),
                ),
        );
        if edit.lost_focus() {
            if !ui.input(|i| i.key_pressed(egui::Key::Escape))
                && let Some(n) = parse_timecode(&draft)
                && timecode(*ms) != draft
            {
                *ms = n as u32;
            }
            ui.data_mut(|d| d.remove::<String>(draft_id));
        } else if edit.has_focus() {
            if edit.gained_focus()
                && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
            {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(draft.chars().count()),
                    )));
                state.store(ui.ctx(), id);
            }
            ui.data_mut(|d| d.insert_temp(draft_id, draft));
        }
        edit.on_hover_text("HH:MM:SS;FF · 30 fps");
    });
}
fn properties(
    ui: &mut Ui,
    asset: &mut MediaAsset,
    size: Option<[u32; 2]>,
    monitor: &MediaMonitor,
    ru: bool,
) {
    let tr = |a, b| text(ru, a, b);
    let p = &mut asset.presentation;
    if asset.kind != MediaKind::Audio {
        choice(ui, tr("Scale", "Масштаб"), &mut p.scale, &SCALES, ru);
        choice(
            ui,
            tr("Alignment", "Выравнивание"),
            &mut p.align,
            &ALIGNMENTS,
            ru,
        );
        toggle(
            ui,
            tr("Flip horizontally", "Зеркально по горизонтали"),
            &mut p.flip_x,
        );
        toggle(
            ui,
            tr("Flip vertically", "Зеркально по вертикали"),
            &mut p.flip_y,
        );
        let mut crop = p.crop.is_some();
        toggle(ui, tr("Crop", "Обрезать"), &mut crop);
        if crop {
            let fields = p.crop.get_or_insert_default();
            if let Some([w, h]) = size
                && (fields.source_width == 0 || fields.source_height == 0)
            {
                fields.source_width = w;
                fields.source_height = h;
            }
            let (bounds, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 85.), Sense::hover());
            let middle = bounds.center().x - bounds.left();
            let x = fields.source_width.max(1) - 1;
            let y = fields.source_height.max(1) - 1;
            let (left, top) = (fields.left, fields.top);
            let sides = [
                (
                    middle - 34.,
                    1.,
                    tr("Top", "Сверху"),
                    y.saturating_sub(fields.bottom),
                    &mut fields.top,
                ),
                (
                    middle - 93.,
                    29.,
                    tr("Left", "Слева"),
                    x.saturating_sub(fields.right),
                    &mut fields.left,
                ),
                (
                    middle + 29.,
                    29.,
                    tr("Right", "Справа"),
                    x.saturating_sub(left),
                    &mut fields.right,
                ),
                (
                    middle - 34.,
                    57.,
                    tr("Bottom", "Снизу"),
                    y.saturating_sub(top),
                    &mut fields.bottom,
                ),
            ];
            for (offset, top, label, max, value) in sides {
                let r = at(bounds, offset + 30., top, 61., 22.);
                caption(ui, r.translate(vec2(-67., 0.)), label);
                ui.place(
                    r,
                    egui::DragValue::new(value)
                        .range(0..=max)
                        .suffix("px")
                        .clamp_existing_to_range(false),
                );
            }
        } else {
            p.crop = None;
        }
        choice(
            ui,
            tr("Rotation", "Поворот"),
            &mut p.rotation,
            &[
                (MediaRotation::R0, "0°", "0°"),
                (MediaRotation::R90, "90°", "90°"),
                (MediaRotation::R180, "180°", "180°"),
                (MediaRotation::R270, "270°", "270°"),
            ],
            ru,
        );
        ui.separator();
    }
    if asset.kind == MediaKind::Image {
        time_row(ui, tr("Duration", "Продолжительность"), &mut p.duration_ms);
        if p.duration_ms > 0 {
            choice(
                ui,
                tr("End behavior", "При завершении"),
                &mut p.end,
                &ENDS,
                ru,
            );
        }
    } else {
        choice(
            ui,
            tr("Playback", "Воспроизведение"),
            &mut asset.looping,
            &[(false, "Stop", "Остановить"), (true, "Loop", "Зацикливать")],
            ru,
        );
        choice(
            ui,
            tr("Retrigger", "Повторный запуск"),
            &mut p.retrigger,
            &[
                (MediaRetrigger::Automatic, "Automatic", "Автоматически"),
                (MediaRetrigger::Always, "Always", "Всегда"),
                (MediaRetrigger::Never, "Never", "Никогда"),
            ],
            ru,
        );
        if asset.kind == MediaKind::Video {
            ui.add_enabled_ui(!asset.looping, |ui| {
                choice(
                    ui,
                    tr("End behavior", "При завершении"),
                    &mut p.end,
                    &ENDS,
                    ru,
                )
            });
        }
        ui.add_enabled_ui(!asset.looping, |ui| {
            choice(
                ui,
                tr("Next cue", "Следующая вставка"),
                &mut p.next,
                &NEXT,
                ru,
            )
        });
        let total = monitor
            .raw_duration()
            .map(|n| (n * 1000.).round() as u32)
            .unwrap_or(86_400_000)
            .max(1);
        let out = p.out_ms.unwrap_or(total).min(total);
        let current = (p.in_ms as f64
            + 10. * monitor.status().position_seconds * f64::from(p.rate_percent))
        .round() as u32;
        for is_in in [true, false] {
            let label = if is_in {
                tr("In point", "Точка входа")
            } else {
                tr("Out point", "Точка выхода")
            };
            label_row(ui, label, 24., |ui| {
                let mut v = if is_in { p.in_ms } else { out };
                let range = if is_in {
                    0..=out.saturating_sub(1)
                } else {
                    p.in_ms.saturating_add(1).min(total)..=total
                };
                let value = ui.add_sized(
                    [123., 22.],
                    egui::DragValue::new(&mut v)
                        .range(range.clone())
                        .speed(33.333)
                        .custom_formatter(|v, _| timecode(v as u32))
                        .custom_parser(parse_timecode)
                        .clamp_existing_to_range(false),
                );
                let from_playhead = ui
                    .add_enabled(
                        monitor.status().available,
                        egui::Button::new(if is_in { "[" } else { "]" }).min_size(vec2(23., 21.)),
                    )
                    .on_hover_text(tr("Use current frame", "Взять текущий кадр"))
                    .clicked();
                let reset = ui
                    .button("×")
                    .on_hover_text(tr("Reset", "Сбросить"))
                    .clicked();
                if from_playhead || value.changed() || reset {
                    if from_playhead {
                        v = current.clamp(*range.start(), *range.end());
                    }
                    if is_in {
                        p.in_ms = if reset { 0 } else { v };
                    } else {
                        p.out_ms = (!reset && v < total).then_some(v);
                    }
                }
            });
        }
        label_row(ui, tr("Play rate", "Скорость"), 24., |ui| {
            ui.add(
                egui::DragValue::new(&mut p.rate_percent)
                    .range(25..=400)
                    .suffix(" %")
                    .speed(1.),
            );
            if ui
                .button("×")
                .on_hover_text(tr("Reset speed", "Сбросить скорость"))
                .clicked()
            {
                p.rate_percent = 100;
            }
        });
        label_row(
            ui,
            tr("Duration", "Продолжительность"),
            22.,
            |ui| {
                ui.label(
                    monitor
                        .status()
                        .duration_seconds
                        .map(|s| timecode((s * 1000.) as u32))
                        .unwrap_or_else(|| "–".into()),
                );
            },
        );
    }
    time_row(ui, tr("Delay time", "Время задержки"), &mut p.delay_ms);
}
fn transition(ui: &mut Ui, asset: &mut MediaAsset, ru: bool) {
    let tr = |a, b| text(ru, a, b);
    let p = &mut asset.presentation;
    let mut mode = match p.transition_ms {
        None => 0,
        Some(0) => 1,
        _ => 2,
    };
    let previous = mode;
    choice(
        ui,
        tr("Transition", "Переход"),
        &mut mode,
        &[
            (0, "Default", "По умолчанию"),
            (1, "Cut", "Стык"),
            (2, "Dissolve", "Плавно"),
        ],
        ru,
    );
    if mode != previous {
        p.transition_ms = match mode {
            0 => None,
            1 => Some(0),
            _ => Some(350),
        };
    }
    if let Some(ms) = &mut p.transition_ms
        && *ms > 0
    {
        label_row(ui, tr("Duration", "Длительность"), 24., |ui| {
            let mut seconds = *ms as f32 / 1000.;
            if ui
                .add(
                    egui::DragValue::new(&mut seconds)
                        .range(0.01..=60.)
                        .fixed_decimals(2)
                        .speed(0.01)
                        .suffix(tr(" s", " с")),
                )
                .changed()
            {
                *ms = (seconds * 1000.).round() as u32;
            }
        });
    }
}

fn effects(ui: &mut Ui, inspector: &mut Inspector, p: &mut MediaEffects, ru: bool) {
    let tr = |a, b| text(ru, a, b);
    let presets = [
        (MediaEffects::default(), "None", "Нет"),
        (
            MediaEffects {
                saturation: -100,
                ..Default::default()
            },
            "Grayscale",
            "Оттенки серого",
        ),
        (
            MediaEffects {
                invert: true,
                ..Default::default()
            },
            "Invert",
            "Инверсия",
        ),
        (
            MediaEffects {
                contrast: 30,
                saturation: 15,
                ..Default::default()
            },
            "Vivid",
            "Насыщенные цвета",
        ),
    ];
    let label = presets
        .iter()
        .find(|v| v.0 == *p)
        .map(|v| tr(v.1, v.2))
        .unwrap_or_else(|| tr("Custom", "Вручную"));
    ui.label(tr("Effect presets", "Предустановки эффектов"));
    egui::ComboBox::from_id_salt("media_presets")
        .width(ui.available_width())
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (value, en, rus) in presets {
                if ui.selectable_label(*p == value, tr(en, rus)).clicked() {
                    *p = value;
                    inspector.effect_rows.clear();
                    inspector.reflect_effects(value);
                }
            }
        });
    ui.add_space(5.);
    let choices = [
        (Effect::Brightness, "Brightness", "Яркость"),
        (Effect::Contrast, "Contrast", "Контрастность"),
        (Effect::Saturation, "Saturation", "Насыщенность"),
        (Effect::Invert, "Invert", "Инверсия"),
    ];
    let mut remove = None;
    for op in &inspector.effect_rows {
        let Some((_, en, rus)) = choices.iter().find(|row| row.0 == *op) else {
            continue;
        };
        ui.push_id(*en, |ui| {
            ui.horizontal(|ui| {
                ui.strong(tr(en, rus));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("×")
                        .on_hover_text(tr("Remove effect", "Убрать эффект"))
                        .clicked()
                    {
                        remove = Some(*op);
                    }
                });
            });
            let number = match op {
                Effect::Brightness => Some(&mut p.brightness),
                Effect::Contrast => Some(&mut p.contrast),
                Effect::Saturation => Some(&mut p.saturation),
                Effect::Invert => None,
            };
            if let Some(value) = number {
                ui.add(egui::Slider::new(value, -100..=100).suffix(" %"));
            } else {
                ui.checkbox(&mut p.invert, tr("Invert colors", "Инвертировать цвета"));
            }
            ui.separator();
        });
    }
    if let Some(effect) = remove {
        inspector.effect_rows.retain(|e| *e != effect);
        match effect {
            Effect::Brightness => p.brightness = 0,
            Effect::Contrast => p.contrast = 0,
            Effect::Saturation => p.saturation = 0,
            Effect::Invert => p.invert = false,
        }
    }
    if inspector.effect_rows.len() < choices.len() {
        let well = if inspector.effect_rows.is_empty() {
            ui.available_height().clamp(150., 280.)
        } else {
            34.
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), well), Sense::hover());
        if inspector.effect_rows.is_empty() {
            ui.painter()
                .rect_stroke(r, 3., Stroke::new(1., LINE), egui::StrokeKind::Inside);
        }
        let add = ui
            .place(
                Area::from_center_size(r.center(), Vec2::splat(30.)),
                egui::Button::new(RichText::new("+").size(23.)).frame(false),
            )
            .on_hover_text(tr("Add effect", "Добавить эффект"));
        popovers::dropdown(&add, 195.).show(|ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(185.);
            for (effect, en, rus) in choices {
                if popovers::row(
                    ui,
                    tr(en, rus),
                    "",
                    false,
                    !inspector.effect_rows.contains(&effect),
                )
                .clicked()
                {
                    inspector.effect_rows.push(effect);
                    match effect {
                        Effect::Brightness => p.brightness = 10,
                        Effect::Contrast => p.contrast = 15,
                        Effect::Saturation => p.saturation = 20,
                        Effect::Invert => p.invert = true,
                    }
                    ui.close();
                }
            }
        });
    }
}

fn transport(ui: &mut Ui, rect: Area, inspector: &mut Inspector, asset: &mut MediaAsset, ru: bool) {
    use crate::ui::preview::{TransportGlyph, media_time, transport_button};
    let tr = |a, b| text(ru, a, b);
    let status = inspector.monitor.status();
    let active = status.available && status.error.is_none();
    let playing = status.playing;
    let duration = status.duration_seconds.unwrap_or(0.).max(0.);
    let now = status.position_seconds.max(0.);
    let mut seek = inspector.scrub.unwrap_or(now);
    let mut action = None;
    let mut track = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    track.set_clip_rect(ui.clip_rect().intersect(rect));
    track.spacing_mut().item_spacing = vec2(0., 0.);
    track.add_enabled_ui(active, |ui| {
        ui.horizontal(|ui| {
            ui.set_height(24.);
            ui.add_sized([66., 20.], egui::Label::new(media_time(seek)));
            ui.spacing_mut().slider_width = (rect.width() - 138.).max(44.);
            let slider = ui.add_enabled(
                duration > 0.,
                egui::Slider::new(&mut seek, 0.0..=duration).show_value(false),
            );
            if markers::timeline(ui, &slider, asset, &mut inspector.marker_edit, status, ru) {
                inspector.tab = Tab::Markers;
            }
            if slider.dragged() {
                inspector.scrub = Some(seek);
            }
            if slider.drag_stopped() || slider.clicked() || slider.changed() && !slider.dragged() {
                action = Some(TransportAction::Seek { seconds: seek });
                inspector.scrub = None;
            }
            ui.add_sized(
                [72., 20.],
                egui::Label::new(format!("−{}", media_time(duration - seek))),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(((rect.width() - 225.) * 0.5).max(0.));
            if ui
                .add_sized([45., 34.], egui::Button::new("|◀").frame(false))
                .on_hover_text(tr("Go to start", "В начало"))
                .clicked()
            {
                action = Some(TransportAction::Seek { seconds: 0. });
            }
            if transport_button(
                ui,
                TransportGlyph::Back,
                tr("Back 15 seconds", "Назад на 15 секунд"),
            )
            .clicked()
            {
                action = Some(TransportAction::SeekRelative { seconds: -15. });
            }
            if transport_button(
                ui,
                if playing {
                    TransportGlyph::Pause
                } else {
                    TransportGlyph::Play
                },
                if playing {
                    tr("Pause", "Пауза")
                } else {
                    tr("Play", "Воспроизвести")
                },
            )
            .clicked()
            {
                action = Some(if playing {
                    TransportAction::Pause
                } else {
                    TransportAction::Play
                });
            }
            if transport_button(
                ui,
                TransportGlyph::Forward,
                tr("Forward 15 seconds", "Вперёд на 15 секунд"),
            )
            .clicked()
            {
                action = Some(TransportAction::SeekRelative { seconds: 15. });
            }
            if transport_button(
                ui,
                TransportGlyph::End(10.),
                tr("Last 10 seconds", "Последние 10 секунд"),
            )
            .clicked()
            {
                action = Some(TransportAction::GoToEnd {
                    seconds_before: 10.,
                });
            }
        });
    });
    if let Some(action) = action {
        inspector.monitor.command(action);
    }
}

fn scene(ui: &mut Ui, rect: Area, asset: &mut MediaAsset, state: &mut Inspector, ru: bool) {
    let tr = |a, b| text(ru, a, b);
    let bottom = if asset.kind == MediaKind::Image {
        20.
    } else {
        73.
    };
    let image = Area::from_min_max(rect.min + vec2(20., 52.), rect.max - vec2(20., bottom));
    ui.painter().rect_filled(image, 0., Color32::BLACK);
    let frame = state
        .still
        .as_ref()
        .map(|s| &s.pixels)
        .or_else(|| state.monitor.frame());
    if let Some(error) = state
        .error
        .as_ref()
        .or(state.monitor.status().error.as_ref())
    {
        let area = image.shrink(12.);
        ui.place(
            area,
            egui::Label::new(
                RichText::new(tr(
                    "File unavailable. Select a replacement in Info.",
                    "Не удалось открыть файл. Выберите замену на вкладке сведений.",
                ))
                .color(Color32::LIGHT_RED),
            )
            .wrap(),
        )
        .on_hover_text(error);
    } else if let Some(frame) = frame {
        state
            .surface
            .paint(ui, image, Some(frame), asset.presentation);
    } else if asset.kind == MediaKind::Audio && state.monitor.status().available {
        Icon::Audio.paint(ui, image.center() - vec2(0., 14.), 48., MUTED);
        ui.painter().text(
            image.center() + vec2(0., 34.),
            Align2::CENTER_CENTER,
            commands::title(asset),
            FontId::proportional(15.),
            TEXT,
        );
    } else {
        ui.place(
            Area::from_center_size(image.center(), Vec2::splat(26.)),
            egui::Spinner::new(),
        );
    }
    if state.monitor.status().has_audio && image.height() > 56. {
        let meters = Area::from_min_size(
            image.left_top() + vec2(5., 16.),
            vec2(13., image.height() - 32.),
        );
        crate::ui::preview::paint_meters(ui, meters, state.monitor.status(), ru);
    }
    if asset.kind != MediaKind::Image {
        let track =
            Area::from_min_max(image.left_bottom() + vec2(0., 4.), rect.max - vec2(20., 7.));
        transport(ui, track, state, asset, ru);
    }
}

fn header(
    ui: &mut Ui,
    area: Area,
    inspector: &mut Inspector,
    asset: &MediaAsset,
    ru: bool,
    native: bool,
) -> (bool, egui::Response) {
    let tr = |a, b| text(ru, a, b);
    let split = area.right() - PANEL;
    let mut open = true;

    let popup = at(area, 13., 3., 298., 27.);
    let button = ui.interact(popup, ui.id().with("cue-selector"), Sense::click());
    let label = ui.painter().layout_no_wrap(
        commands::title(asset).to_owned(),
        FontId::proportional(15.),
        Color32::from_gray(167),
    );
    let end = popup.left() + label.size().x.min(popup.width() - 23.);
    ui.painter()
        .with_clip_rect(
            Area::from_min_max(popup.min, pos2(end, popup.bottom())).intersect(ui.clip_rect()),
        )
        .galley(
            popup.left_center() - vec2(0., label.size().y * 0.5),
            label,
            TEXT,
        );
    Icon::ChevronDown.paint(ui, pos2(end + 11., popup.center().y), 11., TEXT);

    let tabs = [
        (Tab::Info, "Information", "Сведения"),
        (Tab::Properties, "Properties", "Свойства"),
        (Tab::Transition, "Transition", "Переход"),
        (Tab::Effects, "Effects", "Эффекты"),
        (Tab::Audio, "Audio", "Аудио"),
        (Tab::Markers, "Playback markers", "Маркеры воспроизведения"),
    ];
    let status = inspector.monitor.status();
    let audio_visible = asset.kind == MediaKind::Audio
        || (asset.kind == MediaKind::Video
            && (!status.available
                || status.has_audio
                || inspector.monitor.source_channels().is_some()));
    if !audio_visible && inspector.tab == Tab::Audio {
        inspector.tab = Tab::Info;
    }
    for (i, (tab, en, rus)) in tabs
        .into_iter()
        .filter(|(tab, _, _)| match tab {
            Tab::Audio => audio_visible,
            Tab::Markers => asset.kind != MediaKind::Image,
            Tab::Effects | Tab::Transition => asset.kind != MediaKind::Audio,
            _ => true,
        })
        .enumerate()
    {
        let r = at(
            area,
            split - area.left() + 12. + i as f32 * 26.,
            4.,
            25.,
            25.,
        );
        let hit = ui
            .interact(r, ui.id().with(("inspect-tab", i)), Sense::click())
            .on_hover_text(tr(en, rus));
        if hit.clicked() {
            inspector.tab = tab;
        }
        let active = tab == inspector.tab;
        let color = if active {
            ACTIVE
        } else if hit.hovered() {
            Color32::WHITE
        } else {
            MUTED
        };
        let center = r.center();
        let stroke = Stroke::new(1.35, color);
        match tab {
            Tab::Info => {
                ui.painter().circle_stroke(center, 7.6, stroke);
                ui.painter().text(
                    center,
                    Align2::CENTER_CENTER,
                    "i",
                    FontId::proportional(13.),
                    color,
                );
            }
            Tab::Properties => {
                for (x, y) in [(-3., -5.), (4., 0.), (-1., 5.)] {
                    ui.painter()
                        .line_segment([center + vec2(-8., y), center + vec2(8., y)], stroke);
                    ui.painter().rect_filled(
                        Area::from_center_size(center + vec2(x, y), vec2(2., 5.)),
                        0.,
                        color,
                    );
                }
            }
            Tab::Transition => Icon::Transition.paint(ui, center, 17., color),
            Tab::Effects => {
                ui.painter().rect_stroke(
                    Area::from_center_size(center, vec2(15., 13.)),
                    1.,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                for k in [-5., 5.] {
                    ui.painter()
                        .line_segment([center + vec2(k, -6.), center + vec2(k, 6.)], stroke);
                    for y in [-4., 0., 4.] {
                        ui.painter()
                            .circle_filled(center + vec2(k * 1.28, y), 0.8, INK);
                    }
                }
            }
            Tab::Audio => Icon::Audio.paint(ui, center, 17., color),
            Tab::Markers => markers::glyph(ui, center, color),
        };
    }
    let maximized = if native {
        ui.input(|i| i.viewport().maximized == Some(true))
    } else {
        inspector.maximized
    };
    for (i, en, rus) in [
        (0, "Close", "Закрыть"),
        (1, "Maximize or restore", "Развернуть или восстановить"),
        (2, "Minimize", "Свернуть"),
    ] {
        let r = Area::from_min_size(
            area.right_top() - vec2(56. * (i + 1) as f32, -3.),
            vec2(55., 27.),
        );
        let hit = ui
            .interact(r, ui.id().with(("inspect-control", i)), Sense::click())
            .on_hover_text(tr(en, rus));
        if hit.hovered() {
            ui.painter().rect_filled(
                r,
                0.,
                if i == 0 {
                    Color32::from_rgb(189, 30, 42)
                } else {
                    LINE
                },
            );
        }
        let c = r.center();
        let stroke = Stroke::new(1., TEXT);
        match i {
            0 => {
                ui.painter()
                    .line_segment([c - vec2(5., 5.), c + vec2(5., 5.)], stroke);
                ui.painter()
                    .line_segment([c - vec2(5., -5.), c + vec2(5., -5.)], stroke);
                if hit.clicked() {
                    open = false;
                }
            }
            1 => {
                ui.painter().rect_stroke(
                    Area::from_center_size(c, Vec2::splat(10.)),
                    0.,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                if hit.clicked() {
                    if native {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    } else {
                        inspector.maximized = !maximized;
                        inspector.minimized = false;
                    }
                }
            }
            _ => {
                ui.painter()
                    .line_segment([c - vec2(5., 0.), c + vec2(5., 0.)], stroke);
                if hit.clicked() {
                    if native {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    } else {
                        inspector.minimized = !inspector.minimized;
                    }
                }
            }
        }
    }
    (open, button)
}

impl App {
    fn inspector_mix(&self) -> &AudioMix {
        let opts = &self.workspace.settings;
        if opts.inspector_audio.device.is_some() {
            &opts.inspector_audio
        } else {
            &opts.main_audio
        }
    }
    pub(crate) fn inspect_slide_media(&mut self) {
        let Some(p) = self.selected() else { return };
        let Some(s) = p.slides.get(self.selected_slide) else {
            return;
        };
        let Some(asset) = &s.media else { return };
        let mut inspector = Inspector::new(asset, Tab::Info);
        inspector.slide = Some((p.id.clone(), s.id.clone()));
        self.ui_state.activate_tool = Some("media-inspector");
        self.media_ui.inspector = Some(inspector);
    }
    pub(super) fn open_media_inspector(
        &mut self,
        state: &mut MediaUiState,
        asset: &MediaAsset,
        tab: Tab,
    ) {
        self.ui_state.activate_tool = Some("media-inspector");
        if let Some(inspector) = state
            .inspector
            .as_mut()
            .filter(|p| p.asset == asset.id && p.slide.is_none())
        {
            inspector.tab = tab;
            inspector.minimized = false;
        } else {
            state.inspector = Some(Inspector::new(asset, tab));
        }
    }

    fn info(&mut self, ui: &mut Ui, inspector: &mut Inspector, asset: &mut MediaAsset, ru: bool) {
        let tr = |a, b| text(ru, a, b);
        let start = ui.cursor().min;
        let width = ui.available_width();
        let form = Area::from_min_size(start, vec2(width, 345.));
        let left = width - 201.;
        let title = at(form, 0., 0., left - 9., 23.);
        caption(ui, title, tr("Action name", "Название действия"));
        let edit = ui.place(
            at(form, left, 0., 201., 23.),
            egui::TextEdit::singleline(&mut inspector.name)
                .char_limit(256)
                .font(FontId::proportional(12.)),
        );
        inspector.editing_name = edit.has_focus();
        if edit.changed() && !inspector.name.trim().is_empty() {
            asset.name = inspector.name.trim().to_owned();
        }
        if edit.lost_focus() {
            inspector.name = commands::title(asset).to_owned();
        }
        let path = at(form, left, 29., 157., 91.);
        caption(
            ui,
            at(form, 0., 29., left - 9., 18.),
            tr("File path", "Путь к файлу"),
        );
        let path_label = egui::Label::new(RichText::new(&asset.path).size(11.5))
            .selectable(true)
            .wrap();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(path));
        child.set_clip_rect(path.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("inspector-path")
            .auto_shrink([false, false])
            .max_height(path.height())
            .show(&mut child, |ui| {
                ui.add(path_label).on_hover_text(&asset.path);
            });
        let show = at(form, width - 44., 96., 21., 23.);
        let swap = show.translate(vec2(22., 0.));
        let reveal = ui
            .interact(show, ui.id().with("reveal"), Sense::click())
            .on_hover_text(tr("Reveal file location", "Открыть местоположение файла"));
        Icon::Search.paint(
            ui,
            show.center(),
            15.,
            if reveal.hovered() { TEXT } else { MUTED },
        );
        if reveal.clicked() {
            self.reveal_asset(asset);
        }
        if inspector.relink.is_some() {
            ui.place(swap, egui::Spinner::new());
        } else {
            let hit = ui
                .interact(swap, ui.id().with("relink"), Sense::click())
                .on_hover_text(tr("Replace file…", "Заменить файл…"));
            Icon::Settings.paint(
                ui,
                swap.center(),
                16.,
                if hit.hovered() { TEXT } else { MUTED },
            );
            if hit.clicked()
                && let Some(path) = rfd::FileDialog::new().pick_file()
            {
                if self.storage_error.is_some()
                    || media_kind(&path) != Some(asset.kind.clone())
                    || !path.is_file()
                {
                    inspector.error = Some(
                        tr(
                            "Choose a file of the same type",
                            "Выберите файл того же типа",
                        )
                        .into(),
                    );
                } else {
                    let root = self.store.as_ref().map(|s| s.directory().to_path_buf());
                    let managed = self.workspace.settings.manage_assets;
                    let is_image = asset.kind == MediaKind::Image;
                    inspector.relink = Some(background(ui.ctx(), move || {
                        if is_image {
                            load_still(&path).map_err(|e| e.to_string())?;
                        }
                        let path = if managed {
                            presenter_store::Store::copy_asset(
                                &root.ok_or("Storage unavailable")?,
                                &path,
                                |_| true,
                            )
                            .map_err(|e| e.to_string())?
                        } else {
                            path.canonicalize().map_err(|e| e.to_string())?
                        };
                        Ok(FileChange { path, managed })
                    }));
                }
            }
        }
        caption(
            ui,
            at(form, 0., 126., left - 9., 20.),
            tr("Thumbnail", "Миниатюра"),
        );
        let thumb = at(form, left, 126., 201., 112.);
        ui.painter()
            .rect_stroke(thumb, 0., Stroke::new(1., LINE), egui::StrokeKind::Inside);
        if asset.kind == MediaKind::Audio {
            Icon::Audio.paint(ui, thumb.center(), 28., MUTED);
        } else {
            let mut plain = asset.clone();
            plain.presentation = MediaPresentation {
                in_ms: asset.presentation.in_ms,
                poster_ms: asset.presentation.poster_ms,
                ..Default::default()
            };
            self.posters.paint(ui, thumb.shrink(2.), &plain, 0.);
        }
        if asset.kind == MediaKind::Video {
            if ui
                .place(
                    at(form, 3., 155., left - 15., 22.),
                    egui::Button::new(tr("Use frame", "Взять кадр")),
                )
                .on_hover_text(tr(
                    "Set thumbnail from preview",
                    "Выбрать миниатюру из предпросмотра",
                ))
                .clicked()
                && inspector.monitor.status().available
            {
                let p = &mut asset.presentation;
                let time = f64::from(p.in_ms)
                    + inspector.monitor.status().position_seconds * 10. * f64::from(p.rate_percent);
                let max = inspector
                    .monitor
                    .raw_duration()
                    .map_or(u32::MAX, |n| (n * 1000.).round() as u32)
                    .saturating_sub(1);
                p.poster_ms = Some((time.round() as u32).min(max));
            }
            if asset.presentation.poster_ms.is_some()
                && ui
                    .place(
                        at(form, 3., 183., left - 15., 22.),
                        egui::Button::new(tr("Reset", "Сбросить")),
                    )
                    .clicked()
            {
                asset.presentation.poster_ms = None;
            }
        }
        caption(
            ui,
            at(form, 0., 241., left - 9., 20.),
            tr("Details", "Подробности"),
        );
        let mut rows = vec![(
            tr("Type", "Тип"),
            Path::new(&asset.path)
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_uppercase(),
        )];
        if let Some([w, h]) = inspector.size() {
            rows.push((tr("Size", "Размер"), format!("{w} × {h}")));
            rows.push((tr("Format", "Формат"), "SDR".into()));
        }
        if let Some(seconds) = inspector.monitor.raw_duration() {
            rows.push((
                tr("Duration", "Длительность"),
                timecode((seconds * 1000.) as u32),
            ));
        }
        for (index, (name, value)) in rows.iter().enumerate() {
            let r = at(form, left, 240. + index as f32 * 21., 201., 21.);
            let pen = ui.painter();
            pen.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1., LINE));
            pen.text(
                r.left_center() + vec2(5., 0.),
                Align2::LEFT_CENTER,
                *name,
                FontId::proportional(11.5),
                TEXT,
            );
            pen.text(
                r.left_center() + vec2(92., 0.),
                Align2::LEFT_CENTER,
                value,
                FontId::proportional(11.5),
                TEXT,
            );
        }
        ui.allocate_space(vec2(width, 241. + rows.len() as f32 * 21.));
    }

    pub(crate) fn media_inspector_dialog(&mut self, ctx: &egui::Context) {
        if self.media_ui.inspector.is_none() {
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |a, b| text(ru, a, b);
        if self.use_tool_viewports(ctx) {
            if !self.tool_window(
                ctx,
                "media-inspector",
                tr("Media Inspector", "Инспектор медиа"),
                SIZE,
                Self::media_inspector_dialog,
            ) {
                self.media_ui.inspector = None;
            }
            return;
        }
        let Some(mut inspector) = self.media_ui.inspector.take() else {
            return;
        };
        if inspector.selected(&self.workspace).is_none() {
            return;
        }
        let native = ctx.viewport_id() != egui::ViewportId::ROOT;
        if !native
            && !egui::Popup::is_any_open(ctx)
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            return;
        }
        if !egui::Popup::is_any_open(ctx) && !ctx.egui_wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
                self.undo();
                inspector.edits = None;
            } else if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                    || i.consume_key(
                        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                        egui::Key::Z,
                    )
            }) {
                self.redo();
                inspector.edits = None;
            }
        }
        let Some(mut asset) = inspector.selected(&self.workspace).cloned() else {
            return;
        };
        let old = asset.clone();
        inspector.update(ctx, &mut asset, self.inspector_mix());
        let bounds = ctx.content_rect();
        let size = if native || inspector.maximized {
            bounds.size() - Vec2::splat(2.)
        } else {
            Vec2::from(SIZE).min(bounds.size() - Vec2::splat(8.))
        };
        let size = if !native && inspector.minimized {
            vec2(size.x, 33.)
        } else {
            size
        };
        let mut next = None;
        let mut open = true;
        let mut window = egui::Window::new(tr("Media Inspector", "Инспектор медиа"))
            .id(egui::Id::new("media-inspector"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_pos(bounds.center() - size * 0.5)
            .fixed_size(size)
            .constrain_to(bounds)
            .movable(!native)
            .frame(
                egui::Frame::new()
                    .fill(TITLE)
                    .corner_radius(7.)
                    .stroke(Stroke::new(1., LINE))
                    .shadow(if native {
                        egui::epaint::Shadow::NONE
                    } else {
                        egui::epaint::Shadow {
                            offset: [0, 9],
                            blur: 25,
                            spread: 1,
                            color: Color32::from_black_alpha(133),
                        }
                    }),
            );
        if native {
            window = window.fixed_pos(bounds.min);
        }
        window.show(ctx, |ui| {
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let split = area.right() - PANEL;
            let right = Area::from_min_max(pos2(split, area.top()), area.max);
            ui.painter().rect_filled(
                right,
                egui::CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 6,
                    se: 6,
                },
                INK,
            );
            ui.painter().line_segment(
                [right.left_top(), right.left_bottom()],
                Stroke::new(1., Color32::from_gray(12)),
            );
            let (keep, button) = header(ui, area, &mut inspector, &asset, ru, native);
            open = keep;

            popovers::dropdown(&button, 304.).show(|ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(294.);
                egui::ScrollArea::vertical()
                    .max_height(306.)
                    .show(ui, |ui| {
                        if let Some((pi, _)) = inspector.attached(&self.workspace) {
                            let p = &self.workspace.presentations[pi];
                            for slide in &p.slides {
                                if let Some(item) = &slide.media
                                    && popovers::row(
                                        ui,
                                        commands::title(item),
                                        "",
                                        inspector
                                            .slide
                                            .as_ref()
                                            .is_some_and(|(_, id)| *id == slide.id),
                                        true,
                                    )
                                    .clicked()
                                {
                                    let mut target = Inspector::new(item, Tab::Info);
                                    target.slide = Some((p.id.clone(), slide.id.clone()));
                                    next = Some(target);
                                    ui.close();
                                }
                            }
                        } else {
                            let ids = &self.workspace.media;
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.;
                                egui::ScrollArea::vertical()
                                    .id_salt("media-cue-source")
                                    .max_height(306.)
                                    .show_rows(ui, 21., ids.len(), |ui, visible| {
                                        for item in &ids[visible] {
                                            if popovers::row(
                                                ui,
                                                commands::title(item),
                                                "",
                                                item.id == asset.id,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                if item.id != asset.id {
                                                    next = Some(Inspector::new(item, Tab::Info));
                                                }
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        }
                    });
            });
            if !native && inspector.minimized {
                return;
            }
            let content =
                Area::from_min_max(right.min + vec2(11., 50.), right.max - vec2(12., 10.));
            ui.painter().line_segment(
                [
                    right.left_top() + vec2(0., 33.),
                    right.right_top() + vec2(0., 33.),
                ],
                Stroke::new(1., Color32::from_gray(16)),
            );
            let mut pane = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("inspect-fields", &asset.id, inspector.tab as u8))
                    .max_rect(content)
                    .layout(egui::Layout::top_down(Align::Min)),
            );
            pane.set_clip_rect(content.intersect(ui.clip_rect()));
            let style = pane.style_mut();
            style.spacing.item_spacing = vec2(4., 5.);
            style.spacing.interact_size.y = 21.;
            style.spacing.slider_width = 239.;
            style.spacing.button_padding = vec2(5., 2.);
            style.visuals.override_text_color = Some(TEXT);
            style.visuals.extreme_bg_color = Color32::from_gray(32);
            style.visuals.text_edit_bg_color = Some(Color32::from_gray(32));
            style.visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(100);
            for w in [
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
                &mut style.visuals.widgets.open,
            ] {
                w.corner_radius = egui::CornerRadius::ZERO;
            }
            for kind in [egui::TextStyle::Button, egui::TextStyle::Body] {
                style.text_styles.insert(kind, FontId::proportional(12.));
            }
            egui::ScrollArea::vertical()
                .id_salt(("inspector-parameters", inspector.tab as u8, &asset.id))
                .auto_shrink([false, false])
                .show(&mut pane, |ui| match inspector.tab {
                    Tab::Info => self.info(ui, &mut inspector, &mut asset, ru),
                    Tab::Properties => {
                        properties(ui, &mut asset, inspector.size(), &inspector.monitor, ru)
                    }
                    Tab::Transition => transition(ui, &mut asset, ru),
                    Tab::Effects => {
                        effects(ui, &mut inspector, &mut asset.presentation.effects, ru)
                    }
                    Tab::Markers => markers::panel(
                        ui,
                        self,
                        &mut asset,
                        &mut inspector.marker_edit,
                        &mut inspector.monitor,
                        ru,
                    ),
                    Tab::Audio => audio::panel(
                        ui,
                        &mut asset,
                        &inspector.monitor,
                        self.workspace.settings.main_audio.channels,
                        ru,
                    ),
                });
            scene(
                ui,
                Area::from_min_max(area.min, right.left_bottom()),
                &mut asset,
                &mut inspector,
                ru,
            );
        });
        let gesture = ctx.dragged_id().or_else(|| {
            ctx.memory(|m| m.focused())
                .filter(|_| ctx.egui_wants_keyboard_input())
        });
        if asset != old {
            inspector.apply(
                self,
                asset.clone(),
                gesture.is_none() || gesture != inspector.edits,
            );
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        inspector.edits = if asset != old || gesture == inspector.edits {
            gesture
        } else {
            None
        };
        if open {
            if let Some(target) = next {
                inspector = target;
                ctx.request_repaint();
            }
            self.media_ui.inspector = Some(inspector);
        } else {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_time_entry_accepts_frames_decimals_and_short_input() {
        for (value, ms) in [
            ("0:10", 10_000),
            ("1:02:03;15", 3_723_500),
            ("1,5", 1500),
            ("00:00:00;01", 33),
            ("24:00:00;00", 86_400_000),
        ] {
            assert_eq!(parse_timecode(value), Some(ms as f64));
            assert!((parse_timecode(&timecode(ms)).unwrap() - ms as f64).abs() <= 17.);
        }
        for invalid in [
            "01:60",
            "01:02:03;30",
            "-1",
            "NaN",
            "91:00:00",
            "02:03:04;",
            "0:00:00:00",
        ] {
            assert!(parse_timecode(invalid).is_none(), "{invalid}");
        }
    }
    #[test]
    fn inspector_and_snapshot_edits_share_undo_without_affecting_custom_cues() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        let asset = MediaAsset {
            markers: Vec::new(),
            id: "m".into(),
            path: "test.png".into(),
            name: "intro".into(),
            kind: MediaKind::Image,
            looping: false,
            muted: false,
            presentation: Default::default(),
        };
        app.workspace.media = vec![asset.clone()];
        app.workspace.media_collections.clear();
        let mut a = Slide::text("1", "1", "A");
        let mut b = Slide::text("2", "2", "A");
        a.media = Some(asset.clone());
        let mut custom = asset.clone();
        custom.presentation.scale = MediaScale::Fill;
        b.media = Some(custom.clone());
        app.workspace.presentations[0].slides = vec![a, b];
        let previous = app.undo.len();
        let mut edited = asset.clone();
        edited.presentation.rotation = MediaRotation::R270;
        app.apply_media_edit(edited.clone(), true);
        edited.presentation.effects.brightness = 15;
        app.apply_media_edit(edited.clone(), false);
        assert_eq!(app.undo.len(), previous + 1);
        assert_eq!(
            app.workspace.presentations[0].slides[0].media.as_ref(),
            Some(&edited)
        );
        assert_eq!(
            app.workspace.presentations[0].slides[1].media.as_ref(),
            Some(&custom)
        );
        app.undo();
        assert_eq!(
            app.workspace.presentations[0].slides[0].media.as_ref(),
            Some(&asset)
        );
        assert_eq!(app.workspace.media[0], asset);
    }
    #[test]
    fn inspector_keeps_a_slide_override_local_when_two_slides_share_one_image() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        let asset = MediaAsset {
            markers: Vec::new(),
            id: "m".into(),
            path: "test.png".into(),
            name: "title".into(),
            kind: MediaKind::Image,
            looping: false,
            muted: false,
            presentation: Default::default(),
        };
        app.workspace.media = vec![asset.clone()];
        let mut s = Slide::text("title", "", "A");
        s.media = Some(asset.clone());
        let mut other = s.clone();
        other.id = new_id();
        app.workspace.presentations[0].slides = vec![s, other];
        app.selected_presentation = 0;
        app.selected_slide = 1;
        app.inspect_slide_media();
        let inspector = app.media_ui.inspector.take().unwrap();
        app.selected_slide = 0;
        let mut changed = asset.clone();
        changed.presentation.flip_y = true;
        inspector.apply(&mut app, changed.clone(), true);
        let slides = &app.workspace.presentations[0].slides;
        assert_eq!(slides[0].media.as_ref(), Some(&asset));
        assert_eq!(slides[1].media.as_ref(), Some(&changed));
        assert_eq!(app.workspace.media[0], asset);
        app.undo();
        assert_eq!(inspector.selected(&app.workspace), Some(&asset));
        app.workspace.presentations[0].slides.remove(1);
        assert!(inspector.selected(&app.workspace).is_none());
    }
    #[test]
    fn every_still_inspector_tab_opens_without_creating_undo_or_triggering_the_show() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        let path = directory.path().join("a.png");
        image::RgbaImage::from_pixel(50, 35, image::Rgba([11, 23, 53, 255]))
            .save(&path)
            .unwrap();
        let asset = MediaAsset {
            markers: Vec::new(),
            id: "m".into(),
            path: path.to_string_lossy().into_owned(),
            name: "intro".into(),
            kind: MediaKind::Image,
            looping: false,
            muted: false,
            presentation: Default::default(),
        };
        app.workspace.media = vec![asset.clone()];
        app.workspace.media_collections.clear();
        app.workspace.language = "ru".into();
        let previous = app.undo.len();
        for dims in [[1066., 443.], [760., 406.], [1210., 520.]] {
            for tab in [Tab::Info, Tab::Properties, Tab::Transition, Tab::Effects] {
                app.media_ui.inspector = Some(Inspector::new(&asset, tab));
                for _ in 0..3 {
                    let input = egui::RawInput {
                        screen_rect: Some(Area::from_min_size(egui::Pos2::ZERO, Vec2::from(dims))),
                        ..Default::default()
                    };
                    ctx.run_ui(input, |ui| app.media_inspector_dialog(ui.ctx()))
                        .textures_delta
                        .clear();
                }
                assert_eq!(app.undo.len(), previous);
                assert_eq!(app.workspace.media[0], asset);
                assert!(app.client.snapshot().state.media.is_none());
            }
        }
        app.workspace.media.clear();
        ctx.run_ui(Default::default(), |ui| {
            app.media_inspector_dialog(ui.ctx())
        })
        .textures_delta
        .clear();
        assert!(app.media_ui.inspector.is_none());
    }
}
