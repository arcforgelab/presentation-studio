//! Bible workspace. Looking up a passage and extending its range never cue the
//! audience. Render the same composed slides in the grid, on Take, and on Save.
use super::*;
use egui::{Align, Align2, FontId, Layout, RectAlign, Ui, vec2};
use presenter_bible::{Book, SYNODAL_ID, SYNODAL_NAME, Translation, Verse};
use serde::{Deserialize, Serialize};

#[path = "bible_format.rs"]
mod format;
#[path = "bible_layout.rs"]
mod layout;
#[path = "bible_navigation.rs"]
mod navigation;
use layout::PassageLook;
pub(crate) use navigation::BiblePreferences;
use navigation::{BibleLink, Navigation};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PassageOptions {
    #[serde(flatten)]
    look: PassageLook,
    library: Option<String>,
    transition_ms: u32,
    table: bool,
    tile: f32,
    quick: bool,
}
impl Default for PassageOptions {
    fn default() -> Self {
        Self {
            look: Default::default(),
            library: None,
            transition_ms: 0,
            table: false,
            tile: 210.,
            quick: true,
        }
    }
}
#[derive(Default)]
pub(crate) struct BibleView {
    pub options: PassageOptions,
    pub preferences: BiblePreferences,
    nav: Navigation,
    catalog: Option<Vec<Translation>>,
    index: Vec<Book>,
    indexed: String,
    query: String,
    hits: Vec<Verse>,
    search_open: bool,
    tab: usize,
    range_start: Option<(String, u32, u32)>,
    focus: bool,
    slides: Vec<Slide>,
    error: String,
    loaded_options: Option<PassageOptions>,
    extra: Vec<String>,
}
impl BibleView {
    pub fn quick_view(&self) -> bool {
        self.options.quick || self.nav.format_open
    }
    pub fn focus_keyword(&mut self) {
        self.nav.focus_keyword = true;
        self.focus = false;
    }
    pub fn invalidate(&mut self) {
        self.catalog = None;
        self.indexed.clear();
        self.index.clear();
        self.slides.clear();
        self.hits.clear();
        self.extra.clear();
        self.error.clear();
        self.search_open = false;
        self.loaded_options = None;
        self.range_start = None;
        self.nav = Default::default();
    }
    pub fn activate(&mut self) {
        self.focus = true;
        self.catalog = None;
        self.loaded_options = None;
        self.nav.format_open = false;
        self.nav.marker = false;
    }
}
fn passage_title(verses: &[Verse]) -> String {
    let Some(start) = verses.first() else {
        return String::new();
    };
    let end = verses.last().unwrap();
    if start == end {
        start.reference()
    } else if start.chapter == end.chapter && start.book == end.book {
        format!("{}-{}", start.reference(), end.verse)
    } else if start.book == end.book {
        format!("{}-{}:{}", start.reference(), end.chapter, end.verse)
    } else {
        format!("{} – {}", start.reference(), end.reference())
    }
}

type Endpoint<'a> = (&'a str, u32, u32);
fn parse_span(query: &str) -> Option<(Endpoint<'_>, Endpoint<'_>)> {
    // "1-я Царств" and "1-е Петра" contain a dash in the actual book title.
    let after = query.find(':')?;
    let dash = after + query[after..].find(['–', '—', '-'])?;
    let (first, last) = query.split_at(dash);
    let last = last.trim_start_matches(['–', '—', '-']);
    let (book, loc) = first.trim().rsplit_once(' ')?;
    let (ch, verse) = loc.split_once(':')?;
    let (other, end) = last.trim().rsplit_once(' ').unwrap_or((book, last.trim()));
    let (end_ch, end_v) = end.split_once(':')?;
    Some((
        (book, ch.parse().ok()?, verse.parse().ok()?),
        (other, end_ch.parse().ok()?, end_v.parse().ok()?),
    ))
}

enum SaveTarget {
    Library,
    Append,
    Playlist(String),
}
impl App {
    // The title shown in the reference box is localized. Use the book code
    // for the hand-off, then let set_passage restore the new edition's title.
    pub(crate) fn retain_bible_reference(&mut self, previous: &str) {
        let Some(db) = &self.bible else { return };
        let Some(first) = self.bible_results.first() else {
            return;
        };
        if self.bible_query != passage_title(&self.bible_results) {
            return;
        }
        let code = |v: &Verse| {
            db.book_code(previous, &v.book)
                .ok()
                .flatten()
                .unwrap_or_else(|| v.book.clone())
        };
        let last = self.bible_results.last().unwrap();
        let start = code(first);
        let end = code(last);
        self.bible_query = if start == end && first.chapter == last.chapter {
            format!("{} {}:{}-{}", start, first.chapter, first.verse, last.verse)
        } else {
            format!(
                "{} {}:{} – {} {}:{}",
                start, first.chapter, first.verse, end, last.chapter, last.verse
            )
        };
    }

    pub(crate) fn set_bible_template(&mut self, template: &Slide) {
        let view = &mut self.ui_state.bible_view;
        view.look_mut().choose_template(Some(template.id.clone()));
        view.loaded_options = None;
    }
    fn install_synodal(&mut self) {
        if self.bible_import.is_some() || self.storage_error.is_some() {
            return;
        }
        let directory = self.data_dir.join("bibles");
        let (tx, rx) = std::sync::mpsc::channel();
        self.bible_import = Some(rx);
        std::thread::spawn(move || {
            let res = presenter_bible::BibleLibrary::open(&directory)
                .and_then(|b| b.install_synodal())
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
    }
    fn bible_options(&mut self, ui: &mut Ui, view: &mut BibleView, translations: &[Translation]) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        ui.set_width(583.);
        ui.set_min_height(394.);
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(12.));
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.));
        ui.spacing_mut().interact_size.y = 18.;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., MUTED);
        ui.spacing_mut().item_spacing = vec2(1., 1.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(156., 389.), Layout::top_down(Align::Min), |ui| {
                for (i, label) in [
                    tr("Slide Options", "Параметры слайда"),
                    tr("Bibles", "Библии"),
                ]
                .into_iter()
                .enumerate()
                {
                    let (r, hit) = ui.allocate_exact_size(vec2(155., 46.), Sense::click());
                    ui.painter().rect_filled(
                        r,
                        0.,
                        if view.tab == i {
                            Color32::from_rgb(60, 111, 162)
                        } else {
                            Color32::from_gray(105)
                        },
                    );
                    (if i == 0 { Icon::Settings } else { Icon::Bible }).paint(
                        ui,
                        r.left_center() + vec2(22., 0.),
                        27.,
                        Color32::WHITE,
                    );
                    ui.painter().text(
                        r.left_center() + vec2(41., 0.),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(11.9),
                        Color32::WHITE,
                    );
                    if hit.clicked() {
                        view.tab = i;
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(418.);
                ui.spacing_mut().item_spacing = vec2(6., 3.);
                if view.tab == 1 {
                    ui.horizontal(|ui| {
                        ui.strong(tr("Free", "Бесплатные"));
                        ui.separator();
                        if ui
                            .button(tr("Import local translation…", "Импортировать перевод…"))
                            .clicked()
                        {
                            self.import_bible_translation();
                        }
                    });
                    let available = translations.iter().any(|t| t.id == SYNODAL_ID);
                    ui.add_space(6.);
                    ui.strong(tr("Russian", "Русский"));
                    egui::Frame::new()
                        .fill(Color32::from_gray(34))
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.set_width(402.);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(245.);
                                    ui.strong(SYNODAL_NAME);
                                    ui.weak(if available {
                                        tr("Installed", "Установлена")
                                    } else {
                                        tr("Not installed", "Не установлена")
                                    });
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if self.bible_import.is_some() {
                                        ui.spinner();
                                    } else if available {
                                        if ui.button(tr("Choose", "Выбрать")).clicked() {
                                            self.bible_translation = SYNODAL_ID.into();
                                            ui.close();
                                        }
                                    } else if ui
                                        .add_enabled(
                                            self.storage_error.is_none(),
                                            egui::Button::new(tr("Install", "Установить")),
                                        )
                                        .clicked()
                                    {
                                        self.install_synodal();
                                    }
                                });
                            });
                            ui.weak("eBible.org  ·  Public Domain  ·  1876");
                        });
                    ui.add_space(8.);
                    ui.label(tr("Installed translations", "Установленные переводы"));
                    egui::ScrollArea::vertical()
                        .max_height(195.)
                        .show(ui, |ui| {
                            for t in translations {
                                if ui
                                    .selectable_value(
                                        &mut self.bible_translation,
                                        t.id.clone(),
                                        format!("{}  ·  {}", t.name, t.verse_count),
                                    )
                                    .clicked()
                                {
                                    ui.close();
                                }
                            }
                        });
                    return;
                }
                let opt = view.look_mut();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(212.);
                        ui.checkbox(
                            &mut opt.numbers,
                            tr("Show verse numbers", "Показывать номера стихов"),
                        );
                        ui.checkbox(&mut opt.split, tr("Break on verses", "Разбивать по стихам"));
                        ui.checkbox(
                            &mut opt.translation,
                            tr("Show translation", "Показывать перевод"),
                        );
                        ui.checkbox(
                            &mut opt.preserve_color,
                            tr("Preserve font color", "Сохранять цвет шрифта"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.add_enabled_ui(opt.split, |ui| {
                            ui.radio_value(
                                &mut opt.reference,
                                1,
                                tr("Verse references", "Ссылки на стихи"),
                            );
                        });
                        ui.radio_value(
                            &mut opt.reference,
                            2,
                            tr("Passage on every slide", "Отрывок на каждом слайде"),
                        );
                        ui.radio_value(
                            &mut opt.reference,
                            3,
                            tr("Passage on last slide", "Отрывок на последнем слайде"),
                        );
                        ui.radio_value(&mut opt.reference, 0, tr("No references", "Без ссылок"));
                    });
                });
                if !opt.split && opt.reference == 1 {
                    opt.reference = 0;
                }
                ui.add_space(16.);
                ui.horizontal(|ui| {
                    ui.add_sized([115., 54.], egui::Label::new(tr("Theme", "Тема")));
                    let (r, hit) = ui.allocate_exact_size(vec2(100., 54.), Sense::click());
                    let tile = egui::Rect::from_min_size(r.min, vec2(90., 51.));
                    checkerboard(ui, tile);
                    let mut id = view.look().verse_layout.clone();
                    if let Some(slide) = id.as_deref().and_then(|id| self.find_template(id)) {
                        paint_thumbnail(&mut self.renderer, ui, tile, &slide, &Default::default());
                    }
                    Icon::ChevronDown.paint(ui, r.right_center() - vec2(4., 0.), 9., MUTED);
                    egui::Popup::menu(&hit).show(|ui| {
                        ui.selectable_value(&mut id, None, tr("None", "Нет"));
                        for p in self
                            .workspace
                            .presentations
                            .iter()
                            .filter(|p| p.category == "Theme")
                        {
                            ui.weak(&p.name);
                            for slide in &p.slides {
                                ui.selectable_value(&mut id, Some(slide.id.clone()), &slide.name);
                            }
                        }
                    });
                    if id != view.look().verse_layout {
                        view.look_mut().choose_template(id);
                    }
                    if ui.button(tr("Format…", "Оформление…")).clicked() {
                        view.nav.format_open = true;
                        ui.close();
                    }
                });
                let opt = &mut view.options;
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [115., 42.],
                        egui::Label::new(tr("Import library", "Импортировать\nбиблиотеку")).wrap(),
                    );
                    let current = self
                        .workspace
                        .libraries
                        .iter()
                        .find(|l| Some(&l.id) == opt.library.as_ref())
                        .map_or("Default", |l| l.name.as_str());
                    egui::ComboBox::from_id_salt("bible-target")
                        .width(284.)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut opt.library, None, "Default");
                            for lib in &self.workspace.libraries {
                                ui.selectable_value(
                                    &mut opt.library,
                                    Some(lib.id.clone()),
                                    &lib.name,
                                );
                            }
                        });
                });
            });
        });
    }
    fn save_passage(&mut self, view: &BibleView, mode: SaveTarget) {
        if !self.passage_ready(view) || self.storage_error.is_some() {
            return;
        }
        let mut slides = view.slides.clone();
        for s in &mut slides {
            s.id = new_id();
            for o in &mut s.objects {
                o.renew_id();
            }
        }
        if matches!(mode, SaveTarget::Append) {
            if let Some(p) = self.selected() {
                let pos = (self.selected_slide + 1).min(p.slides.len());
                self.checkpoint();
                self.workspace.presentations[self.selected_presentation]
                    .slides
                    .splice(pos..pos, slides);
                self.notify(
                    self.tr(
                        "Passage added to presentation",
                        "Отрывок добавлен в презентацию",
                    )
                    .into(),
                    false,
                );
            }
            return;
        }
        let name = passage_title(&self.bible_results);
        let id = new_id();
        let mut next = self.workspace.clone();
        next.presentations.push(Presentation {
            id: id.clone(),
            name: name.clone(),
            category: "Bible".into(),
            slides,
            announcement: false,
            copyright: Default::default(),
            arrangements: vec![],
            selected_arrangement: None,
            source_path: None,
        });
        if let Err(e) = next.move_document(&id, view.options.library.as_deref()) {
            self.notify(e, true);
            return;
        }
        if let SaveTarget::Playlist(key) = mode {
            let Some(list) = next.playlists.iter_mut().find(|l| l.id == key) else {
                return;
            };
            list.insert_presentation(list.presentation_ids.len(), id);
        }
        if let Err(e) = next.validate() {
            self.notify(e, true);
            return;
        }
        self.checkpoint();
        self.workspace = next;
        self.notify(format!("{}  {name}", self.tr("Saved", "Сохранено")), false);
    }

    fn read_reference(&mut self, view: &mut BibleView) {
        let q = self.bible_query.trim().replace(['–', '—'], "-");
        if let Some((begin, end)) = parse_span(&q) {
            if let Some(lib) = &self.bible {
                let result = lib.span(&self.bible_translation, begin, end);
                self.set_passage(view, result);
            }
        } else if let Some((book, ch, start, end)) = crate::tools::parse_reference(&q) {
            let name = navigation::resolve_label(&view.index, &book);
            self.bible_passage(view, &name, ch, start, end);
        } else if let Some((name, number)) = q.rsplit_once(' ')
            && let Ok(ch) = number.parse::<u32>()
            && let Some(db) = &self.bible
        {
            let result = db.chapter(
                &self.bible_translation,
                &navigation::resolve_label(&view.index, name),
                ch,
            );
            self.set_passage(view, result);
        } else {
            self.bible_results.clear();
            view.slides.clear();
            view.loaded_options = None;
            view.error = self
                .tr("Example — John 3:16–18", "Пример — Ин 3:16–18")
                .into();
        }
    }
    fn set_passage(&mut self, view: &mut BibleView, result: presenter_bible::Result<Vec<Verse>>) {
        view.loaded_options = None;
        view.slides.clear();
        self.bible_results.clear();
        view.nav.page = 0;
        view.nav.select_end = false;
        view.nav.reveal = true;
        view.nav.marker = false;
        match result {
            Ok(verses) if !verses.is_empty() => {
                self.bible_query = passage_title(&verses);
                self.bible_results = verses;
                view.preferences.last = Some(BibleLink {
                    edition: self.bible_translation.clone(),
                    reference: self.bible_query.clone(),
                });
                view.error.clear();
            }
            _ => view.error = self.tr("Passage not found", "Отрывок не найден").into(),
        }
    }
    fn bible_passage(&mut self, view: &mut BibleView, name: &str, ch: u32, a: u32, b: u32) {
        if let Some(lib) = &self.bible {
            let result = lib.passage(&self.bible_translation, name, ch, a, b);
            self.set_passage(view, result);
        }
    }
    fn bible_reference_field(&mut self, ui: &mut Ui, view: &mut BibleView, size: f32) {
        let ru = self.workspace.language == "ru";
        let mut lookup = None;
        let width = (size - 19.).max(78.);
        let edit = ui.add_sized(
            [width, 22.],
            egui::TextEdit::singleline(&mut self.bible_query)
                .char_limit(300)
                .hint_text(if ru {
                    "Поиск по Библии"
                } else {
                    "Bible Lookup"
                }),
        );
        if view.focus || edit.gained_focus() {
            creation::select_name(ui.ctx(), &edit, &self.bible_query);
            view.focus = false;
        }
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.read_reference(view);
        }
        let arrow = ui.add_sized([19., 22.], egui::Button::new("▾"));
        if arrow.clicked() {
            view.range_start = None;
        }
        egui::Popup::menu(&arrow)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .frame(toolbar::menu::menu_frame_for(true))
            .show(|ui| {
                toolbar::menu::desktop_menu_style(ui);
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() - 240.).max(150.))
                    .show(ui, |ui| {
                        ui.set_width(205.);
                        for book in &view.index {
                            ui.menu_button(&book.name, |ui| {
                                toolbar::menu::desktop_menu_style(ui);
                                egui::ScrollArea::vertical()
                                    .max_height((ui.ctx().content_rect().height() - 70.).max(150.))
                                    .id_salt(&book.name)
                                    .show(ui, |ui| {
                                        ui.set_width(91.);
                                        for ch in &book.chapters {
                                            let label = ch.number.to_string();
                                            let response = ui.menu_button(label, |ui| {
                                                toolbar::menu::desktop_menu_style(ui);
                                                egui::ScrollArea::vertical()
                                                    .id_salt((&book.name, ch.number))
                                                    .max_height(
                                                        (ui.ctx().content_rect().height() - 70.)
                                                            .max(150.),
                                                    )
                                                    .show(ui, |ui| {
                                                        ui.set_width(62.);
                                                        for &v in &ch.verses {
                                                            let start = view
                                                                .range_start
                                                                .as_ref()
                                                                .filter(|(b, n, _)| {
                                                                    b == &book.name
                                                                        && *n == ch.number
                                                                })
                                                                .map(|t| t.2);
                                                            if ui
                                                                .selectable_label(
                                                                    start == Some(v),
                                                                    v.to_string(),
                                                                )
                                                                .clicked()
                                                            {
                                                                if let Some(start) = start {
                                                                    lookup = Some((
                                                                        book.name.clone(),
                                                                        ch.number,
                                                                        start.min(v),
                                                                        start.max(v),
                                                                    ));
                                                                    view.range_start = None;
                                                                    ui.close_kind(
                                                                        egui::UiKind::Menu,
                                                                    );
                                                                    egui::Popup::close_all(
                                                                        ui.ctx(),
                                                                    );
                                                                } else {
                                                                    view.range_start = Some((
                                                                        book.name.clone(),
                                                                        ch.number,
                                                                        v,
                                                                    ));
                                                                    let last = ch
                                                                        .verses
                                                                        .last()
                                                                        .copied()
                                                                        .unwrap_or(v);
                                                                    lookup = Some((
                                                                        book.name.clone(),
                                                                        ch.number,
                                                                        v,
                                                                        last,
                                                                    ));
                                                                }
                                                            }
                                                        }
                                                    });
                                            });
                                            if response.response.clicked() {
                                                lookup =
                                                    Some((book.name.clone(), ch.number, 1, 1001));
                                                view.range_start = None;
                                            }
                                        }
                                    });
                            });
                        }
                    });
            });
        if let Some((name, ch, a, b)) = lookup {
            self.bible_passage(view, &name, ch, a, b);
        }
    }
    fn bible_keyword_field(&mut self, ui: &mut Ui, view: &mut BibleView, width: f32) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let search = ui.add_sized(
            [width, 22.],
            egui::TextEdit::singleline(&mut view.query)
                .char_limit(320)
                .hint_text(tr("Search", "Поиск")),
        );
        if view.nav.focus_keyword {
            search.request_focus();
            view.nav.focus_keyword = false;
        }
        if search.changed() {
            view.hits.clear();
            view.search_open = false;
        }
        if !view.query.is_empty() {
            let clear = egui::Rect::from_center_size(
                search.rect.right_center() - vec2(11., 0.),
                Vec2::splat(16.),
            );
            Icon::Clear.paint(ui, clear.center(), 14., MUTED);
            if ui
                .interact(clear, search.id.with("clear"), Sense::click())
                .clicked()
            {
                view.query.clear();
                view.search_open = false;
                view.hits.clear();
            }
        }
        let go = search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if go && let Some(b) = &self.bible {
            match b.search(&self.bible_translation, &view.query, 500) {
                Ok(hits) => {
                    view.hits = hits;
                    view.search_open = !view.query.is_empty();
                    view.error.clear();
                }
                Err(err) => view.error = err.to_string(),
            }
        }
        let mut lookup = None;
        let mut open = view.search_open;
        egui::Popup::from_response(&search)
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(492.)
            .gap(-4.)
            .frame(
                egui::Frame::popup(ui.style())
                    .fill(Color32::from_gray(33))
                    .corner_radius(0.),
            )
            .show(|ui| {
                ui.set_width(486.);
                if view.hits.is_empty() {
                    ui.label(tr("No results", "Ничего не найдено"));
                }
                egui::ScrollArea::vertical()
                    .id_salt("verse-matches")
                    .max_height(390.)
                    .show(ui, |ui| {
                        for verse in &view.hits {
                            ui.horizontal(|ui| {
                                ui.strong(verse.reference());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button(tr("Chapter", "Глава")).clicked() {
                                        lookup = Some((verse.book.clone(), verse.chapter, 1, 1001));
                                    }
                                    if ui.button(tr("Verse", "Стих")).clicked() {
                                        lookup = Some((
                                            verse.book.clone(),
                                            verse.chapter,
                                            verse.verse,
                                            verse.verse,
                                        ));
                                    }
                                });
                            });
                            ui.add(
                                egui::Label::new(egui::RichText::new(&verse.text).size(12.)).wrap(),
                            );
                            ui.add(egui::Separator::default().spacing(3.));
                        }
                    });
            });
        view.search_open = open;
        if let Some((name, ch, a, b)) = lookup {
            self.bible_passage(view, &name, ch, a, b);
        }
    }
    fn bible_footer(&mut self, root: &mut Ui, view: &mut BibleView) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let ready = self.passage_ready(view);
        let mut save = None;
        let mut extend = None;
        egui::Panel::bottom("scripture-footer")
            .exact_size(26.)
            .frame(egui::Frame::new().fill(Color32::from_gray(30)))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = vec2(2., 0.);
                let width = ui.available_width();
                let (bar, _) = ui.allocate_exact_size(vec2(width, 25.), Sense::hover());
                let parts = [
                    (0., (width * 0.4).max(116.)),
                    (width * 0.5 - 64., 129.),
                    ((width - 199.).max(0.), 199.),
                ];
                for (i, (x, w)) in parts.into_iter().enumerate() {
                    let section = egui::Rect::from_min_size(bar.min + vec2(x, 0.), vec2(w, 25.));
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(section)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| match i {
                            0 => {
                                ui.add_space(6.);
                                let r = ui.add_sized(
                                    [118., 22.],
                                    egui::Button::new(tr("Save As…  ▾", "Сохранить как…  ▾"))
                                        .fill(Color32::from_gray(99)),
                                );
                                toolbar::popovers::dropdown(&r, 289.).show(|ui| {
                                    toolbar::menu::desktop_menu_style(ui);
                                    ui.set_width(279.);
                                    if toolbar::popovers::row(
                                        ui,
                                        tr("Save as presentation", "Сохранить в виде презентации"),
                                        "",
                                        false,
                                        ready,
                                    )
                                    .clicked()
                                    {
                                        save = Some(SaveTarget::Library);
                                        ui.close();
                                    }
                                    if toolbar::popovers::row(
                                        ui,
                                        tr(
                                            "Copy to selected presentation",
                                            "Скопировать в выбранную презентацию",
                                        ),
                                        "",
                                        false,
                                        ready && self.selected().is_some(),
                                    )
                                    .clicked()
                                    {
                                        save = Some(SaveTarget::Append);
                                        ui.close();
                                    }
                                    ui.add_enabled_ui(ready, |ui| {
                                        ui.menu_button(
                                            tr(
                                                "         Save to Playlist",
                                                "         Сохранить в плейлисте",
                                            ),
                                            |ui| {
                                                ui.set_min_width(185.);
                                                ui.weak(tr("PLAYLIST", "ПЛЕЙЛИСТ"));
                                                for list in &self.workspace.playlists {
                                                    if ui.button(&list.name).clicked() {
                                                        save = Some(SaveTarget::Playlist(
                                                            list.id.clone(),
                                                        ));
                                                        ui.close();
                                                    }
                                                }
                                            },
                                        );
                                    });
                                    toolbar::menu::desktop_menu_divider(ui);
                                });
                                if width >= 714. {
                                    ui.separator();
                                    let (cut, fade, custom) = grid::transition_segments(
                                        ui,
                                        ORANGE,
                                        tr("Transition", "Переход"),
                                        true,
                                    );
                                    if cut || fade {
                                        view.options.transition_ms = if cut { 0 } else { 600 };
                                    }
                                    egui::Popup::menu(&custom).show(|ui| {
                                        ui.add(
                                            egui::Slider::new(
                                                &mut view.options.transition_ms,
                                                0..=60000,
                                            )
                                            .suffix(" ms"),
                                        );
                                    });
                                    let caption = if view.options.transition_ms == 0 {
                                        tr("Cut 0s", "Стык 0s").into()
                                    } else {
                                        format!("{} ms", view.options.transition_ms)
                                    };
                                    ui.label(caption);
                                }
                            }
                            1 if width > 472. => {
                                ui.add_enabled_ui(ready, |ui| {
                                    if ui
                                        .button(tr("‹ Verse", "‹ Стих"))
                                        .on_hover_text(tr(
                                            "Add the previous verse",
                                            "Добавить предыдущий стих",
                                        ))
                                        .clicked()
                                    {
                                        extend = Some(false);
                                    }
                                    if ui
                                        .button(tr("Verse ›", "Стих ›"))
                                        .on_hover_text(tr(
                                            "Add the next verse",
                                            "Добавить следующий стих",
                                        ))
                                        .clicked()
                                    {
                                        extend = Some(true);
                                    }
                                });
                            }
                            2 if width > 389. => {
                                if grid::footer_icon(
                                    ui,
                                    "bible-grid",
                                    Icon::Grid,
                                    tr("Grid", "Сетка"),
                                    if view.quick_view() || view.options.table {
                                        MUTED
                                    } else {
                                        BLUE
                                    },
                                )
                                .clicked()
                                {
                                    view.options.table = false;
                                    view.options.quick = false;
                                    view.nav.format_open = false;
                                }
                                if grid::footer_icon(
                                    ui,
                                    "bible-table",
                                    Icon::Table,
                                    tr("Table", "Таблица"),
                                    if !view.quick_view() && view.options.table {
                                        BLUE
                                    } else {
                                        MUTED
                                    },
                                )
                                .clicked()
                                {
                                    view.options.table = true;
                                    view.options.quick = false;
                                    view.nav.format_open = false;
                                }
                                ui.menu_button(Icon::More.text(15.), |ui| {
                                    ui.checkbox(
                                        &mut view.look_mut().split,
                                        tr("Break on verses", "Разбивать по стихам"),
                                    );
                                    ui.checkbox(
                                        &mut view.look_mut().numbers,
                                        tr("Show numbers", "Показывать номера стихов"),
                                    );
                                });
                                if view.quick_view() {
                                    grid::zoom_control(
                                        ui,
                                        view.preferences.read_size.get_or_insert(15.),
                                        11.0..=25.,
                                        tr("Chapter font size", "Размер текста главы"),
                                    );
                                } else {
                                    grid::zoom_control(
                                        ui,
                                        &mut view.options.tile,
                                        110.0..=430.,
                                        tr("Zoom", "Масштаб"),
                                    );
                                }
                            }
                            _ => {}
                        },
                    );
                }
            });
        if let Some(mode) = save {
            self.save_passage(view, mode);
        }
        if self.bible_results.len() < 1001
            && let Some(forward) = extend
            && let Some(origin) = if forward {
                self.bible_results.last()
            } else {
                self.bible_results.first()
            }
            && let Some(db) = &self.bible
        {
            match db.adjacent(&self.bible_translation, origin, forward) {
                Ok(Some(verse)) => {
                    if forward {
                        self.bible_results.push(verse)
                    } else {
                        self.bible_results.insert(0, verse)
                    }
                    let verses = std::mem::take(&mut self.bible_results);
                    self.set_passage(view, Ok(verses));
                }
                Ok(None) => {}
                Err(e) => view.error = e.to_string(),
            }
        }
    }

    fn bible_tiles(&mut self, ui: &mut Ui, view: &mut BibleView) {
        let table = view.options.table;
        let width = ui.available_width() - 12.;
        let requested = view.options.tile.clamp(110., 430.).min(width.max(60.));
        let approx = ((width + 12.) / (requested + 12.)).round().max(1.);
        let tile = requested.min((width + 12.) / approx - 12.);
        let columns = if table {
            1
        } else {
            ((width + 12.) / (tile + 12.)).round().max(1.) as usize
        };
        let height = if table {
            tile * 0.41 + 3.
        } else {
            tile * 9. / 16. + 20.
        };
        let mut take = None;
        let snapshot = self.client.snapshot();
        let live = snapshot.state.current.as_ref().map(|s| &s.id);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("bible-scroll")
            .show_rows(
                ui,
                height,
                view.slides.len().div_ceil(columns),
                |ui, rows| {
                    for row in rows {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.;
                            for i in row * columns..((row + 1) * columns).min(view.slides.len()) {
                                let s = &view.slides[i];
                                let (area, hit) = ui.allocate_exact_size(
                                    vec2(if table { width } else { tile }, height),
                                    Sense::click(),
                                );
                                let preview = if table {
                                    egui::Rect::from_min_size(
                                        area.min,
                                        vec2(height * 16. / 9., height),
                                    )
                                } else {
                                    egui::Rect::from_min_size(area.min, vec2(tile, height - 20.))
                                };
                                checkerboard(ui, preview);
                                paint_thumbnail(
                                    &mut self.renderer,
                                    ui,
                                    preview,
                                    s,
                                    &RenderOptions::default(),
                                );
                                let label = if table {
                                    egui::Rect::from_min_max(preview.right_top(), area.max)
                                } else {
                                    egui::Rect::from_min_max(preview.left_bottom(), area.max)
                                };
                                ui.painter().rect_filled(
                                    label,
                                    0.,
                                    Color32::from_gray(if table { 47 } else { 95 }),
                                );
                                let paint =
                                    ui.painter().with_clip_rect(label.intersect(ui.clip_rect()));
                                paint.text(
                                    label.min + vec2(5., 3.),
                                    Align2::LEFT_TOP,
                                    format!(
                                        "{}  {}",
                                        i + 1,
                                        if i == 0 || view.look().split || table {
                                            &s.name
                                        } else {
                                            ""
                                        }
                                    ),
                                    FontId::proportional(12.),
                                    Color32::WHITE,
                                );
                                if table {
                                    paint.text(
                                        label.min + vec2(5., 24.),
                                        Align2::LEFT_TOP,
                                        s.plain_text(),
                                        FontId::proportional(14.),
                                        Color32::WHITE,
                                    );
                                }
                                if live == Some(&s.id) || hit.hovered() {
                                    ui.painter().rect_stroke(
                                        area,
                                        0.,
                                        Stroke::new(
                                            2.,
                                            if live == Some(&s.id) { ORANGE } else { BLUE },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if hit.clicked() {
                                    take = Some(i);
                                }
                            }
                        });
                    }
                },
            );
        if let Some(page) = take {
            view.nav.page = page;
            self.take_passage(view);
        }
    }
    pub(crate) fn bible_workspace(&mut self, root: &mut Ui) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut view = std::mem::take(&mut self.ui_state.bible_view);
        if std::mem::take(&mut self.ui_state.text_tools_open) {
            view.nav.format_open = !view.nav.format_open;
            view.nav.marker = false;
        }
        if view.catalog.is_none() {
            match self.bible.as_ref().map(|db| db.translations()) {
                Some(Ok(items)) => view.catalog = Some(items),
                Some(Err(e)) => {
                    view.catalog = Some(vec![]);
                    view.error = e.to_string();
                }
                None => {
                    view.catalog = Some(vec![]);
                    view.error = tr("Library unavailable", "Хранилище недоступно").into();
                }
            }
        }
        let translations = view.catalog.take().unwrap_or_default();
        if let Some(t) = translations.first()
            && !translations.iter().any(|t| t.id == self.bible_translation)
        {
            self.bible_translation = t.id.clone();
        }
        if self.bible_translation != view.indexed {
            self.retain_bible_reference(&view.indexed);
            view.range_start = None;
            for other in &mut view.extra {
                if *other == self.bible_translation && !view.indexed.is_empty() {
                    *other = view.indexed.clone();
                }
            }
            view.extra.retain(|id| id != &self.bible_translation);
            view.indexed = self.bible_translation.clone();
            view.index = self
                .bible
                .as_ref()
                .and_then(|db| db.index(&self.bible_translation).ok())
                .unwrap_or_default();
            view.nav.clear_chapter();
            view.hits.clear();
            view.search_open = false;
            view.loaded_options = None;
            self.bible_results.clear();
            if self.bible_query.is_empty()
                && let Some(last) = &view.preferences.last
                && last.edition == view.indexed
            {
                self.bible_query = last.reference.clone();
            }
            if !self.bible_query.is_empty() {
                self.read_reference(&mut view);
            } else if view.options.quick {
                self.first_bible_verse(&mut view);
            }
        }
        let have = !translations.is_empty();
        self.bible_header(root, &mut view, &translations);
        if self.bible_translation != view.indexed {
            // A picker can change editions midway through this frame.
            // Never cue previous text under a new translation's name.
            view.catalog = Some(translations);
            self.ui_state.bible_view = view;
            root.ctx().request_repaint();
            return;
        }
        self.prepare_passage(&mut view, &translations);
        self.bible_footer(root, &mut view);
        self.prepare_passage(&mut view, &translations);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(35))
                    .inner_margin(7),
            )
            .show(root, |ui| {
                if !view.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &view.error);
                }
                if self.bible_import.is_some() {
                    ui.spinner();
                }
                if !have {
                    self.bible_empty(ui);
                } else if view.options.quick || view.nav.format_open {
                    self.bible_browser(ui, &mut view, &translations);
                } else {
                    self.bible_tiles(ui, &mut view);
                }
            });
        view.catalog = Some(translations);
        self.ui_state.bible_view = view;
    }
}
#[cfg(test)]
mod tests {
    use super::layout::compose_passage;
    use super::*;
    #[test]
    fn translation_queue_survives_invalid_file_and_changes_language_without_cueing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let open = || App::open(&ctx, dir.path().into(), 0, false, None, false, false);
        let mut app = open();
        let first = dir.path().join("first.xml");
        let second = dir.path().join("second.xml");
        for (path, id, book, text) in [
            (&first, "one", "Первая книга", "Первый текст"),
            (&second, "two", "Second book", "Other text"),
        ] {
            std::fs::write(path, format!(r#"<XMLBIBLE bibleid="{id}" biblename="{id}"><BIBLEBOOK bname="{book}" bsname="JOH"><CHAPTER cnumber="3"><VERS vnumber="16">{text}</VERS><VERS vnumber="17">{text} 2</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#)).unwrap();
        }
        app.queue_translations([first, dir.path().join("missing.rvbible"), second]);
        let started = Instant::now();
        while app.bible_import.is_some() {
            app.poll_translation_import(&ctx);
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.bible_translation, "two");
        assert_eq!(app.bible.as_ref().unwrap().translations().unwrap().len(), 2);
        let paint = |app: &mut App| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_min_size(egui::vec2(1440., 920.));
                app.bible_workspace(ui);
            });
            output.textures_delta.clear();
        };
        app.bible_query = "JOH 3:16-17".to_string();
        app.ui_state.bible_view.options.look.split = true;
        app.ui_state.bible_view.extra.push("one".into());
        paint(&mut app);
        assert_eq!(app.bible_query, "Second book 3:16-17");
        let slides = &app.ui_state.bible_view.slides;
        assert_eq!(slides.len(), 2);
        assert!(slides[0].plain_text().contains("Первый текст"));
        assert!(slides[0].plain_text().contains("Other text"));
        app.bible_translation = "one".into();
        paint(&mut app);
        assert_eq!(app.bible_query, "Первая книга 3:16-17");
        let view = std::mem::take(&mut app.ui_state.bible_view);
        assert_eq!(view.extra, ["two"]);
        assert_eq!(view.slides.len(), 2);
        assert!(view.slides[0].plain_text().starts_with("Первый текст"));
        assert!(view.slides[0].plain_text().contains("Other text"));
        app.save_passage(&view, SaveTarget::Library);
        assert_eq!(app.workspace.presentations.last().unwrap().slides.len(), 2);
        assert!(app.client.snapshot().state.current.is_none());
        app.save_ui_preferences();
        drop(app);
        assert_eq!(open().bible_translation, "one");
    }

    #[test]
    fn spanning_references_roundtrip_at_book_and_chapter_boundaries() {
        assert_eq!(
            parse_span("Бытие 1:31-2:2"),
            Some((("Бытие", 1, 31), ("Бытие", 2, 2)))
        );
        assert_eq!(
            parse_span("1 Иоанна 5:21 – 2 Иоанна 1:1"),
            Some((("1 Иоанна", 5, 21), ("2 Иоанна", 1, 1)))
        );
        assert!(parse_span("Иоанна 3:16-18").is_none());
    }
    #[test]
    fn composing_a_range_preserves_text_and_captions() {
        let values = (1..=6)
            .map(|i| Verse {
                book: "Book".into(),
                chapter: 10,
                verse: i,
                text: format!("{} {i}", "A".repeat(90)),
            })
            .collect::<Vec<_>>();
        let mut options = PassageOptions {
            look: PassageLook {
                reference: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        let workspace = Workspace::default();
        let a = compose_passage(&values, "Translation", &options, &workspace);
        assert!(a.len() > 1 && a.len() < values.len());
        assert_eq!(
            a.iter()
                .map(Slide::plain_text)
                .collect::<Vec<_>>()
                .join(" "),
            values
                .iter()
                .map(|v| v.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        );
        assert!(
            a.iter()
                .all(|s| s.name == "Book 10:1-6" && s.objects.len() == 1)
        );
        options.look.split = true;
        options.look.numbers = true;
        options.look.translation = true;
        options.look.reference = 1;
        let b = compose_passage(&values, "Translation", &options, &workspace);
        assert_eq!(b.len(), 6);
        assert!(b[5].plain_text().starts_with("6 "));
        assert!(b[5].plain_text().contains("Book 10:6  ·  Translation"));
        options.look.reference = 3;
        options.look.translation = false;
        let c = compose_passage(&values, "Translation", &options, &workspace);
        assert_eq!(c[0].objects.len(), 1);
        assert_eq!(c[5].objects.len(), 2);
    }
}
