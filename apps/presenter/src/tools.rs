use super::*;
use egui::Color32;
#[path = "tools_automation.rs"]
pub(crate) mod automation;

impl App {
    pub(crate) fn import_bible_translation(&mut self) {
        if self.storage_error.is_some() || self.bible_import.is_some() {
            return;
        }
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                self.tr("Bible translations", "Переводы Библии"),
                &["rvbible", "xml", "json"],
            )
            .add_filter("RVBible", &["rvbible"])
            .add_filter("OSIS / Zefania", &["xml"])
            .add_filter("JSON", &["json"])
            .pick_files()
        {
            self.queue_translations(paths);
        }
    }

    pub(crate) fn queue_translations(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        if self.storage_error.is_some() {
            return;
        }
        for path in paths {
            if !self.bible_queue.contains(&path) {
                self.bible_queue.push_back(path);
            }
        }
        self.next_translation();
    }

    fn next_translation(&mut self) {
        if self.bible_import.is_some() {
            return;
        }
        let Some(path) = self.bible_queue.pop_front() else {
            return;
        };
        let directory = self.data_dir.join("bibles");
        let (tx, rx) = std::sync::mpsc::channel();
        self.bible_import = Some(rx);
        std::thread::spawn(move || {
            let result = presenter_bible::BibleLibrary::open(&directory)
                .and_then(|library| library.import_file(&path))
                .map_err(|e| {
                    format!(
                        "{} — {e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                });
            let _ = tx.send(result);
        });
    }

    pub(crate) fn poll_translation_import(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        let Some(rx) = &self.bible_import else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(self
                .tr("Translation import interrupted", "Импорт перевода прерван")
                .into()),
        };
        self.bible_import = None;
        match result {
            Ok(edition) => {
                self.retain_bible_reference(&self.bible_translation.clone());
                self.ui_state.bible_view.invalidate();
                self.bible_results.clear();
                self.bible_translation = edition.id;
                let caption = self.tr("Verses imported", "Загружено стихов");
                self.notify(
                    format!("{} · {caption} {}", edition.name, edition.verse_count),
                    false,
                );
            }
            Err(message) => {
                let caption = self.tr(
                    "Could not import translation",
                    "Не удалось импортировать перевод",
                );
                self.notify(format!("{caption} · {message}"), true);
            }
        }
        self.next_translation();
        ctx.request_repaint();
    }
}

pub(crate) fn parse_reference(query: &str) -> Option<(String, u32, u32, u32)> {
    let (left, verse) = query.trim().split_once(':')?;
    let left = left.trim_end();
    let (book, chapter) = left.split_at(left.trim_end_matches(|c: char| c.is_ascii_digit()).len());
    let book = book.trim_end();
    let verse = verse.trim();
    let (start, end) = verse.split_once('-').unwrap_or((verse, verse));
    let chapter = chapter.parse().ok()?;
    let start = start.trim().parse().ok()?;
    let end = end.trim().parse().ok()?;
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
            parse_reference("Yuhanno3:16"),
            Some(("Yuhanno".into(), 3, 16, 16))
        );
        assert_eq!(
            parse_reference("1Кор13:4 - 7"),
            Some(("1Кор".into(), 13, 4, 7))
        );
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
