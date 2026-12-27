use crate::{BibleError, Result, Source, Verse};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::collections::{BTreeMap, HashSet};
fn invalid(message: impl Into<String>) -> BibleError {
    BibleError::Invalid(message.into())
}
fn number(value: &str, field: &str) -> Result<u32> {
    let n = value
        .parse::<u32>()
        .map_err(|_| invalid(format!("{field} must be an integer")))?;
    if n == 0 || n > 10000 {
        return Err(invalid(format!("{field} must be between 1 and 10000")));
    }
    Ok(n)
}
fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
pub(crate) fn parse(bytes: &[u8]) -> Result<Source> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let mut source = if bytes.starts_with(b"PK\x03\x04") {
        crate::rvbible::parse(bytes)?
    } else if bytes.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'{') {
        serde_json::from_slice(bytes)?
    } else {
        parse_xml(bytes)?
    };
    validate(&mut source)?;
    Ok(source)
}
pub(crate) fn validate(source: &mut Source) -> Result<()> {
    source.id = source.id.trim().to_string();
    source.name = normalized(&source.name);
    if source.id.is_empty()
        || source.id.len() > 256
        || source.name.is_empty()
        || source.name.len() > 512
    {
        return Err(invalid(
            "translation id/name must be nonempty and at most 256/512 UTF-8 bytes",
        ));
    }
    if source.verses.is_empty() || source.verses.len() > 200000 {
        return Err(invalid("translation must contain 1–200000 verses"));
    }
    let mut keys = HashSet::new();
    let mut aliases = BTreeMap::new();
    for (alias, book) in &source.aliases {
        let alias = crate::book_key(alias);
        let book = normalized(book);
        if alias.is_empty() {
            continue;
        }
        if let Some(prior) = aliases.insert(alias.clone(), book.clone())
            && prior != book
        {
            return Err(invalid(format!("ambiguous book alias: {alias}")));
        }
    }
    for v in &mut source.verses {
        v.book = normalized(&v.book);
        v.text = normalized(&v.text);
        if v.book.is_empty()
            || v.book.len() > 256
            || v.text.is_empty()
            || v.text.len() > 65536
            || v.chapter == 0
            || v.chapter > 10000
            || v.verse == 0
            || v.verse > 10000
        {
            return Err(invalid(
                "invalid book, chapter, verse or empty/oversized verse text",
            ));
        }
        if !keys.insert((v.book.to_lowercase(), v.chapter, v.verse)) {
            return Err(invalid(format!("duplicate verse: {}", v.reference())));
        }
        let alias = crate::book_key(&v.book);
        if let Some(prior) = aliases.insert(alias.clone(), v.book.clone())
            && prior != v.book
        {
            return Err(invalid(format!("ambiguous book name: {alias}")));
        }
    }
    source.aliases = aliases.into_iter().collect();
    Ok(())
}
#[derive(Clone, Copy, PartialEq)]
enum Format {
    Unknown,
    Osis,
    Zefania,
}
#[derive(Clone, Copy)]
enum TitleKind {
    Translation,
    Book,
    Identifier,
}
struct State {
    format: Format,
    id: String,
    name: String,
    verses: Vec<Verse>,
    aliases: Vec<(String, String)>,
    book: String,
    book_depth: usize,
    chapter: Option<u32>,
    chapter_depth: usize,
    current: Option<Verse>,
    milestone_id: Option<String>,
    title: Option<(usize, TitleKind, String)>,
    book_titles: BTreeMap<String, String>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            format: Format::Unknown,
            id: String::new(),
            name: String::new(),
            verses: vec![],
            aliases: vec![],
            book: String::new(),
            book_depth: 0,
            chapter: None,
            chapter_depth: 0,
            current: None,
            milestone_id: None,
            title: None,
            book_titles: BTreeMap::new(),
        }
    }
}
fn attrs(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    for a in e.attributes() {
        let a = a.map_err(|e| invalid(e.to_string()))?;
        let key = String::from_utf8(a.key.local_name().as_ref().to_vec())
            .map_err(|_| invalid("invalid attribute name"))?;
        let value = a
            .decode_and_unescape_value(reader.decoder())
            .map_err(|e| invalid(e.to_string()))?
            .into_owned();
        if result.insert(key, value).is_some() {
            return Err(invalid("duplicate XML attribute"));
        }
    }
    Ok(result)
}
fn osis_reference(reference: &str) -> Result<(String, u32, u32)> {
    let parts = reference.split('.').collect::<Vec<_>>();
    if parts.len() != 3 || parts[0].is_empty() || parts[0].contains(char::is_whitespace) {
        return Err(invalid(
            "OSIS verse must have exactly one Book.Chapter.Verse identifier; bridges/ranges need explicit individual verses",
        ));
    }
    Ok((
        parts[0].into(),
        number(parts[1], "chapter")?,
        number(parts[2], "verse")?,
    ))
}
impl State {
    fn finish_verse(&mut self) -> Result<()> {
        let verse = self
            .current
            .take()
            .ok_or_else(|| invalid("verse end has no matching start"))?;
        if self.verses.len() >= 200000 {
            return Err(invalid("verse count exceeds 200000"));
        }
        self.verses.push(verse);
        self.milestone_id = None;
        Ok(())
    }
    fn text(&mut self, text: &str) -> Result<()> {
        if let Some(v) = &mut self.current {
            if v.text.len() + text.len() > 65536 {
                return Err(invalid("verse text exceeds 64 KiB"));
            }
            v.text.push_str(text);
        } else if let Some((_, _, value)) = &mut self.title {
            if value.len() + text.len() > 4096 {
                return Err(invalid("title exceeds 4096 bytes"));
            }
            value.push_str(text);
        }
        Ok(())
    }
    fn start(
        &mut self,
        name: &str,
        a: &BTreeMap<String, String>,
        depth: usize,
        empty: bool,
    ) -> Result<()> {
        if depth == 1 {
            self.format = match name {
                "osis" => Format::Osis,
                "XMLBIBLE" => Format::Zefania,
                _ => return Err(invalid("XML root must be osis or XMLBIBLE")),
            };
        }
        if self.format == Format::Osis && name == "osisText" {
            self.id = a.get("osisIDWork").cloned().unwrap_or_default();
        }
        if self.format == Format::Zefania && name == "XMLBIBLE" {
            self.id = a.get("bibleid").cloned().unwrap_or_default();
            self.name = a.get("biblename").cloned().unwrap_or_default();
        }
        let is_book = (self.format == Format::Osis
            && name == "div"
            && a.get("type").is_some_and(|t| t == "book"))
            || (self.format == Format::Zefania && name == "BIBLEBOOK");
        if is_book {
            if !self.book.is_empty() || self.current.is_some() {
                return Err(invalid("nested books are not supported"));
            }
            self.book = if self.format == Format::Osis {
                a.get("osisID").cloned().unwrap_or_default()
            } else {
                a.get("bname")
                    .or_else(|| a.get("bsname"))
                    .cloned()
                    .unwrap_or_default()
            };
            if self.book.is_empty() {
                return Err(invalid("book identifier/name is missing"));
            }
            self.book_depth = depth;
            for key in ["bnumber", "bname", "bsname", "osisID"] {
                if let Some(alias) = a.get(key) {
                    self.aliases.push((alias.clone(), self.book.clone()));
                }
            }
        }
        if name == "CHAPTER" && self.format == Format::Zefania {
            if self.book.is_empty() {
                return Err(invalid("chapter outside a book"));
            }
            self.chapter = Some(number(
                a.get("cnumber").map(String::as_str).unwrap_or(""),
                "chapter",
            )?);
            self.chapter_depth = depth;
        }
        if name == "chapter" && self.format == Format::Osis && empty {
            return Err(invalid(
                "OSIS chapter milestones are not supported; use chapter containers",
            ));
        }
        if name == "chapter" && self.format == Format::Osis && !empty {
            let reference = a.get("osisID").map(String::as_str).unwrap_or("");
            let mut parts = reference.split('.');
            let book = parts.next().unwrap_or("");
            let chapter = parts.next().unwrap_or("");
            if parts.next().is_some() || book.is_empty() {
                return Err(invalid("OSIS chapter needs Book.Chapter"));
            }
            self.chapter = Some(number(chapter, "chapter")?);
            self.chapter_depth = depth;
        }
        if name == "identifier"
            && self.format == Format::Zefania
            && self.book.is_empty()
            && self.title.is_none()
        {
            self.title = Some((depth, TitleKind::Identifier, String::new()));
        }
        if name == "title" && self.current.is_none() && self.title.is_none() {
            let kind = if !self.book.is_empty() && self.chapter.is_none() {
                Some(TitleKind::Book)
            } else if self.book.is_empty() {
                Some(TitleKind::Translation)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.title = Some((depth, kind, String::new()));
            }
        }
        let is_verse = (self.format == Format::Osis && name == "verse")
            || (self.format == Format::Zefania && name == "VERS");
        if is_verse {
            if self.format == Format::Osis && a.contains_key("eID") {
                let end = &a["eID"];
                if self.milestone_id.as_ref() != Some(end) {
                    return Err(invalid("OSIS verse end does not match its milestone start"));
                }
                self.finish_verse()?;
                return Ok(());
            }
            if self.current.is_some() {
                return Err(invalid("nested or unterminated verses"));
            }
            let (book, chapter, verse) = if self.format == Format::Osis {
                let reference = a
                    .get("osisID")
                    .or_else(|| a.get("sID"))
                    .ok_or_else(|| invalid("OSIS verse identifier is missing"))?;
                let parsed = osis_reference(reference)?;
                if empty {
                    if a.get("sID") != Some(reference) {
                        return Err(invalid(
                            "empty OSIS verse requires matching sID/osisID milestone",
                        ));
                    }
                    self.milestone_id = Some(reference.clone());
                }
                parsed
            } else {
                (
                    self.book.clone(),
                    self.chapter
                        .ok_or_else(|| invalid("verse outside chapter"))?,
                    number(a.get("vnumber").map(String::as_str).unwrap_or(""), "verse")?,
                )
            };
            self.current = Some(Verse {
                book,
                chapter,
                verse,
                text: String::new(),
            });
            if empty && self.format == Format::Zefania {
                self.finish_verse()?;
            }
        }
        if matches!(name, "lb" | "br" | "BR" | "PARAGRAPH") {
            self.text(" ")?;
        }
        Ok(())
    }
    fn end(&mut self, name: &str, depth: usize) -> Result<()> {
        if ((name == "verse" && self.format == Format::Osis)
            || (name == "VERS" && self.format == Format::Zefania))
            && self.milestone_id.is_none()
        {
            self.finish_verse()?;
        }
        if self.title.as_ref().is_some_and(|(d, _, _)| *d == depth) {
            let (_, kind, value) = self.title.take().unwrap();
            let value = normalized(&value);
            if !value.is_empty() {
                match kind {
                    TitleKind::Translation => {
                        if self.name.is_empty() {
                            self.name = value;
                        }
                    }
                    TitleKind::Identifier => {
                        if self.id.is_empty() {
                            self.id = value;
                        }
                    }
                    TitleKind::Book => {
                        self.book_titles.insert(self.book.clone(), value);
                    }
                }
            }
        }
        if depth == self.chapter_depth {
            if self.current.is_some() {
                return Err(invalid("chapter closes before its verse milestone"));
            }
            self.chapter = None;
            self.chapter_depth = 0;
        }
        if depth == self.book_depth {
            if self.current.is_some() {
                return Err(invalid("book closes before its verse milestone"));
            }
            self.book.clear();
            self.book_depth = 0;
        }
        Ok(())
    }
}
fn parse_xml(bytes: &[u8]) -> Result<Source> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(false);
    let mut state = State::default();
    let mut depth = 0usize;
    let mut ended = false;
    loop {
        let event = reader.read_event().map_err(|e| invalid(e.to_string()))?;
        match event {
            Event::Start(e) => {
                if ended {
                    return Err(invalid("multiple XML roots"));
                }
                depth += 1;
                if depth > 128 {
                    return Err(invalid("XML nesting exceeds 128"));
                }
                let name = String::from_utf8(e.local_name().as_ref().to_vec())
                    .map_err(|_| invalid("invalid XML name"))?;
                let a = attrs(&e, &reader)?;
                state.start(&name, &a, depth, false)?;
            }
            Event::Empty(e) => {
                if ended {
                    return Err(invalid("multiple XML roots"));
                }
                let name = String::from_utf8(e.local_name().as_ref().to_vec())
                    .map_err(|_| invalid("invalid XML name"))?;
                let a = attrs(&e, &reader)?;
                state.start(&name, &a, depth + 1, true)?;
                if name != "verse" && name != "VERS" {
                    state.end(&name, depth + 1)?;
                }
            }
            Event::End(e) => {
                let name = String::from_utf8(e.local_name().as_ref().to_vec())
                    .map_err(|_| invalid("invalid XML name"))?;
                state.end(&name, depth)?;
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| invalid("unbalanced XML"))?;
                if depth == 0 {
                    ended = true;
                }
            }
            Event::Text(e) => {
                let text = e.decode().map_err(|e| invalid(e.to_string()))?;
                if depth == 0 && !text.trim().is_empty() {
                    return Err(invalid("text outside XML root"));
                }
                state.text(&text)?;
            }
            Event::CData(e) => state.text(&e.decode().map_err(|e| invalid(e.to_string()))?)?,
            Event::GeneralRef(e) => {
                let name = e.decode().map_err(|e| invalid(e.to_string()))?;
                let encoded = format!("&{name};");
                let decoded =
                    quick_xml::escape::unescape(&encoded).map_err(|e| invalid(e.to_string()))?;
                state.text(&decoded)?;
            }
            Event::DocType(_) => {
                return Err(invalid("DOCTYPE and entity declarations are not accepted"));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 || !ended || state.current.is_some() {
        return Err(invalid("incomplete XML or verse milestone"));
    }
    if state.id.is_empty() {
        return Err(invalid(
            "XML translation needs bibleid or osisText.osisIDWork",
        ));
    }
    if state.name.is_empty() {
        state.name = state.id.clone();
    }
    for verse in &mut state.verses {
        if let Some(title) = state.book_titles.get(&verse.book) {
            state.aliases.push((verse.book.clone(), title.clone()));
            verse.book = title.clone();
        }
    }
    for (_, book) in &mut state.aliases {
        if let Some(title) = state.book_titles.get(book) {
            *book = title.clone();
        }
    }
    Ok(Source {
        id: state.id,
        name: state.name,
        verses: state.verses,
        aliases: state.aliases,
    })
}
