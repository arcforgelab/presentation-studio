//! Operator feedback is local to the control surface. No dialog or notification is
//! part of the audience / stage render tree.
use super::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(crate) struct Activity {
    last_status: String,
    last_failure: Option<Instant>,
    last_runtime_error: Option<String>,
    recent: VecDeque<String>,
    toast: Option<(Instant, String, bool)>,
    pub(crate) save_error: Option<String>,
    pub(crate) stop_dialog: bool,
}

impl Activity {
    fn record(&mut self, text: String, problem: bool) {
        if text.is_empty() {
            return;
        }
        if self.recent.front() != Some(&text) {
            self.recent.push_front(text.clone());
            self.recent.truncate(20);
        }
        self.toast = Some((Instant::now(), text, problem));
    }
    pub(crate) fn notices(&self) -> impl Iterator<Item = &str> {
        self.recent.iter().map(String::as_str)
    }
}

fn local_message(value: &str, ru: bool) -> String {
    if ru && value.contains("Custom shapes require the updated show process") {
        return "Для новых фигур нужна новая версия показа. Перезапустите показ после мероприятия."
            .into();
    }
    if ru && value.contains("Stage screen previews require the updated show process") {
        return "Для предпросмотра зала на сцене нужна новая версия показа. Перезапустите показ после мероприятия.".into();
    }
    if ru && value.contains("Media changes require the updated show process") {
        return "Для изменённого медиа нужна новая версия показа. Перезапустите показ после мероприятия.".into();
    }
    if !ru {
        return value.to_owned();
    }
    let summary = if value.contains("Assigned display is disconnected") {
        "Назначенный монитор отключён. Подключите его или выберите другой экран."
    } else if value.contains("not connected") || value.contains("identity has not been verified") {
        "Нет связи с показом. Дождитесь подключения и повторите команду."
    } else if value.contains("another service or workspace") {
        "Порт занят другим рабочим пространством. Закройте второй экземпляр или выберите другой порт."
    } else if value.contains("Show process exited") || value.contains("show restarted") {
        "Показ перезапущен. Повторите последнюю команду, если она не сработала."
    } else if value.contains("does not exist or is not a regular local file") {
        "Медиафайл не найден. Укажите новый путь в медиатеке."
    } else if value.contains("Media decoder initialization timed out")
        || value.contains("Media decoder has not returned a frame")
    {
        "Медиадвижок не успел загрузить файл. Повторите запуск в панели воспроизведения."
    } else if value.contains("retaining the last stable frame")
        || value.contains("Media decoder exited")
    {
        "Ошибка воспроизведения. Проверьте файл и повторите запуск."
    } else if value.contains("Command queue unavailable") {
        "Не удалось отправить команду. Повторите попытку."
    } else if value.starts_with("Import:") {
        "Не удалось импортировать файл."
    } else if value.starts_with("Export:") {
        "Не удалось экспортировать файл."
    } else {
        return value.to_owned();
    };
    summary.into()
}

impl App {
    pub(crate) fn notify(&mut self, message: String, error: bool) {
        self.status = message.clone();
        self.ui_state.activity.last_status = message.clone();
        self.ui_state.activity.record(message, error);
    }

    pub(crate) fn show_activity(&mut self, ctx: &egui::Context) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let connection = self.client.snapshot();
        let activity = &mut self.ui_state.activity;
        if activity.last_status != self.status {
            activity.last_status = self.status.clone();
            if !self.status.is_empty()
                && !matches!(
                    self.status.as_str(),
                    "Workspace saved" | "Рабочее пространство сохранено"
                )
            {
                let problem = [
                    "Import:",
                    "Export:",
                    "не удалось",
                    "не импорт",
                    "ошибка",
                    "отказ",
                    "stopped",
                    "failed",
                    "unavailable",
                    "missing",
                    "invalid",
                    "not found",
                    "could not",
                ]
                .iter()
                .any(|fragment| {
                    self.status
                        .to_lowercase()
                        .contains(&fragment.to_lowercase())
                });
                activity.record(self.status.clone(), problem);
            }
        }
        if let Some((at, message)) = &connection.last_failure
            && activity.last_failure != Some(*at)
        {
            activity.last_failure = Some(*at);
            activity.record(message.clone(), true);
        }
        let problem = connection
            .workspace_error
            .as_ref()
            .or(connection.state.last_error.as_ref())
            .or(connection.media_transport.error.as_ref())
            .or(connection.audio_transport.error.as_ref())
            .or(connection.announcement_transport.error.as_ref())
            .or_else(|| {
                connection
                    .displays
                    .windows
                    .values()
                    .find_map(|output| output.error.as_ref())
            });
        if activity.last_runtime_error.as_ref() != problem {
            activity.last_runtime_error = problem.cloned();
            if let Some(value) = problem {
                activity.record(value.clone(), true);
            }
        }
        if let Some(error) = self.renderer.take_errors().last()
            && activity.recent.front() != Some(error)
        {
            activity.record(error.clone(), true);
        }
        let disconnected = !connection.connected
            && self
                .supervisor
                .as_ref()
                .is_some_and(|watch| !watch.starting())
            && self.started.elapsed() > Duration::from_millis(950);
        let mut retry = false;
        let mut save = false;
        let mut dismiss = false;
        let mut stop = false;
        if disconnected || activity.save_error.is_some() {
            egui::Area::new(egui::Id::new("show-connection-alert"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0., 52.))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(91, 45, 39))
                        .stroke(Stroke::new(1., Color32::from_rgb(176, 93, 76)))
                        .corner_radius(5.)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.set_max_width((ctx.content_rect().width() - 40.).clamp(300., 720.));
                            ui.horizontal(|ui| {
                                if let Some(error) = &activity.save_error {
                                    ui.label(
                                        RichText::new(tr(
                                            "Unsaved changes",
                                            "Изменения не сохранены",
                                        ))
                                        .strong(),
                                    )
                                    .on_hover_text(error);
                                    save =
                                        ui.button(tr("Retry save", "Сохранить ещё раз")).clicked();
                                } else if let Some(watch) = &self.supervisor {
                                    let text = if watch.paused {
                                        tr("Show stopped", "Показ остановлен")
                                    } else if watch.exhausted() {
                                        tr("Could not start the show", "Не удалось запустить показ")
                                    } else if connection
                                        .error
                                        .as_ref()
                                        .is_some_and(|s| s.contains("another service or workspace"))
                                    {
                                        tr(
                                            "Another workspace is using this port",
                                            "Порт занят другим рабочим пространством",
                                        )
                                    } else {
                                        tr(
                                            "Show disconnected · reconnecting…",
                                            "Нет связи с показом · переподключение…",
                                        )
                                    };
                                    ui.label(RichText::new(text).strong()).on_hover_text(
                                        watch
                                            .last_error
                                            .as_deref()
                                            .or(connection.error.as_deref())
                                            .unwrap_or(""),
                                    );
                                    retry = ui
                                        .button(if watch.paused {
                                            tr("Start show", "Запустить показ")
                                        } else {
                                            tr("Reconnect", "Подключить")
                                        })
                                        .clicked();
                                }
                            });
                        });
                });
        } else if let Some((created, message, problem)) = &activity.toast {
            if created.elapsed() < Duration::from_secs(if *problem { 9 } else { 3 }) {
                egui::Area::new(egui::Id::new("operator-recent-action"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0., 53.))
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(if *problem {
                                Color32::from_rgb(91, 45, 39)
                            } else {
                                Color32::from_gray(57)
                            })
                            .corner_radius(5.)
                            .stroke(Stroke::new(
                                1.,
                                if *problem {
                                    Color32::from_rgb(176, 93, 76)
                                } else {
                                    Color32::from_gray(100)
                                },
                            ))
                            .inner_margin(6)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.set_max_width(
                                        (ctx.content_rect().width() - 64.).clamp(300., 640.),
                                    );
                                    ui.add(egui::Label::new(local_message(message, ru)).truncate())
                                        .on_hover_text(message);
                                    dismiss =
                                        Icon::Clear.button(ui, tr("Dismiss", "Закрыть")).clicked();
                                });
                            });
                    });
            } else {
                dismiss = true;
            }
        }
        if dismiss {
            activity.toast = None;
        }
        if activity.stop_dialog {
            let mut open = true;
            let mut cancel = false;
            egui::Window::new(tr("Stop the show?","Остановить показ?")).id(egui::Id::new("stop-show-confirm"))
                .collapsible(false).resizable(false).open(&mut open).anchor(egui::Align2::CENTER_CENTER,Vec2::ZERO)
                .show(ctx,|ui|{
                    ui.set_width(370.);
                    ui.label(tr("Audience and Stage windows will close. Video, audio and timers will stop. Your library will stay open.",
                        "Окна аудитории и сцены закроются. Воспроизведение и таймеры остановятся. Библиотека останется открытой."));
                    ui.separator();
                    ui.horizontal(|ui|{
                        cancel=ui.button(tr("Cancel","Отмена")).clicked();
                        stop=ui.add_enabled(connection.connected,egui::Button::new(tr("Stop show","Остановить показ")).fill(Color32::from_rgb(167,62,52))).clicked();
                    });
                });
            activity.stop_dialog = open && !stop && !cancel;
        }
        if stop {
            if let Some(supervisor) = &mut self.supervisor {
                supervisor.paused = true;
            }
            self.client.post("/shutdown");
        }
        if retry {
            self.retry_show();
        }
        if save {
            self.save();
        }
    }
}
