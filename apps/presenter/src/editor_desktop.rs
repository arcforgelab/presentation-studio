//! Desktop editor chrome and its commands. All edits apply to the same
//! presentation snapshots as Show, Reflow, export and undo.
use super::*;
use crate::ui::{
    Icon,
    toolbar::{
        menu::{self, Action},
        popovers::row,
    },
};
use commands::{ObjectAction as OA, ViewState};
use egui::{Align, Align2, FontId, Layout, Ui, vec2};

const PANEL: Color32 = Color32::from_gray(34);
const BLUE: Color32 = Color32::from_rgb(0, 122, 246);
const TAB: Color32 = Color32::from_rgb(60, 111, 163);
const GOLD: Color32 = Color32::from_rgb(250, 220, 38);
const GRAY: Color32 = Color32::from_gray(177);

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    Presentation,
    #[default]
    Slide,
    Shape,
    Text,
    Build,
}
fn tab_key() -> egui::Id {
    egui::Id::new("desktop-editor-tab")
}
pub(super) fn activate_tab(ctx: &egui::Context, text: bool) {
    ctx.data_mut(|d| d.insert_temp(tab_key(), if text { Tab::Text } else { Tab::Shape }));
}
fn label(o: &SlideObject, ru: bool) -> String {
    if let ObjectContent::Text { text } = &o.content {
        if let Some(first) = text.text.trim().lines().next() {
            let mut head = first.chars().take(54).collect::<String>();
            if text.text.trim() != head {
                head.push('…');
            }
            return head;
        }
        if o.name.is_empty() || o.name == "Text" || o.name == "Текст" {
            return if ru { "Текст" } else { "Text" }.into();
        }
    }
    o.name.clone()
}
fn sep(ui: &mut Ui) {
    ui.add(egui::Separator::default().spacing(2.));
}
fn header(ui: &mut Ui, name: &str) -> egui::Response {
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    ui.painter().rect_filled(area, 0., PANEL);
    ui.painter()
        .with_clip_rect(area.intersect(ui.clip_rect()))
        .text(
            area.left_center() + vec2(6., 0.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.5),
            Color32::WHITE,
        );
    let button =
        egui::Rect::from_center_size(area.right_center() - vec2(15., 0.), Vec2::splat(24.));
    ui.painter().rect_filled(button, 0., PANEL);
    Icon::Plus.paint(ui, button.center(), 16., GRAY);
    r
}
fn checkbox_color(ui: &mut Ui, caption: &str, c: &mut Color) {
    let mut on = c[3] > 0;
    ui.horizontal(|ui| {
        if ui.checkbox(&mut on, caption).changed() {
            c[3] = if on { 255 } else { 0 };
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.color_edit_button_srgba_unmultiplied(c);
        });
    });
}
#[derive(Clone, Copy, PartialEq)]
enum Format {
    Bold,
    Italic,
    Underline,
    Strike,
    Larger,
    Smaller,
    Left,
    Right,
    Center,
    Justify,
    AllCaps,
    NoCaps,
    TitleCase,
    StartCase,
}
impl App {
    pub(super) fn desktop_navigator(&mut self, ui: &mut Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let canvas_only = matches!(p.category.as_str(), "CCLI" | "Mask");
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut swap = None;
        if !canvas_only {
            let names = matches!(p.category.as_str(), "Theme" | "Props");
            let height = (ui.available_height() * 0.76 - 31.).max(115.);
            let head = header(
                ui,
                if p.category == "Props" {
                    "Default Collection  ▾"
                } else {
                    &p.name
                },
            );
            if p.category == "Theme" {
                let x = head.rect.right_center() - vec2(55., 0.);
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(x, vec2(16., 18.)),
                    0.,
                    PANEL,
                );
                Icon::ChevronDown.paint(ui, x, 11., GRAY);
            }
            if head.clicked() {
                if names
                    && head
                        .interact_pointer_pos()
                        .is_some_and(|p| p.x < head.rect.right() - 32.)
                {
                    egui::Popup::open_id(ui.ctx(), head.id.with("source"));
                } else {
                    self.add_slide();
                }
            }
            if names {
                egui::Popup::from_response(&head)
                    .id(head.id.with("source"))
                    .open_memory(None)
                    .frame(menu::menu_frame_for(true))
                    .show(|ui| {
                        menu::desktop_menu_style(ui);
                        ui.set_width(204.);
                        for (i, doc) in self
                            .workspace
                            .presentations
                            .iter()
                            .enumerate()
                            .filter(|(_, doc)| doc.category == p.category)
                        {
                            if row(ui, &doc.name, "", doc.id == p.id, true).clicked() {
                                swap = Some(i);
                                ui.close();
                            }
                        }
                        sep(ui);
                        if ui.button(tr("Create new…", "Создать…")).clicked() {
                            self.create_document_kind(
                                &p.category,
                                if p.category == "Theme" {
                                    tr("New theme", "Новая тема")
                                } else {
                                    tr("Overlay", "Оверлей")
                                },
                            );
                            ui.close();
                        }
                    });
            }
            egui::ScrollArea::vertical()
                .id_salt(("editor-slides", &p.id))
                .auto_shrink([false, false])
                .max_height(height)
                .show(ui, |ui| {
                    let mut collapsed = false;
                    for (i, s) in p.slides.iter().enumerate() {
                        if !names && (i == 0 || s.group != p.slides[i - 1].group) {
                            let id = ui.id().with(("collapsed", &s.id));
                            collapsed = ui.data(|d| d.get_temp(id).unwrap_or(false));
                            let (r, h) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 30.),
                                Sense::click(),
                            );
                            if h.clicked() {
                                collapsed = !collapsed;
                                ui.data_mut(|d| d.insert_temp(id, collapsed));
                            }
                            let group = if s.group.is_empty() {
                                tr("Group", "Группа")
                            } else {
                                &s.group
                            };
                            (if collapsed {
                                Icon::ChevronRight
                            } else {
                                Icon::ChevronDown
                            })
                            .paint(
                                ui,
                                r.left_center() + vec2(11., 0.),
                                11.,
                                GRAY,
                            );
                            ui.painter()
                                .with_clip_rect(r.intersect(ui.clip_rect()))
                                .text(
                                    r.left_center() + vec2(24., 0.),
                                    Align2::LEFT_CENTER,
                                    group,
                                    brand::font(12., true),
                                    Color32::from_gray(217),
                                );
                        }
                        if collapsed {
                            continue;
                        }
                        let width = ui.available_width();
                        let w = (width - 31.).clamp(65., 223.);
                        let h = w * 9. / 16.;
                        let (area, hit) =
                            ui.allocate_exact_size(vec2(width, h + 36.), Sense::click_and_drag());
                        let preview = egui::Rect::from_center_size(
                            area.center_top() + vec2(0., 11. + h * 0.5),
                            vec2(w, h),
                        );
                        if ui.is_rect_visible(area) {
                            if self.selected_slide == i || hit.hovered() {
                                ui.painter().rect_filled(
                                    area,
                                    0.,
                                    if self.selected_slide == i {
                                        BLUE
                                    } else {
                                        Color32::from_gray(55)
                                    },
                                );
                            }
                            checker(ui, preview);
                            ui::paint_media_thumbnail(
                                &mut self.renderer,
                                &mut self.posters,
                                ui,
                                preview,
                                s,
                            );
                            if self.selected_slide == i {
                                ui.painter().rect_stroke(
                                    preview,
                                    0.,
                                    Stroke::new(2., GOLD),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            let caption = if names {
                                s.name.clone()
                            } else {
                                (i + 1).to_string()
                            };
                            let cap = egui::Rect::from_min_max(
                                area.left_bottom() - vec2(0., 22.),
                                area.max,
                            );
                            ui.painter()
                                .with_clip_rect(cap.intersect(ui.clip_rect()))
                                .text(
                                    if names {
                                        cap.center()
                                    } else {
                                        cap.left_center() + vec2(7., 0.)
                                    },
                                    if names {
                                        Align2::CENTER_CENTER
                                    } else {
                                        Align2::LEFT_CENTER
                                    },
                                    caption,
                                    FontId::proportional(12.),
                                    Color32::WHITE,
                                );
                        }
                        if hit.clicked() || hit.secondary_clicked() {
                            self.selected_slide = i;
                            self.editor_select_index(ui.ctx(), None, false);
                            self.ui_state.slide_selection.clear();
                            self.features.playback_selection = None;
                        }
                        if hit.drag_started() {
                            hit.dnd_set_drag_payload(EditorSlide(i, p.id.clone()));
                        }
                        if let Some(payload) = hit.dnd_release_payload::<EditorSlide>()
                            && payload.1 == p.id
                            && payload.0 != i
                            && payload.0 < p.slides.len()
                        {
                            self.checkpoint();
                            let slides = &mut self.workspace.presentations
                                [self.selected_presentation]
                                .slides;
                            let copy = slides.remove(payload.0);
                            slides.insert(i, copy);
                            self.selected_slide = i;
                            self.selected_object = None;
                        }
                        egui::Popup::context_menu(&hit)
                            .frame(menu::menu_frame_for(true))
                            .show(|ui| {
                                menu::desktop_menu_style(ui);
                                ui.set_width(297.);
                                if row(ui, tr("Themes", "Темы"), "", false, true).clicked() {
                                    self.show_theme_picker = true;
                                    ui.close();
                                }
                                sep(ui);
                                for (title, key, action) in [
                                    (tr("Copy", "Копировать"), "Ctrl+C", 0),
                                    (tr("Paste", "Вставить"), "Ctrl+V", 1),
                                    (tr("Duplicate", "Дублировать"), "Ctrl+D", 2),
                                    (tr("Delete", "Удалить"), "Delete", 3),
                                    (
                                        tr("Copy text style", "Копировать стиль текста"),
                                        "Alt+Shift+C",
                                        4,
                                    ),
                                    (
                                        tr("Paste text style", "Вставить стиль текста"),
                                        "Alt+Shift+V",
                                        5,
                                    ),
                                ] {
                                    let enabled = match action {
                                        1 => self.has_slide_clipboard(ui.ctx()),
                                        3 => p.slides.len() > 1,
                                        5 => self.menu_action_enabled(ui.ctx(), Action::PasteStyle),
                                        _ => true,
                                    };
                                    if row(ui, title, key, false, enabled).clicked() {
                                        match action {
                                            0 => self.menu_copy(ui.ctx()),
                                            1 => self.menu_paste(ui.ctx()),
                                            2 => self.duplicate_slide(i),
                                            3 => self.delete_selected_slides(),
                                            4 => self
                                                .execute_menu_action(ui.ctx(), Action::CopyStyle),
                                            _ => self
                                                .execute_menu_action(ui.ctx(), Action::PasteStyle),
                                        }
                                        ui.close();
                                    }
                                }
                                menu::desktop_menu_divider(ui);
                            });
                    }
                });
        }
        if let Some(index) = swap {
            self.select_document(index);
        }
        sep(ui);
        let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
        ui.painter().text(
            title.left_center() + vec2(5., 0.),
            Align2::LEFT_CENTER,
            tr("Objects", "Объекты"),
            FontId::proportional(12.),
            Color32::WHITE,
        );
        sep(ui);
        let Some(s) = self.slide().cloned() else {
            return;
        };
        let ids = self.editor_selection(ui.ctx());
        egui::ScrollArea::vertical()
            .id_salt("desktop-editor-objects")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, o) in s.objects.iter().enumerate().rev() {
                    let (r, hit) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 32.),
                        Sense::click_and_drag(),
                    );
                    let selected = ids.contains(&o.id);
                    let over = ui.rect_contains_pointer(r);
                    if selected || over {
                        ui.painter().rect_filled(
                            r,
                            0.,
                            if selected {
                                BLUE
                            } else {
                                Color32::from_gray(60)
                            },
                        );
                    }
                    let name = label(o, ru);
                    let icon = match &o.content {
                        ObjectContent::Text { .. } => Icon::Easy,
                        ObjectContent::Image { .. } => Icon::Media,
                        ObjectContent::Shape {
                            shape: ShapeKind::Ellipse,
                            ..
                        } => Icon::Circle,
                        _ => Icon::Theme,
                    };
                    let ink = if o.visible { Color32::WHITE } else { GRAY };
                    icon.paint(ui, r.left_center() + vec2(16., 0.), 20., ink);
                    let end = if over || o.appearance.locked || !o.visible {
                        45.
                    } else {
                        5.
                    };
                    let clip = egui::Rect::from_min_max(r.min, r.max - vec2(end, 0.));
                    ui.painter()
                        .with_clip_rect(clip.intersect(ui.clip_rect()))
                        .text(
                            r.left_center() + vec2(31., 0.),
                            Align2::LEFT_CENTER,
                            &name,
                            FontId::proportional(11.8),
                            ink,
                        );
                    if hit.clicked() || hit.secondary_clicked() && !selected {
                        self.editor_select_index(
                            ui.ctx(),
                            Some(i),
                            ui.input(|i| {
                                i.modifiers.shift || i.modifiers.command || i.modifiers.ctrl
                            }),
                        );
                    }
                    if hit.double_clicked() {
                        self.begin_inline_text(ui.ctx(), i);
                    }
                    if hit.drag_started() && !o.appearance.locked {
                        hit.dnd_set_drag_payload(EditorObject(i, s.id.clone()));
                    }
                    if let Some(src) = hit.dnd_release_payload::<EditorObject>()
                        && src.1 == s.id
                        && src.0 != i
                        && src.0 < s.objects.len()
                        && !o.appearance.locked
                    {
                        self.checkpoint();
                        let objects = &mut self.workspace.presentations[self.selected_presentation]
                            .slides[self.selected_slide]
                            .objects;
                        let item = objects.remove(src.0);
                        objects.insert(i, item);
                        self.editor_select_index(ui.ctx(), Some(i), false);
                    }
                    egui::Popup::context_menu(&hit)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| self.desktop_object_menu(ui));
                    for (j, action, tip) in [
                        (
                            0,
                            OA::ToggleLocked,
                            if o.appearance.locked {
                                tr("Unlock", "Открепить")
                            } else {
                                tr("Lock", "Закрепить")
                            },
                        ),
                        (
                            1,
                            OA::ToggleVisible,
                            if o.visible {
                                tr("Hide", "Скрыть")
                            } else {
                                tr("Show", "Показать")
                            },
                        ),
                    ] {
                        if !over
                            && (if j == 0 {
                                !o.appearance.locked
                            } else {
                                o.visible
                            })
                        {
                            continue;
                        }
                        let rect = egui::Rect::from_center_size(
                            r.right_center() - vec2(12. + 21. * j as f32, 0.),
                            vec2(21., 24.),
                        );
                        let resp = ui
                            .interact(rect, hit.id.with(j), Sense::click())
                            .on_hover_text(tip);
                        glyph(
                            ui,
                            rect.center(),
                            if j == 0 {
                                if o.appearance.locked {
                                    "\u{e2fa}"
                                } else {
                                    "\u{e300}"
                                }
                            } else if o.visible {
                                "\u{e224}"
                            } else {
                                "\u{e226}"
                            },
                            16.,
                            ink,
                        );
                        if resp.clicked() {
                            self.editor_select_index(ui.ctx(), Some(i), false);
                            self.editor_selected_action(action, ui.ctx());
                        }
                    }
                    hit.on_hover_text(name);
                }
            });
    }
    pub(super) fn begin_inline_text(&mut self, ctx: &egui::Context, index: usize) {
        if let Some(o) = self.slide().and_then(|s| s.objects.get(index))
            && !o.appearance.locked
            && o.visible
            && matches!(o.content, ObjectContent::Text { .. })
        {
            let id = o.id.clone();
            self.editor_select_index(ctx, Some(index), false);
            let mut state = ViewState::load(ctx);
            state.inline = Some(id);
            state.inline_focus = true;
            state.store(ctx);
            activate_tab(ctx, true);
        }
    }

    fn selected_format(&mut self, ctx: &egui::Context, action: Format) {
        let ids = self.editor_selection(ctx);
        let Some(source) = self.slide() else {
            return;
        };
        let mut slide = source.clone();
        for o in &mut slide.objects {
            if o.appearance.locked || !ids.is_empty() && !ids.contains(&o.id) {
                continue;
            }
            let ObjectContent::Text { text } = &mut o.content else {
                continue;
            };
            use Format::*;
            match action {
                Bold => text.bold = !text.bold,
                Italic => text.italic = !text.italic,
                Underline => text.effects.underline = !text.effects.underline,
                Strike => text.effects.strikethrough = !text.effects.strikethrough,
                Larger | Smaller => {
                    let delta = if action == Larger { 1. } else { -1. };
                    text.font_size = (text.font_size + delta).clamp(0.1, 4096.);
                    for span in &mut text.spans {
                        if let Some(x) = &mut span.font_size {
                            *x = (*x + delta).clamp(0.1, 4096.);
                        }
                    }
                }
                Left => text.align = TextAlign::Left,
                Right => text.align = TextAlign::Right,
                Center => text.align = TextAlign::Center,
                Justify => text.align = TextAlign::Justify,
                AllCaps => text.capitalization = TextCapitalization::AllCaps,
                NoCaps => text.capitalization = TextCapitalization::None,
                TitleCase => text.capitalization = TextCapitalization::TitleCase,
                StartCase => text.capitalization = TextCapitalization::StartCase,
            }
            if matches!(action, Bold | Italic) {
                for span in &mut text.spans {
                    if action == Bold {
                        span.bold = None;
                    } else {
                        span.italic = None;
                    }
                }
            }
        }
        if &slide != source {
            self.checkpoint();
            self.workspace.presentations[self.selected_presentation].slides[self.selected_slide] =
                slide;
        }
    }
    fn format_all(&mut self) {
        let Some(text) = self.selected_text().cloned() else {
            return;
        };
        self.checkpoint();
        for slide in &mut self.workspace.presentations[self.selected_presentation].slides {
            for obj in &mut slide.objects {
                if !obj.appearance.locked
                    && let ObjectContent::Text { text: t } = &mut obj.content
                {
                    let body = std::mem::take(&mut t.text);
                    *t = text.clone();
                    t.text = body;
                    t.spans.clear();
                }
            }
        }
    }
    fn insert_inline_text(&mut self, ctx: &egui::Context) {
        self.editor_insert_text();
        if let Some(index) = self.selected_object {
            self.begin_inline_text(ctx, index);
        }
    }
    pub(super) fn desktop_edit_keys(&mut self, ctx: &egui::Context) -> bool {
        use egui::{Key as K, Modifiers as M};
        if ctx.input_mut(|i| i.consume_key(M::NONE, K::T)) {
            self.insert_inline_text(ctx);
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(M::COMMAND, K::T)) {
            self.ui_state.text_tools_open = true;
            return true;
        }
        for (m, k, a) in [
            (M::SHIFT, K::F, OA::Front),
            (M::SHIFT, K::B, OA::Back),
            (M::ALT, K::F, OA::Forward),
            (M::ALT, K::B, OA::Backward),
        ] {
            if ctx.input_mut(|i| i.consume_key(M::COMMAND | m, k)) {
                self.editor_selected_action(a, ctx);
                return true;
            }
        }
        for (k, f) in [
            (K::B, Format::Bold),
            (K::I, Format::Italic),
            (K::U, Format::Underline),
            (K::Equals, Format::Larger),
            (K::Minus, Format::Smaller),
        ] {
            if ctx.input_mut(|i| i.consume_key(M::COMMAND, k)) {
                self.selected_format(ctx, f);
                return true;
            }
        }
        false
    }
    fn text_menu_actions(&mut self, ui: &mut Ui, short: bool) {
        use Format::*;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        menu::desktop_menu_style(ui);
        ui.set_width(if short { 229. } else { 349. });
        let has = self.selected_text().is_some();
        if !short {
            if row(
                ui,
                tr(
                    "Apply text style to all slides",
                    "Применить стиль текста ко всем слайдам",
                ),
                "",
                false,
                has,
            )
            .clicked()
            {
                self.format_all();
                ui.close();
            }
            sep(ui);
            if row(
                ui,
                tr("Change font", "Изменить шрифт"),
                "Ctrl+T",
                false,
                has,
            )
            .clicked()
            {
                self.ui_state.text_tools_open = true;
                ui.close();
            }
            sep(ui);
        }
        for (name, key, op) in [
            (tr("Bold", "Полужирный"), "Ctrl+B", Bold),
            (tr("Italic", "Курсив"), "Ctrl+I", Italic),
            (tr("Underline", "Подчеркивание"), "Ctrl+U", Underline),
            (tr("Strikethrough", "Зачеркивание"), "", Strike),
            (tr("Bigger", "Крупнее"), "Ctrl+=", Larger),
            (tr("Smaller", "Мельче"), "Ctrl+-", Smaller),
        ] {
            let checked = self.selected_text().is_some_and(|t| match op {
                Bold => t.bold,
                Italic => t.italic,
                Underline => t.effects.underline,
                Strike => t.effects.strikethrough,
                _ => false,
            });
            if row(ui, name, key, checked, has).clicked() {
                self.selected_format(ui.ctx(), op);
                ui.close();
            }
        }
        if !short {
            sep(ui);
            ui.menu_button(
                tr(
                    "         Character spacing",
                    "         Межсимвольный интервал",
                ),
                |ui| {
                    for (label, amount) in [
                        (tr("Tighter", "Уменьшить"), -1.),
                        (tr("Reset", "Сбросить"), 0.),
                        (tr("Looser", "Увеличить"), 1.),
                    ] {
                        if ui.button(label).clicked() {
                            let ids = self.editor_selection(ui.ctx());
                            if self.slide().is_some() {
                                self.checkpoint();
                                for o in &mut self.workspace.presentations
                                    [self.selected_presentation]
                                    .slides[self.selected_slide]
                                    .objects
                                {
                                    if !o.appearance.locked
                                        && (ids.is_empty() || ids.contains(&o.id))
                                        && let ObjectContent::Text { text } = &mut o.content
                                    {
                                        text.effects.tracking = if amount == 0. {
                                            0.
                                        } else {
                                            (text.effects.tracking + amount).clamp(-120., 240.)
                                        };
                                    }
                                }
                            }
                            ui.close();
                        }
                    }
                },
            );
            for (title, values) in [
                (
                    tr("         Capitalization", "         Капитализация"),
                    [
                        (tr("None", "Нет"), NoCaps),
                        (tr("All caps", "Все заглавные"), AllCaps),
                        (tr("Title case", "Заголовок"), TitleCase),
                        (tr("Start case", "Начало слов"), StartCase),
                    ],
                ),
                (
                    tr("         Alignment", "         Выравнивание"),
                    [
                        (tr("Left", "Слева"), Left),
                        (tr("Center", "По центру"), Center),
                        (tr("Right", "Справа"), Right),
                        (tr("Justify", "По ширине"), Justify),
                    ],
                ),
            ] {
                ui.menu_button(title, |ui| {
                    for (name, op) in values {
                        if ui.button(name).clicked() {
                            self.selected_format(ui.ctx(), op);
                            ui.close();
                        }
                    }
                });
            }
        }
        menu::desktop_menu_divider(ui);
    }
    pub(crate) fn desktop_editor_menu(&mut self, ui: &mut Ui) {
        if self.mode == Mode::Reflow && !self.show_stage_editor {
            self.text_menu_actions(ui, true);
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        menu::desktop_menu_style(ui);
        ui.set_width(306.);
        if self.show_stage_editor {
            self.stage_menu_commands(ui);
            return;
        }
        ui.menu_button(tr("         Insert", "         Вставка"), |ui| {
            self.desktop_insert_menu(ui)
        });
        ui.menu_button(tr("         Text", "         Текст"), |ui| {
            self.text_menu_actions(ui, false)
        });
        ui.menu_button(
            tr("         Arrange", "         Компоновка"),
            |ui| self.arrangement_controls(ui, true),
        );
        sep(ui);
        let mut state = ViewState::load(ui.ctx());
        for (name, prop) in [
            (tr("Show rulers", "Показывать линейки"), &mut state.rulers),
            (
                tr("Show theme guides", "Показывать направляющие темы"),
                &mut state.theme_guides,
            ),
            (
                tr("Show slide guides", "Показывать направляющие слайда"),
                &mut state.guides,
            ),
        ] {
            if row(ui, name, "", *prop, true).clicked() {
                *prop = !*prop;
                ui.close();
            }
        }
        ui.menu_button(tr("         Zoom", "         Масштаб"), |ui| {
            zoom_menu(ui, &mut state, ru)
        });
        state.store(ui.ctx());
        menu::desktop_menu_divider(ui);
    }
    fn arrangement_controls(&mut self, ui: &mut Ui, full: bool) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        menu::desktop_menu_style(ui);
        ui.set_min_width(290.);
        let active = self.selected_object.is_some();
        for (title, key, action) in [
            (
                tr("Bring forward", "Подвинуть вперед"),
                "Ctrl+Alt+F",
                OA::Forward,
            ),
            (
                tr("Bring to front", "На передний план"),
                "Ctrl+Shift+F",
                OA::Front,
            ),
            (
                tr("Send backward", "Подвинуть назад"),
                "Ctrl+Alt+B",
                OA::Backward,
            ),
            (
                tr("Send to back", "На задний план"),
                "Ctrl+Shift+B",
                OA::Back,
            ),
        ] {
            if row(ui, title, key, false, active).clicked() {
                self.editor_selected_action(action, ui.ctx());
                ui.close();
            }
        }
        sep(ui);
        ui.menu_button(
            if full {
                tr("         Align Objects", "         Выравнивание объектов")
            } else {
                tr("         Align", "         Выровнять")
            },
            |ui| {
                for (title, action) in [
                    (tr("Left", "По левому краю"), OA::Left),
                    (tr("Center horizontally", "По горизонтали"), OA::Center),
                    (tr("Right", "По правому краю"), OA::Right),
                    (tr("Top", "По верхнему краю"), OA::Top),
                    (tr("Center vertically", "По вертикали"), OA::Middle),
                    (tr("Bottom", "По нижнему краю"), OA::Bottom),
                ] {
                    if ui.button(title).clicked() {
                        self.editor_selected_action(action, ui.ctx());
                        ui.close();
                    }
                }
            },
        );
        ui.menu_button(
            tr("         Distribute", "         Распределить"),
            |ui| {
                let active = self.editor_selection(ui.ctx()).len() >= 3;
                for (title, action) in [
                    (tr("Horizontal", "По горизонтали"), OA::DistributeHorizontal),
                    (tr("Vertical", "По вертикали"), OA::DistributeVertical),
                ] {
                    if ui.add_enabled(active, egui::Button::new(title)).clicked() {
                        self.editor_selected_action(action, ui.ctx());
                        ui.close();
                    }
                }
            },
        );
        if full {
            sep(ui);
            for (title, action) in [
                (
                    tr("Flip vertically", "Зеркально по вертикали"),
                    OA::MirrorVertical,
                ),
                (
                    tr("Flip horizontally", "Зеркально по горизонтали"),
                    OA::MirrorHorizontal,
                ),
            ] {
                if row(ui, title, "", false, active).clicked() {
                    self.editor_selected_action(action, ui.ctx());
                    ui.close();
                }
            }
            let locked = self
                .selected_object
                .and_then(|i| self.slide()?.objects.get(i))
                .is_some_and(|o| o.appearance.locked);
            if row(
                ui,
                if locked {
                    tr("Unlock", "Открепить")
                } else {
                    tr("Lock", "Закрепить")
                },
                "",
                false,
                active,
            )
            .clicked()
            {
                self.editor_selected_action(OA::ToggleLocked, ui.ctx());
                ui.close();
            }
            let any = self
                .slide()
                .is_some_and(|s| s.objects.iter().any(|o| o.appearance.locked));
            if row(ui, tr("Unlock all", "Открепить всё"), "", false, any).clicked() {
                self.checkpoint();
                for o in &mut self.workspace.presentations[self.selected_presentation].slides
                    [self.selected_slide]
                    .objects
                {
                    o.appearance.locked = false;
                }
                ui.close();
            }
        }
    }
    pub(super) fn desktop_object_menu(&mut self, ui: &mut Ui) {
        self.desktop_object_menu_at(ui, &[]);
    }
    pub(super) fn desktop_object_menu_at(&mut self, ui: &mut Ui, hits: &[usize]) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let object = self
            .selected_object
            .and_then(|i| self.slide()?.objects.get(i))
            .cloned();
        menu::desktop_menu_style(ui);
        ui.set_width(334.);
        if hits.len() > 1 {
            ui.menu_button(
                tr("         Select Element", "         Выбрать элемент"),
                |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_width(270.);
                    let selected = self.editor_selection(ui.ctx());
                    for &index in hits {
                        let Some(o) = self.slide().and_then(|s| s.objects.get(index)) else {
                            continue;
                        };
                        let name = label(o, ru);
                        let number = format!("#{}", index + 1);
                        if row(ui, &name, &number, selected.contains(&o.id), true)
                            .on_hover_text(&name)
                            .clicked()
                        {
                            self.editor_select_index(ui.ctx(), Some(index), false);
                            ui.close();
                        }
                    }
                },
            );
            sep(ui);
        }
        if let Some(o) = &object {
            ui.weak(format!("         {}", label(o, ru)));
            sep(ui);
        }
        let locked = object.as_ref().is_some_and(|o| o.appearance.locked);
        for (name, key, action) in [
            (tr("Cut", "Вырезать"), "Ctrl+X", Action::Cut),
            (tr("Copy", "Копировать"), "Ctrl+C", Action::Copy),
            (tr("Paste", "Вставить"), "Ctrl+V", Action::Paste),
            (tr("Duplicate", "Дублировать"), "Ctrl+D", Action::Duplicate),
            (tr("Delete", "Удалить"), "Delete", Action::Delete),
            (
                tr("Copy text style", "Копировать стиль текста"),
                "Alt+Shift+C",
                Action::CopyStyle,
            ),
            (
                tr("Paste text style", "Вставить стиль текста"),
                "Alt+Shift+V",
                Action::PasteStyle,
            ),
            (tr("Select All", "Выбрать всё"), "Ctrl+A", Action::SelectAll),
            (tr("Deselect", "Снять выделение"), "", Action::Deselect),
        ] {
            if matches!(action, Action::CopyStyle | Action::SelectAll) {
                sep(ui);
            }
            let enable = self.menu_action_enabled(ui.ctx(), action)
                && !(locked && matches!(action, Action::Cut | Action::Delete | Action::PasteStyle));
            if row(ui, name, key, false, enable).clicked() {
                self.execute_menu_action(ui.ctx(), action);
                ui.close();
            }
        }
        if let (Some(o), Some(index)) = (object, self.selected_object) {
            sep(ui);
            self.arrangement_controls(ui, false);
            sep(ui);
            if matches!(o.content, ObjectContent::Text { .. }) {
                if row(
                    ui,
                    tr("Edit Text", "Редактировать текст"),
                    "",
                    false,
                    !locked,
                )
                .clicked()
                {
                    self.begin_inline_text(ui.ctx(), index);
                    ui.close();
                }
                if row(
                    ui,
                    tr(
                        "Edit text in overlay",
                        "Редактировать текст в режиме оверлея",
                    ),
                    "",
                    false,
                    !locked,
                )
                .clicked()
                {
                    self.cue_action(ui.ctx(), ui::cues::CueAction::Quick);
                    ui.close();
                }
            }
            if row(
                ui,
                if o.visible {
                    tr("Hide", "Скрыть")
                } else {
                    tr("Show", "Показать")
                },
                "",
                false,
                true,
            )
            .clicked()
            {
                self.editor_selected_action(OA::ToggleVisible, ui.ctx());
                ui.close();
            }
            if row(
                ui,
                if locked {
                    tr("Unlock", "Открепить")
                } else {
                    tr("Lock", "Закрепить")
                },
                "",
                false,
                true,
            )
            .clicked()
            {
                self.editor_selected_action(OA::ToggleLocked, ui.ctx());
                ui.close();
            }
        } else {
            ui.menu_button(tr("         Insert", "         Вставка"), |ui| {
                self.desktop_insert_menu(ui)
            });
        }
        menu::desktop_menu_divider(ui);
    }
    fn desktop_insert_menu(&mut self, ui: &mut Ui) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        menu::desktop_menu_style(ui);
        ui.set_width(190.);
        if row(ui, tr("Text", "Текст"), "T", false, true).clicked() {
            self.insert_inline_text(ui.ctx());
            ui.close();
        }
        ui.menu_button(tr("         Shapes", "         Фигуры"), |ui| {
            shape_picker(self, ui)
        });
        if row(ui, tr("Line", "Линия"), "", false, true).clicked() {
            self.editor_insert_shape(ShapeKind::Line);
            ui.close();
        }
        if row(ui, tr("Media…", "Мультимедиа…"), "", false, true).clicked() {
            self.editor_insert_image();
            ui.close();
        }
        if row(ui, tr("Video…", "Видео…"), "", false, true).clicked() {
            self.cue_action(ui.ctx(), ui::cues::CueAction::Media);
            ui.close();
        }
    }

    pub(super) fn desktop_tools(&mut self, ui: &mut Ui, bounds: egui::Rect) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let width = (bounds.width() - 41.).clamp(155., 577.);
        let tools =
            egui::Rect::from_center_size(bounds.center_top() + vec2(0., 45.), vec2(width, 38.));
        ui.painter().rect_filled(tools, 4., PANEL);
        let step = tools.width() / 7.;
        for (i, (icon, tip)) in [
            (
                Icon::Easy,
                tr("Add text object", "Вставить текстовый объект"),
            ),
            (Icon::Theme, tr("Shapes", "Фигуры")),
            (
                Icon::Edit,
                tr("Draw a custom shape", "Нарисовать произвольную фигуру"),
            ),
            (Icon::Media, tr("Insert image", "Вставить изображение")),
            (Icon::Video, tr("Video or audio", "Видео или аудио")),
            (Icon::Globe, tr("Links and inputs", "Ссылки и входы")),
            (Icon::More, tr("More", "Дополнительно")),
        ]
        .into_iter()
        .enumerate()
        {
            let r = egui::Rect::from_min_size(
                tools.min + vec2(i as f32 * step + 3., 3.),
                vec2(step - 6., 32.),
            );
            let button = ui
                .interact(r, ui.id().with(("desktop-editor-tool", i)), Sense::click())
                .on_hover_text(tip);
            if i != 0 {
                let x = r.left() - 3.;
                ui.painter().line_segment(
                    [egui::pos2(x, r.top() + 1.), egui::pos2(x, r.bottom() - 1.)],
                    Stroke::new(1., Color32::from_gray(70)),
                );
            }
            if i == 2 && shapes::active(ui.ctx()) {
                ui.painter().rect_filled(r, 4., BLUE);
            } else if button.hovered() {
                ui.painter().rect_filled(r, 4., Color32::from_gray(78));
            }
            let c = Color32::from_gray(235);
            if i == 1 {
                ui.painter()
                    .circle_filled(r.center() - vec2(5., 3.), 8.5, c);
                let square =
                    egui::Rect::from_center_size(r.center() + vec2(3., 3.), Vec2::splat(16.));
                ui.painter().rect(
                    square,
                    3.,
                    c,
                    Stroke::new(1.4, PANEL),
                    egui::StrokeKind::Outside,
                );
                if step > 46. {
                    Icon::ChevronDown.paint(ui, r.right_center() - vec2(10., 0.), 10., GRAY);
                }
            } else {
                icon.paint(ui, r.center(), 21.5, c);
            }
            match i {
                0 if button.clicked() => self.insert_inline_text(ui.ctx()),
                1 => {
                    egui::Popup::menu(&button)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| shape_picker(self, ui));
                }
                2 if button.clicked() => self.editor_draw(ui.ctx()),
                3 if button.clicked() => self.editor_insert_image(),
                4 if button.clicked() => self.cue_action(ui.ctx(), ui::cues::CueAction::Media),
                5 => {
                    egui::Popup::menu(&button)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| {
                            menu::desktop_menu_style(ui);
                            if ui
                                .button(tr("Configure Inputs…", "Настройка входов…"))
                                .clicked()
                            {
                                self.open_settings_page(ui::settings::SettingsPage::Inputs);
                                ui.close();
                            }
                            if ui
                                .button(tr("Network settings…", "Настройки сети…"))
                                .clicked()
                            {
                                self.open_settings_page(ui::settings::SettingsPage::Network);
                                ui.close();
                            }
                        });
                }
                6 => {
                    egui::Popup::menu(&button)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| {
                            self.desktop_object_menu(ui);
                        });
                }
                _ => {}
            }
        }
    }
    pub(super) fn editor_footer(
        &mut self,
        ui: &mut Ui,
        bounds: egui::Rect,
        page: egui::Rect,
        scale: f32,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut view = ViewState::load(ui.ctx());
        if view.rulers {
            crate::stage_editor::desktop::rulers(ui, bounds, page, scale);
        }
        let bar = egui::Rect::from_min_max(bounds.left_bottom() - vec2(0., 22.), bounds.max);
        let adjusted = bounds.shrink2(vec2(17., 0.));
        ui.painter().rect_filled(bar, 0., PANEL);
        for vertical in [false, true] {
            let track = if vertical {
                egui::Rect::from_min_max(bounds.right_top() + vec2(-17., 18.), bar.right_top())
            } else {
                egui::Rect::from_min_max(
                    egui::pos2(adjusted.left(), bar.top() - 17.),
                    egui::pos2(adjusted.right(), bar.top()),
                )
            };
            ui.painter().rect_filled(track, 0., PANEL);
            let len = if vertical {
                track.height()
            } else {
                track.width()
            };
            let extent = if vertical {
                page.height()
            } else {
                page.width()
            }
            .max(1.);
            let pan = if vertical {
                &mut view.pan.y
            } else {
                &mut view.pan.x
            };
            let handle = (len * len / (2. * len + extent)).clamp(18., len.max(18.));
            let middle = len * 0.5 - (*pan / extent).clamp(-0.5, 0.5) * (len - handle);
            let (origin, sz) = if vertical {
                (track.center_top() + vec2(0., middle), vec2(7., handle))
            } else {
                (track.left_center() + vec2(middle, 0.), vec2(handle, 7.))
            };
            let r = egui::Rect::from_center_size(origin, sz);
            let hit = ui.interact(
                track,
                ui.id().with(("pan-track", vertical)),
                Sense::click_and_drag(),
            );
            ui.painter().rect_filled(
                r,
                4.,
                if hit.hovered() {
                    Color32::WHITE
                } else {
                    Color32::from_gray(129)
                },
            );
            if let Some(pt) = hit.interact_pointer_pos()
                && len > handle
            {
                *pan = ((len * 0.5
                    - if vertical {
                        pt.y - track.top()
                    } else {
                        pt.x - track.left()
                    })
                    / (len - handle))
                    .clamp(-0.5, 0.5)
                    * extent;
            }
        }
        let a = bar.left_center() + vec2(9., 0.);
        let pos = ui
            .ctx()
            .pointer_hover_pos()
            .filter(|p| page.contains(*p))
            .map(|p| (p - page.min) / scale);
        let size = self
            .selected_object
            .and_then(|i| self.slide()?.objects.get(i))
            .map(|o| o.rect);
        let x = |v: Option<f32>| v.map_or("----".to_owned(), |v| format!("{v:.0}"));
        let text = format!(
            "X: {}   Y: {}     {}: {}   {}: {}",
            x(pos.map(|v| v.x)),
            x(pos.map(|v| v.y)),
            tr("W", "Ш"),
            x(size.map(|r| r.width)),
            tr("H", "В"),
            x(size.map(|r| r.height))
        );
        if bar.width() > 472. {
            ui.painter().text(
                a,
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(11.),
                Color32::from_gray(220),
            );
        }
        for (i, tip) in [
            tr("Show rulers", "Показывать линейки"),
            tr("Grid", "Сетка"),
            tr("Snap to grid", "Привязка к сетке"),
            tr("Transparency", "Показать прозрачность"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = egui::Rect::from_center_size(
                bar.right_center() - vec2(101. + 30. * i as f32, 0.),
                vec2(25., 20.),
            );
            let b = ui
                .interact(r, ui.id().with(("footer-switch", i)), Sense::click())
                .on_hover_text(tip);
            let target = match i {
                0 => &mut view.rulers,
                1 => &mut view.grid,
                2 => &mut view.snap,
                _ => &mut view.transparent,
            };
            if b.clicked() {
                *target = !*target;
            }
            let color = if *target {
                BLUE
            } else if b.hovered() {
                Color32::WHITE
            } else {
                GRAY
            };
            if i == 3 {
                for col in 0..4 {
                    for row in 0..4 {
                        if (col + row) % 2 == 0 {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    r.center() + vec2(-8. + col as f32 * 4., -8. + row as f32 * 4.),
                                    Vec2::splat(4.),
                                ),
                                0.,
                                color,
                            );
                        }
                    }
                }
            } else {
                [Icon::Library, Icon::Grid, Icon::Target][i].paint(ui, r.center(), 18., color);
            }
        }
        let zoom = egui::Rect::from_center_size(bar.right_center() - vec2(41., 0.), vec2(78., 21.));
        let response = ui.interact(zoom, ui.id().with("editor-zoom"), Sense::click());
        Icon::Search.paint(ui, zoom.left_center() + vec2(12., 0.), 17., BLUE);
        ui.painter().text(
            zoom.right_center() - vec2(4., 0.),
            Align2::RIGHT_CENTER,
            format!("{:.2}%", scale * 100.),
            FontId::proportional(11.5),
            BLUE,
        );
        egui::Popup::menu(&response).show(|ui| zoom_menu(ui, &mut view, ru));
        if view.notes {
            let mut show = true;
            let mut text = self.slide().map(|s| s.notes.clone()).unwrap_or_default();
            egui::Window::new(tr("Slide Notes", "Примечания к слайду"))
                .id(egui::Id::new("desktop-slide-notes"))
                .open(&mut show)
                .default_width(432.)
                .default_pos(bounds.left_bottom() - vec2(0., 234.))
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut text)
                                .desired_rows(8)
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        self.checkpoint();
                        self.workspace.presentations[self.selected_presentation].slides
                            [self.selected_slide]
                            .notes = text;
                    }
                });
            view.notes = show;
        }
        view.store(ui.ctx());
    }
    fn slide_media_properties(
        &mut self,
        ui: &mut Ui,
        slide: &mut Slide,
        ru: bool,
    ) -> Option<ui::cues::CueAction> {
        let tr = |a, b| if ru { b } else { a };
        let mut op = None;
        ui.horizontal(|ui| {
            ui.label(tr("Media action", "Действие с мультимедиа"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Icon::Plus
                    .button(ui, tr("Add media", "Добавить медиа"))
                    .clicked()
                {
                    op = Some(ui::cues::CueAction::Media);
                }
            });
        });
        if let Some(asset) = &slide.media {
            let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 57.), Sense::click());
            let thumb = egui::Rect::from_min_size(r.min, vec2(87., 49.));
            checker(ui, thumb);
            if asset.kind == MediaKind::Audio {
                Icon::Audio.paint(ui, thumb.center(), 22., GRAY);
            } else {
                self.posters.paint(ui, thumb, asset, 0.);
            }
            let title =
                egui::Rect::from_min_max(r.min + vec2(96., 1.), r.right_top() + vec2(0., 23.));
            ui.painter()
                .with_clip_rect(title.intersect(ui.clip_rect()))
                .text(
                    title.left_center(),
                    Align2::LEFT_CENTER,
                    &asset.name,
                    FontId::proportional(12.),
                    Color32::WHITE,
                );
            let inspector = egui::Rect::from_min_size(
                r.min + vec2(96., 28.),
                vec2((r.width() - 134.).min(109.), 22.),
            );
            if ui
                .place(inspector, egui::Button::new(tr("Inspector…", "Инспектор…")))
                .clicked()
                || hit.double_clicked()
            {
                op = Some(ui::cues::CueAction::InspectMedia);
            }
            let remove = egui::Rect::from_min_size(r.right_top() + vec2(-27., 28.), vec2(25., 22.));
            if ui
                .place(remove, egui::Button::new("−"))
                .on_hover_text(tr("Remove media", "Убрать мультимедиа"))
                .clicked()
            {
                slide.media = None;
            }
        }
        op
    }
    pub(super) fn desktop_inspector(&mut self, root: &mut Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        let Some(s) = p.slides.get(self.selected_slide) else {
            return;
        };
        let selected = self.selected_object.filter(|idx| *idx < s.objects.len());
        let obj = selected.map(|i| &s.objects[i]);
        let has_text = obj.is_some_and(|o| matches!(o.content, ObjectContent::Text { .. }));
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        root.spacing_mut().item_spacing = vec2(1., 1.);
        root.spacing_mut().interact_size.y = 22.;
        root.style_mut()
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(12.));
        root.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.));
        root.visuals_mut().extreme_bg_color = Color32::from_gray(30);
        root.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(101);
        root.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
        root.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
        root.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., Color32::from_gray(97));
        let special = matches!(p.category.as_str(), "Theme" | "Mask" | "Props" | "CCLI");
        let mut tab = root
            .data(|d| d.get_temp::<Tab>(tab_key()))
            .unwrap_or(Tab::Slide);
        if obj.is_some() {
            if tab == Tab::Presentation || tab == Tab::Slide || !has_text && tab == Tab::Text {
                tab = Tab::Shape;
            }
        } else if matches!(tab, Tab::Shape | Tab::Text) || special {
            tab = Tab::Slide;
        }
        let tabs = if obj.is_some() {
            vec![
                (Tab::Shape, tr("Shape", "Фигура"), true),
                (Tab::Text, tr("Text", "Текст"), has_text),
                (Tab::Build, tr("Build", "Построение"), true),
            ]
        } else if special {
            vec![(
                Tab::Slide,
                match p.category.as_str() {
                    "Theme" => tr("Theme Slide", "Слайд темы"),
                    "Mask" => tr("Mask", "Маска"),
                    "Props" => tr("Overlay", "Оверлей"),
                    _ => tr("Slide", "Слайд"),
                },
                true,
            )]
        } else {
            vec![
                (Tab::Presentation, tr("Presentation", "Презентация"), true),
                (Tab::Slide, tr("Slide", "Слайд"), true),
                (Tab::Build, tr("Build", "Построение"), true),
            ]
        };
        let w = (root.available_width() - tabs.len() as f32 + 1.) / tabs.len() as f32;
        root.horizontal(|ui| {
            for (value, text, enabled) in tabs {
                let (r, resp) = ui.allocate_exact_size(
                    vec2(w, 25.),
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                ui.painter().rect_filled(
                    r,
                    0.,
                    if tab == value {
                        TAB
                    } else if resp.hovered() {
                        Color32::from_gray(112)
                    } else {
                        Color32::from_gray(83)
                    },
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(11.8),
                    if enabled { Color32::WHITE } else { GRAY },
                );
                if resp.clicked() {
                    tab = value;
                }
            }
        });
        root.data_mut(|d| d.insert_temp(tab_key(), tab));
        let rect = root.available_rect_before_wrap();
        let bottom =
            egui::Rect::from_min_size(rect.left_bottom() - vec2(0., 28.), vec2(rect.width(), 28.));
        let scroll =
            egui::Rect::from_min_max(rect.min + vec2(10., 5.), bottom.right_top() - vec2(7., 3.));
        root.scope_builder(egui::UiBuilder::new().max_rect(scroll), |ui| {
            ui.set_clip_rect(scroll.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing = vec2(5., 6.);
            egui::ScrollArea::vertical()
                .id_salt(("properties", tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut p2 = p.clone();
                    let slide = &mut p2.slides[self.selected_slide];
                    let mut operation = None;
                    match tab {
                        Tab::Shape | Tab::Text => {
                            let Some(i) = selected else { return };
                            let o = &mut slide.objects[i];
                            let locked = o.appearance.locked;
                            if locked {
                                if ui.button(tr("Unlock object", "Открепить объект")).clicked()
                                {
                                    o.appearance.locked = false;
                                }
                                sep(ui);
                            }
                            ui.add_enabled_ui(!locked, |ui| {
                                if tab == Tab::Shape {
                                    inspector::geometry(ui, o, slide.width, slide.height, ru);
                                    ui.horizontal(|ui| {
                                        for (name, prop) in [
                                            (
                                                tr("Flip H", "По горизонтали"),
                                                &mut o.appearance.flip_horizontal,
                                            ),
                                            (
                                                tr("Flip V", "По вертикали"),
                                                &mut o.appearance.flip_vertical,
                                            ),
                                        ] {
                                            ui.toggle_value(prop, name);
                                        }
                                    });
                                    inspector::opacity_control(
                                        ui,
                                        &mut o.appearance.opacity,
                                        tr("Opacity", "Непрозрачность"),
                                    );
                                    sep(ui);
                                    inspector::appearance(ui, o, ru);
                                    sep(ui);
                                    ui.checkbox(&mut o.visible, tr("Visibility", "Видимость"));
                                    ui.checkbox(&mut o.appearance.locked, tr("Lock", "Закрепить"));
                                    ui.collapsing(
                                        tr("Object name", "Название объекта"),
                                        |ui| {
                                            ui.text_edit_singleline(&mut o.name);
                                        },
                                    );
                                } else if let ObjectContent::Text { text } = &mut o.content {
                                    ui.horizontal(|ui| {
                                        for (label, a) in [
                                            (
                                                tr("Copy style", "Копировать стиль"),
                                                Action::CopyStyle,
                                            ),
                                            (
                                                tr("Paste style", "Вставить стиль"),
                                                Action::PasteStyle,
                                            ),
                                        ] {
                                            if ui
                                                .add_enabled(
                                                    self.menu_action_enabled(ui.ctx(), a),
                                                    egui::Button::new(label),
                                                )
                                                .clicked()
                                            {
                                                self.execute_menu_action(ui.ctx(), a);
                                            }
                                        }
                                    });
                                    sep(ui);
                                    ui::text_palette::controls(
                                        ui,
                                        text,
                                        ru,
                                        true,
                                        &mut self.renderer,
                                    );
                                    sep(ui);
                                    ui.collapsing(
                                        tr("Edit text", "Редактировать текст"),
                                        |ui| {
                                            presenter_render::edit_rich_text_with_language(
                                                ui,
                                                rich_text_editor_id(&p.id, &s.id, &o.id),
                                                text,
                                                &self.workspace.language,
                                            );
                                        },
                                    );
                                }
                            });
                        }
                        Tab::Presentation => {
                            checkbox_color(ui, tr("Background", "Фон"), &mut slide.background);
                            if slide.background != s.background {
                                let color = slide.background;
                                for s in &mut p2.slides {
                                    s.background = color;
                                }
                            }
                            sep(ui);
                            size_control(ui, &mut p2, self.selected_slide, true, ru);
                            sep(ui);
                            let mut duration = s.transition_ms;
                            transition_widget(ui, &mut duration, ru);
                            if duration != s.transition_ms {
                                for s in &mut p2.slides {
                                    s.transition_ms = duration;
                                }
                            }
                            sep(ui);
                            ui.strong(tr("Copyright", "Авторские права"));
                            let c = &mut p2.copyright;
                            ui.checkbox(
                                &mut c.display,
                                tr("Display on screen", "Отображать на экране"),
                            );
                            egui::Grid::new("editor-credits")
                                .num_columns(2)
                                .spacing(vec2(4., 6.))
                                .min_col_width(70.)
                                .show(ui, |ui| {
                                    for (name, field) in [
                                        (tr("Title", "Название"), &mut c.title),
                                        (tr("Artist", "Исполнитель"), &mut c.artist),
                                        (tr("Author", "Автор"), &mut c.author),
                                        (tr("Album", "Альбом"), &mut c.album),
                                        (tr("Publisher", "Издатель"), &mut c.publisher),
                                    ] {
                                        ui.label(name);
                                        ui.add_sized(
                                            [143., 22.],
                                            egui::TextEdit::singleline(field).char_limit(512),
                                        );
                                        ui.end_row();
                                    }
                                    for (name, field) in [
                                        (tr("CCLI number", "Номер CCLI"), &mut c.song_number),
                                        (tr("Year", "Год"), &mut c.year),
                                    ] {
                                        ui.label(name);
                                        ui.add_sized([143., 22.], egui::DragValue::new(field));
                                        ui.end_row();
                                    }
                                });
                            if ui
                                .button(tr("Edit license layout…", "Редактор CCLI…"))
                                .clicked()
                            {
                                self.open_studio_overlay("CCLI");
                            }
                        }
                        Tab::Slide => {
                            if p.category == "Theme" {
                                ui.horizontal(|ui| {
                                    ui.label(tr("Name", "Название"));
                                    ui.add_sized(
                                        [ui.available_width(), 22.],
                                        egui::TextEdit::singleline(&mut slide.name).char_limit(256),
                                    );
                                });
                                sep(ui);
                                size_control(ui, &mut p2, self.selected_slide, false, ru);
                                sep(ui);
                                let slide = &mut p2.slides[self.selected_slide];
                                checkbox_color(ui, tr("Background", "Фон"), &mut slide.background);
                                sep(ui);
                                operation = self.slide_media_properties(ui, slide, ru);
                            } else if p.category == "CCLI" {
                                size_control(ui, &mut p2, self.selected_slide, false, ru);
                                ui.separator();
                                let mut display = self.workspace.settings.copyright;
                                let mut notice = self.workspace.settings.copyright_text.clone();
                                if ui
                                    .checkbox(&mut display, tr("Global notice", "Общая подпись"))
                                    .changed()
                                    || ui
                                        .add(
                                            egui::TextEdit::multiline(&mut notice)
                                                .hint_text(tr("License number", "Номер лицензии"))
                                                .desired_rows(2),
                                        )
                                        .changed()
                                {
                                    self.checkpoint();
                                    self.workspace.settings.copyright = display;
                                    self.workspace.settings.copyright_text = notice;
                                }
                            } else {
                                if !special {
                                    let mut enabled = !slide.behavior.disabled;
                                    if ui
                                        .checkbox(&mut enabled, tr("Enabled", "Включен"))
                                        .changed()
                                    {
                                        slide.behavior.disabled = !enabled;
                                    }
                                    sep(ui);
                                    ui.horizontal(|ui| {
                                        ui.label(tr("Hot Key", "Горячая клавиша"));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_sized(
                                                        [50., 22.],
                                                        egui::Button::new(
                                                            slide
                                                                .behavior
                                                                .hot_key
                                                                .map(|c| c.to_string())
                                                                .unwrap_or_default(),
                                                        )
                                                        .fill(PANEL),
                                                    )
                                                    .clicked()
                                                {
                                                    operation = Some(ui::cues::CueAction::HotKey);
                                                }
                                            },
                                        );
                                    });
                                    sep(ui);
                                }
                                ui.label(if special {
                                    tr("Name", "Название")
                                } else {
                                    tr("Label", "Ярлык")
                                });
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [ui.available_width() - 40., 22.],
                                        egui::TextEdit::singleline(&mut slide.name),
                                    );
                                    ui.menu_button("▾", |ui| {
                                        if ui.button(tr("None", "Нет")).clicked() {
                                            slide.name.clear();
                                            ui.close();
                                        }
                                        for label in &self.workspace.settings.labels {
                                            if ui.button(&label.name).clicked() {
                                                slide.name = label.name.clone();
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                                sep(ui);
                                checkbox_color(ui, tr("Background", "Фон"), &mut slide.background);
                                sep(ui);
                                operation =
                                    self.slide_media_properties(ui, slide, ru).or(operation);
                                sep(ui);
                                if !special {
                                    ui.horizontal(|ui| {
                                        ui.label(tr("Actions", "Действия слайда"));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if Icon::Plus
                                                    .button(
                                                        ui,
                                                        tr("Action palette", "Панель действий"),
                                                    )
                                                    .clicked()
                                                {
                                                    self.ui_state.views.actions = true;
                                                }
                                            },
                                        );
                                    });
                                    if ui
                                        .button(tr("Go to Next Timer…", "К следующему таймеру…"))
                                        .clicked()
                                    {
                                        operation = Some(ui::cues::CueAction::Advance);
                                    }
                                    ui.collapsing(tr("Group", "Группа"), |ui| {
                                        ui.text_edit_singleline(&mut slide.group);
                                    });
                                } else {
                                    if p.category == "Props" {
                                        transition_widget(ui, &mut slide.transition_ms, ru);
                                    }
                                    size_control(ui, &mut p2, self.selected_slide, false, ru);
                                }
                            }
                        }
                        Tab::Build => {
                            self.build_panel(ui, slide, selected);
                        }
                    }
                    if p != p2 {
                        self.checkpoint();
                        if let Some(target) = self
                            .workspace
                            .presentations
                            .iter_mut()
                            .find(|q| q.id == p2.id)
                        {
                            *target = p2;
                        }
                    }
                    if let Some(op) = operation {
                        self.cue_action(ui.ctx(), op);
                    }
                });
        });
        root.scope_builder(
            egui::UiBuilder::new()
                .max_rect(bottom)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().button_padding.x = 5.;
                ui.add_space(4.);
                if ui
                    .button(tr("Slide Notes", "Примечания к слайду"))
                    .clicked()
                {
                    let mut v = ViewState::load(ui.ctx());
                    v.notes = !v.notes;
                    v.store(ui.ctx());
                }
                if !special && ui.small_button(tr("Time", "Время")).clicked() {
                    self.cue_action(ui.ctx(), ui::cues::CueAction::Advance);
                }
                if ui.button(tr("Show", "Показ")).clicked() {
                    self.switch_main_mode(ui.ctx(), Mode::Show);
                }
            },
        );
    }
}
struct EditorObject(usize, String);
struct EditorSlide(usize, String);
fn glyph(ui: &Ui, p: egui::Pos2, g: &str, size: f32, c: Color32) {
    ui.painter()
        .text(p, Align2::CENTER_CENTER, g, Icon::font(size), c);
}
fn checker(ui: &Ui, r: egui::Rect) {
    crate::ui::checkerboard(ui, r);
}
fn zoom_menu(ui: &mut Ui, state: &mut ViewState, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    menu::desktop_menu_style(ui);
    ui.set_width(245.);
    for (name, n) in [
        (tr("Zoom In", "Увеличить"), 0),
        (tr("Zoom Out", "Уменьшить"), 1),
        (tr("Actual Size", "Фактический размер"), 2),
        (tr("Fit Slide", "По размеру слайда"), 3),
        (tr("Fit Canvas", "По размеру холста"), 4),
    ] {
        if row(ui, name, "", n == 3 && state.zoom == 1., true).clicked() {
            state.zoom = match n {
                0 => (state.zoom * 1.25).min(8.),
                1 => (state.zoom / 1.25).max(0.1),
                2 => ui
                    .data(|d| d.get_temp::<f32>(egui::Id::new("editor-fit-scale")))
                    .map_or(1., |v| v.recip().clamp(0.1, 8.)),
                3 => 1.,
                _ => 0.86,
            };
            state.pan = Vec2::ZERO;
            ui.close();
        }
    }
}
fn shape_picker(app: &mut App, ui: &mut Ui) {
    menu::desktop_menu_style(ui);
    app.editor_shape_menu(ui);
}
pub(crate) fn size_control(ui: &mut Ui, p: &mut Presentation, index: usize, all: bool, ru: bool) {
    let Some(s) = p.slides.get(index) else {
        return;
    };
    let (mut width, mut height) = (s.width, s.height);
    ui.horizontal(|ui| {
        ui.label(if ru { "Размер" } else { "Size" });
        egui::ComboBox::from_id_salt("slide-resolution")
            .width(171.)
            .selected_text(format!("{width:.0} × {height:.0}"))
            .show_ui(ui, |ui| {
                for (w, h) in [
                    (1920., 1080.),
                    (1280., 720.),
                    (1024., 768.),
                    (800., 600.),
                    (3840., 2160.),
                    (1080., 1920.),
                ] {
                    if ui.button(format!("{w:.0} × {h:.0}")).clicked() {
                        width = w;
                        height = h;
                        ui.close();
                    }
                }
            });
    });
    if (width, height) != (s.width, s.height) {
        for (i, s) in p.slides.iter_mut().enumerate() {
            if all || i == index {
                let (x, y) = (width / s.width, height / s.height);
                for o in &mut s.objects {
                    o.rect.x *= x;
                    o.rect.y *= y;
                    o.rect.width *= x;
                    o.rect.height *= y;
                    if let ObjectContent::Text { text } = &mut o.content {
                        text.font_size = (text.font_size * y).clamp(0.1, 4096.);
                        for span in &mut text.spans {
                            if let Some(fs) = &mut span.font_size {
                                *fs = (*fs * y).clamp(0.1, 4096.);
                            }
                        }
                    }
                }
                s.width = width;
                s.height = height;
            }
        }
    }
}
pub(super) fn transition_widget(ui: &mut Ui, ms: &mut u32, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    ui.label(tr("Transition", "Переход"));
    let name = if *ms == 0 {
        tr("Choose transition", "Выбрать переход").into()
    } else {
        format!("{} · {:.1}s", tr("Dissolve", "Наплыв"), *ms as f32 / 1000.)
    };
    let r = ui.add_sized([ui.available_width(), 24.], egui::Button::new(name));
    egui::Popup::from_toggle_button_response(&r)
        .width(264.)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.horizontal(|ui| {
                if ui.button(tr("Cut", "Стык")).clicked() {
                    *ms = 0;
                }
                if ui.button(tr("Dissolve", "Наплыв")).clicked() {
                    *ms = 600;
                }
                if ui.button(tr("Reset", "Сбросить")).clicked() {
                    *ms = 0;
                }
            });
            ui.add(
                egui::Slider::new(ms, 0..=60000)
                    .suffix(" ms")
                    .logarithmic(true),
            );
        });
}

impl App {
    pub(super) fn paint_inline_text(
        &mut self,
        ui: &mut Ui,
        s: &Slide,
        page: egui::Rect,
        scale: f32,
        v: &mut ViewState,
    ) -> bool {
        let Some((i, o)) = s
            .objects
            .iter()
            .enumerate()
            .find(|(_, o)| Some(&o.id) == v.inline.as_ref())
        else {
            return false;
        };
        let ObjectContent::Text { text } = &o.content else {
            return false;
        };
        let region = egui::Rect::from_min_size(
            page.min + vec2(o.rect.x, o.rect.y) * scale,
            vec2(
                (o.rect.width * scale).max(35.),
                (o.rect.height * scale).max(28.),
            ),
        );
        let mut value = text.text.clone();
        let id = egui::Id::new((
            "in-place",
            &self.workspace.presentations[self.selected_presentation].id,
            &s.id,
            &o.id,
        ));
        ui.painter().rect_stroke(
            region,
            0.,
            Stroke::new(1.5, BLUE),
            egui::StrokeKind::Outside,
        );
        let focus = v.inline_focus;
        let response = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(region)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(region.intersect(ui.clip_rect()));
                    ui.visuals_mut().text_cursor.stroke.color = Color32::WHITE;
                    let [r, g, b, a] = text.color;
                    ui.add(
                        egui::TextEdit::multiline(&mut value)
                            .id(id)
                            .frame(egui::Frame::NONE)
                            .font(FontId::proportional(
                                (text.font_size * scale).clamp(9., 512.),
                            ))
                            .text_color(Color32::from_rgba_unmultiplied(r, g, b, a))
                            .horizontal_align(match text.align {
                                TextAlign::Left | TextAlign::Justify => Align::Min,
                                TextAlign::Center => Align::Center,
                                TextAlign::Right => Align::Max,
                            })
                            .vertical_align(match text.vertical_align {
                                TextVerticalAlign::Top => Align::Min,
                                TextVerticalAlign::Middle => Align::Center,
                                TextVerticalAlign::Bottom => Align::Max,
                            })
                            .desired_width(region.width())
                            .min_size(region.size())
                            .desired_rows(1),
                    )
                },
            )
            .inner;
        if focus {
            response.request_focus();
            v.inline_focus = false;
        }
        if response.changed() {
            self.checkpoint();
            if let ObjectContent::Text { text } = &mut self.workspace.presentations
                [self.selected_presentation]
                .slides[self.selected_slide]
                .objects[i]
                .content
            {
                presenter_render::update_rich_text(text, &value);
            }
        }
        if !focus
            && (response.lost_focus()
                || response.clicked_elsewhere()
                || ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            response.surrender_focus();
            v.inline = None;
        }
        true
    }
}
