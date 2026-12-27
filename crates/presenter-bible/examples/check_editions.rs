//! Exercise local user-supplied editions in an isolated directory without
//! printing any verse text or changing a user's installed translations.
use presenter_bible::BibleLibrary;
use std::error::Error;
use std::path::PathBuf;
fn main() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let paths = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    if paths.is_empty() {
        return Err("Specify one or more local translations".into());
    }
    let db = BibleLibrary::open(dir.path())?;
    db.install_synodal()?;
    for path in &paths {
        let tr = db.import_file(path)?;
        println!("{} • {} • {}", tr.id, tr.name, tr.verse_count);
    }
    drop(db);
    let db = BibleLibrary::open(dir.path())?;
    let catalog = db.translations()?;
    for tr in &catalog {
        let books = db.index(&tr.id)?;
        let chapters = books.iter().map(|b| b.chapters.len()).sum::<usize>();
        let passage = db.passage(&tr.id, "Ин", 3, 16, 18)?;
        if passage.len() != 3 || passage != db.passage(&tr.id, "John", 3, 16, 18)? {
            return Err(format!("{} — reference check failed", tr.id).into());
        }
        let query = passage[0]
            .text
            .split_whitespace()
            .take(6)
            .collect::<Vec<_>>()
            .join(" ");
        if !db.search(&tr.id, &query, 100)?.contains(&passage[0]) {
            return Err("Search failed".into());
        }
        assert_eq!(
            db.adjacent(&tr.id, &passage[1], true)?.as_ref(),
            Some(&passage[2])
        );
        assert_eq!(
            db.adjacent(&tr.id, &passage[1], false)?.as_ref(),
            Some(&passage[0])
        );
        let origin = db
            .book_code(&tr.id, &passage[0].book)?
            .ok_or("no common book code")?;
        for other in &catalog {
            assert_eq!(db.passage(&other.id, &origin, 3, 16, 18)?.len(), 3);
        }
        println!(
            "{} • {} books • {} chapters • {} verses • {} • aliases, search, neighbours and cross-edition lookup OK",
            tr.id,
            books.len(),
            chapters,
            tr.verse_count,
            passage[0].reference()
        );
    }
    Ok(())
}
