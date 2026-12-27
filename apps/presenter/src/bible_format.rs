//! Live preview and object bindings for scripture, sharing the slide editor's
//! text inspector. Editing does not touch a presentation or the live snapshot.
use super::*;
use egui::{Rect as Area, StrokeKind, UiBuilder, pos2};
use layout::{PageLayout, Preset, text_of, theme_boxes, theme_slide};
use presenter_core::Rect as BoxRect;

fn preset_name(preset: Preset, ru: bool) -> &'static str {
    match (preset, ru) {
        (Preset::Clear, true) => "Прозрачный",
        (Preset::Clear, false) => "Transparent",
        (Preset::Midnight, true) => "Полночь",
        (Preset::Midnight, false) => "Midnight",
        (Preset::Paper, true) => "Светлый",
        (Preset::Paper, false) => "Paper",
        (Preset::LowerThird, true) => "Нижняя треть",
        (Preset::LowerThird, false) => "Lower third",
    }
}
fn geometry(ui: &mut Ui, rect: &mut BoxRect, ru: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4., 3.);
        for (caption, value, max) in [
            ("X", &mut rect.x, 1920.),
            ("Y", &mut rect.y, 1080.),
            (if ru { "Ш" } else { "W" }, &mut rect.width, 1920.),
            (if ru { "В" } else { "H" }, &mut rect.height, 1080.),
        ] {
            ui.add_sized(
                [62., 22.],
                egui::DragValue::new(value)
                    .prefix(format!("{caption} "))
                    .range(0.0..=max)
                    .speed(2.)
                    .max_decimals(0)
                    .clamp_existing_to_range(false),
            );
        }
    });
}

fn in_frame(mut rect: BoxRect) -> BoxRect {
    rect.width = rect.width.clamp(40., 1920.);
    rect.height = rect.height.clamp(24., 1080.);
    rect.x = rect.x.clamp(0., 1920. - rect.width);
    rect.y = rect.y.clamp(0., 1080. - rect.height);
    rect
}

fn bind_box(ui: &mut Ui, view: &mut BibleView, workspace: &Workspace) {
    let ru = workspace.language == "ru";
    let role = view.nav.role;
    let mut look = view.look().clone();
    if role == 1
        && look.reference_layout.is_some()
        && ui
            .small_button(if ru {
                "Использовать общую тему"
            } else {
                "Use shared theme"
            })
            .clicked()
    {
        look.reference_layout = None;
        look.blocks[role] = Default::default();
    }
    let id = if role == 1 {
        look.reference_layout
            .as_ref()
            .or(look.verse_layout.as_ref())
    } else {
        look.verse_layout.as_ref()
    };
    if let Some(theme) = theme_slide(id.map(String::as_str), workspace, &view.nav.gallery) {
        let automatic = if ru {
            "Автоматически"
        } else {
            "Automatic"
        };
        let assigned = look.blocks[role].object.as_ref();
        let label = theme_boxes(theme)
            .find(|o| Some(&o.id) == assigned)
            .map_or(automatic, |o| o.name.as_str());
        let mut next = assigned.cloned();
        ui.label(if ru {
            "Блок в теме"
        } else {
            "Theme object"
        });
        egui::ComboBox::from_id_salt(("bible-text-box", role))
            .selected_text(label)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut next, None, automatic);
                for (i, o) in theme_boxes(theme).enumerate() {
                    ui.selectable_value(
                        &mut next,
                        Some(o.id.clone()),
                        format!("{}. {}", i + 1, o.name),
                    );
                }
            });
        if next.as_ref() != assigned {
            if next.is_some() {
                for slot in &mut look.blocks {
                    if slot.object == next {
                        *slot = Default::default();
                    }
                }
            }
            look.blocks[role] = layout::Block {
                object: next,
                ..Default::default()
            };
        }
    }
    if &look != view.look() {
        *view.look_mut() = look;
    }
}

fn choose_look(ui: &mut Ui, view: &mut BibleView, workspace: &Workspace) {
    let ru = workspace.language == "ru";
    let tr = |en, rus| if ru { rus } else { en };
    let look = view.look().clone();
    let label = theme_slide(look.verse_layout.as_deref(), workspace, &view.nav.gallery)
        .map_or(preset_name(look.preset, ru), |s| s.name.as_str());
    let mut replacement = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("passage-style")
            .selected_text(label)
            .width(ui.available_width() - 37.)
            .show_ui(ui, |ui| {
                if !view.preferences.stored.is_empty() {
                    ui.weak(tr("My Bible styles", "Мои стили Библии"));
                    for (name, style) in &view.preferences.stored {
                        if ui.selectable_label(&look == style, name).clicked() {
                            replacement = Some(style.clone());
                        }
                    }
                    ui.separator();
                }
                for p in [
                    Preset::Clear,
                    Preset::Midnight,
                    Preset::Paper,
                    Preset::LowerThird,
                ] {
                    if ui
                        .selectable_label(
                            look.verse_layout.is_none() && look.preset == p,
                            preset_name(p, ru),
                        )
                        .clicked()
                    {
                        let mut next = look.clone();
                        next.choose_template(None);
                        next.preset = p;
                        replacement = Some(next);
                    }
                }
                for theme in workspace
                    .presentations
                    .iter()
                    .filter(|p| p.category == "Theme")
                    .chain(&view.nav.gallery)
                {
                    ui.menu_button(&theme.name, |ui| {
                        for s in &theme.slides {
                            if ui
                                .selectable_label(
                                    look.verse_layout.as_ref() == Some(&s.id),
                                    &s.name,
                                )
                                .clicked()
                            {
                                let mut next = look.clone();
                                next.choose_template(Some(s.id.clone()));
                                replacement = Some(next);
                                ui.close_kind(egui::UiKind::Menu);
                                egui::Popup::close_all(ui.ctx());
                            }
                        }
                    });
                }
            });
        let save = Icon::Plus.button(ui, tr("Save a Bible style", "Сохранить стиль Библии"));
        egui::Popup::from_toggle_button_response(&save)
            .width(245.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(245.);
                ui.strong(tr("Save Bible style", "Сохранить стиль Библии"));
                let name = &mut view.nav.save_name;
                ui.add(
                    egui::TextEdit::singleline(name)
                        .char_limit(64)
                        .hint_text(tr("Style name", "Название стиля")),
                );
                let key = name.trim().to_owned();
                let saved = &mut view.preferences.stored;
                let idx = saved.iter().position(|(n, _)| n == &key);
                let allowed = !key.is_empty() && (idx.is_some() || saved.len() < 16);
                if ui
                    .add_enabled(
                        allowed,
                        egui::Button::new(if idx.is_some() {
                            tr("Update style", "Обновить стиль")
                        } else {
                            tr("Save", "Сохранить")
                        }),
                    )
                    .clicked()
                {
                    if let Some(i) = idx {
                        saved[i].1 = look.clone();
                    } else {
                        saved.push((key, look.clone()));
                    }
                    name.clear();
                    ui.close();
                }
                if !saved.is_empty() {
                    ui.separator();
                    let mut remove = None;
                    for (i, (key, _)) in saved.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if Icon::Clear
                                .button(ui, tr("Remove saved style", "Удалить сохранённый стиль"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                            if ui.selectable_label(name == key, key).clicked() {
                                name.clone_from(key);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        saved.remove(i);
                    }
                }
            });
    });
    if let Some(next) = replacement {
        *view.look_mut() = next;
    }
}

impl App {
    fn scripture_inspector(&mut self, ui: &mut Ui, view: &mut BibleView) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        ui.spacing_mut().interact_size.y = 23.;
        ui.spacing_mut().item_spacing = vec2(5., 5.);
        ui.spacing_mut().combo_width = 56.;
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(83);
        ui.strong(tr("Bible style", "Оформление Библии"));
        choose_look(ui, view, &self.workspace);
        let mut local = view.local_index().is_some();
        let enabled = self.passage_ready(view) && (local || view.preferences.custom.len() < 32);
        if ui
            .add_enabled(
                enabled,
                egui::Checkbox::new(
                    &mut local,
                    tr("Only for this passage", "Только для этого отрывка"),
                ),
            )
            .on_hover_text(tr(
                "When unchecked, use the shared style",
                "Снимите флажок, чтобы вернуться к общему стилю",
            ))
            .changed()
        {
            view.local_style(local);
        }
        ui.horizontal(|ui| {
            let roles = [
                tr("Verse", "Стих"),
                tr("Reference", "Ссылка"),
                tr("Translation", "Перевод"),
            ];
            for (i, label) in roles.into_iter().enumerate() {
                if ui.selectable_value(&mut view.nav.role, i, label).clicked() {
                    if i == 1 && view.look().reference == 0 {
                        view.look_mut().reference = 2;
                    }
                    if i == 2 && view.extra.is_empty() {
                        view.look_mut().translation = true;
                        view.look_mut().separate_translation = true;
                    }
                }
            }
        });
        let role = view.nav.role;
        if role == 1 {
            let mut id = view.look().reference;
            let list = [
                tr("Hidden", "Без ссылки"),
                tr("On each verse", "На каждом стихе"),
                tr("On every slide", "Отрывок на каждом слайде"),
                tr("On the last slide", "На последнем слайде"),
            ];
            egui::ComboBox::from_id_salt("caption-kind")
                .width(ui.available_width())
                .selected_text(list[usize::from(id.min(3))])
                .show_ui(ui, |ui| {
                    for (i, label) in list.iter().enumerate() {
                        ui.selectable_value(&mut id, i as u8, *label);
                    }
                });
            if id == 1 {
                view.look_mut().split = true;
            }
            view.look_mut().reference = id;
        }
        if role == 2 && !view.extra.is_empty() {
            ui.small(tr(
                "Each translation has a column heading.",
                "У каждого перевода свой заголовок колонки.",
            ));
        }
        if role == 2 && view.extra.is_empty() {
            ui.checkbox(
                &mut view.look_mut().translation,
                tr("Show translation", "Показывать перевод"),
            );
            ui.checkbox(
                &mut view.look_mut().separate_translation,
                tr("Separate box", "Отдельный блок"),
            );
        }
        if role == 0 {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut view.look_mut().numbers, tr("Numbers", "Номера"));
                if ui
                    .checkbox(
                        &mut view.look_mut().split,
                        tr("One verse per slide", "По стихам"),
                    )
                    .changed()
                    && !view.look().split
                    && view.look().reference == 1
                {
                    view.look_mut().reference = 2;
                }
            });
            if view.look().numbers {
                ui.horizontal(|ui| {
                    let look = view.look_mut();
                    let mut color = look.number_color.unwrap_or([255, 210, 124, 255]);
                    if ui
                        .color_edit_button_srgba_unmultiplied(&mut color)
                        .on_hover_text(tr("Verse number color", "Цвет номера стиха"))
                        .changed()
                    {
                        look.number_color = Some(color);
                    }
                    let mut percent = look.number_scale * 100.;
                    if ui
                        .add(
                            egui::DragValue::new(&mut percent)
                                .range(30.0..=150.)
                                .suffix("%"),
                        )
                        .changed()
                    {
                        look.number_scale = percent / 100.;
                    }
                    ui.toggle_value(&mut look.number_bold, RichText::new("B").strong());
                    if ui.small_button(tr("Reset", "Сброс")).clicked() {
                        look.number_bold = false;
                        look.number_scale = 1.;
                        look.number_color = None;
                    }
                });
            }
        }
        bind_box(ui, view, &self.workspace);
        let mut options = view.options.clone();
        options.look = view.look().clone();
        let layout = PageLayout::resolve(
            &options,
            &self.workspace,
            &view.nav.gallery,
            view.extra.len() + 1,
        );
        let block = &layout.blocks[role];
        let mut rect = block.rect;
        let mut text = text_of(block).clone();
        ui.horizontal(|ui| {
            ui.label(tr("Background", "Фон"));
            let mut background = layout.background();
            if ui
                .color_edit_button_srgba_unmultiplied(&mut background)
                .changed()
            {
                view.look_mut().background = Some(background);
            }
            if ui
                .small_button(tr("Reset block", "Сбросить блок"))
                .clicked()
            {
                view.look_mut().blocks[role] = Default::default();
            }
        });
        if role != 2 || view.extra.is_empty() {
            geometry(ui, &mut rect, ru);
        }
        if rect != block.rect {
            view.look_mut().blocks[role].rect = Some(in_frame(rect));
        }
        ui.push_id(("scripture-text", role), |ui| {
            text_palette::controls(ui, &mut text, ru, true, &mut self.renderer);
        });
        if &text != text_of(block) {
            view.look_mut().blocks[role].text = Some(text);
        }
    }

    pub(super) fn format_passage(
        &mut self,
        ui: &mut Ui,
        view: &mut BibleView,
        catalog: &[Translation],
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let bounds = ui.available_rect_before_wrap();
        let inspector_width = (bounds.width() * 0.32)
            .clamp(239., 316.)
            .min(bounds.width() * 0.55);
        let inspector = Area::from_min_max(
            pos2(bounds.right() - inspector_width, bounds.top()),
            bounds.max,
        );
        ui.painter()
            .rect_filled(inspector, 3., Color32::from_gray(51));
        let pane = inspector.shrink(8.);
        ui.scope_builder(
            UiBuilder::new().id_salt("bible-inspector").max_rect(pane),
            |ui| {
                ui.set_clip_rect(pane.intersect(ui.clip_rect()));
                egui::ScrollArea::vertical()
                    .id_salt("inspector-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.scripture_inspector(ui, view));
            },
        );
        self.prepare_passage(view, catalog);
        let main = Area::from_min_max(bounds.min, pos2(inspector.left() - 9., bounds.bottom()));
        let mut command = false;
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("bible-style-preview")
                .max_rect(main),
            |ui| {
                ui.set_clip_rect(main.intersect(ui.clip_rect()));
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr("Preview", "Предпросмотр"));
                    if let Some(slide) = view.slides.get(view.nav.page) {
                        ui.label(&slide.name);
                    }
                });
                let area =
                    Area::from_min_max(ui.cursor().min, pos2(main.right(), main.bottom() - 81.));
                let frame = presenter_render::fit_rect(area, 1920., 1080.);
                ui.painter().rect_filled(frame, 0., Color32::BLACK);
                if let Some(s) = view.slides.get(view.nav.page) {
                    paint_thumbnail(&mut self.renderer, ui, frame, s, &Default::default());
                    self.bible_handles(ui, view, frame);
                }
                let bottom = Area::from_min_max(pos2(main.left(), frame.bottom() + 7.), main.max);
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(bottom)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("‹").clicked() {
                                view.nav.page = view.nav.page.saturating_sub(1);
                                view.nav.reveal = true;
                            }
                            ui.label(format!(
                                "{} / {}",
                                (view.nav.page + 1).min(view.slides.len()),
                                view.slides.len()
                            ));
                            if ui.button("›").clicked() && view.nav.page + 1 < view.slides.len() {
                                view.nav.page += 1;
                                view.nav.reveal = true;
                            }
                            if ui
                                .add_enabled(
                                    self.client.connected() && self.passage_ready(view),
                                    egui::Button::new(
                                        RichText::new(tr("Show", "Показать")).color(Color32::WHITE),
                                    )
                                    .fill(BLUE),
                                )
                                .clicked()
                            {
                                command = true;
                            }
                        });
                        ui.small(tr(
                            "Drag a block to move it. Drag its corner to resize.",
                            "Перетащите блок за текст или измените размер за угол.",
                        ));
                    },
                );
            },
        );
        if command {
            self.take_passage(view);
        }
    }
    fn bible_handles(&self, ui: &mut Ui, view: &mut BibleView, frame: Area) {
        let mut opts = view.options.clone();
        opts.look = view.look().clone();
        let layout = PageLayout::resolve(
            &opts,
            &self.workspace,
            &view.nav.gallery,
            view.extra.len() + 1,
        );
        let scale = frame.width() / 1920.;
        if scale <= 0. {
            return;
        }
        let mut edits = None;
        for (i, block) in layout.blocks.iter().enumerate() {
            if i == 1
                && opts.look.reference == 0
                && !(opts.look.translation && !opts.look.separate_translation)
            {
                continue;
            }
            if i == 2
                && (!view.extra.is_empty()
                    || !opts.look.translation
                    || !opts.look.separate_translation)
            {
                continue;
            }
            let r = block.rect;
            let area = Area::from_min_size(
                frame.min + vec2(r.x, r.y) * scale,
                vec2(r.width, r.height) * scale,
            );
            let handle = Area::from_center_size(area.right_bottom(), Vec2::splat(11.));
            let shift = ui
                .interact(
                    area.intersect(frame),
                    ui.id().with(("block", i)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::Move);
            let selected = i == view.nav.role;
            ui.painter().rect_stroke(
                area,
                0.,
                Stroke::new(
                    if selected { 1.75 } else { 1. },
                    if selected {
                        Color32::from_rgb(102, 181, 255)
                    } else {
                        Color32::from_white_alpha(95)
                    },
                ),
                StrokeKind::Inside,
            );
            let mut resize = None;
            if selected {
                ui.painter().rect_filled(handle, 1., BLUE);
                resize = Some(
                    ui.interact(handle, ui.id().with(("resize", i)), Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeNwSe),
                );
            }
            for (hit, sizing) in
                std::iter::once((&shift, false)).chain(resize.as_ref().map(|r| (r, true)))
            {
                if hit.clicked() || hit.drag_started() {
                    view.nav.role = i;
                }
                if hit.dragged() {
                    let delta = hit.drag_delta() / scale;
                    let mut rect = r;
                    if sizing {
                        rect.width = (r.width + delta.x).clamp(40., (1920. - r.x).max(40.));
                        rect.height = (r.height + delta.y).clamp(24., (1080. - r.y).max(24.));
                    } else {
                        rect.x += delta.x;
                        rect.y += delta.y;
                    }
                    edits = Some((i, in_frame(rect)));
                }
            }
        }
        if let Some((i, rect)) = edits {
            view.look_mut().blocks[i].rect = Some(rect);
        }
    }
}
