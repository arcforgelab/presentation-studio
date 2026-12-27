//! Quick, reversible passage selection. The grid works entirely from the local
//! translation index. Only an explicit Take can send a slide to the show process.
use super::*;
use egui::{Rect as Area, StrokeKind, UiBuilder, pos2};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct BibleLink {
    pub edition: String,
    pub reference: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct BiblePreferences {
    pub(super) last: Option<BibleLink>,
    pub(super) read_size: Option<f32>,
    favourites: Vec<BibleLink>,
    history: Vec<BibleLink>,
    pub(super) custom: Vec<(BibleLink, PassageLook)>,
    pub(super) stored: Vec<(String, PassageLook)>,
}
impl BiblePreferences {
    fn remember(&mut self, link: BibleLink) {
        self.history.retain(|entry| entry != &link);
        self.history.insert(0, link);
        self.history.truncate(50);
    }
    fn favourite(&mut self, link: BibleLink) {
        if let Some(i) = self.favourites.iter().position(|entry| entry == &link) {
            self.favourites.remove(i);
        } else {
            self.favourites.push(link);
        }
    }
    pub(crate) fn sanitize(&mut self) {
        self.favourites.truncate(200);
        self.history.truncate(50);
        self.custom.truncate(32);
        self.stored.truncate(16);
        if let Some(size) = &mut self.read_size {
            *size = size.clamp(11., 25.);
        }
    }
}

#[derive(Default)]
pub(super) struct Navigation {
    pub page: usize,
    pub ranges: Vec<Range<usize>>,
    pub missing: usize,
    pub focus_keyword: bool,
    pub select_end: bool,
    pub reveal: bool,
    pub format_open: bool,
    pub role: usize,
    pub marker: bool,
    pub ink: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub marks: Vec<layout::Mark>,
    pub gallery: Vec<Presentation>,
    pub save_name: String,
    chapter: Vec<Verse>,
    labels: Vec<BookLabel>,
    current_book: usize,
    current_chapter: usize,
}
impl Navigation {
    pub fn clear_chapter(&mut self) {
        self.chapter.clear();
        self.labels.clear();
        self.marks.clear();
        self.current_book = 0;
        self.current_chapter = 0;
        self.page = 0;
        self.reveal = true;
        self.marker = false;
        self.select_end = false;
        self.ranges.clear();
    }
}

impl BibleView {
    pub(super) fn local_index(&self) -> Option<usize> {
        let link = self.preferences.last.as_ref()?;
        self.preferences
            .custom
            .iter()
            .position(|(key, _)| key == link)
    }
    pub(super) fn look(&self) -> &PassageLook {
        if let Some(i) = self.local_index() {
            &self.preferences.custom[i].1
        } else {
            &self.options.look
        }
    }
    pub(super) fn look_mut(&mut self) -> &mut PassageLook {
        if let Some(i) = self.local_index() {
            &mut self.preferences.custom[i].1
        } else {
            &mut self.options.look
        }
    }
    pub(super) fn local_style(&mut self, on: bool) {
        if on
            && self.local_index().is_none()
            && let Some(key) = self.preferences.last.clone()
        {
            self.preferences
                .custom
                .push((key, self.options.look.clone()));
        } else if !on && let Some(i) = self.local_index() {
            self.preferences.custom.remove(i);
        }
    }
}

struct BookLabel {
    short: String,
    color: Color32,
}
fn book_label(book: &Book) -> BookLabel {
    // Use source identity, not grid position. A one-book edition of John
    // should still be a Gospel, and unfamiliar books keep their native label.
    let code = book.code.unwrap_or_default();
    let (short, group) = match code {
        "GEN" => ("Быт", 0),
        "EXO" => ("Исх", 0),
        "LEV" => ("Лев", 0),
        "NUM" => ("Чис", 0),
        "DEU" => ("Втор", 0),
        "JOS" => ("Нав", 1),
        "JDG" => ("Суд", 1),
        "RUT" => ("Руф", 1),
        "1SA" => ("1Цар", 1),
        "2SA" => ("2Цар", 1),
        "1KI" => ("3Цар", 1),
        "2KI" => ("4Цар", 1),
        "1CH" => ("1Пар", 1),
        "2CH" => ("2Пар", 1),
        "EZR" => ("Езд", 1),
        "NEH" => ("Неем", 1),
        "EST" => ("Есф", 1),
        "JOB" => ("Иов", 2),
        "PSA" => ("Пс", 2),
        "PRO" => ("Прит", 2),
        "ECC" => ("Еккл", 2),
        "SOL" => ("Песн", 2),
        "ISA" => ("Ис", 3),
        "JER" => ("Иер", 3),
        "LAM" => ("Плач", 3),
        "EZE" => ("Иез", 3),
        "DAN" => ("Дан", 3),
        "HOS" => ("Ос", 3),
        "JOE" => ("Иоил", 3),
        "AMO" => ("Ам", 3),
        "OBA" => ("Авд", 3),
        "JON" => ("Ион", 3),
        "MIC" => ("Мих", 3),
        "NAH" => ("Наум", 3),
        "HAB" => ("Авв", 3),
        "ZEP" => ("Соф", 3),
        "HAG" => ("Агг", 3),
        "ZEC" => ("Зах", 3),
        "MAL" => ("Мал", 3),
        "MAT" => ("Мф", 4),
        "MAR" => ("Мк", 4),
        "LUK" => ("Лк", 4),
        "JOH" => ("Ин", 4),
        "ACT" => ("Деян", 5),
        "ROM" => ("Рим", 6),
        "1CO" => ("1Кор", 6),
        "2CO" => ("2Кор", 6),
        "GAL" => ("Гал", 6),
        "EPH" => ("Еф", 6),
        "PHI" => ("Флп", 6),
        "COL" => ("Кол", 6),
        "1TH" => ("1Фес", 6),
        "2TH" => ("2Фес", 6),
        "1TI" => ("1Тим", 6),
        "2TI" => ("2Тим", 6),
        "TIT" => ("Тит", 6),
        "PHM" => ("Флм", 6),
        "HEB" => ("Евр", 6),
        "JAM" => ("Иак", 6),
        "1PE" => ("1Пет", 6),
        "2PE" => ("2Пет", 6),
        "1JO" => ("1Ин", 6),
        "2JO" => ("2Ин", 6),
        "3JO" => ("3Ин", 6),
        "JUD" => ("Иуд", 6),
        "REV" => ("Откр", 7),
        _ => (book.name.as_str(), 8),
    };
    let [r, g, b] = [
        [127, 79, 42],
        [180, 96, 17],
        [175, 51, 48],
        [136, 57, 127],
        [64, 77, 153],
        [16, 121, 145],
        [19, 118, 84],
        [95, 128, 25],
        [78, 86, 99],
    ][group];
    let short = if !code.is_empty() && book.name.chars().any(|c| ('А'..='я').contains(&c)) {
        short.to_owned()
    } else {
        // Use the edition's alphabet, even when the operator UI is Russian.
        let mut letters = 0;
        book.name
            .chars()
            .filter(|c| !c.is_whitespace())
            .take_while(|c| {
                if c.is_alphabetic() {
                    letters += 1;
                }
                letters <= 3
            })
            .take(6)
            .collect()
    };
    BookLabel {
        short,
        color: Color32::from_rgb(r, g, b),
    }
}

fn grid_labels(index: &[Book]) -> Vec<BookLabel> {
    let mut labels: Vec<_> = index.iter().map(book_label).collect();
    // e.g. Mark and Marsiya, or Filippiliklar and Filimo‘n. Do not
    // silently direct an operator to the first matching three-letter key.
    let mut counts = HashMap::<String, usize>::new();
    for item in &labels {
        *counts.entry(item.short.to_lowercase()).or_default() += 1;
    }
    for (item, book) in labels.iter_mut().zip(index) {
        if counts[&item.short.to_lowercase()] > 1 {
            let mut name = book.name.clone();
            name.retain(|c| !c.is_whitespace());
            item.short = name.chars().take(5).collect();
        }
    }
    labels
}

pub(super) fn resolve_label(index: &[Book], input: &str) -> String {
    let key = input.trim().trim_end_matches('.').to_lowercase();
    if index.iter().any(|b| {
        b.name.to_lowercase() == key || b.code.is_some_and(|c| c.eq_ignore_ascii_case(&key))
    }) {
        return input.to_owned();
    }
    let labels = grid_labels(index);
    let mut matches = index
        .iter()
        .zip(labels)
        .filter(|(_, label)| label.short.to_lowercase() == key)
        .map(|(b, _)| b);
    if let Some(book) = matches.next()
        && matches.next().is_none()
    {
        return book.name.clone();
    }
    input.to_owned()
}

fn area(ui: &mut Ui, id: &str, rect: Area, body: impl FnOnce(&mut Ui)) {
    ui.scope_builder(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            body(ui);
        },
    );
}

fn cell(
    ui: &mut Ui,
    rect: Area,
    label: &str,
    subtitle: Option<&str>,
    color: Color32,
    (selected, active): (bool, bool),
    reveal: bool,
) -> egui::Response {
    let hit = ui.allocate_rect(rect, Sense::click());
    if reveal && active {
        hit.scroll_to_me(Some(Align::Center));
    }
    let info = subtitle.unwrap_or(label);
    hit.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, info));
    if ui.is_rect_visible(rect) {
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let bg = if active {
            color.gamma_multiply(0.43)
        } else if selected {
            color.gamma_multiply(0.68)
        } else if hit.hovered() {
            color.lerp_to_gamma(Color32::WHITE, 0.16)
        } else {
            color
        };
        p.rect_filled(rect, 2., bg);
        if selected || hit.hovered() || hit.has_focus() {
            p.rect_stroke(
                rect,
                2.,
                Stroke::new(
                    if active { 2. } else { 1. },
                    if selected {
                        Color32::from_rgb(255, 224, 163)
                    } else {
                        Color32::WHITE
                    },
                ),
                StrokeKind::Inside,
            );
        }
        let sub = subtitle.filter(|s| *s != label && rect.width() >= 43. && rect.height() >= 35.);
        let mut size = if subtitle.is_some() {
            (rect.height() * 0.48).clamp(12., 23.)
        } else {
            (rect.height() * 0.56).clamp(11., 27.)
        };
        let width = (rect.width() - 5.).max(9.);
        let caption = |name: &str, sz: f32| {
            p.layout_no_wrap(name.into(), FontId::proportional(sz), Color32::WHITE)
        };
        let text = caption(label, size);
        size = (size * width / text.size().x.max(width)).max(10.);
        let center = rect.center();
        p.text(
            center - vec2(0., if sub.is_some() { 5.5 } else { 0. }),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(size),
            Color32::WHITE,
        );
        if let Some(name) = sub {
            let mut job = egui::text::LayoutJob::simple_singleline(
                name.into(),
                FontId::proportional(10.),
                Color32::from_gray(246),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            let galley = p.layout_job(job);
            let pos = Align2::CENTER_BOTTOM
                .anchor_size(rect.center_bottom() - vec2(0., 2.), galley.size())
                .min;
            p.galley(pos, galley, Color32::WHITE);
        }
    }
    if subtitle.is_some() {
        hit.on_hover_text(info)
    } else {
        hit
    }
}

/// Fixed positions across selections. A long psalm scrolls only its number
/// panel. Neither the books nor the other panel move out of the operator's reach.
fn tiles(
    ui: &mut Ui,
    id: &str,
    rect: Area,
    len: usize,
    columns: usize,
    min_h: f32,
    mut draw: impl FnMut(&mut Ui, usize, Area),
) {
    let cols = columns.max(1);
    let rows = len.div_ceil(cols).max(1);
    let height = (rect.height() / rows as f32).clamp(min_h, if len < 14 { 68. } else { 102. });
    area(ui, id, rect, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let origin = ui.cursor().min;
                let step = ui.available_width() / cols as f32;
                ui.set_min_height(rows as f32 * height);
                for i in 0..len {
                    let p = origin + vec2((i % cols) as f32 * step, (i / cols) as f32 * height);
                    let tile = Area::from_min_size(p, vec2(step, height)).shrink(1.);
                    draw(ui, i, tile);
                }
            });
    });
}

enum Browse {
    Book(usize),
    Chapter(usize),
    Verse(u32, bool),
    Step(bool),
    Page(bool),
    All,
    Show,
}
impl App {
    pub(crate) fn can_take_bible(&self) -> bool {
        self.client.connected() && self.passage_ready(&self.ui_state.bible_view)
    }
    pub(crate) fn bible_command(&mut self, forward: Option<bool>) {
        let mut view = std::mem::take(&mut self.ui_state.bible_view);
        self.browse_bible(&mut view, forward.map_or(Browse::Show, Browse::Page));
        self.ui_state.bible_view = view;
    }
    pub(super) fn passage_ready(&self, view: &BibleView) -> bool {
        !view.slides.is_empty()
            && !self.bible_results.is_empty()
            && view.error.is_empty()
            && self.bible_translation == view.indexed
            && self.bible_query == passage_title(&self.bible_results)
    }
    pub(super) fn take_passage(&mut self, view: &mut BibleView) {
        if !self.passage_ready(view) || !self.client.connected() {
            return;
        }
        let Some(s) = view.slides.get(view.nav.page) else {
            return;
        };
        self.client.command(Command::Take {
            presentation_name: passage_title(&self.bible_results),
            slide: s.clone(),
            next: view.slides.get(view.nav.page + 1).cloned(),
        });
        if let Some(link) = view.preferences.last.clone() {
            view.preferences.remember(link);
        }
    }
    pub(super) fn first_bible_verse(&mut self, view: &mut BibleView) {
        if let Some(b) = view.index.first()
            && let Some(ch) = b.chapters.first()
            && let Some(&v) = ch.verses.first()
        {
            let book = b.name.clone();
            self.bible_passage(view, &book, ch.number, v, v);
        }
    }
    fn sync_bible_chapter(&self, view: &mut BibleView) {
        let first = view.nav.ranges.get(view.nav.page).map_or(0, |r| r.start);
        if let Some(v) = self.bible_results.get(first)
            && let Some(b) = view.index.iter().position(|b| b.name == v.book)
            && let Some(c) = view.index[b]
                .chapters
                .iter()
                .position(|ch| ch.number == v.chapter)
        {
            view.nav.current_book = b;
            view.nav.current_chapter = c;
        }
        let Some(book) = view.index.get(view.nav.current_book) else {
            return;
        };
        let Some(ch) = book.chapters.get(view.nav.current_chapter) else {
            return;
        };
        if view
            .nav
            .chapter
            .first()
            .is_none_or(|v| v.book != book.name || v.chapter != ch.number)
        {
            view.nav.chapter.clear();
            if let Some(db) = &self.bible {
                match db.chapter(&view.indexed, &book.name, ch.number) {
                    Ok(chapter) => view.nav.chapter = chapter,
                    Err(e) => view.error = e.to_string(),
                }
            }
            view.nav.reveal = true;
        }
    }
    fn browse_bible(&mut self, view: &mut BibleView, action: Browse) {
        if self.bible_translation != view.indexed {
            return;
        }
        let Some(db) = &self.bible else {
            return;
        };
        match action {
            Browse::Book(i) | Browse::Chapter(i) => {
                let (b, c) = if matches!(action, Browse::Book(_)) {
                    (i, 0)
                } else {
                    (view.nav.current_book, i)
                };
                let Some(book) = view.index.get(b) else {
                    return;
                };
                let Some(ch) = book.chapters.get(c) else {
                    return;
                };
                let Some(&v) = ch.verses.first() else {
                    return;
                };
                let result = db.passage(&view.indexed, &book.name, ch.number, v, v);
                self.set_passage(view, result);
            }
            Browse::Verse(number, range) => {
                let Some(row) = view.nav.chapter.iter().find(|v| v.verse == number) else {
                    return;
                };
                let start = self
                    .bible_results
                    .first()
                    .filter(|v| v.book == row.book && v.chapter == row.chapter);
                if (range || view.nav.select_end)
                    && let Some(start) = start
                {
                    let a = start.verse.min(number);
                    let z = start.verse.max(number);
                    let result = db.passage(&view.indexed, &row.book, row.chapter, a, z);
                    self.set_passage(view, result);
                } else {
                    self.set_passage(view, Ok(vec![row.clone()]));
                }
            }
            Browse::All => self.set_passage(view, Ok(view.nav.chapter.clone())),
            Browse::Step(forward) => {
                let origin = if forward {
                    self.bible_results.last()
                } else {
                    self.bible_results.first()
                };
                if let Some(v) = origin {
                    match db.adjacent(&view.indexed, v, forward) {
                        Ok(Some(adjacent)) => self.set_passage(view, Ok(vec![adjacent])),
                        Ok(None) => {}
                        Err(e) => view.error = e.to_string(),
                    }
                }
            }
            Browse::Page(forward) => {
                if forward && view.nav.page + 1 < view.slides.len() {
                    view.nav.page += 1;
                } else if !forward && view.nav.page > 0 {
                    view.nav.page -= 1;
                } else {
                    self.browse_bible(view, Browse::Step(forward));
                    return;
                }
                view.nav.reveal = true;
            }
            Browse::Show => self.take_passage(view),
        }
    }
    fn open_link(&mut self, view: &mut BibleView, link: BibleLink) {
        self.bible_query = link.reference;
        self.bible_translation = link.edition;
        if self.bible_translation == view.indexed {
            self.read_reference(view);
        } else {
            self.bible_results.clear();
            view.slides.clear();
            view.loaded_options = None;
        }
    }
    fn bible_links(
        &mut self,
        ui: &mut Ui,
        view: &mut BibleView,
        catalog: &[Translation],
        recent: bool,
        compact: bool,
    ) {
        let ru = self.workspace.language == "ru";
        let title = match (recent, ru) {
            (true, true) => "История",
            (false, true) => "Избранное",
            (true, false) => "History",
            _ => "Favourites",
        };
        let icon = if recent { Icon::Timer } else { Icon::Heart };
        let hit = if compact {
            icon.button(ui, title)
        } else {
            ui.button(title)
        };
        let mut open = None;
        egui::Popup::menu(&hit).width(300.).show(|ui| {
            ui.set_width(300.);
            ui.strong(title);
            let list = if recent {
                &mut view.preferences.history
            } else {
                &mut view.preferences.favourites
            };
            if list.is_empty() {
                ui.weak(if ru {
                    if recent {
                        "Ещё ничего не показывали"
                    } else {
                        "Добавьте отрывок сердечком"
                    }
                } else if recent {
                    "Nothing shown yet"
                } else {
                    "Use the heart to add a passage"
                });
            }
            let mut remove = None;
            egui::ScrollArea::vertical()
                .max_height(335.)
                .show(ui, |ui| {
                    for (i, link) in list.iter().enumerate() {
                        let edition = catalog.iter().find(|t| t.id == link.edition);
                        let label = edition.map_or(link.edition.as_str(), |t| t.name.as_str());
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(edition.is_some(), |ui| {
                                let name = format!("{}  ·  {label}", link.reference);
                                if ui
                                    .add_sized([260., 25.], egui::Button::new(&name).truncate())
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    open = Some(link.clone());
                                    ui.close();
                                }
                            });
                            if Icon::Clear
                                .button(
                                    ui,
                                    if ru {
                                        "Убрать из списка"
                                    } else {
                                        "Remove from list"
                                    },
                                )
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                    }
                });
            if let Some(i) = remove {
                list.remove(i);
            }
        });
        if let Some(link) = open {
            self.open_link(view, link);
        }
    }

    pub(super) fn bible_header(
        &mut self,
        root: &mut Ui,
        view: &mut BibleView,
        catalog: &[Translation],
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |en, ru_text| if ru { ru_text } else { en };
        let have = !catalog.is_empty();
        let quick = view.quick_view();
        let width = root.available_width();
        let compact = width < 838.;
        if view.nav.gallery.is_empty() {
            view.nav.gallery = themes::original_layouts(&self.workspace.language);
        }
        egui::Panel::top("passage-header")
            .exact_size(if have && !quick { 66. } else { 34. })
            .frame(egui::Frame::new().fill(Color32::from_gray(41)))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 4.);
                ui.spacing_mut().interact_size.y = 24.;
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(77);
                ui.visuals_mut().extreme_bg_color = Color32::from_gray(28);
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.add_space(2.);
                    if have {
                        let input =
                            ((width - if compact { 332. } else { 418. }) / 2.).clamp(92., 282.);
                        self.bible_reference_field(ui, view, input);
                        if width >= 516. {
                            self.bible_keyword_field(ui, view, input);
                        }
                        if width >= 575. {
                            self.bible_links(ui, view, catalog, false, compact);
                            self.bible_links(ui, view, catalog, true, compact);
                        }
                    } else {
                        ui.strong(tr("Bible library", "Библиотека переводов"));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(3.);
                        let button =
                            ui.add_sized([86., 24.], egui::Button::new(tr("Options", "Параметры")));
                        let x = (button.rect.right() - 593.)
                            .clamp(1., (ui.ctx().content_rect().right() - 597.).max(1.));
                        egui::Popup::from_toggle_button_response(&button)
                            .align(RectAlign::BOTTOM_START)
                            .anchor(pos2(x, button.rect.bottom()))
                            .align_alternatives(&[])
                            .frame(
                                egui::Frame::new()
                                    .inner_margin(3)
                                    .stroke(Stroke::new(1., Color32::from_gray(38)))
                                    .fill(HEADER)
                                    .shadow(ui.visuals().popup_shadow),
                            )
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .width(590.)
                            .show(|ui| self.bible_options(ui, view, catalog));
                        if have {
                            if ui
                                .selectable_label(!quick, tr("Slides", "Слайды"))
                                .clicked()
                            {
                                view.options.quick = false;
                                view.nav.format_open = false;
                                view.nav.marker = false;
                            }
                            if ui.selectable_label(quick, tr("Books", "Книги")).clicked() {
                                view.options.quick = true;
                                view.nav.format_open = false;
                                view.nav.marker = false;
                                if self.bible_results.is_empty() && self.bible_query.is_empty() {
                                    self.first_bible_verse(view);
                                }
                                view.nav.reveal = true;
                            }
                        }
                    });
                });
                if have && !quick {
                    ui.horizontal(|ui| {
                        ui.add_space(2.);
                        self.edition_picker(ui, view, catalog, (width * 0.38).clamp(140., 385.));
                        if ui.button(tr("Format…", "Оформление…")).clicked() {
                            view.nav.format_open = true;
                        }
                        if width > 620. {
                            ui.checkbox(
                                &mut view.look_mut().split,
                                tr("Break on verses", "Разбивать по стихам"),
                            );
                        }
                        if width > 880. {
                            ui.checkbox(
                                &mut view.look_mut().numbers,
                                tr("Verse numbers", "Номера стихов"),
                            );
                        }
                    });
                }
            });
    }
    fn edition_picker(
        &mut self,
        ui: &mut Ui,
        view: &mut BibleView,
        catalog: &[Translation],
        width: f32,
    ) {
        let ru = self.workspace.language == "ru";
        let current = catalog
            .iter()
            .find(|t| t.id == self.bible_translation)
            .map_or("", |t| t.name.as_str());
        egui::ComboBox::from_id_salt("edition")
            .width(width.max(72.))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for t in catalog {
                    ui.selectable_value(&mut self.bible_translation, t.id.clone(), &t.name);
                }
            });
        let plus = ui
            .add(egui::Button::new(Icon::Plus.text(16.)).selected(!view.extra.is_empty()))
            .on_hover_text(if ru {
                "Параллельные переводы"
            } else {
                "Parallel translations"
            });
        egui::Popup::menu(&plus)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.strong(if ru {
                    "Параллельные переводы"
                } else {
                    "Parallel translations"
                });
                for t in catalog.iter().filter(|t| t.id != self.bible_translation) {
                    let mut on = view.extra.contains(&t.id);
                    if ui.checkbox(&mut on, &t.name).changed() {
                        if on {
                            view.extra.push(t.id.clone())
                        } else {
                            view.extra.retain(|k| k != &t.id);
                        }
                        view.loaded_options = None;
                        view.nav.page = 0;
                    }
                }
                ui.separator();
                if ui
                    .button(if ru {
                        "Импортировать перевод…"
                    } else {
                        "Import translation…"
                    })
                    .clicked()
                {
                    self.import_bible_translation();
                    ui.close();
                }
                ui.weak(if self.bible_translation == SYNODAL_ID {
                    "Russian Synodal Bible  ·  eBible.org  ·  Public Domain"
                } else if ru {
                    "Права указаны в источнике перевода."
                } else {
                    "See the translation source for rights."
                });
            });
    }
    pub(super) fn bible_empty(&mut self, ui: &mut Ui) {
        ui.add_space((ui.available_height() * 0.32).max(8.));
        ui.vertical_centered(|ui| {
            ui.heading(self.tr("Choose a Bible translation", "Выберите перевод Библии"));
            ui.add_space(12.);
            ui.add_enabled_ui(
                self.bible_import.is_none() && self.storage_error.is_none() && self.bible.is_some(),
                |ui| {
                    if ui
                        .button(self.tr(
                            "Install Russian Synodal Bible offline",
                            "Установить Синодальный перевод",
                        ))
                        .clicked()
                    {
                        self.install_synodal();
                    }
                    if ui
                        .button(self.tr("Import translation…", "Импортировать перевод…"))
                        .clicked()
                    {
                        self.import_bible_translation();
                    }
                },
            );
            ui.weak("eBible.org  ·  Public Domain");
        });
    }
    fn scripture_grids(&self, ui: &mut Ui, view: &mut BibleView) -> Option<Browse> {
        let ru = self.workspace.language == "ru";
        if view.nav.labels.len() != view.index.len() {
            view.nav.labels = grid_labels(&view.index);
        }
        let nav = &view.nav;
        let book = view.index.get(nav.current_book)?;
        let chapter = book.chapters.get(nav.current_chapter)?;
        let mut action = None;
        let bounds = ui.available_rect_before_wrap();
        let columns = if bounds.width() >= 415. {
            11
        } else {
            (bounds.width() / 39.).floor().max(1.) as usize
        };
        let rows = view.index.len().div_ceil(columns);
        let h = (bounds.height() * 0.48).min(56. * rows as f32).max(34.);
        let mut books = bounds;
        books.set_height(h);
        tiles(
            ui,
            "scripture-books",
            books,
            view.index.len(),
            columns,
            29.,
            |ui, i, rect| {
                let b = &view.index[i];
                let item = &nav.labels[i];
                let active = nav.current_book == i;
                let len = item.short.chars().count();
                let shortened;
                let label = if len > 5 {
                    shortened = item.short.chars().take(4).collect::<String>();
                    shortened.as_str()
                } else {
                    &item.short
                };
                let hit = cell(
                    ui,
                    rect,
                    label,
                    Some(&b.name),
                    item.color,
                    (active, active),
                    nav.reveal,
                );
                if hit.clicked() {
                    action = Some(Browse::Book(i));
                }
            },
        );
        let mid = bounds.center().x;
        let mut chapters = Area::from_min_max(
            pos2(bounds.left(), books.bottom() + 4.),
            pos2(mid - 4., bounds.bottom()),
        );
        let mut verses = Area::from_min_max(pos2(mid + 4., chapters.top()), bounds.max);
        let color = book_label(book).color;
        let title_height = 28.;
        let mut ch_label = chapters;
        ch_label.set_height(title_height);
        let mut v_label = verses;
        v_label.set_height(title_height);
        area(ui, "chapter-head", ch_label, |ui| {
            ui.horizontal_centered(|ui| {
                ui.strong(if ru { "Главы" } else { "Chapters" });
                ui.weak(book.chapters.len().to_string());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(if ru {
                            "Вся глава"
                        } else {
                            "Entire chapter"
                        })
                        .clicked()
                    {
                        action = Some(Browse::All);
                    }
                });
            });
        });
        let mut end = view.nav.select_end;
        area(ui, "verse-head", v_label, |ui| {
            ui.horizontal_centered(|ui| {
                ui.strong(if ru { "Стихи" } else { "Verses" });
                ui.weak(chapter.verses.len().to_string());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = match (ru, end) {
                        (true, true) => "До стиха…",
                        (true, false) => "Диапазон",
                        (false, true) => "Through…",
                        _ => "Range",
                    };
                    ui.toggle_value(&mut end, label).on_hover_text(if ru {
                        "Выберите последний стих или нажмите Shift и номер стиха"
                    } else {
                        "Pick an end verse or Shift-click a verse"
                    });
                });
            });
        });
        chapters.min.y += title_height;
        verses.min.y += title_height;
        let grid_cols = |len: usize, width: f32| {
            let max = (width / if len >= 100 { 30. } else { 26. }).floor().max(1.) as usize;
            // Keep adjacent cell hit targets aligned even for very short books.
            (((len as f32 * 1.5).sqrt().round() as usize).clamp(5, 14)).min(max)
        };
        tiles(
            ui,
            "scripture-chapters",
            chapters,
            book.chapters.len(),
            grid_cols(book.chapters.len(), chapters.width()),
            26.,
            |ui, i, rect| {
                let is_current = nav.current_chapter == i;
                let n = book.chapters[i].number;
                if cell(
                    ui,
                    rect,
                    &n.to_string(),
                    None,
                    color,
                    (is_current, is_current),
                    nav.reveal,
                )
                .clicked()
                {
                    action = Some(Browse::Chapter(i));
                }
            },
        );
        let rows = selected_rows(&self.bible_results, nav, &book.name, chapter.number);
        let vcolor = color.lerp_to_gamma(Color32::WHITE, 0.12);
        tiles(
            ui,
            "scripture-verses",
            verses,
            chapter.verses.len(),
            grid_cols(chapter.verses.len(), verses.width()),
            26.,
            |ui, i, rect| {
                let n = chapter.verses[i];
                let (selected, active) = rows.get(&n).copied().unwrap_or_default();
                let hit = cell(
                    ui,
                    rect,
                    &n.to_string(),
                    None,
                    vcolor,
                    (selected, active),
                    nav.reveal,
                );
                if hit.clicked() {
                    action = Some(Browse::Verse(n, ui.input(|i| i.modifiers.shift)));
                }
            },
        );
        view.nav.select_end = end;
        action
    }
    fn chapter_pane(
        &mut self,
        ui: &mut Ui,
        view: &mut BibleView,
        catalog: &[Translation],
    ) -> Option<Browse> {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut action = None;
        let ready = self.passage_ready(view);
        let bounds = ui.available_rect_before_wrap();
        let width = bounds.width();
        ui.painter().rect_filled(bounds, 3., Color32::from_gray(44));
        let mut head = bounds.shrink(5.);
        head.set_height(60.);
        area(ui, "edition-panel", head, |ui| {
            ui.spacing_mut().item_spacing = vec2(4., 3.);
            ui.spacing_mut().interact_size.y = 24.;
            ui.horizontal(|ui| {
                self.edition_picker(ui, view, catalog, head.width() - 37.);
            });
            ui.horizontal(|ui| {
                if let Some(v) = view.nav.chapter.first() {
                    let title = format!("{} {}", v.book, v.chapter);
                    ui.add_sized(
                        [head.width() - 64., 26.],
                        egui::Label::new(RichText::new(&title).size(17.).strong()).truncate(),
                    )
                    .on_hover_text(title);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let Some(key) = view.preferences.last.clone() else {
                        return;
                    };
                    let fav = view.preferences.favourites.contains(&key);
                    let ink = if fav {
                        Color32::from_rgb(255, 134, 148)
                    } else {
                        Color32::WHITE
                    };
                    let label = if fav {
                        tr("Remove from favourites", "Убрать из избранного")
                    } else {
                        tr("Add to favourites", "Добавить в избранное")
                    };
                    if ui
                        .add_enabled(
                            ready && (fav || view.preferences.favourites.len() < 200),
                            egui::Button::new(Icon::Heart.text(18.).color(ink)).selected(fav),
                        )
                        .on_hover_text(label)
                        .clicked()
                    {
                        view.preferences.favourite(key);
                    }
                    let marker = ui
                        .add(egui::Button::new(Icon::Edit.text(17.)).selected(view.nav.marker))
                        .on_hover_text(tr(
                            "Highlight words in the chapter",
                            "Выделить слова в тексте главы",
                        ));
                    if marker.clicked() {
                        view.nav.marker = !view.nav.marker;
                    }
                });
            });
        });
        let mut top = head.bottom() + 2.;
        if view.nav.marker {
            let line = Area::from_min_size(pos2(bounds.left() + 4., top), vec2(width - 8., 27.));
            area(ui, "word-marker", line, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().interact_size = vec2(25., 21.);
                    ui.label(tr("Highlight", "Маркер"));
                    ui.color_edit_button_srgba_unmultiplied(
                        view.nav.ink.get_or_insert([255, 214, 100, 255]),
                    );
                    ui.toggle_value(&mut view.nav.bold, RichText::new("B").strong());
                    ui.toggle_value(&mut view.nav.italic, RichText::new("I").italics());
                    if ui
                        .small_button(tr("Clear", "Снять"))
                        .on_hover_text(tr(
                            "Remove highlights from this chapter",
                            "Снять выделение со всей главы",
                        ))
                        .clicked()
                    {
                        view.nav.marks.retain(|m| {
                            !view
                                .nav
                                .chapter
                                .iter()
                                .any(|v| v.reference() == m.reference)
                        });
                        view.loaded_options = None;
                    }
                });
            });
            top += 29.;
        }
        if view.nav.missing != 0 {
            let line = Area::from_min_size(pos2(bounds.left() + 4., top), vec2(width - 8., 22.));
            area(ui, "missing-verse", line, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} · {}",
                            tr("Missing in parallel text", "Пропуски в переводе"),
                            view.nav.missing
                        ))
                        .color(Color32::LIGHT_YELLOW),
                    )
                    .truncate(),
                );
            });
            top += 23.;
        }
        let footer_h = if view.nav.format_open {
            38.
        } else {
            (width * 0.30).clamp(96., 150.)
        };
        let footer =
            Area::from_min_max(pos2(bounds.left(), bounds.bottom() - footer_h), bounds.max);
        let reading = Area::from_min_max(
            pos2(bounds.left(), top),
            pos2(bounds.right(), footer.top() - 2.),
        );
        ui.painter()
            .rect_filled(reading, 0., Color32::from_gray(33));
        if let Some(first) = view.nav.chapter.first() {
            let selected =
                selected_rows(&self.bible_results, &view.nav, &first.book, first.chapter);
            let mut mark = None;
            area(ui, "chapter-reading", reading, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                egui::ScrollArea::vertical()
                    .id_salt("bible-rows")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut revealed = false;
                        for row in &view.nav.chapter {
                            let active = selected.get(&row.verse).copied().unwrap_or_default();
                            let size = view
                                .preferences
                                .read_size
                                .unwrap_or((width * 0.04).clamp(13., 17.));
                            let (resp, picked) = verse_row(ui, row, &view.nav, active, size);
                            if active.1 && view.nav.reveal && !revealed {
                                resp.scroll_to_me(Some(Align::Center));
                                revealed = true;
                            }
                            if let Some(range) = picked {
                                mark = Some((row.reference(), range));
                            } else if resp.clicked() && !view.nav.marker {
                                action =
                                    Some(Browse::Verse(row.verse, ui.input(|i| i.modifiers.shift)));
                            }
                        }
                    });
            });
            if let Some((reference, range)) = mark {
                let nav = &mut view.nav;
                if let Some(i) = nav
                    .marks
                    .iter()
                    .position(|m| m.reference == reference && m.range == range)
                {
                    nav.marks.remove(i);
                } else {
                    nav.marks.push(layout::Mark {
                        reference,
                        range,
                        color: nav.ink.unwrap_or([255, 214, 100, 255]),
                        bold: nav.bold,
                        italic: nav.italic,
                    });
                }
                view.loaded_options = None;
            }
        }
        area(ui, "passage-actions", footer.shrink(4.), |ui| {
            let snapshot = self.client.snapshot();
            let sent = view.slides.get(view.nav.page).is_some_and(|page| {
                snapshot
                    .state
                    .current
                    .as_ref()
                    .is_some_and(|s| s.id == page.id)
            });
            if !view.nav.format_open {
                let buttons = (width * 0.43).clamp(116., 165.);
                let offset = ui.cursor().min;
                let h = ui.available_height();
                let preview = Area::from_min_size(offset, vec2(width - buttons - 16., h));
                let image = presenter_render::fit_rect(preview, 1920., 1080.);
                let hit = ui
                    .interact(image, ui.id().with("passage-preview"), Sense::click())
                    .on_hover_text(tr(
                        "Open formatting and preview",
                        "Открыть оформление и предпросмотр",
                    ));
                ui.painter().rect_filled(image, 2., Color32::BLACK);
                if let Some(s) = view.slides.get(view.nav.page) {
                    paint_thumbnail(&mut self.renderer, ui, image, s, &Default::default());
                }
                if hit.clicked() {
                    view.nav.format_open = true;
                }
                if sent || hit.hovered() {
                    ui.painter().rect_stroke(
                        image,
                        2.,
                        Stroke::new(2., if sent { ORANGE } else { BLUE }),
                        StrokeKind::Inside,
                    );
                }
                let controls =
                    Area::from_min_size(pos2(preview.right() + 7., offset.y), vec2(buttons, h));
                area(ui, "quick-take", controls, |ui| {
                    ui.spacing_mut().item_spacing = vec2(1., 4.);
                    ui.spacing_mut().interact_size.y = 24.;
                    ui.add_space(((h - 86.) / 2.).max(0.));
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized([25., 22.], egui::Button::new("‹"))
                            .on_hover_text(tr(
                                "Previous slide or verse",
                                "Предыдущий слайд или стих",
                            ))
                            .clicked()
                        {
                            action = Some(Browse::Page(false));
                        }
                        let label = if view.slides.len() > 1 {
                            format!("{} / {}", view.nav.page + 1, view.slides.len())
                        } else {
                            self.bible_results.first().map_or_else(
                                || "—".into(),
                                |v| format!("{}:{}", v.chapter, v.verse),
                            )
                        };
                        ui.add_sized([buttons - 56., 22.], egui::Label::new(&label).truncate())
                            .on_hover_text(&self.bible_query);
                        if ui
                            .add_sized([25., 22.], egui::Button::new("›"))
                            .on_hover_text(tr("Next slide or verse", "Следующий слайд или стих"))
                            .clicked()
                        {
                            action = Some(Browse::Page(true));
                        }
                    });
                    if ui
                        .add_sized(
                            [buttons, 25.],
                            egui::Button::new(tr("Format…", "Оформление…")),
                        )
                        .clicked()
                    {
                        view.nav.format_open = true;
                    }
                    if ui
                        .add_enabled(
                            ready && snapshot.connected && view.indexed == self.bible_translation,
                            egui::Button::new(
                                RichText::new(tr("Show", "Показать"))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .min_size(vec2(buttons, 27.))
                            .fill(BLUE),
                        )
                        .on_hover_text(tr(
                            "Show the prepared slide",
                            "Вывести подготовленный слайд в зал",
                        ))
                        .clicked()
                    {
                        action = Some(Browse::Show);
                    }
                });
            } else {
                ui.horizontal_centered(|ui| {
                    if ui.button(tr("Back to books", "К выбору книг")).clicked() {
                        view.nav.format_open = false;
                        view.nav.reveal = true;
                    }
                    if width > 285. {
                        ui.weak(tr("Preview only", "Предпросмотр"));
                    }
                });
            }
        });
        action
    }
    pub(super) fn bible_browser(
        &mut self,
        ui: &mut Ui,
        view: &mut BibleView,
        catalog: &[Translation],
    ) {
        let bounds = ui.available_rect_before_wrap();
        if bounds.width() < 350. || bounds.height() < 190. {
            return;
        }
        self.sync_bible_chapter(view);
        let left = (bounds.width() * 0.327)
            .clamp(250., 545.)
            .min(bounds.width() * 0.48);
        let chapter = Area::from_min_size(bounds.min, vec2(left, bounds.height()));
        let right = Area::from_min_max(pos2(chapter.right() + 8., bounds.top()), bounds.max);
        let mut pending = None;
        let format = view.nav.format_open;
        area(ui, "chapter-panel", chapter, |ui| {
            pending = self.chapter_pane(ui, view, catalog);
        });
        if self.bible_translation != view.indexed {
            ui.ctx().request_repaint();
            return;
        }
        area(ui, "passage-main", right, |ui| {
            if format {
                self.format_passage(ui, view, catalog);
            } else if let Some(action) = self.scripture_grids(ui, view) {
                pending = Some(action);
            }
        });
        view.nav.reveal = false;
        if !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
            && !self.show_theme_picker
            && !self.operator_dialog_open()
            && !self.operator_menu_dialog_open(ui.ctx())
        {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                pending = Some(Browse::Page(false));
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
                pending = Some(Browse::Page(true));
            }
        }
        if let Some(action) = pending {
            self.browse_bible(view, action);
            ui.ctx().request_repaint();
        }
    }
}
fn selected_rows(
    verses: &[Verse],
    nav: &Navigation,
    book: &str,
    chapter: u32,
) -> HashMap<u32, (bool, bool)> {
    let active = nav.ranges.get(nav.page);
    verses
        .iter()
        .enumerate()
        .filter(|(_, v)| v.book == book && v.chapter == chapter)
        .map(|(i, v)| {
            (
                v.verse,
                (true, active.is_some_and(|range| range.contains(&i))),
            )
        })
        .collect()
}

fn word_at(text: &str, cursor: usize) -> Option<Range<usize>> {
    let at = text
        .char_indices()
        .nth(cursor)
        .map_or(text.len(), |(n, _)| n);
    let first = text[..at]
        .rfind(char::is_whitespace)
        .map_or(0, |i| i + text[i..].chars().next().unwrap().len_utf8());
    let end = text[at..]
        .find(char::is_whitespace)
        .map_or(text.len(), |i| i + at);
    (first < end).then_some(first..end)
}

fn verse_row(
    ui: &mut Ui,
    row: &Verse,
    nav: &Navigation,
    (selected, active): (bool, bool),
    size: f32,
) -> (egui::Response, Option<Range<usize>>) {
    let inset = if row.verse > 99 { 38. } else { 29. };
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat {
        font_id: FontId::proportional(size),
        color: if selected {
            Color32::WHITE
        } else {
            Color32::from_gray(224)
        },
        ..Default::default()
    };
    let reference = row.reference();
    let mut marks = nav
        .marks
        .iter()
        .filter(|m| m.reference == reference)
        .collect::<Vec<_>>();
    marks.sort_by_key(|m| m.range.start);
    let mut start = 0;
    for m in marks {
        if m.range.start >= start
            && let Some(word) = row.text.get(m.range.clone())
        {
            job.append(&row.text[start..m.range.start], 0., format.clone());
            job.append(
                word,
                0.,
                egui::TextFormat {
                    color: Color32::from_rgb(m.color[0], m.color[1], m.color[2]),
                    underline: Stroke::new(1., Color32::LIGHT_GRAY),
                    italics: m.italic,
                    ..format.clone()
                },
            );
            start = m.range.end;
        }
    }
    job.append(&row.text[start..], 0., format);
    job.wrap.max_width = (ui.available_width() - inset - 14.).max(24.);
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + 15.),
        Sense::click(),
    );
    let pos = rect.min + vec2(inset, 7.);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if active {
            Color32::from_rgb(35, 88, 151)
        } else if selected {
            Color32::from_rgb(43, 66, 95)
        } else if response.hovered() {
            HEADER
        } else {
            Color32::from_gray(33)
        };
        p.rect_filled(rect, 0., bg);
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1., LINE));
        p.text(
            pos2(pos.x - 6., pos.y),
            Align2::RIGHT_TOP,
            row.verse.to_string(),
            FontId::proportional(size),
            if selected {
                Color32::WHITE
            } else {
                Color32::from_rgb(137, 189, 247)
            },
        );
        p.galley(pos, galley.clone(), Color32::WHITE);
    }
    let range = if nav.marker
        && response.clicked()
        && let Some(point) = response.interact_pointer_pos()
        && point.x >= pos.x
    {
        word_at(&row.text, galley.cursor_from_pos(point - pos).index.into())
    } else {
        None
    };
    (response, range)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn open(ctx: &egui::Context, dir: &Path) -> App {
        let mut app = App::open(ctx, dir.to_owned(), 0, false, None, false, false);
        app.workspace.language = "ru".into();
        app.show_bible = true;
        app
    }
    fn paint(ctx: &egui::Context, app: &mut App, width: f32) {
        let mut frame = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Area::from_min_size(egui::Pos2::ZERO, vec2(width, 610.))),
                ..Default::default()
            },
            |ui| app.bible_workspace(ui),
        );
        frame.textures_delta.clear();
    }
    #[test]
    fn browse_range_local_style_marks_history_and_restore_never_take() {
        let root = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = open(&ctx, root.path());
        app.bible.as_ref().unwrap().install_synodal().unwrap();
        paint(&ctx, &mut app, 896.);
        let mut v = std::mem::take(&mut app.ui_state.bible_view);
        assert_eq!(v.index.len(), 66);
        assert_eq!(v.nav.chapter.len(), 31);
        assert_eq!(app.bible_query, "Бытие 1:1");
        assert_eq!(v.index[42].code, Some("JOH"));
        let cat = v.catalog.clone().unwrap();
        app.browse_bible(&mut v, Browse::Book(42));
        app.sync_bible_chapter(&mut v);
        app.browse_bible(&mut v, Browse::Chapter(2));
        app.sync_bible_chapter(&mut v);
        app.browse_bible(&mut v, Browse::Verse(18, false));
        v.nav.select_end = true;
        app.browse_bible(&mut v, Browse::Verse(16, false));
        assert_eq!(app.bible_query, "От Иоанна 3:16-18");
        assert_eq!(app.bible_results.len(), 3);
        let saved = v.preferences.last.clone().unwrap();
        v.preferences.favourite(saved.clone());
        v.local_style(true);
        v.look_mut().numbers = true;
        v.look_mut().split = true;
        v.look_mut().preset = layout::Preset::Midnight;
        v.look_mut().translation = true;
        v.look_mut().separate_translation = true;
        let word = word_at(&app.bible_results[0].text, 5).unwrap();
        let expected = &app.bible_results[0].text[word.clone()];
        assert_eq!(expected, "так");
        v.nav.marks.push(layout::Mark {
            reference: app.bible_results[0].reference(),
            range: word,
            color: [1, 2, 3, 255],
            bold: true,
            italic: false,
        });
        app.prepare_passage(&mut v, &cat);
        assert_eq!(v.slides.len(), 3);
        let s = &v.slides[0];
        assert_eq!(s.objects.len(), 3);
        let body = layout::text_of(&s.objects[0]);
        let mark = body
            .spans
            .iter()
            .find(|s| s.color == Some([1, 2, 3, 255]))
            .unwrap();
        assert_eq!(&body.text[mark.start..mark.end], "так");
        assert_eq!(mark.bold, Some(true));
        assert!(body.text.starts_with("16 Ибо"));
        assert!(layout::text_of(&s.objects[1]).text.ends_with("3:16-18"));
        assert_eq!(layout::text_of(&s.objects[2]).text, SYNODAL_NAME);
        app.save_passage(&v, SaveTarget::Library);
        let exported = &app.workspace.presentations.last().unwrap().slides[0];
        assert_eq!(exported.plain_text(), s.plain_text());
        assert_ne!(exported.id, s.id);
        assert_eq!(layout::text_of(&exported.objects[0]).spans, body.spans);
        app.workspace.validate().unwrap();
        app.browse_bible(&mut v, Browse::Step(true));
        assert_eq!(app.bible_query, "От Иоанна 3:19");
        assert!(!v.look().split);
        assert!(!v.look().translation);
        assert!(!v.look().numbers);
        app.open_link(&mut v, saved.clone());
        assert!(v.look().split);
        assert!(v.preferences.history.is_empty());
        v.preferences.remember(saved.clone());
        v.preferences.remember(saved.clone());
        app.ui_state.bible_view = v;
        app.save_ui_preferences();
        drop(app);
        let mut app = open(&ctx, root.path());
        paint(&ctx, &mut app, 1380.);
        let v = &app.ui_state.bible_view;
        assert_eq!(app.bible_query, saved.reference);
        assert_eq!(
            v.preferences.favourites.as_slice(),
            std::slice::from_ref(&saved)
        );
        assert_eq!(v.preferences.history, [saved]);
        assert!(v.look().split && v.look().numbers);
        assert_eq!(v.slides.len(), 3);
        assert!(app.client.snapshot().state.current.is_none());
    }
    #[test]
    fn legacy_layout_and_hyphenated_book_names_remain_usable() {
        let options:PassageOptions=serde_json::from_str(r#"{"numbers":true,"reference":3,"verse_layout":"old","reference_layout":"old-caption","tile":188.0}"#).unwrap();
        assert!(options.quick && options.look.numbers);
        assert_eq!(options.look.reference, 3);
        assert_eq!(options.look.verse_layout.as_deref(), Some("old"));
        assert_eq!(
            options.look.reference_layout.as_deref(),
            Some("old-caption")
        );
        assert_eq!(
            parse_span("1-е Петра 1:25-2:2"),
            Some((("1-е Петра", 1, 25), ("1-е Петра", 2, 2)))
        );
    }
    #[test]
    #[ignore = "optional user-supplied RVBible files, never bundled"]
    fn real_rvbible_import_and_parallel_ui() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&ctx, dir.path());
        let paths =
            std::env::var_os("STUDIO_BIBLE_FILES").expect("pass local paths in STUDIO_BIBLE_FILES");
        app.queue_translations(std::env::split_paths(&paths));
        let begin = Instant::now();
        while app.bible_import.is_some() {
            app.poll_translation_import(&ctx);
            assert!(begin.elapsed() < Duration::from_secs(90));
            std::thread::sleep(Duration::from_millis(10));
        }
        let cat = app.bible.as_ref().unwrap().translations().unwrap();
        assert_eq!(cat.len(), 3);
        for (id, count) in [("NRT", 31163), ("RST+", 31162), ("UZLB16", 30775)] {
            assert_eq!(cat.iter().find(|t| t.id == id).unwrap().verse_count, count);
            app.bible_translation = id.into();
            app.bible_query = "Ин 3:16-18".into();
            paint(&ctx, &mut app, 911.);
            let index = &app.ui_state.bible_view.index;
            assert_eq!(index.len(), 66);
            assert!(index.iter().all(|b| b.code.is_some()));
            let labels = grid_labels(index);
            for (b, l) in index.iter().zip(&labels) {
                let resolve = resolve_label(index, &l.short);
                let first = &b.chapters[0];
                let actual = app
                    .bible
                    .as_ref()
                    .unwrap()
                    .chapter(id, &resolve, first.number)
                    .unwrap();
                assert_eq!(
                    actual.first().map(|v| &v.book),
                    Some(&b.name),
                    "{} {} {}",
                    id,
                    b.name,
                    l.short
                );
            }
            assert_eq!(app.bible_results.len(), 3);
            assert!(app.bible_query.ends_with("3:16-18"));
            let db = app.bible.as_ref().unwrap();
            for b in index {
                for ch in &b.chapters {
                    let values = db.chapter(id, &b.name, ch.number).unwrap();
                    assert_eq!(
                        values.iter().map(|r| r.verse).collect::<Vec<_>>(),
                        ch.verses
                    );
                }
            }
            println!("{id} - all 66 labels and all chapters verified");
        }
        let mut view = std::mem::take(&mut app.ui_state.bible_view);
        for q in ["Yuh 3:16", "Yuhanno3:16", "Ин 3:16", "John 3:16"] {
            app.bible_query = q.into();
            app.read_reference(&mut view);
            assert_eq!(app.bible_query, "Yuhanno 3:16");
        }
        for ap in ["‘", "’", "'", "ʻ", "ʼ"] {
            let db = app.bible.as_ref().unwrap();
            assert!(
                !db.passage("UZLB16", &format!("Qo{ap}shiq"), 1, 1, 1)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                db.search("UZLB16", &format!("O{ap}g{ap}lini"), 1000)
                    .unwrap()
                    .contains(&app.bible_results[0])
            );
        }
        view.extra = vec!["RST+".into(), "NRT".into()];
        app.prepare_passage(&mut view, &cat);
        assert_eq!(view.slides.len(), 1);
        let slide = &view.slides[0];
        let mut prior = 0.;
        for (index, id) in ["UZLB16", "RST+", "NRT"].iter().enumerate() {
            let expect = app
                .bible
                .as_ref()
                .unwrap()
                .passage(id, "JOH", 3, 16, 16)
                .unwrap();
            let block = &slide.objects[index];
            assert!(block.rect.x >= prior);
            prior = block.rect.x + block.rect.width;
            let body = layout::text_of(block);
            assert_eq!(body.text, expect[0].text);
            let metrics =
                app.renderer
                    .measure_fitted_text(body, block.rect.width, block.rect.height);
            assert!(metrics.font_scale > 0.9, "{} {}", id, metrics.font_scale);
            assert!(metrics.line_ranges.len() > 2);
        }
        app.save_passage(&view, SaveTarget::Library);
        app.workspace.validate().unwrap();
        app.bible_query = "Ibtido 1:18".into();
        app.read_reference(&mut view);
        assert!(view.slides.is_empty() && !view.error.is_empty());
        assert!(!app.passage_ready(&view));
        assert!(app.client.snapshot().state.current.is_none());
        drop(app);
        let reopened = open(&ctx, dir.path());
        assert_eq!(
            reopened
                .bible
                .as_ref()
                .unwrap()
                .translations()
                .unwrap()
                .len(),
            3
        );
    }
}
