//! File inputs feed the workspace mix. A cue does not own the output device.
use super::*;
use egui::{CornerRadius, StrokeKind};

fn ramp(ui: &mut Ui, label: &str, value: &mut u32, ru: bool) {
    label_row(ui, label, 24., |ui| {
        let mut seconds = f64::from(*value) / 1000.;
        ui.spacing_mut().slider_width = 115.;
        let slide = ui.add(
            egui::Slider::new(&mut seconds, 0.0..=60.0)
                .show_value(false)
                .logarithmic(true)
                .smallest_positive(0.01)
                .step_by(0.01),
        );
        if slide.double_clicked() {
            seconds = 0.;
        }
        let field = ui.add_sized(
            [64., 21.],
            egui::DragValue::new(&mut seconds)
                .range(0.0..=60.0)
                .speed(0.01)
                .max_decimals(3)
                .suffix(text(ru, " s", " с")),
        );
        if slide.changed() || field.changed() || slide.double_clicked() {
            *value = (seconds * 1000.).round() as u32;
        }
    });
}

fn channel_matrix(ui: &mut Ui, audio: &mut MediaAudio, inputs: usize, outputs: usize, ru: bool) {
    let tr = |a, b| text(ru, a, b);
    let cell = if inputs.max(outputs) > 5 { 24. } else { 32. };
    let width = (118. + cell * outputs as f32).max(278.);
    ui.set_width(width);
    ui.spacing_mut().item_spacing = vec2(3., 3.);
    ui.horizontal(|ui| {
        ui.menu_button(tr("Mapping…", "Назначения…"), |ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(133.);
            for (automatic, name) in [(true, tr("Auto", "Авто")), (false, tr("Clear", "Убрать"))]
            {
                if ui
                    .selectable_label(
                        if automatic {
                            audio.automatic_mapping()
                        } else {
                            audio.channels.iter().all(|c| c.outputs == 0)
                        },
                        name,
                    )
                    .clicked()
                {
                    audio.reset_mapping(automatic);
                    ui.close();
                }
            }
        });
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(tr("Output channel", "Выходной канал")).size(12.));
        });
    });
    let (area, _) = ui.allocate_exact_size(vec2(width, 24. + inputs as f32 * cell), Sense::hover());
    let left = area.right() - outputs as f32 * cell;
    let paint = ui.painter();
    paint.text(
        pos2(area.left(), area.top() + 12.),
        Align2::LEFT_CENTER,
        tr("Media channel", "Канал медиа"),
        FontId::proportional(12.),
        MUTED,
    );
    for out in 0..outputs {
        paint.text(
            pos2(left + (out as f32 + 0.5) * cell, area.top() + 12.),
            Align2::CENTER_CENTER,
            out + 1,
            FontId::proportional(12.),
            TEXT,
        );
    }
    for input in 0..inputs {
        let y = area.top() + 24. + input as f32 * cell;
        ui.painter().text(
            pos2(left - 10., y + cell * 0.5),
            Align2::RIGHT_CENTER,
            format!("{} {}", tr("Channel", "Канал"), input + 1),
            FontId::proportional(12.),
            TEXT,
        );
        for out in 0..outputs {
            let rect = Area::from_min_size(pos2(left + out as f32 * cell, y), Vec2::splat(cell));
            let hit = ui.interact(
                rect,
                ui.id().with(("file-route", input, out)),
                Sense::click(),
            );
            if hit.clicked() {
                audio.map_channel(input, out, inputs, outputs);
            }
            let connected = audio.output_mask(input, inputs, outputs) & (1 << out) != 0;
            let label = format!(
                "{} {} → {} {}",
                tr("Media", "Медиа"),
                input + 1,
                tr("Output", "Выход"),
                out + 1
            );
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, connected, &label)
            });
            ui.painter().rect_filled(
                rect.shrink(0.5),
                CornerRadius::ZERO,
                if connected {
                    Color32::from_rgb(74, 135, 192)
                } else {
                    Color32::from_gray(68)
                },
            );
            if hit.hovered() || hit.has_focus() {
                ui.painter().rect_stroke(
                    rect.shrink(0.5),
                    0.,
                    Stroke::new(1., TEXT),
                    StrokeKind::Inside,
                );
            }
            hit.on_hover_text(label);
        }
    }
}

fn gain_field(ui: &mut Ui, value: &mut i16, width: f32, ru: bool) {
    ui.spacing_mut().slider_width = width;
    let hit = ui.add(egui::Slider::new(value, -60..=12).show_value(false));
    if hit.double_clicked() {
        *value = 0;
    }
    hit.on_hover_text(text(
        ru,
        "Double-click for 0 dB",
        "Двойной щелчок для сброса на 0 дБ",
    ));
    ui.add_sized(
        [62., 21.],
        egui::DragValue::new(value)
            .range(-60..=12)
            .suffix(text(ru, " dB", " дБ")),
    );
}

fn input_strip(
    ui: &mut Ui,
    channel: &mut MediaAudioChannel,
    index: usize,
    peak: Option<f64>,
    ru: bool,
) {
    let tr = |a, b| text(ru, a, b);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("file-input", index))
            .max_rect(area.shrink2(vec2(0., 2.)))
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 4.;
    let label = Area::from_min_size(area.min, vec2(70., 32.));
    row.painter().text(
        label.left_top() + vec2(2., 8.),
        Align2::LEFT_CENTER,
        format!("{} {}", tr("Channel", "Канал"), index + 1),
        FontId::proportional(11.5),
        TEXT,
    );
    let meter = at(label, 2., 20., 64., 4.);
    row.painter().rect_filled(meter, 0., Color32::from_gray(49));
    if let Some(db) = peak.filter(|v| v.is_finite()) {
        let mut level = meter;
        level.set_width(meter.width() * ((db as f32 + 60.) / 60.).clamp(0., 1.));
        let color = if db > -3. {
            Color32::from_rgb(208, 61, 45)
        } else if db > -12. {
            Color32::from_rgb(190, 158, 48)
        } else {
            Color32::from_rgb(79, 156, 55)
        };
        row.painter().rect_filled(level, 0., color);
    }
    row.interact(label, row.id().with("meter"), Sense::hover())
        .on_hover_text(peak.map_or_else(
            || tr("Input level", "Уровень входа").to_string(),
            |db| format!("{db:.1} dBFS"),
        ));
    row.add_space(70.);
    for (value, glyph, hint, color) in [
        (
            &mut channel.muted,
            "M",
            tr("Mute channel", "Заглушить канал"),
            Color32::from_rgb(166, 59, 40),
        ),
        (
            &mut channel.solo,
            "S",
            tr("Solo channel", "Слушать отдельно"),
            Color32::from_rgb(161, 114, 33),
        ),
    ] {
        let mut button = egui::Button::new(glyph).selected(*value);
        if *value {
            button = button.fill(color);
        }
        if row
            .add_sized([23., 21.], button)
            .on_hover_text(hint)
            .clicked()
        {
            *value = !*value;
        }
    }
    let slider = (row.available_width() - 70.).max(28.);
    gain_field(&mut row, &mut channel.gain_db, slider, ru);
}

pub(super) fn panel(
    ui: &mut Ui,
    asset: &mut MediaAsset,
    monitor: &MediaMonitor,
    outputs: usize,
    ru: bool,
) {
    let tr = |a, b| text(ru, a, b);
    let audio = &mut asset.presentation.audio;
    let sources = monitor.source_channels();
    let inputs = sources.unwrap_or_default().min(8);
    let outputs = outputs.clamp(1, 8);
    ramp(ui, tr("Ramp in", "Нарастание"), &mut audio.ramp_in_ms, ru);
    ramp(ui, tr("Ramp out", "Затухание"), &mut audio.ramp_out_ms, ru);
    ui.separator();
    label_row(ui, tr("Channels", "Каналы"), 25., |ui| {
        let hit = ui.add_enabled(
            inputs > 0,
            egui::Button::new(tr("Channel routing…", "Маршрутизация…"))
                .min_size(vec2(ui.available_width(), 22.)),
        );
        egui::Popup::menu(&hit)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .layout(egui::Layout::top_down(Align::Min))
            .show(|ui| channel_matrix(ui, audio, inputs, outputs, ru));
    });
    let peaks = monitor.source_peak_db();
    for (index, channel) in audio.channels.iter_mut().take(inputs).enumerate() {
        input_strip(ui, channel, index, peaks.get(index).copied(), ru);
    }
    if sources.is_some_and(|count| count > 8) {
        ui.label(tr(
            "The first eight channels are editable.",
            "Доступны первые восемь каналов.",
        ));
    } else if inputs == 0 {
        ui.weak(
            if monitor.status().available && !monitor.status().has_audio {
                tr("No audio track", "Нет звуковой дорожки")
            } else {
                tr("Reading channels…", "Определение каналов…")
            },
        );
    }
    ui.separator();
    label_row(ui, tr("Volume", "Громкость"), 24., |ui| {
        gain_field(ui, &mut asset.presentation.gain_db, 116., ru)
    });
    toggle(ui, tr("Mute", "Без звука"), &mut asset.muted);
    label_row(ui, "", 26., |ui| {
        if ui.button(tr("Reset levels", "Сбросить уровни")).clicked() {
            asset.presentation.gain_db = 0;
            for channel in &mut audio.channels {
                channel.gain_db = 0;
            }
        }
    });
}
