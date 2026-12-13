use super::*;
use egui::Color32;
#[path = "tools_automation.rs"]
mod automation;

impl App {
    pub(crate) fn bible_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_bible {
            return;
        }
        let mut open = true;
        let title = self.tr("Bibles", "Библия").to_owned();
        egui::Window::new(title)
            .open(&mut open)
            .default_size([760.0, 640.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            self.bible_import.is_none() && self.storage_error.is_none(),
                            egui::Button::new(
                                self.tr("Import local translation…", "Импортировать перевод…"),
                            ),
                        )
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("OSIS / Zefania / JSON", &["xml", "json"])
                            .pick_file()
                    {
                        let directory = self.data_dir.join("bibles");
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.bible_import = Some(rx);
                        std::thread::spawn(move || {
                            let result = presenter_bible::BibleLibrary::open(&directory)
                                .and_then(|library| library.import_file(&path))
                                .map_err(|e| e.to_string());
                            let _ = tx.send(result);
                        });
                    }
                    if self.bible_import.is_some() {
                        ui.spinner();
                    }
                });
                let translations = match &self.bible {
                    Some(library) => library.translations().unwrap_or_default(),
                    None => {
                        ui.label(self.tr(
                            "Bible storage is unavailable.",
                            "Хранилище переводов недоступно.",
                        ));
                        return;
                    }
                };
                if translations.is_empty() {
                    ui.add_space(20.0);
                    ui.label(self.tr(
                        "Import an OSIS, Zefania XML or JSON translation to search offline.",
                        "Импортируйте перевод OSIS, Zefania XML или JSON для автономного поиска.",
                    ));
                    ui.small(self.tr(
                        "No paid translations are bundled.",
                        "Платные переводы в комплект не включены.",
                    ));
                    return;
                }
                if self.bible_translation.is_empty() {
                    self.bible_translation = translations[0].id.clone();
                }
                let translation_name = translations
                    .iter()
                    .find(|t| t.id == self.bible_translation)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let previous_translation = self.bible_translation.clone();
                egui::ComboBox::from_id_salt("bible_translation")
                    .selected_text(&translation_name)
                    .show_ui(ui, |ui| {
                        for t in &translations {
                            ui.selectable_value(
                                &mut self.bible_translation,
                                t.id.clone(),
                                format!("{} · {}", t.name, t.verse_count),
                            );
                        }
                    });
                if self.bible_translation != previous_translation {
                    self.bible_results.clear();
                }
                let translation_name = translations
                    .iter()
                    .find(|t| t.id == self.bible_translation)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let mut search = false;
                ui.horizontal(|ui| {
                    let hint = self.tr(
                        "Text or reference: John 3:16-18",
                        "Текст или ссылка: Иоанна 3:16-18",
                    );
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.bible_query)
                            .hint_text(hint)
                            .desired_width(530.0),
                    );
                    search |=
                        response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    search |= ui.button(self.tr("Search", "Найти")).clicked();
                });
                if search && let Some(library) = &self.bible {
                    let result = if let Some((book, chapter, start, end)) =
                        parse_reference(&self.bible_query)
                    {
                        library.passage(&self.bible_translation, &book, chapter, start, end)
                    } else {
                        library.search(&self.bible_translation, &self.bible_query, 100)
                    };
                    match result {
                        Ok(verses) => self.bible_results = verses,
                        Err(error) => {
                            self.bible_results.clear();
                            self.status = error.to_string();
                        }
                    }
                }
                ui.separator();
                let verses = self.bible_results.clone();
                egui::ScrollArea::vertical()
                    .id_salt("bible_results")
                    .show(ui, |ui| {
                        for verse in verses {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.strong(verse.reference());
                                ui.label(&verse.text);
                                ui.horizontal(|ui| {
                                    if ui.button(self.tr("Take live", "В эфир")).clicked() {
                                        let slide = verse_slide(&verse, &translation_name);
                                        self.client.command(Command::Take {
                                            presentation_name: verse.reference(),
                                            slide,
                                            next: None,
                                        });
                                    }
                                    if ui
                                        .button(self.tr("Add to library", "В библиотеку"))
                                        .clicked()
                                    {
                                        self.checkpoint();
                                        let slide = verse_slide(&verse, &translation_name);
                                        self.workspace.presentations.push(Presentation {
                                            id: new_id(),
                                            name: verse.reference(),
                                            category: "Bible".into(),
                                            slides: vec![slide],
                                            arrangements: vec![],
                                            selected_arrangement: None,
                                            source_path: None,
                                        });
                                        self.selected_presentation =
                                            self.workspace.presentations.len() - 1;
                                        self.selected_slide = 0;
                                    }
                                });
                            });
                        }
                    });
            });
        self.show_bible = open;
    }
}

fn verse_slide(verse: &presenter_bible::Verse, translation: &str) -> Slide {
    let mut slide = Slide::text(
        &verse.reference(),
        &format!("{}\n\n{}", verse.text, verse.reference()),
        "Bible",
    );
    slide.notes = translation.into();
    slide
}
fn parse_reference(query: &str) -> Option<(String, u32, u32, u32)> {
    let (book, location) = query.trim().rsplit_once(' ')?;
    let (chapter, verse) = location.split_once(':')?;
    let (start, end) = verse.split_once('-').unwrap_or((verse, verse));
    let chapter = chapter.parse().ok()?;
    let start = start.parse().ok()?;
    let end = end.parse().ok()?;
    if book.is_empty() || chapter == 0 || start == 0 || end < start {
        return None;
    }
    Some((book.into(), chapter, start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_multiname_russian_reference() {
        assert_eq!(
            parse_reference("1 Иоанна 3:16-18"),
            Some(("1 Иоанна".into(), 3, 16, 18))
        );
        assert_eq!(
            parse_reference("John 3:16"),
            Some(("John".into(), 3, 16, 16))
        );
        assert!(parse_reference("John 0:0").is_none());
        assert!(parse_reference("John 3:20-16").is_none());
        assert!(parse_reference("ordinary words").is_none());
    }
}
