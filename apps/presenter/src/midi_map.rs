use super::*;
use crate::midi::{DEFAULT_NOTES, note_name};
use egui::{Align2, FontId, Rect as Area, Sense, Stroke, Ui, vec2};

const LABELS: [(&str, &str); 32] = [
    ("All", "Все"),
    ("Slide", "Слайд"),
    ("Background", "Фон"),
    ("Announcements", "Оповещения"),
    ("Overlays", "Оверлеи"),
    ("Messages", "Сообщения"),
    ("Audio", "Аудио"),
    ("Go to start", "В начало"),
    ("Play/Pause", "Воспроизведение/пауза"),
    ("Play", "Воспроизведение"),
    ("Pause", "Пауза"),
    ("Next item", "Следующий элемент"),
    ("Previous item", "Предыдущий элемент"),
    ("Next slide", "Следующий слайд"),
    ("Previous slide", "Предыдущий слайд"),
    ("Play timeline", "Запустить шкалу времени"),
    ("Stop timeline", "Остановить шкалу времени"),
    ("Rewind timeline", "Перемотка назад"),
    ("Select playlist", "Выбрать плейлист"),
    ("Select item", "Выбрать элемент"),
    ("Trigger slide", "Запустить слайд"),
    ("Select media playlist", "Выбрать мультимедийный плейлист"),
    ("Trigger media", "Запустить мультимедиа"),
    ("Select audio playlist", "Выбрать звуковой плейлист"),
    ("Trigger audio", "Запустить аудио"),
    ("Select overlay collection", "Выбрать коллекцию оверлеев"),
    ("Show/hide overlay", "Показать/убрать оверлей"),
    ("Select macro collection", "Выбрать коллекцию макросов"),
    ("Trigger macro", "Запустить макрос"),
    ("Start timer", "Запустить таймер"),
    ("Stop timer", "Остановить таймер"),
    ("Reset timer", "Сбросить таймер"),
];

fn spinner(ui: &mut Ui, id: usize, p: egui::Pos2, n: &mut u8) {
    let r = Area::from_min_size(p, vec2(50., 22.));
    ui.painter().rect(
        r,
        0.,
        Color32::from_gray(34),
        Stroke::new(1., Color32::from_gray(138)),
        egui::StrokeKind::Inside,
    );
    let field = Area::from_min_size(p + vec2(1., 1.), vec2(32., 20.));
    let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(field).id_salt(("midi", id)));
    sub.spacing_mut().interact_size = field.size();
    sub.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    sub.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
    sub.add_sized(
        field.size(),
        egui::DragValue::new(n).range(0..=127).speed(0.25),
    );
    for (delta, h) in [(1_i16, 6.), (-1, 16.)] {
        let c = r.right_top() + vec2(-8.5, h);
        let hit = ui.interact(
            Area::from_center_size(c, vec2(16., 10.)),
            ui.id().with(("step", id, delta)),
            Sense::click(),
        );
        ui.painter().rect_filled(
            hit.rect,
            0.,
            Color32::from_gray(if hit.hovered() { 139 } else { 100 }),
        );
        let d = delta as f32;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                c + vec2(-4., 2. * d),
                c + vec2(4., 2. * d),
                c - vec2(0., 2. * d),
            ],
            Color32::LIGHT_GRAY,
            Stroke::NONE,
        ));
        if hit.clicked() {
            *n = (i16::from(*n) + delta).clamp(0, 127) as u8;
        }
    }
}

fn draw(ui: &mut Ui, notes: &mut [u8; 32], start: &mut u8, ru: bool) -> bool {
    let tr = |en, r| if ru { r } else { en };
    let (r, _) = ui.allocate_exact_size(vec2(734., 603.), Sense::hover());
    let at = |x, y| r.min + vec2(x, y);
    let font = FontId::proportional(12.);
    let light = Color32::from_gray(231);
    ui.painter().rect_filled(r, 7., Color32::from_gray(67));
    ui.painter().text(
        at(367., 16.),
        Align2::CENTER_CENTER,
        tr("MIDI Map", "MIDI-карта"),
        FontId::proportional(13.),
        light,
    );
    let close = ui.interact(
        Area::from_center_size(at(708., 16.), Vec2::splat(24.)),
        ui.id().with("midi-close"),
        Sense::click(),
    );
    Icon::Clear.paint(
        ui,
        close.rect.center(),
        15.,
        if close.hovered() {
            Color32::WHITE
        } else {
            MUTED
        },
    );
    for y in [32., 80.] {
        ui.painter().hline(
            r.x_range(),
            r.top() + y,
            Stroke::new(1., Color32::from_gray(102)),
        );
    }
    spinner(ui, 33, at(16., 48.), start);
    let button = |ui: &mut Ui, x, y, w, label: &str| {
        let rect = Area::from_min_size(at(x, y), vec2(w, 22.));
        ui.place(
            rect,
            egui::Button::new(RichText::new(label).size(if w < 100. { 11. } else { 12. }))
                .wrap_mode(egui::TextWrapMode::Extend)
                .min_size(rect.size())
                .corner_radius(1.)
                .fill(Color32::from_gray(107)),
        )
        .clicked()
    };
    if button(ui, 71., 48., 96., tr("Auto Fill", "Автозаполнение")) {
        for (i, n) in notes.iter_mut().enumerate() {
            *n = (*start + i as u8) % 128;
        }
    }
    ui.painter().text(
        at(172., 59.),
        Align2::LEFT_CENTER,
        tr(
            "Enter the starting note number for auto fill.",
            "Введите начальный номер ноты для автозаполнения полей.",
        ),
        font.clone(),
        light,
    );
    let panel = |x, y, w, title: &str| {
        ui.painter().text(
            at(x + 10., y - 7.),
            Align2::LEFT_CENTER,
            title,
            font.clone(),
            light,
        );
        ui.painter().rect_filled(
            Area::from_min_size(at(x, y), vec2(w, 210.)),
            9.,
            Color32::from_gray(107),
        );
    };
    panel(16., 101., 234., tr("Clear commands", "Убрать команды"));
    panel(260., 101., 224., tr("Video control", "Управление видео"));
    panel(
        494.,
        101.,
        224.,
        tr("Presentation actions", "Действия презентации"),
    );
    panel(16., 341., 702., tr("Select by index", "Выбор по индексу"));
    for (i, (en, rus)) in LABELS.iter().enumerate() {
        let (x, y, w) = match i {
            0..=6 => (140., 106. + 25. * i as f32, 115.),
            7..=10 => (374., 106. + 25. * (i - 7) as f32, 105.),
            11..=17 => (608., 106. + 25. * (i - 11) as f32, 105.),
            18..=24 => (140., 346. + 25. * (i - 18) as f32, 115.),
            _ => (390., 346. + 25. * (i - 25) as f32, 133.),
        };
        let text = format!("{}:", tr(en, rus));
        let field = Area::from_min_size(at(x - w - 5., y), vec2(w, 22.));
        let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), font.clone(), light);
        job.wrap.max_rows = 1;
        job.wrap.max_width = w;
        job.wrap.break_anywhere = true;
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(
            field.right_center() - vec2(galley.size().x, galley.size().y / 2.),
            galley,
            light,
        );
        ui.interact(field, ui.id().with(("note-label", i)), Sense::hover())
            .on_hover_text(text);
        spinner(ui, i, at(x, y), &mut notes[i]);
        let duplicate = notes.iter().filter(|n| **n == notes[i]).count() > 1;
        ui.painter().text(
            at(x + 55., y + 11.),
            Align2::LEFT_CENTER,
            note_name(notes[i]),
            font.clone(),
            if duplicate {
                Color32::from_rgb(255, 194, 132)
            } else {
                light
            },
        );
    }
    let help = tr(
        "Note velocity determines the index of the item to trigger. Values range from 1 to 127.",
        "Громкость MIDI-ноты определяет индекс вызываемого элемента. Эта переменная может принимать значения в диапазоне 1–127.",
    );
    let g = ui.painter().layout(help.into(), font, light, 214.);
    ui.painter().galley(at(494., 349.), g, light);
    if button(
        ui,
        183.,
        566.,
        369.,
        tr(
            "Auto fill each section from its first value",
            "Автозаполнение выбором первого значения в каждом пункте",
        ),
    ) {
        for range in [0..7, 7..11, 11..18, 18..32] {
            let n = notes[range.start];
            for (i, v) in notes[range].iter_mut().enumerate() {
                *v = (n + i as u8) % 128;
            }
        }
    }
    close.clicked()
}

impl App {
    pub(super) fn midi_map(&mut self, ctx: &egui::Context) {
        if !self.ui_state.settings.midi {
            return;
        }
        let ru = self.workspace.language == "ru";
        if self.use_tool_viewports(ctx) {
            if !self.tool_window(
                ctx,
                "midi-map",
                self.tr("MIDI Map", "MIDI-карта"),
                [736., 605.],
                Self::midi_map,
            ) {
                self.ui_state.settings.midi = false;
            }
            return;
        }
        let mut notes = <&[u8; 32]>::try_from(self.workspace.settings.midi_notes.as_slice())
            .copied()
            .unwrap_or(DEFAULT_NOTES);
        let before = notes;
        let mut start = self.ui_state.settings.midi_start;
        let mut done = false;
        egui::Window::new("MIDI")
            .id("midi-map-panel".into())
            .title_bar(false)
            .fixed_size([734., 603.])
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(67))
                    .corner_radius(7.)
                    .stroke(Stroke::new(1., Color32::from_gray(86))),
            )
            .show(ctx, |ui| {
                done = draw(ui, &mut notes, &mut start, ru);
            });
        self.ui_state.settings.midi_start = start;
        if before != notes && self.storage_error.is_none() {
            self.checkpoint();
            self.workspace.settings.midi_notes = notes.to_vec();
            if let Some(d) = &mut self.ui_state.settings.general {
                d.options.midi_notes = notes.to_vec();
            }
        }
        if done || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.ui_state.settings.midi = false;
        }
    }
}
