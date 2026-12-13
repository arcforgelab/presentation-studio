use super::{DETAIL, Icon};
use crate::App;
use presenter_core::{Command, ShowTimer};

fn reset_command(draft: &ShowTimer) -> Option<Command> {
    if draft.id.is_empty()
        || draft.name.trim().is_empty()
        || !draft.duration_seconds.is_finite()
        || draft.duration_seconds < 0.0
    {
        return None;
    }
    Some(Command::SetTimer {
        timer: ShowTimer {
            remaining_seconds: draft.duration_seconds,
            running: false,
            ..draft.clone()
        },
    })
}

struct Buttons {
    apply: egui::Response,
    cancel: egui::Response,
}

fn editor_body(
    ui: &mut egui::Ui,
    draft: &mut ShowTimer,
    russian: bool,
    connected: bool,
) -> Buttons {
    let tr = |en, ru| if russian { ru } else { en };
    ui.label(tr("Name", "Название"));
    ui.add(
        egui::TextEdit::singleline(&mut draft.name)
            .id(egui::Id::new("countdown-editor-name"))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(5.0);
    ui.label(tr("Duration, seconds", "Длительность, секунды"));
    ui.add(
        egui::DragValue::new(&mut draft.duration_seconds)
            .range(0.0..=31_536_000.0)
            .clamp_existing_to_range(false)
            .speed(1.0)
            .max_decimals(3),
    );
    ui.add_space(8.0);
    ui.add(egui::Label::new(tr(
        "Applying pauses this countdown and resets its remaining time to the duration above.",
        "Применение приостановит таймер и установит оставшееся время равным указанной длительности.",
    )).wrap());
    if !connected {
        ui.add(
            egui::Label::new(tr(
                "Connect the show process to apply changes.",
                "Для применения изменений нужен работающий процесс показа.",
            ))
            .wrap(),
        );
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let cancel = ui.button(tr("Cancel", "Отмена"));
        let apply = ui.add_enabled(
            connected && reset_command(draft).is_some(),
            egui::Button::new(tr("Apply and reset", "Применить и сбросить")),
        );
        Buttons { apply, cancel }
    })
    .inner
}

impl App {
    pub(crate) fn existing_countdown_rows(
        &mut self,
        ui: &mut egui::Ui,
        timers: &[ShowTimer],
        connected: bool,
    ) {
        let russian = self.workspace.language == "ru";
        let tr = |en, ru| if russian { ru } else { en };
        for timer in timers {
            egui::Frame::new()
                .fill(if timer.running {
                    egui::Color32::from_rgb(61, 78, 60)
                } else {
                    DETAIL
                })
                .inner_margin(5)
                .show(ui, |ui| {
                    ui.add(egui::Label::new(&timer.name).truncate())
                        .on_hover_text(&timer.name);
                    ui.horizontal(|ui| {
                        let remain = timer.remaining_seconds.max(0.0) as u64;
                        ui.monospace(format!(
                            "{:02}:{:02}:{:02}",
                            remain / 3600,
                            remain / 60 % 60,
                            remain % 60
                        ));
                        ui.add_enabled_ui(connected, |ui| {
                            if ui
                                .button(if timer.running {
                                    tr("Pause", "Пауза")
                                } else {
                                    tr("Start", "Пуск")
                                })
                                .clicked()
                            {
                                self.client.command(Command::SetTimer {
                                    timer: ShowTimer {
                                        running: !timer.running,
                                        ..timer.clone()
                                    },
                                });
                            }
                            if Icon::Clear
                                .button(ui, tr("Reset timer", "Сбросить таймер"))
                                .clicked()
                            {
                                self.client.command(Command::SetTimer {
                                    timer: ShowTimer {
                                        running: false,
                                        remaining_seconds: timer.duration_seconds,
                                        ..timer.clone()
                                    },
                                });
                            }
                        });
                        if Icon::Settings
                            .button(ui, tr("Countdown settings", "Настройки таймера"))
                            .clicked()
                        {
                            self.features.timer_editor = Some(timer.clone());
                        }
                    });
                });
        }
    }

    pub(crate) fn countdown_editor_dialog(&mut self, context: &egui::Context) {
        let Some(mut draft) = self.features.timer_editor.take() else {
            return;
        };
        let russian = self.workspace.language == "ru";
        let connected = self.client.snapshot().connected;
        let mut open = true;
        let mut cancel = false;
        let mut command = None;
        let available = context.content_rect().shrink(12.0);
        egui::Window::new(if russian {
            "Настройки таймера"
        } else {
            "Countdown settings"
        })
        .id(egui::Id::new("countdown-editor"))
        .open(&mut open)
        .default_width(420.0)
        .min_width(300.0)
        .max_width((available.width() - 24.0).max(300.0))
        .constrain_to(available)
        .collapsible(false)
        .resizable(false)
        .show(context, |ui| {
            let buttons = editor_body(ui, &mut draft, russian, connected);
            cancel = buttons.cancel.clicked();
            if buttons.apply.clicked() {
                command = reset_command(&draft);
            }
        });
        if let Some(command) = command {
            self.client.command(command);
        } else if open && !cancel {
            self.features.timer_editor = Some(draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timer() -> ShowTimer {
        ShowTimer {
            id: "native-countdown-id".into(),
            name: "Original name".into(),
            duration_seconds: 300.0,
            remaining_seconds: 123.25,
            running: true,
        }
    }

    fn frame(
        context: &egui::Context,
        draft: &mut ShowTimer,
        connected: bool,
        events: Vec<egui::Event>,
    ) -> Buttons {
        let mut buttons = None;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(330.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                buttons = Some(editor_body(ui, draft, false, connected));
            },
        );
        output.textures_delta.clear();
        buttons.unwrap()
    }

    fn click(
        context: &egui::Context,
        draft: &mut ShowTimer,
        connected: bool,
        point: egui::Pos2,
    ) -> Buttons {
        frame(
            context,
            draft,
            connected,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            context,
            draft,
            connected,
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        )
    }

    #[test]
    fn apply_button_resets_same_running_timer_with_explicit_name_and_duration() {
        let context = egui::Context::default();
        let original = timer();
        let mut draft = ShowTimer {
            name: "Service time".into(),
            duration_seconds: 720.5,
            ..original.clone()
        };
        let initial = frame(&context, &mut draft, true, vec![]);
        let buttons = click(&context, &mut draft, true, initial.apply.rect.center());
        assert!(buttons.apply.clicked());
        let command = reset_command(&draft).unwrap();
        let mut live = presenter_core::LiveState {
            timers: vec![original],
            ..Default::default()
        };
        live.apply(command).unwrap();
        assert_eq!(live.timers.len(), 1);
        assert_eq!(
            live.timers[0],
            ShowTimer {
                id: "native-countdown-id".into(),
                name: "Service time".into(),
                duration_seconds: 720.5,
                remaining_seconds: 720.5,
                running: false
            }
        );
    }

    #[test]
    fn typing_and_cancel_do_not_mutate_the_running_timer_or_send_apply() {
        let context = egui::Context::default();
        let original = timer();
        let mut draft = original.clone();
        frame(&context, &mut draft, true, vec![]);
        context.memory_mut(|memory| memory.request_focus(egui::Id::new("countdown-editor-name")));
        frame(
            &context,
            &mut draft,
            true,
            vec![egui::Event::Text(" edited".into())],
        );
        assert!(draft.name.contains("edited"));
        assert_eq!(original, timer());
        assert_eq!(draft.remaining_seconds, original.remaining_seconds);
        assert_eq!(draft.running, original.running);
        let buttons = frame(&context, &mut draft, true, vec![]);
        let cancelled = click(&context, &mut draft, true, buttons.cancel.rect.center());
        assert!(cancelled.cancel.clicked());
        assert!(!cancelled.apply.clicked());
    }

    #[test]
    fn disconnected_apply_and_invalid_values_are_rejected_without_clamping_imported_drafts() {
        let context = egui::Context::default();
        let mut draft = timer();
        draft.duration_seconds = 31_536_001.0;
        let before = draft.clone();
        let buttons = frame(&context, &mut draft, false, vec![]);
        assert!(!buttons.apply.enabled());
        assert!(
            !click(&context, &mut draft, false, buttons.apply.rect.center())
                .apply
                .clicked()
        );
        assert_eq!(draft, before);
        for duration in [-1.0, f64::NAN, f64::INFINITY] {
            draft.duration_seconds = duration;
            assert!(reset_command(&draft).is_none());
        }
        draft = timer();
        draft.name = "  ".into();
        assert!(reset_command(&draft).is_none());
    }

    #[test]
    fn editing_a_real_app_draft_leaves_runtime_countdown_and_workspace_untouched() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().to_owned(),
            0,
            true,
            None,
            false,
            false,
        );
        let original = timer();
        app.client.connection.lock().unwrap().state.timers = vec![original.clone()];
        app.features.timer_editor = Some(original.clone());
        let workspace_before = serde_json::to_value(&app.workspace).unwrap();
        let render = |app: &mut App, events| {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 688.0),
                    )),
                    events,
                    ..Default::default()
                },
                |_ui| app.countdown_editor_dialog(&context),
            );
            output.textures_delta.clear();
        };
        render(&mut app, vec![]);
        context.memory_mut(|memory| memory.request_focus(egui::Id::new("countdown-editor-name")));
        render(&mut app, vec![egui::Event::Text(" new draft".into())]);
        let draft = app.features.timer_editor.as_mut().unwrap();
        assert!(draft.name.contains("new draft"));
        draft.duration_seconds = 900.0;
        render(&mut app, vec![]);
        assert_eq!(app.client.snapshot().state.timers, [original]);
        assert_eq!(
            serde_json::to_value(&app.workspace).unwrap(),
            workspace_before
        );
        assert_eq!(
            app.features.timer_editor.as_ref().unwrap().duration_seconds,
            900.0
        );
    }
}
