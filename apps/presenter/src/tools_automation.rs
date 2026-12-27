//! Structured local automation editing with conflict detection and explicit save.
use super::*;
use chrono::{Local, NaiveDateTime, TimeZone};
use presenter_automation::{Catalog, Cue, Macro, ScheduledMacro, Timeline};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Macros,
    Timelines,
    Schedules,
}
#[derive(Clone, Default)]
struct Draft {
    catalog: Catalog,
    base: serde_json::Value,
    pending: Option<serde_json::Value>,
    tab: Tab,
    selected: usize,
    error: Option<String>,
    schedule_text: String,
    schedule_id: String,
}
impl Draft {
    fn from_value(value: &serde_json::Value) -> Result<Self, String> {
        let catalog: Catalog = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        Ok(Self {
            catalog,
            base: value.clone(),
            ..Default::default()
        })
    }
    fn changed(&self) -> bool {
        serde_json::to_value(&self.catalog).is_ok_and(|v| v != self.base)
    }
    fn conflicted(&self, value: &serde_json::Value) -> bool {
        self.pending.is_none() && value != &self.base
    }
    fn validated_value(&self) -> Result<serde_json::Value, String> {
        self.catalog.validate().map_err(|e| e.to_string())?;
        serde_json::to_value(&self.catalog).map_err(|e| e.to_string())
    }
}
pub(crate) fn command_title(command: &Command, ru: bool) -> String {
    let tr = |en, ru_text| if ru { ru_text } else { en };
    match command {
        Command::StepBuild { backwards } => if *backwards {
            tr("Previous build", "Предыдущее построение")
        } else {
            tr("Next build", "Следующее построение")
        }
        .into(),
        Command::Take {
            presentation_name,
            slide,
            ..
        } => format!(
            "{}: {presentation_name} / {}",
            tr("Slide", "Слайд"),
            slide.name
        ),
        Command::ClearAudio => tr("Clear audio", "Остановить аудио").into(),
        Command::ClearGroup { .. } => tr("Clear group", "Очистить группу").into(),
        Command::Clear { layer } => format!(
            "{}: {}",
            tr("Clear", "Очистить"),
            layer.map_or(tr("All", "Всё"), |l| crate::ui::layer_name(l, ru))
        ),
        Command::PresentMessage { preset, .. } => preset.name.clone(),
        Command::ToggleProp { slide, .. } => slide.name.clone(),
        Command::SetMessage { text } => format!("{}: {text}", tr("Message", "Титр")),
        Command::SetStageMessage { text } => {
            format!("{}: {text}", tr("Stage message", "Сообщение сцене"))
        }
        Command::PlayBinMedia { media, .. } => format!("{}: {}", tr("Media", "Медиа"), media.name),
        Command::SetMedia { media } => format!(
            "{}: {}",
            tr("Media", "Медиа"),
            media.as_ref().map_or(tr("Clear", "Очистить"), |m| &m.name)
        ),
        Command::SetLayer { layer, visible } => format!(
            "{}: {}",
            crate::ui::layer_name(*layer, ru),
            if *visible {
                tr("Show", "Показать")
            } else {
                tr("Hide", "Скрыть")
            }
        ),
        Command::ScreenTest { .. } => tr("Test Patterns", "Тестовые паттерны").into(),
        Command::RemoveTimer { .. } => tr("Delete timer", "Удалить таймер").into(),
        Command::SetTimer { timer } | Command::ControlTimer { timer, .. } => {
            format!("{}: {}", tr("Timer", "Таймер"), timer.name)
        }
        Command::SetOutputs { .. } => tr("Screen configuration", "Настройка экранов").into(),
        Command::SetStageLayouts { .. } => tr("Stage layouts", "Макеты сцены").into(),
        Command::SetTransition { milliseconds } => format!(
            "{}: {:.2} s",
            tr("Transition", "Переход"),
            *milliseconds as f64 / 1000.
        ),
        Command::SetMediaTransition { milliseconds } => format!(
            "{}  {:.2} s",
            tr("Media transition", "Переход медиа"),
            *milliseconds as f64 / 1000.
        ),
        Command::SetOverlay { layer, slides } => format!(
            "{}: {}",
            crate::ui::layer_name(*layer, ru),
            slides
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Command::ApplyLook { look } => look.name.clone(),
        Command::SetStageOnly { .. } => tr("Stage-only slides", "Слайды только на сцене").into(),
        Command::CueVideo { media } => format!(
            "{} · {}",
            tr("Load video paused", "Загрузить видео на паузе"),
            media.name
        ),
        Command::SetScreenColor { .. } => tr("Screen color", "Цвет экрана").into(),
    }
}
fn timeline_for(p: &Presentation, interval_ms: u64) -> Timeline {
    let order = crate::features::arrangement_order(p, p.selected_arrangement.as_deref());
    let cues = order
        .iter()
        .enumerate()
        .map(|(position, index)| Cue {
            id: new_id(),
            at_ms: position as u64 * interval_ms,
            commands: vec![p.cue(
                &p.slides[*index],
                order.get(position + 1).map(|i| &p.slides[*i]),
            )],
        })
        .collect();
    Timeline {
        id: new_id(),
        name: p.name.clone(),
        duration_ms: (order.len() as u64 * interval_ms).max(1),
        looping: false,
        cues,
    }
}

impl App {
    pub(crate) fn automation_dialog(&mut self, ctx: &egui::Context) {
        let key = egui::Id::new("structured-automation-draft");
        if !self.show_automation {
            ctx.data_mut(|d| d.remove::<Draft>(key));
            return;
        }
        let connection = self.client.snapshot();
        let ru = self.workspace.language == "ru";
        let tr = |en, ru_text| if ru { ru_text } else { en };
        let mut draft = ctx.data_mut(|d| d.get_temp::<Draft>(key));
        if draft.is_none() && connection.automation_ready {
            draft = Draft::from_value(&connection.automation).ok();
            if let Some(item) = &mut draft
                && let Some(tab) = self.ui_state.views.automation_tab.take()
            {
                item.tab = match tab {
                    1 => Tab::Timelines,
                    2 => Tab::Schedules,
                    _ => Tab::Macros,
                };
            }
            if let Some(d) = &mut draft
                && let Some(id) = self.ui_state.macro_bin.focus_macro.take()
                && let Some(i) = d.catalog.macros.iter().position(|m| m.id == id)
            {
                d.tab = Tab::Macros;
                d.selected = i;
            }
            let args: Vec<_> = std::env::args().collect();
            if let Some(value) = args
                .iter()
                .position(|arg| arg == "--automation-tab")
                .and_then(|i| args.get(i + 1))
                && let Some(draft) = &mut draft
            {
                draft.tab = match value.as_str() {
                    "timeline" => Tab::Timelines,
                    "calendar" => Tab::Schedules,
                    _ => Tab::Macros,
                };
            }
        }
        let mut open = true;
        let mut cancel = false;
        egui::Window::new(tr("Macros & Timeline","Макросы и таймлайн"))
            .id(egui::Id::new("automation-editor-window")).open(&mut open)
            .default_size([960.,620.]).max_size(ctx.content_rect().size()-egui::vec2(32.,48.))
            .show(ctx,|ui|{
                let Some(draft)=&mut draft else {
                    ui.spinner();ui.label(tr("Waiting for the show process…","Ожидание подключения к показу…"));
                    if let Some(error)=&connection.error{ui.colored_label(Color32::LIGHT_RED,error);}
                    return;
                };
                if draft.pending.is_some()&&!connection.catalog_busy {
                    if draft.pending.as_ref()==Some(&connection.automation) {
                        draft.base=connection.automation.clone();draft.pending=None;draft.error=None;
                    } else {
                        draft.pending=None;
                        draft.error=Some(connection.command_error.clone().unwrap_or_else(||tr("The show did not accept the changes. Your draft is retained.","Показ не принял изменения. Черновик сохранён в окне.").into()));
                    }
                }
                let conflict=draft.conflicted(&connection.automation);
                let editable=connection.can_edit_automation()&&draft.pending.is_none()&&!conflict;
                ui.horizontal(|ui|{
                    for(tab,en,russian)in[(Tab::Macros,"Macros","Макросы"),(Tab::Timelines,"Timeline","Таймлайн"),(Tab::Schedules,"Calendar","Расписание")]{
                        if ui.selectable_label(draft.tab==tab,tr(en,russian)).clicked(){draft.tab=tab;draft.selected=0;}
                    }
                    if draft.changed(){ui.label(tr("Unsaved changes","Есть изменения"));}
                    if connection.catalog_busy{ui.spinner();}
                });
                let engine=&connection.automation_status["engine"];
                if engine["running"]==true||engine["paused"]==true {
                    ui.horizontal_wrapped(|ui|{
                        ui.label(format!("{} {:.2} s",tr("Position","Позиция"),engine["position_ms"].as_u64().unwrap_or(0)as f64/1000.));
                        for(route,en,russian)in[("pause","Pause","Пауза"),("resume","Resume","Продолжить"),("stop","Stop","Остановить")]{
                            if ui.add_enabled(connection.can_control_automation(),egui::Button::new(tr(en,russian))).clicked(){self.client.post(&format!("/automation/{route}"));}
                        }
                    });
                    ui.small(tr("Stop playback before changing the catalog.","Для изменения каталога остановите таймлайн."));
                }
                if conflict {
                    ui.colored_label(Color32::YELLOW,tr("The catalog changed elsewhere. Reload it before saving.","Каталог изменён из другого окна. Загрузите его заново перед сохранением."));
                }
                if let Some(error)=draft.error.as_ref().or(connection.command_error.as_ref()) {ui.colored_label(Color32::LIGHT_RED,error);}
                ui.separator();
                egui::Panel::bottom("automation-footer").exact_size(34.).frame(egui::Frame::NONE).show(ui,|ui|{
                    ui.horizontal(|ui|{
                        if ui.add_enabled(editable&&draft.changed(),egui::Button::new(tr("Save changes","Сохранить изменения"))).clicked(){
                            match draft.validated_value(){Ok(value)=>{self.client.put_json("/automation",value.clone());draft.pending=Some(value);draft.error=None;},Err(e)=>draft.error=Some(e)}
                        }
                        if ui.add_enabled(!connection.catalog_busy,egui::Button::new(tr("Reload","Загрузить заново"))).clicked()
                            && let Ok(next)=Draft::from_value(&connection.automation){*draft=next;}

                        cancel=ui.add_enabled(draft.pending.is_none(),egui::Button::new(if draft.changed(){tr("Close without saving","Закрыть без сохранения")}else{tr("Close","Закрыть")})).clicked();
                    });
                });
                egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                    match draft.tab {
                        Tab::Macros=>self.macro_catalog_ui(ui,draft,editable,connection.can_control_automation()),
                        Tab::Timelines=>self.timeline_catalog_ui(ui,draft,editable,connection.can_control_automation()),
                        Tab::Schedules=>self.schedule_catalog_ui(ui,draft,editable),
                    }
                });
            });
        self.show_automation = open && !cancel;
        if self.show_automation {
            if let Some(draft) = draft {
                ctx.data_mut(|d| d.insert_temp(key, draft));
            }
        } else {
            ctx.data_mut(|d| d.remove::<Draft>(key));
        }
    }

    fn macro_catalog_ui(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut Draft,
        editable: bool,
        controllable: bool,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_macro_name)
                    .hint_text(tr("New macro name", "Имя нового макроса"))
                    .desired_width(260.),
            );
            if ui
                .add_enabled(editable, egui::Button::new(tr("New macro", "Новый макрос")))
                .clicked()
            {
                draft.catalog.macros.push(Macro {
                    id: new_id(),
                    name: if self.new_macro_name.trim().is_empty() {
                        tr("New macro", "Новый макрос").into()
                    } else {
                        self.new_macro_name.trim().into()
                    },
                    commands: vec![],
                });
                draft.selected = draft.catalog.macros.len() - 1;
            }
        });
        let mut remove = None;
        let changed = draft.changed();
        for (i, item) in draft.catalog.macros.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [ui.available_width() - 180., 24.],
                        egui::Button::new(&item.name)
                            .selected(i == draft.selected)
                            .truncate(),
                    )
                    .clicked()
                {
                    draft.selected = i;
                }
                if ui
                    .add_enabled(
                        controllable && !changed,
                        egui::Button::new(tr("Run", "Запустить")),
                    )
                    .clicked()
                {
                    self.client
                        .post(&format!("/automation/macros/{}/trigger", item.id));
                }
                if ui
                    .add_enabled(editable, egui::Button::new(tr("Delete", "Удалить")))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            let id = draft.catalog.macros.remove(i).id;
            draft.catalog.schedules.retain(|s| s.macro_id != id);
            draft.catalog.collections.forget(&id);
            draft.selected = draft
                .selected
                .min(draft.catalog.macros.len().saturating_sub(1));
        }
        ui.separator();
        if let Some(item) = draft.catalog.macros.get_mut(draft.selected) {
            ui.add_enabled(
                editable,
                egui::TextEdit::singleline(&mut item.name).desired_width(400.),
            );
            self.command_list_ui(ui, &mut item.commands, editable);
        } else {
            ui.label(tr(
                "Create a macro to combine several actions.",
                "Создайте макрос для объединения нескольких действий.",
            ));
        }
    }

    fn command_list_ui(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>, editable: bool) {
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        let mut action = None;
        for (i, command) in commands.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [(ui.available_width() - 160.).max(80.), 22.],
                        egui::Label::new(command_title(command, ru)).truncate(),
                    );
                    if ui
                        .add_enabled(editable && i > 0, egui::Button::new(tr("Up", "Выше")))
                        .clicked()
                    {
                        action = Some((i, 0));
                    }
                    if ui
                        .add_enabled(editable, egui::Button::new(tr("Remove", "Убрать")))
                        .clicked()
                    {
                        action = Some((i, 1));
                    }
                });
                ui.add_enabled_ui(editable, |ui| match command {
                    Command::SetMessage { text } | Command::SetStageMessage { text } => {
                        ui.add(
                            egui::TextEdit::multiline(text)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    Command::SetTransition { milliseconds }
                    | Command::SetMediaTransition { milliseconds } => {
                        ui.add(
                            egui::DragValue::new(milliseconds)
                                .range(0..=60000)
                                .suffix(tr(" ms", " мс")),
                        );
                    }
                    Command::SetLayer { visible, .. } => {
                        ui.checkbox(visible, tr("Visible", "Видимый"));
                    }
                    _ => {}
                });
            });
        }
        if let Some((i, kind)) = action {
            if kind == 0 {
                commands.swap(i, i - 1);
            } else {
                commands.remove(i);
            }
        }
        ui.add_enabled_ui(editable, |ui| {
            ui.menu_button(tr("Add action", "Добавить действие"), |ui| {
                if ui
                    .add_enabled(
                        self.slide().is_some(),
                        egui::Button::new(tr("Selected slide", "Выбранный слайд")),
                    )
                    .clicked()
                {
                    if let Some(p) = self.selected()
                        && let Some(slide) = p.slides.get(self.selected_slide)
                    {
                        commands.push(p.cue(slide, p.slides.get(self.selected_slide + 1)));
                    }
                    ui.close();
                }
                ui.menu_button(tr("Clear", "Очистить"), |ui| {
                    if ui.button(tr("All layers", "Все слои")).clicked() {
                        commands.push(Command::Clear { layer: None });
                        ui.close();
                    }
                    for layer in Layer::ALL {
                        if ui.button(crate::ui::layer_name(layer, ru)).clicked() {
                            commands.push(Command::Clear { layer: Some(layer) });
                            ui.close();
                        }
                    }
                });
                for (kind, en, russian) in [
                    (0, "Audience message", "Титр аудитории"),
                    (1, "Stage message", "Сообщение сцене"),
                    (2, "Transition duration", "Длительность перехода"),
                ] {
                    if ui.button(tr(en, russian)).clicked() {
                        commands.push(match kind {
                            0 => Command::SetMessage {
                                text: self.message.clone(),
                            },
                            1 => Command::SetStageMessage {
                                text: self.stage_message.clone(),
                            },
                            _ => Command::SetTransition { milliseconds: 350 },
                        });
                        ui.close();
                    }
                }
                ui.menu_button(tr("Media", "Медиа"), |ui| {
                    for asset in &self.workspace.media {
                        if ui.button(&asset.name).clicked() {
                            commands.push(Command::SetMedia {
                                media: Some(asset.clone()),
                            });
                            ui.close();
                        }
                    }
                });
                ui.menu_button(
                    tr("Layer visibility", "Видимость слоёв"),
                    |ui| {
                        for layer in Layer::ALL {
                            if ui.button(crate::ui::layer_name(layer, ru)).clicked() {
                                commands.push(Command::SetLayer {
                                    layer,
                                    visible: true,
                                });
                                ui.close();
                            }
                        }
                    },
                );
            });
        });
    }

    fn timeline_catalog_ui(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut Draft,
        editable: bool,
        controllable: bool,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Slide duration", "Время слайда"));
            ui.add(
                egui::DragValue::new(&mut self.timeline_interval)
                    .range(0.1..=3600.)
                    .suffix(tr(" s", " с")),
            );
            if ui
                .add_enabled(
                    editable && self.selected().is_some(),
                    egui::Button::new(tr("From presentation", "Из презентации")),
                )
                .clicked()
                && let Some(p) = self.selected()
            {
                draft
                    .catalog
                    .timelines
                    .push(timeline_for(p, (self.timeline_interval * 1000.) as u64));
                draft.selected = draft.catalog.timelines.len() - 1;
            }
            if ui
                .add_enabled(
                    editable,
                    egui::Button::new(tr("New timeline", "Новый таймлайн")),
                )
                .clicked()
            {
                draft.catalog.timelines.push(Timeline {
                    id: new_id(),
                    name: tr("New timeline", "Новый таймлайн").into(),
                    duration_ms: 60000,
                    looping: false,
                    cues: vec![],
                });
                draft.selected = draft.catalog.timelines.len() - 1;
            }
        });
        let mut remove = None;
        let changed = draft.changed();
        for (i, timeline) in draft.catalog.timelines.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [ui.available_width() - 180., 24.],
                        egui::Button::new(&timeline.name)
                            .selected(i == draft.selected)
                            .truncate(),
                    )
                    .clicked()
                {
                    draft.selected = i;
                }
                if ui
                    .add_enabled(
                        controllable && !changed,
                        egui::Button::new(tr("Play", "Пуск")),
                    )
                    .clicked()
                {
                    self.client
                        .post(&format!("/automation/timelines/{}/start", timeline.id));
                }
                if ui
                    .add_enabled(editable, egui::Button::new(tr("Delete", "Удалить")))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            draft.catalog.timelines.remove(i);
            draft.selected = draft
                .selected
                .min(draft.catalog.timelines.len().saturating_sub(1));
        }
        ui.separator();
        if let Some(timeline) = draft.catalog.timelines.get_mut(draft.selected) {
            ui.add_enabled_ui(editable, |ui| {
                ui.text_edit_singleline(&mut timeline.name);
                ui.horizontal(|ui| {
                    ui.label(tr("Duration", "Длительность"));
                    ui.add(
                        egui::DragValue::new(&mut timeline.duration_ms)
                            .range(1..=604800000)
                            .suffix(tr(" ms", " мс")),
                    );
                    ui.checkbox(&mut timeline.looping, tr("Loop", "Повторять"));
                });
            });
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 55.), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2., Color32::from_gray(25));
            for step in 0..=10 {
                let x = rect.left() + rect.width() * step as f32 / 10.;
                ui.painter().line_segment(
                    [
                        egui::pos2(x, rect.top() + 22.),
                        egui::pos2(x, rect.bottom()),
                    ],
                    egui::Stroke::new(1., Color32::GRAY),
                );
                ui.painter().text(
                    egui::pos2(if step == 10 { x - 3. } else { x + 3. }, rect.top() + 4.),
                    if step == 10 {
                        egui::Align2::RIGHT_TOP
                    } else {
                        egui::Align2::LEFT_TOP
                    },
                    format!(
                        "{:.1}{}",
                        timeline.duration_ms as f64 * step as f64 / 10000.,
                        tr("s", "с")
                    ),
                    egui::FontId::proportional(10.),
                    Color32::GRAY,
                );
            }
            for cue in &timeline.cues {
                let x = rect.left()
                    + rect.width()
                        * (cue.at_ms as f32 / timeline.duration_ms.max(1) as f32).clamp(0., 1.);
                ui.painter().circle_filled(
                    egui::pos2(x, rect.center().y + 8.),
                    5.,
                    crate::ui::BLUE,
                );
            }
            let mut remove = None;
            for (i, cue) in timeline.cues.iter_mut().enumerate() {
                ui.push_id(&cue.id, |ui| {
                    egui::CollapsingHeader::new(format!(
                        "{} {} · {:.2}s",
                        tr("Cue", "Событие"),
                        i + 1,
                        cue.at_ms as f64 / 1000.
                    ))
                    .id_salt("cue")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(tr("Time", "Время"));
                            ui.add_enabled(
                                editable,
                                egui::DragValue::new(&mut cue.at_ms)
                                    .range(0..=timeline.duration_ms)
                                    .suffix(tr(" ms", " мс")),
                            );
                            if ui
                                .add_enabled(
                                    editable,
                                    egui::Button::new(tr("Remove cue", "Удалить событие")),
                                )
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                        self.command_list_ui(ui, &mut cue.commands, editable);
                    });
                });
            }
            if let Some(i) = remove {
                timeline.cues.remove(i);
            }
            if ui
                .add_enabled(
                    editable,
                    egui::Button::new(tr("Add cue", "Добавить событие")),
                )
                .clicked()
            {
                timeline.cues.push(Cue {
                    id: new_id(),
                    at_ms: timeline.cues.last().map_or(0, |c| {
                        c.at_ms.saturating_add(1000).min(timeline.duration_ms)
                    }),
                    commands: vec![],
                });
            }
        }
    }
    fn schedule_catalog_ui(&mut self, ui: &mut egui::Ui, draft: &mut Draft, editable: bool) {
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        if ui
            .add_enabled(
                editable && !draft.catalog.macros.is_empty(),
                egui::Button::new(tr("New scheduled macro", "Добавить в расписание")),
            )
            .clicked()
        {
            draft.catalog.schedules.push(ScheduledMacro {
                id: new_id(),
                macro_id: draft.catalog.macros[0].id.clone(),
                at_unix_millis: (chrono::Utc::now().timestamp_millis() + 300000).max(0) as u64,
                fire_if_past: false,
            });
            draft.selected = draft.catalog.schedules.len() - 1;
        }
        let mut remove = None;
        for (i, item) in draft.catalog.schedules.iter().enumerate() {
            ui.horizontal(|ui| {
                let name = draft
                    .catalog
                    .macros
                    .iter()
                    .find(|m| m.id == item.macro_id)
                    .map_or("?", |m| m.name.as_str());
                let when = chrono::DateTime::from_timestamp_millis(item.at_unix_millis as i64)
                    .map(|t| {
                        t.with_timezone(&Local)
                            .format("%Y-%m-%d %H:%M:%S")
                            .to_string()
                    })
                    .unwrap_or_default();
                if ui
                    .add_sized(
                        [ui.available_width() - 100., 24.],
                        egui::Button::new(format!("{when} · {name}"))
                            .selected(i == draft.selected)
                            .truncate(),
                    )
                    .clicked()
                {
                    draft.selected = i;
                }
                if ui
                    .add_enabled(editable, egui::Button::new(tr("Delete", "Удалить")))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            draft.catalog.schedules.remove(i);
            draft.selected = draft
                .selected
                .min(draft.catalog.schedules.len().saturating_sub(1));
        }
        ui.separator();
        if let Some(item) = draft.catalog.schedules.get_mut(draft.selected) {
            if draft.schedule_id != item.id {
                draft.schedule_id = item.id.clone();
                draft.schedule_text =
                    chrono::DateTime::from_timestamp_millis(item.at_unix_millis as i64)
                        .map(|t| {
                            t.with_timezone(&Local)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_default();
            }
            ui.add_enabled_ui(editable, |ui| {
                egui::ComboBox::from_id_salt("scheduled-macro")
                    .selected_text(
                        draft
                            .catalog
                            .macros
                            .iter()
                            .find(|m| m.id == item.macro_id)
                            .map_or("?", |m| m.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for m in &draft.catalog.macros {
                            ui.selectable_value(&mut item.macro_id, m.id.clone(), &m.name);
                        }
                    });
                ui.label(tr(
                    "Local date and time: YYYY-MM-DD HH:MM:SS",
                    "Местная дата и время: ГГГГ-ММ-ДД ЧЧ:ММ:СС",
                ));
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut draft.schedule_text);
                    if ui.button(tr("Set time", "Установить время")).clicked() {
                        match NaiveDateTime::parse_from_str(
                            &draft.schedule_text,
                            "%Y-%m-%d %H:%M:%S",
                        )
                        .ok()
                        .and_then(|date| Local.from_local_datetime(&date).single())
                        .filter(|date| date.timestamp_millis() >= 0)
                        {
                            Some(date) => {
                                item.at_unix_millis = date.timestamp_millis() as u64;
                                draft.error = None;
                            }
                            None => {
                                draft.error = Some(
                                    tr(
                                        "Enter a valid, unambiguous local date and time.",
                                        "Укажите корректную и однозначную местную дату и время.",
                                    )
                                    .into(),
                                )
                            }
                        }
                    }
                });
                ui.checkbox(
                    &mut item.fire_if_past,
                    tr(
                        "Run if overdue when loading the catalog",
                        "Выполнить просроченное при загрузке каталога",
                    ),
                );
            });
        } else if draft.catalog.macros.is_empty() {
            ui.label(tr(
                "Create a macro before adding a schedule.",
                "Сначала создайте макрос.",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_timeline_follows_repeated_arrangement_and_correct_next_snapshots() {
        let mut p = Workspace::demo().presentations.remove(0);
        p.slides = vec![
            Slide::text("Verse", "A", "Verse"),
            Slide::text("Chorus", "B", "Chorus"),
        ];
        p.arrangements = vec![Arrangement {
            id: "a".into(),
            name: "Order".into(),
            groups: vec!["Chorus".into(), "Verse".into(), "Chorus".into()],
        }];
        p.selected_arrangement = Some("a".into());
        let timeline = timeline_for(&p, 1200);
        assert_eq!(timeline.duration_ms, 3600);
        assert_eq!(timeline.cues.len(), 3);
        let Command::Take { slide, next, .. } = &timeline.cues[0].commands[0] else {
            panic!()
        };
        assert_eq!(slide.name, "Chorus");
        assert_eq!(next.as_ref().unwrap().name, "Verse");
        let Command::Take { next, .. } = &timeline.cues[2].commands[0] else {
            panic!()
        };
        assert!(next.is_none());
    }
    #[test]
    fn automation_draft_detects_conflicts_and_rejects_invalid_cues_before_publish() {
        let initial = serde_json::to_value(Catalog::default()).unwrap();
        let mut draft = Draft::from_value(&initial).unwrap();
        assert!(!draft.changed());
        draft.catalog.timelines.push(Timeline {
            id: "t".into(),
            name: "Test".into(),
            duration_ms: 100,
            looping: false,
            cues: vec![Cue {
                id: "c".into(),
                at_ms: 200,
                commands: vec![],
            }],
        });
        assert!(draft.changed());
        assert!(draft.validated_value().is_err());
        assert!(!draft.conflicted(&initial));
        let mut external = initial.clone();
        external["macros"] = serde_json::json!([{"id":"m","name":"Other","commands":[]}]);
        assert!(draft.conflicted(&external));
    }
    #[test]
    fn all_automation_tabs_render_on_small_window_in_both_languages_without_committing() {
        for language in ["ru", "en"] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = egui::Context::default();
            let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
            app.workspace.language = language.into();
            app.show_automation = true;
            let value = serde_json::to_value(Catalog::default()).unwrap();
            {
                let mut c = app.client.connection.lock().unwrap();
                c.connected = true;
                c.automation_ready = true;
                c.automation = value.clone();
            }
            for tab in [Tab::Macros, Tab::Timelines, Tab::Schedules] {
                let mut draft = Draft::from_value(&value).unwrap();
                draft.tab = tab;
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new("structured-automation-draft"), draft)
                });
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1280., 720.),
                        )),
                        ..Default::default()
                    },
                    |_| app.automation_dialog(&ctx),
                );
                assert!(!output.shapes.is_empty());
                output.textures_delta.clear();
                assert_eq!(app.client.snapshot().automation, value);
            }
        }
    }
}
