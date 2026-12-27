//! Install the optional offline text into an explicitly selected library.
//! Existing editions are left in place. This tool does not open the operator.
use presenter_bible::{BibleLibrary, SYNODAL_ID};
use std::{error::Error, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("expected the Bible library directory")?,
    );
    let db = BibleLibrary::open(&dir)?;
    if !db.translations()?.iter().any(|t| t.id == SYNODAL_ID) {
        db.install_synodal()?;
    }
    drop(db);
    let db = BibleLibrary::open(&dir)?;
    let tr = db
        .translations()?
        .into_iter()
        .find(|t| t.id == SYNODAL_ID)
        .ok_or("translation unavailable")?;
    let index = db.index(SYNODAL_ID)?;
    let by_ref = db.passage(SYNODAL_ID, "Ин", 3, 16, 16)?;
    let matches = db.search(SYNODAL_ID, "так возлюбил Бог мир", 50)?;
    if tr.verse_count != 31169
        || by_ref.len() != 1
        || !matches.contains(&by_ref[0])
        || index.len() != 66
        || db.passage(SYNODAL_ID, "Бытие", 1, 1, 31)?.len() != 31
    {
        return Err("translation check failed".into());
    }
    println!(
        "{} • {} books • {} chapters • {} verses • {} • search verified",
        tr.name,
        index.len(),
        index.iter().map(|b| b.chapters.len()).sum::<usize>(),
        tr.verse_count,
        by_ref[0].reference()
    );
    Ok(())
}
