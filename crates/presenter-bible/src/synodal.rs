//! Russian Synodal Bible, public-domain verse text supplied by eBible.org.
//! See assets/RUSSYN.md for provenance. SQL from the download is never used.
use super::*;
pub const SYNODAL_ID: &str = "russyn";
pub const SYNODAL_NAME: &str = "Синодальный перевод (RST)";

pub(super) const BOOKS: &str = "GEN|Бытие|Быт|Бт|Genesis
EXO|Исход|Исх|Exodus
LEV|Левит|Лев|Лв
NUM|Числа|Чис|Чс
DEU|Второзаконие|Втор|Втр
JOS|Иисус Навин|Нав|Иисуса Навина|И.Нав
JDG|Судьи|Суд|Судей
RUT|Руфь|Руф
1SA|1 Царств|1Цар|1 Цар|1. Царств|1Царств
2SA|2 Царств|2Цар|2 Цар|2. Царств|2Царств
1KI|3 Царств|3Цар|3 Цар|3. Царств|3Царств
2KI|4 Царств|4Цар|4 Цар|4. Царств|4Царств
1CH|1 Паралипоменон|1Пар|1 Пар|1. Паралипоменон
2CH|2 Паралипоменон|2Пар|2 Пар|2. Паралипоменон
EZR|Ездра|Езд|Ездры|1 Ездры
NEH|Неемия|Неем|Неемии
EST|Есфирь|Есф
JOB|Иов|Иова
PSA|Псалтирь|Пс|Псалом|Псалмы|Псалтырь|Psalms
PRO|Притчи|Прит|Пр|Притчи Соломона
ECC|Екклесиаст|Еккл|Екк|Екклесиаста
SOL|Песнь Песней|Песн|Пес|Песня Песней
ISA|Исаия|Ис|Исаии|Исайя|Исаий
JER|Иеремия|Иер|Иеремии
LAM|Плач Иеремии|Плач|Пл
EZE|Иезекииль|Иез|Иезекииля
DAN|Даниил|Дан|Даниила
HOS|Осия|Ос|Осии
JOE|Иоиль|Иоил|Иоиля
AMO|Амос|Ам|Амоса
OBA|Авдий|Авд|Авдия
JON|Иона|Ион|Ионы|Jonah
MIC|Михей|Мих|Михея
NAH|Наум|Наума
HAB|Аввакум|Авв|Аввакума
ZEP|Софония|Соф|Софонии
HAG|Аггей|Агг|Аггея
ZEC|Захария|Зах|Захарии
MAL|Малахия|Мал|Малахии
MAT|От Матфея|Матфея|Мф|Мат|Матф|Матфей|Евангелие от Матфея|Matthew
MAR|От Марка|Марка|Мк|Мар|Марк|Mark
LUK|От Луки|Луки|Лк|Лук|Лука|Luke
JOH|От Иоанна|Иоанна|Ин|Иоан|Иоанн|Иоанна Богослова|Евангелие от Иоанна|John|Jn|Jhn
ACT|Деяния|Деян|Деян Ап|Деяния апостолов|Acts
ROM|К Римлянам|Римлянам|Рим|Romans
1CO|1 Коринфянам|1Кор|1 Кор|1Коринфянам|1 Коринф
2CO|2 Коринфянам|2Кор|2 Кор|2Коринфянам|2 Коринф
GAL|К Галатам|Галатам|Гал
EPH|К Ефесянам|Ефесянам|Еф|Ефес
PHI|К Филиппийцам|Филиппийцам|Флп|Фил|Филип
COL|К Колоссянам|Колоссянам|Кол
1TH|1 Фессалоникийцам|1Фес|1 Фес|1 Солунянам|1Фессалоникийцам
2TH|2 Фессалоникийцам|2Фес|2 Фес|2 Солунянам|2Фессалоникийцам
1TI|1 Тимофею|1Тим|1 Тим|1Тимофею
2TI|2 Тимофею|2Тим|2 Тим|2Тимофею
TIT|К Титу|Титу|Тит
PHM|К Филимону|Филимону|Флм|Филим
HEB|К Евреям|Евреям|Евр
JAM|Иакова|Иак|Иаков
1PE|1 Петра|1Пет|1 Пет|1Петра
2PE|2 Петра|2Пет|2 Пет|2Петра
1JO|1 Иоанна|1Ин|1 Ин|1Иоанна|1 Иоан|1Иоан
2JO|2 Иоанна|2Ин|2 Ин|2Иоанна|2 Иоан|2Иоан
3JO|3 Иоанна|3Ин|3 Ин|3Иоанна|3 Иоан|3Иоан
JUD|Иуды|Иуд|Иуда
REV|Откровение|Откр|Отк|Откровение Иоанна Богослова|Апокалипсис|Revelation";
impl BibleLibrary {
    pub fn install_synodal(&self) -> Result<Translation> {
        let mut names = std::collections::HashMap::new();
        let mut aliases = Vec::new();
        for row in BOOKS.lines() {
            let mut labels = row.split('|');
            let code = labels.next().unwrap();
            let name = labels.next().unwrap();
            names.insert(code, name);
            for alias in labels.chain([code]) {
                aliases.push((alias.to_owned(), name.to_owned()));
            }
        }
        let mut raw = String::new();
        flate2::read::GzDecoder::new(include_bytes!("../assets/russyn_vpl.txt.gz").as_slice())
            .take(MAX_FILE)
            .read_to_string(&mut raw)?;
        let mut verses = Vec::with_capacity(31169);
        let invalid = || BibleError::Invalid("damaged RUSSYN data file".into());
        for line in raw.trim_start_matches('\u{feff}').lines() {
            let (code, rest) = line.split_once(' ').ok_or_else(invalid)?;
            let (reference, text) = rest.split_once(' ').ok_or_else(invalid)?;
            let (chapter, verse) = reference.split_once(':').ok_or_else(invalid)?;
            verses.push(Verse {
                book: names.get(code).ok_or_else(invalid)?.to_string(),
                chapter: chapter.parse().map_err(|_| invalid())?,
                verse: verse.parse().map_err(|_| invalid())?,
                text: text.into(),
            });
        }
        if verses.len() != 31169 {
            return Err(invalid());
        }
        let mut source = Source {
            id: SYNODAL_ID.into(),
            name: SYNODAL_NAME.into(),
            verses,
            aliases,
        };
        import::validate(&mut source)?;
        self.install(source, false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installs_in_order_and_reopens_without_replacing_existing_data() {
        let d = tempfile::tempdir().unwrap();
        let b = BibleLibrary::open(d.path()).unwrap();
        assert_eq!(b.install_synodal().unwrap().verse_count, 31169);
        assert!(b.install_synodal().is_err());
        drop(b);
        let b = BibleLibrary::open(d.path()).unwrap();
        let index = b.index(SYNODAL_ID).unwrap();
        assert_eq!(index.len(), 66);
        assert_eq!(index.iter().map(|b| b.chapters.len()).sum::<usize>(), 1189);
        let book = b.passage(SYNODAL_ID, "быт.", 1, 1, 31).unwrap();
        assert_eq!(book.len(), 31);
        assert_eq!(
            b.adjacent(SYNODAL_ID, &book[30], true)
                .unwrap()
                .unwrap()
                .reference(),
            "Бытие 2:1"
        );
        assert!(b.adjacent(SYNODAL_ID, &book[0], false).unwrap().is_none());
        let hit = b.passage(SYNODAL_ID, "Иоанна", 3, 16, 16).unwrap();
        for alias in ["Ин", "JOHN", "Иоанн", "От Иоанна"] {
            assert_eq!(b.passage(SYNODAL_ID, alias, 3, 16, 16).unwrap(), hit);
        }
        assert!(
            b.search(SYNODAL_ID, "так возлюбил Бог мир", 50)
                .unwrap()
                .contains(&hit[0])
        );
        assert_eq!(b.passage(SYNODAL_ID, "Откр", 22, 21, 21).unwrap().len(), 1);
    }
}
