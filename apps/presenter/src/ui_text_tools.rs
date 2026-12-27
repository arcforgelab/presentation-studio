//! Fast formatting of the selected text object without leaving Show mode.
use super::*;
impl App {
    pub(super) fn quick_text_tools(&mut self, ctx: &egui::Context) {
        if !self.ui_state.text_tools_open {
            return;
        }
        if self.ui_state.desktop_layout {
            self.desktop_text_palette(ctx);
            return;
        }
        let Some(slide) = self.slide().cloned() else {
            self.ui_state.text_tools_open = false;
            return;
        };
        let selected = self
            .selected_object
            .filter(|i| {
                slide
                    .objects
                    .get(*i)
                    .is_some_and(|o| matches!(o.content, ObjectContent::Text { .. }))
            })
            .or_else(|| {
                slide
                    .objects
                    .iter()
                    .position(|o| matches!(o.content, ObjectContent::Text { .. }))
            });
        let mut open = true;
        let mut edit = None;
        egui::Window::new(self.tr("Text", "Текст"))
            .id(egui::Id::new("quick_text_tools"))
            .open(&mut open)
            .default_pos(egui::pos2(65., 50.))
            .default_width(310.)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                let Some(index) = selected else {
                    ui.label(self.tr(
                        "This slide has no text objects",
                        "На этом слайде нет текстовых объектов",
                    ));
                    return;
                };
                let mut object = index;
                egui::ComboBox::from_id_salt("quick_text_object")
                    .width(ui.available_width())
                    .selected_text(&slide.objects[index].name)
                    .show_ui(ui, |ui| {
                        for (i, o) in slide
                            .objects
                            .iter()
                            .enumerate()
                            .filter(|(_, o)| matches!(o.content, ObjectContent::Text { .. }))
                        {
                            ui.selectable_value(&mut object, i, &o.name);
                        }
                    });
                self.selected_object = Some(object);
                let ObjectContent::Text { text: original } = &slide.objects[object].content else {
                    return;
                };
                let mut text = original.clone();
                ui.horizontal(|ui| {
                    ui.label(self.tr("Font", "Шрифт"));
                    ui.add(
                        egui::TextEdit::singleline(&mut text.font_family)
                            .char_limit(128)
                            .desired_width(190.),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(self.tr("Size", "Размер"));
                    ui.add(
                        egui::DragValue::new(&mut text.font_size)
                            .range(0.1..=4096.)
                            .speed(0.5),
                    );
                    ui.color_edit_button_srgba_unmultiplied(&mut text.color);
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut text.bold, self.tr("Bold", "Жирный"));
                    ui.checkbox(&mut text.italic, self.tr("Italic", "Курсив"));
                });
                ui.horizontal(|ui| {
                    for (align, en, ru) in [
                        (TextAlign::Left, "Left", "Слева"),
                        (TextAlign::Center, "Center", "По центру"),
                        (TextAlign::Right, "Right", "Справа"),
                    ] {
                        ui.selectable_value(&mut text.align, align, self.tr(en, ru));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(self.tr("Line spacing", "Интерлиньяж"));
                    ui.add(
                        egui::DragValue::new(&mut text.line_height)
                            .range(0.1..=10.)
                            .speed(0.01),
                    );
                });
                ui.separator();
                if ui
                    .button(self.tr("Open full editor…", "Открыть полный редактор…"))
                    .clicked()
                {
                    self.mode = Mode::Edit;
                }
                if &text != original {
                    edit = Some((object, text));
                }
            });
        self.ui_state.text_tools_open = open;
        if let Some((index, text)) = edit {
            self.checkpoint();
            if let Some(object) = self
                .workspace
                .presentations
                .get_mut(self.selected_presentation)
                .and_then(|p| p.slides.get_mut(self.selected_slide))
                .and_then(|s| s.objects.get_mut(index))
            {
                object.content = ObjectContent::Text { text };
            }
        }
    }
}
