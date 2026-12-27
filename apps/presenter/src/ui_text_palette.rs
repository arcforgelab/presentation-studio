//! Compact typography controls shared by the desktop toolbar and inspector.
use super::*;
use egui::{Align, FontId, Layout, Ui, vec2};

fn switch(ui: &mut Ui, label: &str, value: &mut bool, ru: bool) {
    ui.horizontal(|ui| {
        ui.add_sized([ui.available_width() - 93., 22.], egui::Label::new(label));
        for (v, name) in [
            (true, if ru { "Вкл." } else { "On" }),
            (false, if ru { "Выкл." } else { "Off" }),
        ] {
            if ui
                .add_sized(
                    [44., 22.],
                    egui::Button::new(name)
                        .fill(if *value == v {
                            Color32::from_rgb(55, 109, 159)
                        } else {
                            Color32::from_gray(109)
                        })
                        .corner_radius(0.),
                )
                .clicked()
            {
                *value = v;
            }
        }
    });
}
pub(super) fn align_button(
    ui: &mut Ui,
    width: f32,
    label: &str,
    index: usize,
    selected: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 21.), Sense::click());
    let fill = if selected {
        Color32::from_rgb(55, 109, 159)
    } else if resp.hovered() {
        Color32::from_gray(126)
    } else {
        Color32::from_gray(107)
    };
    let p = ui.painter();
    p.rect_filled(rect, 0., fill);
    let pt = rect.center();
    let line = |a, b, c, d| {
        p.line_segment(
            [pt + vec2(a, b), pt + vec2(c, d)],
            Stroke::new(1.2, Color32::from_gray(225)),
        );
    };
    if index < 4 {
        for (i, w) in [16., 11., 14., 9.].into_iter().enumerate() {
            let w = if index == 3 { 16. } else { w };
            let x = [-8., -w / 2., 8. - w, -8.][index];
            let y = i as f32 * 3.6 - 5.4;
            line(x, y, x + w, y);
        }
    } else {
        let y = (index as f32 - 5.) * 6.;
        line(-8., y, 8., y);
        if index != 4 {
            line(0., -6., 0., y - 1.);
            line(-2.5, y - 3., 0., y - 1.);
            line(2.5, y - 3., 0., y - 1.);
        }
        if index != 6 {
            line(0., 6., 0., y + 1.);
            line(-2.5, y + 3., 0., y + 1.);
            line(2.5, y + 3., 0., y + 1.);
        }
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    resp.on_hover_text(label).clicked()
}
fn number(ui: &mut Ui, v: &mut f32, max: f32, suffix: &str) {
    ui.add_sized(
        [63., 22.],
        egui::DragValue::new(v)
            .range(0.0..=max)
            .clamp_existing_to_range(false)
            .speed(0.3)
            .suffix(suffix),
    );
}

pub(crate) fn controls(
    ui: &mut Ui,
    text: &mut presenter_core::RichText,
    ru: bool,
    advanced: bool,
    renderer: &mut Renderer,
) {
    let tr = |en, rus| if ru { rus } else { en };
    let width = ui.available_width();
    ui.spacing_mut().item_spacing = vec2(2., if advanced { 5. } else { 3.0 });
    ui.spacing_mut().button_padding = vec2(3., 1.);
    ui.spacing_mut().combo_width = 38.;
    ui.spacing_mut().interact_size.y = 22.;
    ui.visuals_mut().extreme_bg_color = Color32::from_gray(35);
    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(107);
    ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
    ui.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    ui.label(tr("Font", "Шрифт"));
    ui.horizontal(|ui| {
        ui.add_sized(
            [width - 24., 22.],
            egui::TextEdit::singleline(&mut text.font_family)
                .background_color(Color32::from_gray(107))
                .hint_text(tr("Typeface", "Гарнитура"))
                .char_limit(128),
        );
        let arrow = ui.add_sized([21., 22.], egui::Button::new("▾"));
        egui::Popup::menu(&arrow)
            .width(218.)
            .align(egui::RectAlign::BOTTOM_END)
            .show(|ui| {
                let names = renderer.font_families();
                ui.set_width(218.);
                egui::ScrollArea::vertical().max_height(310.).show_rows(
                    ui,
                    20.,
                    names.len(),
                    |ui, range| {
                        for i in range {
                            let font = &names[i];
                            if ui
                                .add_sized(
                                    [209., 20.],
                                    egui::Button::selectable(&text.font_family == font, font)
                                        .truncate(),
                                )
                                .on_hover_text(font)
                                .clicked()
                            {
                                text.font_family.clone_from(font);
                                ui.close();
                            }
                        }
                    },
                );
            });
    });
    ui.horizontal(|ui| {
        let faces = [
            tr("Regular", "Обычный"),
            tr("Bold", "Полужирный"),
            tr("Italic", "Курсив"),
            tr("Bold italic", "Полужирный курсив"),
        ];
        let active = usize::from(text.bold) + 2 * usize::from(text.italic);
        egui::ComboBox::from_id_salt("face")
            .width(width - 72.)
            .selected_text(faces[active])
            .show_ui(ui, |ui| {
                for (i, name) in faces.iter().enumerate() {
                    if ui.selectable_label(i == active, *name).clicked() {
                        text.bold = i & 1 != 0;
                        text.italic = i & 2 != 0;
                        ui.close();
                    }
                }
            });
        ui.spacing_mut().interact_size = vec2(65., 22.);
        ui.color_edit_button_srgba_unmultiplied(&mut text.color)
            .on_hover_text(tr("Text color", "Цвет текста"));
    });
    if advanced {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(34., 22.);
            ui.toggle_value(&mut text.bold, egui::RichText::new("B").strong())
                .on_hover_text(tr("Bold", "Полужирный"));
            ui.toggle_value(&mut text.italic, egui::RichText::new("I").italics())
                .on_hover_text(tr("Italic", "Курсив"));
            ui.toggle_value(
                &mut text.effects.underline,
                egui::RichText::new("U").underline(),
            )
            .on_hover_text(tr("Underline", "Подчеркивание"));
            ui.toggle_value(
                &mut text.effects.strikethrough,
                egui::RichText::new("S").strikethrough(),
            )
            .on_hover_text(tr("Strike through", "Зачеркивание"));
            let btn = Icon::Settings.button(ui, tr("Text settings", "Параметры текста"));
            egui::Popup::from_toggle_button_response(&btn)
                .width(254.)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(247.);
                    egui::Grid::new("text-geometry")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(tr("Letter spacing", "Межсимвольный интервал"));
                            ui.add(
                                egui::DragValue::new(&mut text.effects.tracking)
                                    .speed(0.05)
                                    .range(-120.0..=240.)
                                    .clamp_existing_to_range(false),
                            );
                            ui.end_row();
                            ui.label(tr("Line height", "Высота строки"));
                            ui.add(
                                egui::DragValue::new(&mut text.line_height)
                                    .speed(0.01)
                                    .range(0.1..=10.),
                            );
                            ui.end_row();
                            for (value, label) in [
                                (&mut text.insets.top, tr("Top", "Отступ сверху")),
                                (&mut text.insets.left, tr("Left", "Отступ слева")),
                                (&mut text.insets.bottom, tr("Bottom", "Отступ снизу")),
                                (&mut text.insets.right, tr("Right", "Отступ справа")),
                            ] {
                                ui.label(label);
                                number(ui, value, 32768., "");
                                ui.end_row();
                            }
                        });
                });
        });
    }
    ui.horizontal(|ui| {
        let w = (width - 73.) / 2.;
        if ui
            .add_sized(
                [w, 22.],
                egui::Button::selectable(text.capitalization == TextCapitalization::None, "Aa"),
            )
            .clicked()
        {
            text.capitalization = TextCapitalization::None;
        }
        if ui
            .add_sized(
                [w, 22.],
                egui::Button::selectable(text.capitalization == TextCapitalization::AllCaps, "AA"),
            )
            .clicked()
        {
            text.capitalization = TextCapitalization::AllCaps;
        }
        ui.add_sized(
            [67., 22.],
            egui::DragValue::new(&mut text.font_size)
                .speed(0.5)
                .range(0.1..=4096.)
                .suffix(" pt"),
        );
    });
    ui.horizontal(|ui| {
        ui.add_sized(
            [width - 72., 12.],
            egui::Label::new(egui::RichText::new(tr("Capitalization", "Капитализация")).size(10.)),
        );
        ui.add_sized(
            [67., 12.],
            egui::Label::new(egui::RichText::new(tr("Size", "Размер")).size(10.)),
        );
    });
    if advanced {
        for (key, names, active) in [
            (
                tr("Case", "Регистр"),
                vec![
                    tr("None", "Нет"),
                    tr("All caps", "Все заглавные"),
                    tr("Title case", "Как заголовок"),
                    tr("Start case", "Начало каждого слова"),
                ],
                text.capitalization as usize,
            ),
            (
                tr("Scale", "Масштаб"),
                vec![
                    tr("None", "Нет"),
                    tr("Down", "Уменьшать"),
                    tr("Up", "Увеличивать"),
                    tr("Up or down", "По размеру блока"),
                ],
                text.fit as usize,
            ),
            (
                tr("Line breaks", "Переносы"),
                vec![
                    tr("None", "Нет"),
                    tr("Single line", "Убрать переносы"),
                    tr("Word per line", "По слову на строку"),
                    tr("Character per line", "По символу на строку"),
                    tr("Replace", "Заменить"),
                ],
                text.effects.transform as usize,
            ),
        ] {
            ui.horizontal(|ui| {
                ui.add_sized([76., 22.], egui::Label::new(key));
                egui::ComboBox::from_id_salt(key)
                    .width(width - 80.)
                    .selected_text(names[active])
                    .show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            if ui.selectable_label(i == active, *n).clicked() {
                                if key == tr("Scale", "Масштаб") {
                                    text.fit = [
                                        TextFit::None,
                                        TextFit::Down,
                                        TextFit::Up,
                                        TextFit::UpDown,
                                    ][i];
                                } else if key == tr("Case", "Регистр") {
                                    text.capitalization = [
                                        TextCapitalization::None,
                                        TextCapitalization::AllCaps,
                                        TextCapitalization::TitleCase,
                                        TextCapitalization::StartCase,
                                    ][i];
                                } else {
                                    text.effects.transform = [
                                        LineTransform::None,
                                        LineTransform::SingleLine,
                                        LineTransform::WordPerLine,
                                        LineTransform::CharacterPerLine,
                                        LineTransform::Replace,
                                    ][i];
                                }
                                ui.close();
                            }
                        }
                    });
            });
        }
        if text.effects.transform == LineTransform::Replace {
            ui.add(
                egui::TextEdit::singleline(&mut text.effects.delimiter)
                    .hint_text(tr("Delimiter", "Разделитель"))
                    .char_limit(40),
            );
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        for (i, (alignment, label)) in [
            (TextAlign::Left, tr("Left", "По левому краю")),
            (TextAlign::Center, tr("Center", "По центру")),
            (TextAlign::Right, tr("Right", "По правому краю")),
            (TextAlign::Justify, tr("Justify", "По ширине")),
        ]
        .into_iter()
        .enumerate()
        {
            if align_button(ui, (width - 6.) / 4., label, i, text.align == alignment) {
                text.align = alignment;
            }
        }
    });
    ui.horizontal(|ui| {
        for (i, (alignment, label)) in [
            (TextVerticalAlign::Top, tr("Top", "Сверху")),
            (TextVerticalAlign::Middle, tr("Middle", "По центру")),
            (TextVerticalAlign::Bottom, tr("Bottom", "Снизу")),
        ]
        .into_iter()
        .enumerate()
        {
            if align_button(
                ui,
                (width - 4.) / 3.,
                label,
                i + 4,
                text.vertical_align == alignment,
            ) {
                text.vertical_align = alignment;
            }
        }
    });
    ui.separator();
    let f = &mut text.effects;
    let mut stroke = f.outline_width > 0.;
    switch(ui, tr("Outline", "Контур"), &mut stroke, ru);
    if stroke && f.outline_width <= 0. {
        f.outline_width = 2.;
    } else if !stroke {
        f.outline_width = 0.;
    }
    ui.add_enabled_ui(stroke, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(width - 142.);
            number(ui, &mut f.outline_width, 96., "");
            ui.spacing_mut().interact_size = vec2(66., 22.);
            ui.color_edit_button_srgba_unmultiplied(&mut f.outline_color);
        });
        ui.horizontal(|ui| {
            ui.add_space(width - 133.);
            ui.small(tr("Width", "Толщина"));
        });
    });
    ui.separator();
    switch(ui, tr("Shadow", "Тень"), &mut f.shadow, ru);
    ui.add_enabled_ui(f.shadow, |ui| {
        ui.horizontal(|ui| {
            number(ui, &mut f.shadow_radius, 150., "");
            let mut percent = f.shadow_opacity * 100.;
            if ui
                .add_sized(
                    [65., 22.],
                    egui::DragValue::new(&mut percent)
                        .range(0.0..=100.)
                        .suffix("%"),
                )
                .changed()
            {
                f.shadow_opacity = percent / 100.;
            }
            ui.spacing_mut().interact_size = vec2(68., 22.);
            ui.color_edit_button_srgba_unmultiplied(&mut f.shadow_color);
        });
        ui.horizontal(|ui| {
            for name in [tr("Blur", "Размытие"), tr("Opacity", "Непрозрачность")]
            {
                ui.add_sized(
                    [65., 12.],
                    egui::Label::new(egui::RichText::new(name).size(9.6)),
                );
            }
        });
        ui.horizontal(|ui| {
            let (r, a) = ui.allocate_exact_size(vec2(width - 142., 20.), Sense::click_and_drag());
            let center = r.right_center() - vec2(17., 0.);
            if let Some(p) = a.interact_pointer_pos() {
                let d = p - center;
                f.shadow_angle = d.angle().to_degrees().rem_euclid(360.);
            }
            ui.painter()
                .circle_filled(center, 9., Color32::from_gray(105));
            ui.painter().circle_filled(
                center + egui::Vec2::angled(f.shadow_angle.to_radians()) * 5.,
                2.,
                Color32::WHITE,
            );
            number(ui, &mut f.shadow_angle, 360., "°");
            number(ui, &mut f.shadow_offset, 1024., "");
        });
        ui.horizontal(|ui| {
            ui.add_space(width - 142.);
            for name in [tr("Angle", "Угол"), tr("Offset", "Смещение")] {
                ui.add_sized(
                    [65., 12.],
                    egui::Label::new(egui::RichText::new(name).size(10.)),
                );
            }
        });
    });
}
pub(super) fn popover(
    ctx: &egui::Context,
    id: &str,
    x: f32,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let pos = egui::pos2(x * (ctx.content_rect().width() / 1384.).clamp(0.6, 1.), 63.);
    let shown = egui::Area::new(egui::Id::new(id))
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .movable(false)
        .default_width(width)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_gray(46))
                .inner_margin(10)
                .corner_radius(5.)
                .stroke(Stroke::new(1., Color32::from_gray(97)))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(width - 22.);
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Body, FontId::proportional(12.));
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Button, FontId::proportional(12.));
                    ui.with_layout(Layout::top_down(Align::Min), body);
                });
        });
    ctx.input(|i| i.key_pressed(egui::Key::Escape) && !egui::Popup::is_any_open(ctx))
        || shown.response.clicked_elsewhere()
            && ctx.pointer_interact_pos().is_some_and(|p| {
                let scale = (ctx.content_rect().width() / 1384.).clamp(0.6, 1.);
                let anchor = if x < 100. { 104. } else { 166. };
                p.y < 24.
                    || p.y < 86. && (p.x - anchor * scale).abs() > 31. * scale
                    || p.y > 86.
                        && !egui::Popup::is_any_open(ctx)
                        && ctx
                            .layer_id_at(p)
                            .is_none_or(|layer| layer.order != egui::Order::Foreground)
            })
}
impl App {
    pub(super) fn desktop_text_palette(&mut self, ctx: &egui::Context) {
        let ru = self.workspace.language == "ru";
        let mut targets = Vec::new();
        let mut current = None;
        if let Some(p) = self.selected() {
            let selected = self.selected_slide_indices();
            let object_ids = self.editor_selection(ctx);
            for index in selected {
                if let Some(slide) = p.slides.get(index) {
                    for (i, o) in slide.objects.iter().enumerate() {
                        if o.appearance.locked
                            || (self.mode == Mode::Edit
                                && !object_ids.is_empty()
                                && !object_ids.contains(&o.id))
                        {
                            continue;
                        }
                        if let ObjectContent::Text { text } = &o.content {
                            if current.is_none() {
                                current = Some(text.clone());
                            }
                            targets.push((index, i));
                        }
                    }
                }
            }
        }
        let mut text = current.clone().unwrap_or_default();
        let close = popover(ctx, "desktop-text", 65., 238., |ui| {
            ui.add_enabled_ui(current.is_some(), |ui| {
                controls(ui, &mut text, ru, false, &mut self.renderer);
            });
        });
        if current.as_ref().is_some_and(|o| o != &text) {
            let old = current.unwrap();
            self.checkpoint();
            for (s, i) in targets {
                if let ObjectContent::Text { text: t } =
                    &mut self.workspace.presentations[self.selected_presentation].slides[s].objects
                        [i]
                        .content
                {
                    apply_style_changes(t, &old, &text);
                }
            }
        }
        if close {
            self.ui_state.text_tools_open = false;
        }
    }
}
/// A mixed selection must not lose its existing sizes or span colors when the
/// operator changes an unrelated attribute such as vertical alignment.
pub(crate) fn apply_style_changes(
    t: &mut presenter_core::RichText,
    old: &presenter_core::RichText,
    new: &presenter_core::RichText,
) {
    macro_rules! update {
        ($($key:ident),*)=>{$(if old.$key!=new.$key{t.$key=new.$key.clone();})*}
    }
    update!(
        font_family,
        font_size,
        bold,
        italic,
        align,
        vertical_align,
        fit,
        line_height,
        capitalization,
        insets
    );
    for span in &mut t.spans {
        if old.font_size != new.font_size {
            span.font_size = None;
        }
        if old.color != new.color {
            span.color = None;
        }
        if old.bold != new.bold {
            span.bold = None;
        }
        if old.italic != new.italic {
            span.italic = None;
        }
    }
    update!(color);
    macro_rules! effect {
        ($($key:ident),*)=>{$(if old.effects.$key!=new.effects.$key{t.effects.$key=new.effects.$key.clone();})*}
    }
    effect!(
        underline,
        strikethrough,
        tracking,
        outline_width,
        outline_color,
        shadow,
        shadow_color,
        shadow_radius,
        shadow_opacity,
        shadow_angle,
        shadow_offset,
        transform,
        delimiter
    );
}
