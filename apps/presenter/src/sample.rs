//! Original local sample media, editable titles and a small bilingual service rundown.
//! Selecting the sample adds content. It never replaces the operator's existing show.
use presenter_core::*;
use std::path::Path;

const ART: [(&str, &str, &str, &[u8]); 6] = [
    (
        "orbit",
        "Orbit",
        "Орбита",
        include_bytes!("../assets/samples/orbit.jpg"),
    ),
    (
        "daybreak",
        "Daybreak",
        "Рассвет",
        include_bytes!("../assets/samples/daybreak.jpg"),
    ),
    (
        "tide",
        "Tide",
        "Волна",
        include_bytes!("../assets/samples/tide.jpg"),
    ),
    (
        "aurora",
        "Northern lights",
        "Сияние",
        include_bytes!("../assets/samples/aurora.jpg"),
    ),
    (
        "summit",
        "Summit",
        "Вершина",
        include_bytes!("../assets/samples/summit.jpg"),
    ),
    (
        "ember",
        "Ember",
        "Пламя",
        include_bytes!("../assets/samples/ember.jpg"),
    ),
];

fn title(
    name: &str,
    heading: &str,
    detail: &str,
    group: &str,
    media: &MediaAsset,
    align: TextAlign,
    size: f32,
) -> Slide {
    let mut slide = Slide::text(name, heading, group);
    let text = &mut slide.objects[0];
    text.name = heading.replace('\n', " ");
    text.rect = Rect {
        x: 112.,
        y: 195.,
        width: 1696.,
        height: 530.,
    };
    if let ObjectContent::Text { text } = &mut text.content {
        text.bold = true;
        text.font_size = size;
        text.fit = TextFit::Down;
        text.align = align;
        text.line_height = 1.;
    }
    let mut caption = text.clone();
    caption.id = new_id();
    caption.name = detail.into();
    caption.rect = Rect {
        x: 119.,
        y: 687.,
        width: 1682.,
        height: 130.,
    };
    caption.content = ObjectContent::Text {
        text: RichText {
            text: detail.into(),
            font_size: 53.,
            bold: false,
            align,
            fit: TextFit::Down,
            ..Default::default()
        },
    };
    slide.objects.push(caption);
    slide.media = Some(media.clone());
    slide.transition_ms = 500;
    slide
}

fn presentation(category: &str, name: &str, slides: Vec<Slide>) -> Presentation {
    Presentation {
        copyright: Default::default(),
        id: new_id(),
        announcement: false,
        name: name.into(),
        category: category.into(),
        slides,
        arrangements: vec![],
        selected_arrangement: None,
        source_path: None,
    }
}

pub(crate) fn build(root: &Path, language: &str) -> anyhow::Result<Workspace> {
    let ru = language == "ru";
    let tr = |en, ru_text| if ru { ru_text } else { en };
    let mut sample = crate::startup::blank(tr("Sunday service", "Воскресное служение"), language);
    sample.playlists.clear();
    sample.media_collections.clear();
    let folder = root.join("media").join("studio-samples-v1");
    std::fs::create_dir_all(&folder)?;
    for (key, en, rus, data) in ART {
        let mut path = folder.join(format!("{key}.jpg"));
        if path.exists() && std::fs::read(&path)?.as_slice() != data {
            // Never overwrite an edited file in the sample folder.
            path = folder.join(format!("{key}-{}.jpg", new_id()));
        }
        if !path.exists() {
            presenter_store::atomic_write(&path, data)?;
        }
        sample.media.push(MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: tr(en, rus).into(),
            path: path.to_string_lossy().into_owned(),
            kind: MediaKind::Image,
            muted: false,
            looping: false,
        });
    }
    let backgrounds = &sample.media;
    let library = tr("Sample library", "Примеры");
    let group = tr("PreShow Loop", "До начала");
    let welcome = presentation(
        library,
        tr("Announcements", "Объявления"),
        vec![
            title(
                "",
                tr("WELCOME", "РАДЫ ВАМ"),
                tr("SUNDAY  /  10:00", "ВОСКРЕСЕНЬЕ  /  10:00"),
                group,
                &backgrounds[0],
                TextAlign::Left,
                196.,
            ),
            title(
                "",
                tr("SILENCE YOUR\nPHONE", "ВЫКЛЮЧИТЕ\nЗВУК"),
                tr("Thank you for your care", "Спасибо за внимание"),
                group,
                &backgrounds[5],
                TextAlign::Left,
                142.,
            ),
            title(
                "",
                tr("STAY IN TOUCH", "БУДЕМ НА СВЯЗИ"),
                tr(
                    "Community news after the service",
                    "Новости общины после служения",
                ),
                group,
                &backgrounds[2],
                TextAlign::Center,
                132.,
            ),
            title(
                "",
                tr("NEXT SUNDAY", "ДО ВСТРЕЧИ"),
                tr("We meet here at 10:00", "В воскресенье в 10:00"),
                group,
                &backgrounds[1],
                TextAlign::Center,
                154.,
            ),
        ],
    );
    let waiting = presentation(
        library,
        tr("Before the service", "Перед служением"),
        vec![title(
            "",
            tr("10:00", "10:00"),
            tr("Service begins", "Начало служения"),
            tr("Group", "Группа"),
            &backgrounds[4],
            TextAlign::Center,
            285.,
        )],
    );
    let mut music = presentation(library, tr("A new day", "Новый день"), vec![]);
    let mut intro = Slide::text(tr("Instrumental", "Вступление"), "", "");
    intro.media = Some(backgrounds[3].clone());
    intro.objects.clear();
    music.slides.push(intro);
    for (group, en, rus) in [
        (
            tr("Verse 1", "Куплет 1"),
            "Morning light fills the room\nWe lift our voices together",
            "Свет рассвета наполняет зал\nМы поём сегодня вместе",
        ),
        (
            tr("Verse 1", "Куплет 1"),
            "Side by side, heart to heart\nWe give thanks for this day",
            "Плечом к плечу, от сердца к сердцу\nБлагодарим за этот день",
        ),
        (
            tr("Chorus", "Припев"),
            "Let our song rise\nLet our joy be heard",
            "Пусть звучит наша песня\nПусть услышат нашу радость",
        ),
        (
            tr("Chorus", "Припев"),
            "There is hope in every dawn\nThere is peace when we pray",
            "Новый день несёт надежду\nВ молитве обретаем мир",
        ),
        (
            tr("Verse 2", "Куплет 2"),
            "Through the quiet of the night\nYou are with us, always near",
            "В тишине ночной Ты рядом\nСвет Твой освещает путь",
        ),
        (
            tr("Verse 2", "Куплет 2"),
            "Every voice, every heart\nTogether in this place",
            "Каждый голос, каждое сердце\nВместе здесь в этот час",
        ),
        (
            tr("Bridge", "Бридж"),
            "Here we stand\nHere we sing",
            "Вместе мы стоим\nВместе мы поём",
        ),
        (
            tr("Ending", "Конец"),
            "Thank You for this day",
            "Благодарим за этот день",
        ),
    ] {
        let mut slide = Slide::text("", tr(en, rus), group);
        let text = &mut slide.objects[0];
        text.rect = Rect {
            x: 20.,
            y: 389.,
            width: 1880.,
            height: 302.,
        };
        text.fill = Some(ObjectFill::Solid {
            color: [6, 12, 24, 196],
        });
        if let ObjectContent::Text { text } = &mut text.content {
            text.font_size = 84.;
            text.bold = true;
            text.fit = TextFit::Down;
            text.line_height = 1.15;
        }
        music.slides.push(slide);
    }
    let mut reading = presentation(
        library,
        tr("Reading", "Чтение"),
        vec![title(
            "",
            tr("A moment\nof reflection", "Время для\nразмышления"),
            tr("Reading  /  Sunday", "Чтение  /  Воскресенье"),
            tr("Reading", "Чтение"),
            &backgrounds[4],
            TextAlign::Left,
            135.,
        )],
    );
    reading.slides[0].notes =
        tr("Pause before the reading.", "Сделайте паузу перед чтением.").into();
    let end = presentation(
        library,
        tr("Closing", "Завершение"),
        vec![title(
            "",
            tr("THANK YOU", "СПАСИБО"),
            tr("See you next Sunday", "До встречи в воскресенье"),
            tr("Ending", "Конец"),
            &backgrounds[0],
            TextAlign::Center,
            168.,
        )],
    );
    sample.presentations = vec![welcome, waiting, music, reading, end];
    sample.playlists.push(Playlist {
        id: new_id(),
        name: tr("Sample playlist", "Пример служения").into(),
        presentation_ids: sample.presentations.iter().map(|p| p.id.clone()).collect(),
        sections: vec![
            PlaylistSection {
                id: new_id(),
                name: tr("PreShow", "До начала").into(),
                before_index: 0,
                color: [121, 171, 56, 255],
            },
            PlaylistSection {
                id: new_id(),
                name: tr("Music", "Музыка").into(),
                before_index: 2,
                color: [94, 153, 197, 255],
            },
            PlaylistSection {
                id: new_id(),
                name: tr("Presentation", "Выступление").into(),
                before_index: 3,
                color: [210, 143, 64, 255],
            },
        ],
    });
    sample.media_collections = vec![
        MediaCollection {
            folder: false,
            id: new_id(),
            name: tr("Backgrounds", "Фоны").into(),
            parent_id: None,
            kind: MediaCollectionKind::Media,
            asset_ids: backgrounds.iter().map(|m| m.id.clone()).collect(),
        },
        MediaCollection {
            folder: false,
            id: new_id(),
            name: tr("Playlist", "Плейлист").into(),
            parent_id: None,
            kind: MediaCollectionKind::Audio,
            asset_ids: vec![],
        },
    ];
    sample.validate().map_err(anyhow::Error::msg)?;
    Ok(sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_are_local_editable_and_round_trip_to_native_documents() {
        let dir = tempfile::tempdir().unwrap();
        for lang in ["ru", "en"] {
            let sample = build(dir.path(), lang).unwrap();
            for p in &sample.presentations {
                let raw = presenter_compat::export_presentation(p).unwrap();
                let doc = presenter_compat::ProDocument::parse(&raw).unwrap();
                let mut slide = doc.presentation();
                assert_eq!(slide.slides.len(), p.slides.len());
                assert_eq!(doc.export(&slide).unwrap(), raw);
                slide.slides[0].name = "Updated".into();
                let updated = doc.export_edited(&slide).unwrap();
                assert_eq!(
                    presenter_compat::ProDocument::parse(&updated)
                        .unwrap()
                        .presentation()
                        .slides[0]
                        .name,
                    "Updated"
                );
            }
            assert!(sample.media.iter().all(|m| Path::new(&m.path).is_file()));
        }
    }
}
