//! Three-column desktop picker. Built-in samples are generated from Ekkya
//! layouts. Opening the gallery does not import or add documents to a library.
use super::*;
use egui::{Align2, FontId, Ui, vec2};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub(crate) struct Gallery {
    recent: Vec<String>,
    media: bool,
    #[serde(skip)]
    selected: Option<String>,
    #[serde(skip)]
    scope_all: bool,
    #[serde(skip)]
    last_view: Option<(u64, bool)>,
    #[serde(skip)]
    dialog: Option<ThemeDialog>,
}
impl Default for Gallery {
    fn default() -> Self {
        Self {
            recent: vec![],
            media: true,
            selected: None,
            scope_all: false,
            last_view: None,
            dialog: None,
        }
    }
}
#[derive(Clone, Copy)]
enum CollectionAction {
    Open(usize),
    Duplicate(usize),
    Properties,
}
#[derive(Default)]
struct GalleryActions {
    chosen: Option<Slide>,
    editor: Option<(String, CollectionAction)>,
    dialog: Option<ThemeDialog>,
    import: bool,
    import_folder: bool,
    copy: bool,
    clear: bool,
}
#[derive(Clone, Default)]
struct ThemeDialog {
    theme: Option<String>,
    slide: Option<String>,
    name: String,
    delete: bool,
    focused: bool,
}

impl ThemeDialog {
    fn title(&self, ru: bool) -> &'static str {
        let (en, rus) = match (self.theme.is_some(), self.slide.is_some(), self.delete) {
            (false, _, _) => ("New theme", "Новая тема"),
            (_, true, true) => ("Delete theme slide", "Удалить слайд темы"),
            (_, true, false) => ("Rename theme slide", "Переименовать слайд темы"),
            (_, false, true) => ("Delete theme", "Удалить тему"),
            (_, false, false) => ("Rename theme", "Переименовать тему"),
        };
        if ru { rus } else { en }
    }

    fn show(&mut self, ctx: &egui::Context, ru: bool, items: &[Presentation]) -> Option<bool> {
        let tr = |en, rus| if ru { rus } else { en };
        let mut confirm = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("gallery-theme-dialog"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(65))
                    .inner_margin(11)
                    .stroke(Stroke::new(1., Color32::from_gray(103)))
                    .shadow(ctx.global_style().visuals.popup_shadow),
            )
            .show(ctx, |ui| {
                let width = (ctx.content_rect().width() - 36.).clamp(150., 335.);
                ui.set_width(width);
                ui.set_min_height(83.);
                ui.spacing_mut().item_spacing = vec2(5., 8.);
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(107);
                ui.visuals_mut().extreme_bg_color = Color32::from_gray(33);
                ui.vertical_centered(|ui| {
                    ui.strong(self.title(ru));
                });
                let mut enter = false;
                if self.delete {
                    ui.add(egui::Label::new(format!("«{}»?", self.name)).truncate())
                        .on_hover_text(&self.name);
                } else {
                    ui.horizontal(|ui| {
                        ui.label(tr("Save as", "Сохранить как"));
                        let combo = self.theme.is_none() && width >= 245.;
                        let field = ui.add_sized(
                            [
                                (ui.available_width() - if combo { 32. } else { 0. }).max(36.),
                                22.,
                            ],
                            egui::TextEdit::singleline(&mut self.name).char_limit(1024),
                        );
                        if !self.focused {
                            creation::select_name(ctx, &field, &self.name);
                            self.focused = true;
                        }
                        enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if combo {
                            ui.menu_button("▾", |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(210.)
                                    .show(ui, |ui| {
                                        for p in items {
                                            if ui
                                                .selectable_label(self.name == p.name, &p.name)
                                                .clicked()
                                            {
                                                self.name.clone_from(&p.name);
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        }
                    });
                }
                let valid =
                    self.delete || (!self.name.trim().is_empty() && self.name.trim().len() <= 1024);
                ui.allocate_ui_with_layout(
                    vec2(width, 23.),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let size = vec2(80., 23.);
                        cancel = ui
                            .add_sized(size, egui::Button::new(tr("Cancel", "Отмена")))
                            .clicked();
                        let label = if self.delete {
                            tr("Delete", "Удалить")
                        } else {
                            tr("Save", "Сохранить")
                        };
                        confirm = ui
                            .add_enabled(valid, egui::Button::new(label).min_size(size))
                            .clicked()
                            || valid && enter;
                    },
                );
            });
        if cancel || modal.should_close() {
            Some(false)
        } else if confirm {
            Some(true)
        } else {
            None
        }
    }
}

pub(super) fn original_layouts(lang: &str) -> Vec<Presentation> {
    let ru = lang == "ru";
    let tr = |en, rus| if ru { rus } else { en };
    let families = [
        (
            tr("Black", "Чёрный"),
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [255, 255, 255, 255],
        ),
        (
            tr("Daybreak", "Рассвет"),
            [85, 29, 62, 255],
            [255, 232, 204, 255],
            [255, 142, 91, 255],
        ),
        (
            tr("Tide", "Волна"),
            [3, 43, 65, 255],
            [240, 255, 251, 255],
            [69, 219, 205, 255],
        ),
        (
            tr("Light", "Свет"),
            [241, 238, 228, 255],
            [40, 37, 45, 255],
            [182, 80, 43, 255],
        ),
        (
            tr("Midnight", "Полночь"),
            [18, 19, 40, 255],
            [241, 236, 255, 255],
            [142, 127, 248, 255],
        ),
        (
            tr("Moss", "Мох"),
            [35, 58, 37, 255],
            [246, 245, 216, 255],
            [189, 216, 120, 255],
        ),
        (
            tr("Uppercase", "Заглавные"),
            [36, 28, 34, 255],
            [255, 242, 200, 255],
            [242, 199, 70, 255],
        ),
        (
            tr("Lyrics", "Текст песни"),
            [0, 0, 0, 0],
            [255; 4],
            [255; 4],
        ),
        (
            tr("Lower thirds", "Титры"),
            [0, 0, 0, 0],
            [255; 4],
            [137, 195, 249, 255],
        ),
    ];
    let names = [
        tr("Title & Subtitle", "Заголовок и подзаголовок"),
        tr("Title", "Заголовок"),
        tr("Quote", "Цитата"),
        tr("Main point", "Главная мысль"),
        tr("Scripture", "Писание"),
        tr("Slide title", "Название слайда"),
        tr("General points", "Список"),
        tr("General text", "Текст"),
        tr("Lyrics", "Текст песни"),
        tr("Lower third", "Нижняя треть"),
        tr("Speaker", "Спикер"),
        tr("Reference", "Ссылка"),
    ];
    families
        .into_iter()
        .enumerate()
        .map(|(family, (name, bg, fg, accent))| {
            let did = format!("builtin-gallery-{family}");
            let slides = names
                .iter()
                .enumerate()
                .map(|(n, label)| {
                    let k = if n == 0 && family == 7 {
                        8
                    } else if n == 0 && family == 8 {
                        10
                    } else {
                        n
                    };
                    let title = match k {
                        0 | 1 => tr("YOUR TITLE HERE", "ВАШ ЗАГОЛОВОК"),
                        2 => tr("“A light to my path.”", "«Свет стезе моей»."),
                        3 => tr("Main point", "Главная мысль"),
                        4 => tr("In the beginning…", "В начале…"),
                        5 => tr("Announcements", "Объявления"),
                        6 => tr(
                            "01    First point\n02    Second point\n03    Third point",
                            "01    Первый пункт\n02    Второй пункт\n03    Третий пункт",
                        ),
                        7 => tr(
                            "Presentation text\nin two lines",
                            "Текст презентации\nна двух строках",
                        ),
                        8 => tr(
                            "This is my song\nThis is my song",
                            "Первая строка\nВторая строка",
                        ),
                        9 => tr("Lower third", "Подпись внизу"),
                        10 => tr("First and last name", "Имя и фамилия"),
                        _ => tr("Reference", "Ссылка"),
                    };
                    let mut s = Slide::text(if n == k { label } else { names[k] }, title, "");
                    s.id = format!("{did}-{n}");
                    s.transition_ms = 0;
                    let caption = matches!(k, 0 | 2 | 3 | 4 | 10);
                    s.background = if k >= 8 { [0; 4] } else { bg };
                    let o = &mut s.objects[0];
                    o.id = format!("{}-t", s.id);
                    o.name = tr("Title", "Заголовок").into();
                    o.rect = presenter_core::Rect {
                        x: 145.,
                        y: if k >= 8 {
                            686.
                        } else if k == 5 {
                            128.
                        } else if caption {
                            308.
                        } else {
                            201.
                        },
                        width: 1630.,
                        height: if k >= 8 {
                            if caption { 146. } else { 256. }
                        } else if caption || k == 5 {
                            258.
                        } else {
                            668.
                        },
                    };
                    if k >= 8 {
                        o.fill = Some(ObjectFill::Solid {
                            color: [6, 10, 32, 187],
                        });
                    }
                    let ObjectContent::Text { text } = &mut o.content else {
                        unreachable!()
                    };
                    text.font_family = "Arial".into();
                    text.color = fg;
                    text.bold = matches!(k, 0 | 1 | 3 | 5 | 10);
                    text.italic = k == 2;
                    text.font_size = [
                        121., 153., 92., 129., 74., 128., 78., 88., 93., 82., 91., 61.,
                    ][k];
                    text.fit = TextFit::Down;
                    text.align = if matches!(k, 3 | 5 | 6 | 9 | 10) {
                        TextAlign::Left
                    } else if k == 11 {
                        TextAlign::Right
                    } else {
                        TextAlign::Center
                    };
                    if family == 6 {
                        text.capitalization = TextCapitalization::AllCaps;
                    }
                    if caption {
                        let mut sub = o.clone();
                        sub.id = format!("{}-s", s.id);
                        sub.name = tr("Subtitle", "Подзаголовок").into();
                        sub.rect.y = if k >= 8 { 832. } else { 568. };
                        sub.rect.height = 123.;
                        if let ObjectContent::Text { text } = &mut sub.content {
                            text.font_size = 61.;
                            text.bold = false;
                            text.italic = false;
                            text.color = accent;
                            text.text = match k {
                                2 | 4 => tr("Reference", "Ссылка"),
                                10 => tr("Speaker", "Спикер"),
                                _ => tr("Subtitle", "Подзаголовок"),
                            }
                            .into();
                        }
                        s.objects.push(sub);
                    }
                    s
                })
                .collect();
            Presentation {
                id: did,
                name: name.into(),
                category: "Theme".into(),
                announcement: false,
                copyright: Default::default(),
                slides,
                arrangements: vec![],
                selected_arrangement: None,
                source_path: None,
            }
        })
        .collect()
}

fn thumbnail(
    renderer: &mut Renderer,
    ui: &mut Ui,
    slide: &Slide,
    media: bool,
    poster: &mut crate::thumbnails::Posters,
    rect: egui::Rect,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let rect = presenter_render::fit_rect(rect, slide.width, slide.height);
    checkerboard(ui, rect);
    if media {
        crate::ui::paint_media_thumbnail(renderer, poster, ui, rect, slide);
    } else {
        paint_thumbnail(renderer, ui, rect, slide, &RenderOptions::default());
    }
}

impl App {
    fn theme_list(&self) -> Vec<Presentation> {
        let mut items = self
            .workspace
            .presentations
            .iter()
            .filter(|p| p.category == "Theme")
            .cloned()
            .collect::<Vec<_>>();
        items.extend(original_layouts(&self.workspace.language));
        items
    }
    pub(super) fn find_template(&self, id: &str) -> Option<Slide> {
        self.workspace.look_slide(id, "Theme").cloned().or_else(|| {
            original_layouts(&self.workspace.language)
                .into_iter()
                .flat_map(|p| p.slides)
                .find(|s| s.id == id)
        })
    }
    fn gallery_body(
        &mut self,
        ui: &mut Ui,
        items: &[Presentation],
        creating: bool,
        view: &mut Gallery,
    ) -> GalleryActions {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut act = GalleryActions::default();
        // Return to the last edited theme when reopening the toolbar picker.
        // A different picker or session must not inherit "apply to all".
        let frame = ui.ctx().cumulative_frame_nr();
        if view
            .last_view
            .is_some_and(|(last, picker)| picker != creating || frame > last + 1)
        {
            if creating || view.last_view.is_some_and(|(_, was_creating)| was_creating) {
                view.selected = None;
            }
            view.scope_all = false;
        }
        view.last_view = Some((frame, creating));
        let selected = items.iter().find(|p| Some(&p.id) == view.selected.as_ref());
        let mut next = selected.map(|p| p.id.clone());
        ui.spacing_mut().item_spacing = vec2(2., 2.);
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
        let title = selected.map_or(tr("Themes", "Темы"), |p| &p.name);
        ui.painter()
            .with_clip_rect(header.shrink2(vec2(62., 0.)))
            .text(
                header.center(),
                Align2::CENTER_CENTER,
                title,
                brand::font(13., true),
                Color32::from_gray(238),
            );
        for i in 0..3 {
            if creating && i != 0 {
                continue;
            }
            let r = egui::Rect::from_center_size(
                if i == 0 {
                    header.left_center() + vec2(11., 0.)
                } else {
                    header.right_center() - vec2(11. + (i - 1) as f32 * 26., 0.)
                },
                Vec2::splat(22.),
            );
            let hit = ui.interact(
                r,
                ui.id().with(("gallery-control", i)),
                if i == 0 && selected.is_none() {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            let c = if hit.hovered() { Color32::WHITE } else { MUTED };
            if i == 0 && selected.is_some() {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "‹",
                    FontId::proportional(24.),
                    c,
                );
                if hit.clicked() {
                    next = None;
                }
                hit.on_hover_text(tr("Back", "Назад"));
            } else if i == 0 {
                brand::mark(ui, r.shrink(2.), None);
                hit.on_hover_text(tr("Local themes", "Локальные темы"));
            } else if i == 1 {
                if let Some(theme) = selected {
                    Icon::Edit.paint(ui, r.center(), 16., c);
                    if hit.clicked() {
                        let layout = if self.selected().is_some_and(|p| p.id == theme.id) {
                            self.selected_slide
                        } else {
                            0
                        };
                        act.editor = Some((theme.id.clone(), CollectionAction::Open(layout)));
                    }
                    hit.on_hover_text(tr("Edit theme", "Редактировать тему"));
                } else {
                    Icon::Plus.paint(ui, r.center(), 16., c);
                    if hit.clicked() {
                        act.dialog = Some(ThemeDialog::default());
                    }
                    let hit = hit.on_hover_text(tr(
                        "New theme · Right-click to import or copy",
                        "Новая тема · Правая кнопка — импорт или копирование",
                    ));
                    hit.context_menu(|ui| {
                        if ui.button(tr("New theme", "Новая тема")).clicked() {
                            act.dialog = Some(ThemeDialog::default());
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                self.selected().is_some_and(|p| !p.slides.is_empty()),
                                egui::Button::new(tr(
                                    "Create from selected presentation",
                                    "Создать из выбранной презентации",
                                )),
                            )
                            .clicked()
                        {
                            act.copy = true;
                            ui.close();
                        }
                        if ui
                            .button(tr("Import theme…", "Импортировать тему…"))
                            .clicked()
                        {
                            act.import = true;
                            ui.close();
                        }
                        if ui
                            .button(tr("Import theme folder…", "Импортировать папку темы…"))
                            .clicked()
                        {
                            act.import_folder = true;
                            ui.close();
                        }
                    });
                }
            } else {
                Icon::Media.paint(ui, r.center(), 17., if view.media { BLUE } else { c });
                if hit.clicked() {
                    view.media = !view.media;
                }
                hit.on_hover_text(tr("Apply media action", "Применять действие с мультимедиа"));
            }
        }
        ui.add(egui::Separator::default().spacing(4.));
        type Card<'a> = (&'a Presentation, &'a Slide, usize, &'a str);
        let mut rows: Vec<(&str, Vec<Card<'_>>)> = Vec::new();
        if let Some(theme) = selected {
            rows.push((
                "",
                theme
                    .slides
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (theme, s, i, s.name.as_str()))
                    .collect(),
            ));
        } else {
            let recent = view
                .recent
                .iter()
                .filter_map(|id| items.iter().find(|p| p.id == *id))
                .filter_map(|p| p.slides.first().map(|s| (p, s, 0, p.name.as_str())))
                .collect::<Vec<_>>();
            if !recent.is_empty() {
                rows.push((tr("Recent", "Недавние"), recent));
            }
            rows.push((
                "",
                items
                    .iter()
                    .filter_map(|p| p.slides.first().map(|s| (p, s, 0, p.name.as_str())))
                    .collect(),
            ));
        }
        let footer = if creating || view.scope_all { 28. } else { 0. };
        let max_height: f32 = if creating { 365. } else { 398. - footer };
        let available = ui.ctx().content_rect().height() - if creating { 68. } else { 123. };
        let height = max_height.min((available - footer).max(60.));
        egui::ScrollArea::vertical()
            .id_salt(("gallery", creating, view.selected.as_deref()))
            .min_scrolled_height(height)
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let available = ui.available_width();
                let columns = (((available + 8.) / 100.).floor() as usize).clamp(1, 3);
                let card_width = ((available - 8. * (columns - 1) as f32) / columns as f32)
                    .floor()
                    .clamp(1., 114.);
                let preview = vec2(card_width, (card_width * 9. / 16.).round());
                for (header, section) in rows {
                    if !header.is_empty() {
                        ui.weak(header);
                    }
                    for chunk in section.chunks(columns) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.;
                            for &(p, s, layout, caption) in chunk {
                                let (card, hit) =
                                    ui.allocate_exact_size(preview + vec2(0., 21.), Sense::click());
                                let rect = egui::Rect::from_min_size(card.min, preview);
                                if hit.hovered() {
                                    ui.painter().rect_stroke(
                                        rect.expand(2.),
                                        1.,
                                        Stroke::new(2., BLUE),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                let sample = if hit.hovered() && selected.is_none() {
                                    let ratio = ui.ctx().pointer_hover_pos().map_or(0., |pos| {
                                        ((pos.x - rect.left()) / rect.width()).clamp(0., 0.9999)
                                    });
                                    &p.slides[(ratio * p.slides.len() as f32) as usize]
                                } else {
                                    s
                                };
                                thumbnail(
                                    &mut self.renderer,
                                    ui,
                                    sample,
                                    creating || view.media,
                                    &mut self.posters,
                                    rect,
                                );
                                let cap = egui::Rect::from_min_max(rect.left_bottom(), card.max);
                                let caption = if caption.trim().is_empty() {
                                    format!("{} {}", tr("Layout", "Макет"), layout + 1)
                                } else {
                                    caption.to_owned()
                                };
                                let hit = hit.on_hover_text(&caption);
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    caption,
                                    FontId::proportional(11.8),
                                    Color32::from_gray(235),
                                );
                                job.wrap.max_width = (card_width - 13.).max(1.);
                                job.wrap.max_rows = 1;
                                job.wrap.overflow_character = Some('…');
                                let g = ui.painter().layout_job(job);
                                let label = cap.center() - g.size() * 0.5 + vec2(5., 0.);
                                ui.painter().circle_filled(
                                    egui::pos2(label.x - 7., cap.center().y),
                                    3.,
                                    BLUE,
                                );
                                ui.painter().galley(label, g, Color32::WHITE);
                                if hit.clicked() {
                                    if selected.is_some() {
                                        act.chosen = Some(s.clone());
                                        view.recent.retain(|id| id != &p.id);
                                        view.recent.insert(0, p.id.clone());
                                        view.recent.truncate(6);
                                    } else {
                                        next = Some(p.id.clone());
                                    }
                                }
                                if !creating {
                                    hit.context_menu(|ui| {
                                        let local =
                                            self.workspace.presentations.iter().any(|item| {
                                                item.category == "Theme" && item.id == p.id
                                            });
                                        if local {
                                            for delete in [false, true] {
                                                let dialog = ThemeDialog {
                                                    theme: Some(p.id.clone()),
                                                    slide: selected.map(|_| s.id.clone()),
                                                    name: if selected.is_some() {
                                                        s.name.clone()
                                                    } else {
                                                        p.name.clone()
                                                    },
                                                    delete,
                                                    focused: false,
                                                };
                                                let enabled = !delete
                                                    || selected.is_none()
                                                    || p.slides.len() > 1;
                                                if ui
                                                    .add_enabled(
                                                        enabled,
                                                        egui::Button::new(dialog.title(ru)),
                                                    )
                                                    .clicked()
                                                {
                                                    act.dialog = Some(dialog);
                                                    ui.close();
                                                }
                                            }
                                            ui.separator();
                                        }
                                        if ui
                                            .button(tr("Edit theme", "Редактировать тему"))
                                            .clicked()
                                        {
                                            act.editor = Some((
                                                p.id.clone(),
                                                CollectionAction::Open(layout),
                                            ));
                                            ui.close();
                                        }
                                        if ui
                                            .button(tr("Duplicate theme", "Дублировать тему"))
                                            .clicked()
                                        {
                                            act.editor = Some((
                                                p.id.clone(),
                                                CollectionAction::Duplicate(layout),
                                            ));
                                            ui.close();
                                        }
                                        if local
                                            && ui
                                                .button(tr("Theme properties…", "Свойства темы…"))
                                                .clicked()
                                        {
                                            act.editor =
                                                Some((p.id.clone(), CollectionAction::Properties));
                                            ui.close();
                                        }
                                        ui.separator();
                                        ui.checkbox(
                                            &mut view.scope_all,
                                            tr("Apply to all slides", "Применять ко всем слайдам"),
                                        );
                                    });
                                }
                            }
                        });
                    }
                    if !header.is_empty() {
                        ui.separator();
                    }
                }
            });
        if !creating && view.scope_all {
            ui.checkbox(
                &mut view.scope_all,
                tr("Apply to all slides", "Применять ко всем слайдам"),
            );
        }
        if creating
            && ui
                .add_sized(
                    [ui.available_width(), 24.],
                    egui::Button::new(tr("Reset to default", "Вернуть по умолчанию")),
                )
                .clicked()
        {
            act.clear = true;
        }
        view.selected = next;
        act
    }

    pub(super) fn new_document_theme(&mut self, ui: &mut Ui, choice: &mut Option<String>) {
        let mut state = std::mem::take(&mut self.ui_state.gallery);
        let items = self.theme_list();
        ui.set_width((ui.ctx().content_rect().width() - 30.).clamp(100., 372.));
        let a = self.gallery_body(ui, &items, true, &mut state);
        if a.clear || a.chosen.is_some() {
            *choice = a.chosen.map(|s| s.id);
            state.selected = None;
            ui.close();
        }
        self.ui_state.gallery = state;
    }
    fn commit_theme_dialog(
        &mut self,
        ctx: &egui::Context,
        dialog: ThemeDialog,
        state: &mut Gallery,
    ) {
        let name = dialog.name.trim();
        if !dialog.delete && (name.is_empty() || name.len() > 1024) {
            return;
        }
        let Some(id) = dialog.theme else {
            if dialog.delete || !self.stage_editor_can_leave(ctx) {
                return;
            }
            self.remember_main_document();
            self.show_bible = false;
            self.show_stage_editor = false;
            self.create_document_kind("Theme", &self.unique_theme_name(name));
            state.selected = self.selected().map(|p| p.id.clone());
            return;
        };
        // Resolve stable IDs again after the dialog. Never substitute a built-in
        // design, a different document, or a new slide at the old position.
        let Some(index) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.category == "Theme" && p.id == id)
        else {
            return;
        };
        let theme = &self.workspace.presentations[index];
        let layout = if let Some(slide_id) = dialog.slide {
            let Some(i) = theme.slides.iter().position(|s| s.id == slide_id) else {
                return;
            };
            Some(i)
        } else {
            None
        };
        if !dialog.delete {
            let current = layout.map_or(&theme.name, |i| &theme.slides[i].name);
            if current == name {
                return;
            }
            let name = if layout.is_some() {
                name.to_owned()
            } else {
                self.unique_theme_name(name)
            };
            self.checkpoint();
            let p = &mut self.workspace.presentations[index];
            if let Some(i) = layout {
                p.slides[i].name = name;
            } else {
                p.name = name;
            }
            return;
        }
        if layout.is_some() && theme.slides.len() <= 1 {
            return;
        }
        let removed: std::collections::HashSet<_> = theme
            .slides
            .iter()
            .enumerate()
            .filter(|(i, _)| layout.is_none_or(|target| *i == target))
            .map(|(_, s)| s.id.as_str())
            .collect();
        let settings = &self.workspace.settings;
        let in_use = self
            .workspace
            .outputs
            .iter()
            .filter_map(|o| o.theme.as_deref())
            .chain(
                settings
                    .looks
                    .iter()
                    .flat_map(|look| look.screens.values())
                    .filter_map(|screen| screen.theme.as_deref()),
            )
            .chain(
                settings
                    .message_presets
                    .iter()
                    .filter_map(|preset| preset.theme.as_deref()),
            )
            .any(|key| removed.contains(key));
        if in_use {
            self.notify(
                self.tr(
                    "A layout is assigned to an output, look or message. Change the assignment first.",
                    "Макет используется экраном, видом или сообщением. Сначала смените назначенный макет.",
                ).into(), true,
            );
            return;
        }
        if let Some(i) = layout {
            self.checkpoint();
            let p = &mut self.workspace.presentations[index];
            p.slides.remove(i);
            if self.selected_presentation == index {
                if self.selected_slide == i {
                    self.selected_object = None;
                    self.selected_slide = i.min(p.slides.len() - 1);
                } else if self.selected_slide > i {
                    self.selected_slide -= 1;
                }
                self.ui_state.slide_selection.clear();
                self.features.playback_selection = None;
            }
        } else {
            if self.selected_presentation == index && self.mode == Mode::Edit {
                self.switch_main_mode(ctx, Mode::Show);
            }
            self.checkpoint();
            self.workspace.presentations.remove(index);
            for library in &mut self.workspace.libraries {
                library.presentation_ids.retain(|item| item != &id);
            }
            for playlist in &mut self.workspace.playlists {
                playlist.retain_presentations(|item| item != &id);
            }
            if self.selected_presentation == index {
                self.select_document(
                    index.min(self.workspace.presentations.len().saturating_sub(1)),
                );
            } else if self.selected_presentation > index {
                self.selected_presentation -= 1;
            }
            state.recent.retain(|item| item != &id);
            state.selected = None;
        }
    }
    fn unique_theme_name(&self, base: &str) -> String {
        let mut name = base.to_owned();
        let mut suffix = 1;
        while self
            .workspace
            .presentations
            .iter()
            .any(|p| p.category == "Theme" && p.name == name)
        {
            suffix += 1;
            name = format!("{base} {suffix}");
        }
        name
    }
    fn enter_theme_editor(&mut self, index: usize, layout: usize) {
        self.remember_main_document();
        self.show_bible = false;
        self.show_stage_editor = false;
        self.select_document(index);
        self.selected_slide = layout.min(
            self.workspace.presentations[index]
                .slides
                .len()
                .saturating_sub(1),
        );
        self.mode = Mode::Edit;
    }
    fn save_theme_copy(&mut self, mut p: Presentation, layout: usize) {
        // Duplicating a local theme must keep its layouts and never insert a
        // document into whichever playlist or library happens to be active.
        let from_theme = p.category == "Theme";
        p.id = new_id();
        p.announcement = false;
        p.category = "Theme".into();
        p.source_path = None;
        if !from_theme {
            p.copyright = Default::default();
            p.arrangements.clear();
            p.selected_arrangement = None;
        }
        for arrangement in &mut p.arrangements {
            let id = new_id();
            if p.selected_arrangement.as_ref() == Some(&arrangement.id) {
                p.selected_arrangement = Some(id.clone());
            }
            arrangement.id = id;
        }
        for s in &mut p.slides {
            s.id = new_id();
            if !from_theme {
                s.behavior = Default::default();
                s.notes.clear();
            }
            for o in &mut s.objects {
                o.renew_id();
            }
        }
        p.name = self.unique_theme_name(&p.name);
        self.remember_main_document();
        self.checkpoint();
        self.workspace.presentations.push(p);
        self.enter_theme_editor(self.workspace.presentations.len() - 1, layout);
    }
    fn edit_gallery_theme(
        &mut self,
        ctx: &egui::Context,
        mut theme: Presentation,
        action: CollectionAction,
    ) {
        let local = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.category == "Theme" && p.id == theme.id);
        if let CollectionAction::Properties = action {
            if let Some(index) = local {
                self.open_presentation_properties(index);
            }
            return;
        }
        if !self.stage_editor_can_leave(ctx) {
            return;
        }
        match (action, local) {
            (CollectionAction::Open(layout), Some(index)) => self.enter_theme_editor(index, layout),
            (CollectionAction::Open(layout) | CollectionAction::Duplicate(layout), _) => {
                theme.name = format!("{} {}", theme.name, self.tr("Copy", "— копия"));
                self.save_theme_copy(theme, layout);
            }
            (CollectionAction::Properties, _) => unreachable!(),
        }
    }
    pub(crate) fn first_theme_layout(&mut self) {
        let theme = original_layouts(&self.workspace.language).remove(0);
        self.save_theme_copy(theme, 0);
    }
    pub(crate) fn desktop_gallery(&mut self, ctx: &egui::Context) {
        let items = self.theme_list();
        let mut state = std::mem::take(&mut self.ui_state.gallery);
        if let Some(mut dialog) = state.dialog.take()
            && state
                .last_view
                .is_some_and(|(last, _)| ctx.cumulative_frame_nr() <= last + 1)
        {
            state.last_view = Some((ctx.cumulative_frame_nr(), false));
            match dialog.show(ctx, self.workspace.language == "ru", &items) {
                None => state.dialog = Some(dialog),
                Some(confirmed) => {
                    if confirmed {
                        self.commit_theme_dialog(ctx, dialog, &mut state);
                    }
                    self.show_theme_picker = false;
                    state.scope_all = false;
                }
            }
            self.ui_state.gallery = state;
            return;
        }
        let mut actions = GalleryActions::default();
        let width = (ctx.content_rect().width() - 8.).clamp(122., 397.);
        let mut close = text_palette::popover(ctx, "toolbar-theme-gallery", 130., width, |ui| {
            actions = self.gallery_body(ui, &items, false, &mut state);
        });
        if let Some(template) = actions.chosen {
            if self.show_bible {
                self.set_bible_template(&template);
            } else if self.selected().is_some() {
                let indices = self.selected_slide_indices();
                let mut copy = self.workspace.clone();
                let p = &mut copy.presentations[self.selected_presentation];
                for (idx, s) in p.slides.iter_mut().enumerate() {
                    if state.scope_all || indices.contains(&idx) {
                        *s = themed_slide(s, &template, state.media && template.media.is_some());
                    }
                }
                if let Err(e) = copy.validate() {
                    self.notify(e, true);
                } else if copy.presentations[self.selected_presentation]
                    != self.workspace.presentations[self.selected_presentation]
                {
                    self.checkpoint();
                    self.workspace = copy;
                    self.selected_object = None;
                    self.reflow_draft = None;
                }
            }
            close = true;
        }
        if let Some((id, op)) = actions.editor
            && let Some(p) = items.into_iter().find(|i| i.id == id)
        {
            self.edit_gallery_theme(ctx, p, op);
            if self.selected().is_some_and(|doc| doc.category == "Theme")
                && !matches!(op, CollectionAction::Properties)
            {
                state.selected = self.selected().map(|doc| doc.id.clone());
            }
            close = true;
        }
        if actions.dialog.is_some() {
            state.dialog = actions.dialog;
            close = false;
        }
        if actions.copy
            && self.stage_editor_can_leave(ctx)
            && let Some(mut p) = self.selected().cloned()
        {
            p.name = format!("{} · {}", p.name, self.tr("Theme", "Тема"));
            self.save_theme_copy(p, 0);
            state.selected = self.selected().map(|doc| doc.id.clone());
            close = true;
        }
        if actions.import || actions.import_folder {
            let dialog =
                rfd::FileDialog::new().set_title(self.tr("Import theme", "Импортировать тему"));
            let path = if actions.import_folder {
                dialog.pick_folder().map(|path| path.join("Theme"))
            } else {
                dialog
                    .add_filter(self.tr("Theme", "Тема"), &["proTheme", "protheme", "zip"])
                    .pick_file()
            };
            if let Some(path) = path {
                self.import_path(path);
            }
            close = true;
        }
        if close {
            self.show_theme_picker = false;
            state.scope_all = false;
            self.features.theme_target = None;
        }
        self.ui_state.gallery = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(ctx: &egui::Context, dir: &std::path::Path) -> App {
        let mut app = App::open(ctx, dir.to_owned(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        app.workspace.language = "en".into();
        app.select_document(0);
        app.selected_slide = 1;
        let mut theme = app.workspace.presentations[0].clone();
        theme.id = new_id();
        theme.category = "Theme".into();
        theme.name = "Local".into();
        theme.slides = vec![
            Slide::text("One", "First", ""),
            Slide::text("Two", "Second", ""),
        ];
        theme.slides[1].background = [1, 2, 3, 255];
        theme.slides[1].notes = "Local notes".into();
        theme.slides[1].objects[0].builds.entrance = Some(ObjectBuild::new(1));
        app.workspace.presentations.push(theme);
        app.show_theme_picker = true;
        app
    }

    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(960., 600.),
                )),
                events,
                ..Default::default()
            },
            |_| {
                if app.show_theme_picker {
                    app.desktop_gallery(ctx);
                }
            },
        );
        out.textures_delta.clear();
        out
    }

    fn click(ctx: &egui::Context, app: &mut App, caption: &str, button: egui::PointerButton) {
        frame(ctx, app, vec![]);
        let out = frame(ctx, app, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == caption => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing gallery control {caption}"));
        click_at(ctx, app, pos, button);
    }

    fn click_at(ctx: &egui::Context, app: &mut App, pos: egui::Pos2, button: egui::PointerButton) {
        frame(ctx, app, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    }

    #[test]
    fn plus_opens_a_centered_named_theme_form_and_reopens_at_the_saved_theme() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, dir.path());
        app.workspace.language = "ru".into();
        let count = app.workspace.presentations.len();
        let area = |key| ctx.memory(|m| m.area_rect(egui::Id::new(key)).unwrap());
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        let gallery = area("toolbar-theme-gallery");
        assert!(
            (gallery.width() - 397.).abs() < 2. && (gallery.height() - 450.).abs() < 4.,
            "gallery {gallery:?}"
        );
        click_at(
            &ctx,
            &mut app,
            gallery.right_top() + vec2(-22., 22.),
            egui::PointerButton::Primary,
        );
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        let dialog = area("gallery-theme-dialog");
        assert!(
            (dialog.width() - 359.).abs() < 2. && (dialog.height() - 107.).abs() < 5.,
            "form {dialog:?}"
        );
        assert!((dialog.center() - egui::pos2(480., 300.)).length() < 2.);
        click(&ctx, &mut app, "Сохранить", egui::PointerButton::Primary);
        assert_eq!(app.workspace.presentations.len(), count);
        assert!(app.ui_state.gallery.dialog.is_some());
        click_at(
            &ctx,
            &mut app,
            dialog.center(),
            egui::PointerButton::Primary,
        );
        frame(&ctx, &mut app, vec![egui::Event::Text("Моя тема".into())]);
        click(&ctx, &mut app, "Сохранить", egui::PointerButton::Primary);
        assert_eq!(app.workspace.presentations.len(), count + 1);
        assert_eq!(app.selected().unwrap().name, "Моя тема");
        assert!(app.in_auxiliary_editor());
        app.switch_main_mode(&ctx, Mode::Show);
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        app.show_theme_picker = true;
        frame(&ctx, &mut app, vec![]);
        assert_eq!(
            app.ui_state.gallery.selected.as_deref(),
            Some(app.workspace.presentations.last().unwrap().id.as_str())
        );
        assert!(!app.ui_state.gallery.scope_all);
    }

    #[test]
    fn layout_rename_and_delete_resolve_ids_and_never_remove_builtins_or_the_last_layout() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, dir.path());
        let before = app.workspace.presentations.clone();
        let local = before.last().unwrap();
        let mut view = Gallery::default();
        let mut command = ThemeDialog {
            theme: Some(local.id.clone()),
            slide: Some(local.slides[1].id.clone()),
            name: "Updated".into(),
            ..Default::default()
        };
        app.commit_theme_dialog(&ctx, command.clone(), &mut view);
        assert_eq!(
            app.workspace.presentations.last().unwrap().slides[1].name,
            "Updated"
        );
        command.delete = true;
        app.commit_theme_dialog(&ctx, command.clone(), &mut view);
        assert_eq!(app.workspace.presentations.last().unwrap().slides.len(), 1);
        app.commit_theme_dialog(&ctx, command.clone(), &mut view);
        command.slide = Some(local.slides[0].id.clone());
        app.commit_theme_dialog(&ctx, command.clone(), &mut view);
        assert_eq!(app.undo.len(), 2);
        command.slide = None;
        app.commit_theme_dialog(&ctx, command.clone(), &mut view);
        assert_eq!(app.workspace.presentations.len(), before.len() - 1);
        assert_eq!((app.selected_presentation, app.selected_slide), (0, 1));
        command.theme = Some(original_layouts("en")[0].id.clone());
        app.commit_theme_dialog(&ctx, command, &mut view);
        assert_eq!(app.undo.len(), 3);
        for _ in 0..3 {
            app.undo();
        }
        assert_eq!(app.workspace.presentations, before);
    }

    #[test]
    fn context_menu_edits_the_clicked_local_layout_and_returns_to_the_show_slide() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, dir.path());
        let before = app.workspace.presentations.clone();
        click(&ctx, &mut app, "Local", egui::PointerButton::Primary);
        click(&ctx, &mut app, "Two", egui::PointerButton::Secondary);
        click(&ctx, &mut app, "Edit theme", egui::PointerButton::Primary);
        assert_eq!(app.slide().unwrap().name, "Two");
        assert!(app.in_auxiliary_editor());
        assert!(!app.show_theme_picker);
        assert_eq!(app.workspace.presentations, before);
        assert!(app.undo.is_empty());
        app.switch_main_mode(&ctx, Mode::Show);
        assert_eq!((app.selected_presentation, app.selected_slide), (0, 1));
    }

    #[test]
    fn duplicating_local_theme_preserves_playlist_and_renews_layout_and_build_ids() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, dir.path());
        let playlists = app.workspace.playlists.clone();
        app.ui_state.library_scope = LibraryScope::Playlist(playlists[0].id.clone());
        app.ui_state.library_occurrence = Some((playlists[0].id.clone(), 0));
        let local = app.workspace.presentations.last().unwrap().clone();
        let initial_count = app.workspace.presentations.len();
        for name in ["Local Copy", "Local Copy 2"] {
            app.edit_gallery_theme(&ctx, local.clone(), CollectionAction::Duplicate(1));
            let duplicate = app.selected().unwrap();
            assert_ne!(duplicate.id, local.id);
            assert_eq!(duplicate.name, name);
            assert_eq!(app.selected_slide, 1);
            let layout = &duplicate.slides[1];
            let original = &local.slides[1];
            assert_ne!(layout.id, original.id);
            assert_eq!(layout.notes, original.notes);
            assert_ne!(layout.objects[0].id, original.objects[0].id);
            assert_ne!(
                layout.objects[0].builds.entrance,
                original.objects[0].builds.entrance
            );
            assert_eq!(app.workspace.playlists, playlists);
            assert!(app.workspace.validate().is_ok());
            app.switch_main_mode(&ctx, Mode::Show);
            assert_eq!(
                app.ui_state.library_occurrence,
                Some((playlists[0].id.clone(), 0))
            );
        }
        app.undo();
        app.undo();
        assert_eq!(app.workspace.presentations.len(), initial_count);
        assert_eq!(app.workspace.presentations.last(), Some(&local));
    }

    #[test]
    fn choosing_a_local_layout_only_updates_the_selected_slides_and_is_undoable() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, dir.path());
        app.select_document(1);
        let before = app.workspace.presentations[1].clone();
        app.ui_state.slide_selection.set(&before, &[1, 3]);
        click(&ctx, &mut app, "Local", egui::PointerButton::Primary);
        click(&ctx, &mut app, "Two", egui::PointerButton::Primary);
        assert!(!app.show_theme_picker);
        for (i, slide) in app.selected().unwrap().slides.iter().enumerate() {
            if [1, 3].contains(&i) {
                assert_eq!(slide.background, [1, 2, 3, 255]);
                assert_eq!(slide.plain_text(), before.slides[i].plain_text());
            } else {
                assert_eq!(slide, &before.slides[i]);
            }
        }
        assert_eq!(app.undo.len(), 1);
        app.undo();
        assert_eq!(app.selected(), Some(&before));
    }

    #[test]
    fn gallery_fits_short_and_narrow_surfaces_and_does_not_reuse_a_dismissed_scope() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, dir.path());
        app.workspace.language = "ru".into();
        let items = app.theme_list();
        let mut state = Gallery::default();
        for (width, height, creating) in
            [(372., 600., false), (270., 345., true), (175., 280., false)]
        {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, height),
                    )),
                    ..Default::default()
                },
                |ui| {
                    app.gallery_body(ui, &items, creating, &mut state);
                    assert!(
                        ui.min_rect().right() <= width + 1.
                            && ui.min_rect().bottom() <= height + 1.,
                        "gallery overflow {:?}",
                        ui.min_rect()
                    );
                    assert!(!state.scope_all && state.selected.is_none());
                },
            );
            out.textures_delta.clear();
            state.selected = Some(items[0].id.clone());
            state.scope_all = true;
        }
    }

    #[test]
    fn original_designs_have_unique_ids_and_valid_geometry() {
        for locale in ["ru", "en"] {
            let designs = original_layouts(locale);
            assert_eq!(designs.len(), 9);
            let w = Workspace {
                presentations: designs,
                ..Default::default()
            };
            w.validate().unwrap();
            let ids: std::collections::HashSet<_> = w
                .presentations
                .iter()
                .flat_map(|p| p.slides.iter())
                .map(|s| &s.id)
                .collect();
            assert_eq!(ids.len(), 108);
        }
    }
}
