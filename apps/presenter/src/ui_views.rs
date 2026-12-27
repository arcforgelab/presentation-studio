//! Modeless View and Help tools. A palette drop binds a typed action to a
//! stable slide ID. Editing a binding must never fire it.
use super::*;
use chrono::{Local, NaiveDateTime, TimeZone};
use egui::{Context, Layout, Ui, vec2};
use presenter_automation::{Catalog, ScheduledMacro};
use std::time::Instant;
#[derive(Default)]
pub(crate) struct ViewState {
    pub print: super::print::PrintState,
    pub calendar: bool,
    pub actions: bool,
    pub timecode: bool,
    pub planning: bool,
    pub new_event: bool,
    pub pointer: Option<Instant>,
    pub automation_tab: Option<u8>,
    pub help: Option<usize>,
    event: Option<(String, String, String)>,
    action: Option<(String, DropAction)>,
    timecode_source: String,
    timecode_list: String,
    feedback: String,
}
impl ViewState {
    pub fn has_focus_dialog(&self) -> bool {
        self.print.open
            || self.calendar
            || self.timecode
            || self.planning
            || self.help.is_some()
            || self.action.is_some()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DropAction {
    Direct(SlideAction),
    Media(bool),
    Timer,
    Overlay,
    Stage,
    Message,
    Look,
    Macro,
    Group,
}
fn shell(name: &str, id: &str, ctx: &Context, width: f32, height: f32) -> egui::Window<'static> {
    egui::Window::new(egui::RichText::new(name.to_owned()).size(
        if matches!(id, "calendar-tool" | "timecode-tool" | "action-palette") {
            13.
        } else {
            18.
        },
    ))
    .id(egui::Id::new(id))
    .collapsible(false)
    .frame(
        egui::Frame::window(&ctx.global_style())
            .fill(DETAIL)
            .inner_margin(egui::Margin::symmetric(
                12,
                if matches!(id, "calendar-tool" | "timecode-tool" | "action-palette") {
                    8
                } else {
                    12
                },
            )),
    )
    .default_pos(ctx.content_rect().center() - vec2(width + 24., height + 47.) * 0.5)
    .default_width(width)
    .resizable(false)
    .constrain_to(ctx.content_rect().shrink(6.))
}

impl App {
    pub(crate) fn run_slide_actions(&self, id: &str) {
        if let Some(actions) = self.workspace.settings.cues.get(id) {
            for a in actions {
                let command = match a {
                    SlideAction::Clear { layer } => Some(Command::Clear { layer: *layer }),
                    SlideAction::ClearAudio => Some(Command::ClearAudio),
                    SlideAction::Group { layers, audio } => Some(Command::ClearGroup {
                        layers: layers.clone(),
                        audio: *audio,
                    }),
                    SlideAction::Message { text } => {
                        Some(Command::SetMessage { text: text.clone() })
                    }
                    SlideAction::Media { id } => {
                        self.workspace.media.iter().find(|m| m.id == *id).map(|m| {
                            Command::SetMedia {
                                media: Some(m.clone()),
                            }
                        })
                    }
                    SlideAction::Timer { id } => self
                        .client
                        .snapshot()
                        .state
                        .timers
                        .into_iter()
                        .find(|t| t.id == *id)
                        .map(|timer| super::timer_editor::started(timer, true)),
                    SlideAction::Overlay { id } => {
                        self.workspace
                            .look_slide(id, "Props")
                            .map(|s| Command::SetOverlay {
                                layer: Layer::Props,
                                slides: vec![s.clone()],
                            })
                    }
                    SlideAction::Stage { layout } => self
                        .workspace
                        .stage_layouts
                        .iter()
                        .find(|l| l.id == *layout)
                        .map(|l| Command::SetStageLayouts {
                            layouts: self.workspace.stage_layouts.clone(),
                            assignments: self
                                .workspace
                                .outputs
                                .iter()
                                .filter(|o| o.role == ScreenRole::Stage)
                                .map(|o| (o.id.clone(), l.id.clone()))
                                .collect(),
                        }),
                    SlideAction::Look { id } => self
                        .workspace
                        .settings
                        .looks
                        .iter()
                        .find(|l| l.id == *id)
                        .map(|l| Command::ApplyLook { look: l.clone() }),
                    SlideAction::Macro { id } => {
                        if self.client.snapshot().automation["macros"]
                            .as_array()
                            .is_some_and(|items| items.iter().any(|item| item["id"] == *id))
                            && id
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                        {
                            self.client
                                .post(&format!("/automation/macros/{id}/trigger"));
                        }
                        None
                    }
                };
                if let Some(command) = command {
                    self.client.command(command);
                }
            }
        }
    }
    pub(crate) fn begin_slide_action(&mut self, id: String, kind: DropAction) {
        if let DropAction::Direct(action) = kind {
            self.bind_action(&id, action);
        } else {
            self.ui_state.views.action = Some((id, kind));
        }
    }
    fn bind_action(&mut self, id: &str, action: SlideAction) {
        if !action.valid()
            || !self
                .workspace
                .presentations
                .iter()
                .any(|p| p.slides.iter().any(|s| s.id == id))
            || self
                .workspace
                .settings
                .cues
                .get(id)
                .is_some_and(|v| v.len() >= 32)
        {
            self.notify(
                self.tr("Cannot add this action", "Не удалось назначить действие")
                    .into(),
                true,
            );
            return;
        }
        self.checkpoint();
        self.workspace
            .settings
            .cues
            .entry(id.into())
            .or_default()
            .push(action);
        self.notify(
            self.tr("Action added to slide", "Действие добавлено на слайд")
                .into(),
            false,
        );
    }
    pub(crate) fn view_tool_dialogs(&mut self, ctx: &Context) {
        self.print_tools(ctx);
        if self.ui_state.views.calendar {
            if self.use_tool_viewports(ctx) {
                if !self.tool_window(
                    ctx,
                    "calendar",
                    self.tr("Calendar", "Календарь"),
                    [747., 462.],
                    Self::calendar_window,
                ) {
                    self.ui_state.views.calendar = false;
                }
            } else {
                self.calendar_window(ctx);
            }
        }
        if self.ui_state.views.timecode {
            if self.use_tool_viewports(ctx) {
                if !self.tool_window(
                    ctx,
                    "timecode",
                    self.tr("Timecode", "Таймкод"),
                    [397., 184.],
                    Self::timecode_window,
                ) {
                    self.ui_state.views.timecode = false;
                }
            } else {
                self.timecode_window(ctx);
            }
        }
        if self.ui_state.views.actions {
            self.action_palette(ctx);
        }
        if self.ui_state.views.action.is_some() {
            self.choose_slide_action(ctx);
        }
        if self.ui_state.views.planning {
            let mut open = true;
            shell(self.tr("Planning Center","Вход в Planning Center"),"studio-planning",ctx,475.,165.).open(&mut open).show(ctx,|ui|{
                ui.heading("Planning Center");
                ui.label(self.tr("Sign in on the provider website. Importing a service plan through this connector is unavailable in this build.",
                    "Вход доступен на сайте сервиса. В этой сборке пока нельзя импортировать план служения из Planning Center."));
                if ui.link(self.tr("Open Planning Center","Открыть Planning Center")).clicked() {
                    self.open_studio_link("https://www.planningcenteronline.com/");
                }
            });
            self.ui_state.views.planning = open;
        }
        if let Some(i) = self.ui_state.views.help {
            self.studio_help(ctx, i);
        }
        if let Some(start) = self.ui_state.views.pointer {
            let elapsed = start.elapsed().as_secs_f32();
            if elapsed > 1.4 {
                self.ui_state.views.pointer = None;
            } else if let Some(pos) = ctx.pointer_hover_pos() {
                let p = ctx.debug_painter();
                let r = 12. + (elapsed * 1.5).fract() * 48.;
                p.circle_stroke(pos, r, Stroke::new(5., Color32::from_black_alpha(150)));
                p.circle_stroke(pos, r, Stroke::new(2.5, Color32::YELLOW));
                ctx.request_repaint();
            }
        }
    }
    fn calendar_window(&mut self, ctx: &Context) {
        let conn = self.client.snapshot();
        let mut catalog =
            serde_json::from_value::<Catalog>(conn.automation.clone()).unwrap_or_default();
        let editable = conn.can_edit_automation();
        let mut changed = false;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut open = true;
        let mut error = None;
        let view = &mut self.ui_state.views;
        shell(
            tr("Calendar", "Календарь"),
            "calendar-tool",
            ctx,
            710.,
            392.,
        )
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(710.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(240., 380.),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_gray(34))
                            .inner_margin(6)
                            .show(ui, |ui| {
                                ui.set_width(228.);
                                ui.set_min_height(371.);
                                let mut enabled = !catalog.calendar_disabled;
                                if ui
                                    .add_enabled(
                                        editable,
                                        egui::Checkbox::new(
                                            &mut enabled,
                                            tr("Calendar enabled", "Календарь включен"),
                                        ),
                                    )
                                    .changed()
                                {
                                    catalog.calendar_disabled = !enabled;
                                    changed = true;
                                }
                                ui.separator();
                                egui::ScrollArea::vertical()
                                    .max_height(294.)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if catalog.schedules.is_empty() {
                                            ui.vertical_centered(|ui| {
                                                ui.add_space(14.);
                                                ui.label(tr("No events", "Событий нет"));
                                            });
                                        }
                                        for event in &catalog.schedules {
                                            let name = catalog
                                                .macros
                                                .iter()
                                                .find(|m| m.id == event.macro_id)
                                                .map_or("?", |m| &m.name);
                                            let date = Local
                                                .timestamp_millis_opt(event.at_unix_millis as i64)
                                                .single()
                                                .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
                                                .unwrap_or_default();
                                            if ui
                                                .selectable_label(
                                                    view.event
                                                        .as_ref()
                                                        .is_some_and(|e| e.0 == event.id),
                                                    format!("{date}\n{name}"),
                                                )
                                                .clicked()
                                            {
                                                view.event = Some((
                                                    event.id.clone(),
                                                    date,
                                                    event.macro_id.clone(),
                                                ));
                                            }
                                        }
                                    });
                                ui.separator();
                                if Icon::Plus
                                    .button(ui, tr("New event", "Новое событие"))
                                    .clicked()
                                {
                                    view.new_event = true;
                                }
                            });
                    },
                );
                ui.vertical(|ui| {
                    ui.set_width(434.);
                    if view.new_event {
                        view.new_event = false;
                        view.event = Some((
                            new_id(),
                            (Local::now() + chrono::Duration::minutes(5))
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string(),
                            catalog
                                .macros
                                .first()
                                .map(|m| m.id.clone())
                                .unwrap_or_default(),
                        ));
                    }
                    if !editable {
                        ui.weak(tr(
                            "Stop the timeline and connect to the show to edit events.",
                            "Для редактирования подключитесь к показу и остановите таймлайн.",
                        ));
                    }
                    let mut close = false;
                    if let Some((id, date, macro_id)) = &mut view.event {
                        ui.heading(tr("Event", "Событие"));
                        ui.label(tr(
                            "Local time · YYYY-MM-DD HH:MM:SS",
                            "Местное время · ГГГГ-ММ-ДД ЧЧ:ММ:СС",
                        ));
                        ui.text_edit_singleline(date);
                        let selected =
                            catalog.macros.iter().find(|m| m.id == *macro_id).map_or(
                                tr("Choose a macro", "Выберите макрос"),
                                |m| m.name.as_str(),
                            );
                        egui::ComboBox::from_id_salt("calendar-macro")
                            .selected_text(selected)
                            .show_ui(ui, |ui| {
                                for m in &catalog.macros {
                                    ui.selectable_value(macro_id, m.id.clone(), &m.name);
                                }
                            });
                        if catalog.macros.is_empty()
                            && ui
                                .button(tr("Create a macro…", "Создать макрос…"))
                                .clicked()
                        {
                            self.show_automation = true;
                            view.automation_tab = Some(0);
                        }
                        if ui
                            .add_enabled(
                                editable && !macro_id.is_empty(),
                                egui::Button::new(tr("Save", "Сохранить")),
                            )
                            .clicked()
                        {
                            let time = NaiveDateTime::parse_from_str(date, "%Y-%m-%d %H:%M:%S")
                                .ok()
                                .and_then(|naive| Local.from_local_datetime(&naive).single());
                            if let Some(t) = time.filter(|time| time > &Local::now()) {
                                if let Some(original) =
                                    catalog.schedules.iter_mut().find(|s| s.id == *id)
                                {
                                    original.macro_id = macro_id.clone();
                                    original.at_unix_millis = t.timestamp_millis() as u64;
                                } else {
                                    catalog.schedules.push(ScheduledMacro {
                                        id: id.clone(),
                                        macro_id: macro_id.clone(),
                                        at_unix_millis: t.timestamp_millis() as u64,
                                        fire_if_past: false,
                                    });
                                }
                                changed = true;
                                close = true;
                            } else {
                                error = Some(tr(
                                    "Select a valid future time",
                                    "Укажите корректное будущее время",
                                ));
                            }
                        }
                        if editable
                            && catalog.schedules.iter().any(|e| e.id == *id)
                            && ui.button(tr("Delete event", "Удалить событие")).clicked()
                        {
                            catalog.schedules.retain(|e| e.id != *id);
                            close = true;
                            changed = true;
                        }
                        if ui.button(tr("Cancel", "Отмена")).clicked() {
                            close = true;
                        }
                    }
                    if close {
                        view.event = None;
                    }
                });
            });
        });
        view.calendar = open;
        if let Some(message) = error {
            self.notify(message.into(), true);
        }
        if changed && let Ok(value) = serde_json::to_value(catalog) {
            self.client.put_json("/automation", value);
        }
    }
    fn timecode_window(&mut self, ctx: &Context) {
        let mut open = true;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let conn = self.client.snapshot();
        let engine = &conn.automation_status["engine"];
        let view = &mut self.ui_state.views;
        shell(tr("Timecode", "Таймкод"), "timecode-tool", ctx, 359., 128.)
            .open(&mut open)
            .show(ctx, |ui| {
                let items = conn.automation["timelines"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let selected = items.iter().find(|t| t["id"] == view.timecode_source);
                let active = engine["running"] == true || engine["paused"] == true;
                let time = engine["position_ms"].as_u64().unwrap_or(0);
                ui.horizontal(|ui| {
                    let mut enabled = active;
                    if ui
                        .add_enabled(
                            conn.can_control_automation() && (selected.is_some() || active),
                            egui::Checkbox::without_text(&mut enabled),
                        )
                        .changed()
                    {
                        if enabled
                            && let Some(item) = selected
                            && let Some(id) = item["id"].as_str()
                        {
                            self.client
                                .post(&format!("/automation/timelines/{id}/start"));
                        } else if !enabled {
                            self.client.post("/automation/stop");
                        }
                    }
                    ui.add_space(64.);
                    let display = if active {
                        format!(
                            "{:02}:{:02}:{:02}:{:02}",
                            time / 3600000,
                            time / 60000 % 60,
                            time / 1000 % 60,
                            time % 1000 * 30 / 1000
                        )
                    } else {
                        "--:--:--:--".into()
                    };
                    ui.label(RichText::new(display).monospace().size(20.));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if Icon::Settings
                            .button(ui, tr("Edit timelines", "Настроить таймлайны"))
                            .clicked()
                        {
                            view.automation_tab = Some(1);
                            self.show_automation = true;
                        }
                    });
                });
                ui.vertical_centered(|ui| {
                    if items.is_empty() {
                        ui.weak(tr("No input configured", "Настройки ввода отсутствуют"));
                    } else {
                        ui.small(tr(
                            "Internal timeline · 30 fps",
                            "Внутренний таймлайн · 30 кадр/с",
                        ));
                    }
                });
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("timecode-source")
                        .width(318.)
                        .selected_text(
                            selected
                                .and_then(|v| v["name"].as_str())
                                .unwrap_or(tr("No timeline", "Нет таймлайна")),
                        )
                        .show_ui(ui, |ui| {
                            for item in &items {
                                if let (Some(id), Some(title)) =
                                    (item["id"].as_str(), item["name"].as_str())
                                {
                                    ui.selectable_value(
                                        &mut view.timecode_source,
                                        id.to_owned(),
                                        title,
                                    );
                                }
                            }
                        });
                    if Icon::Table
                        .button(ui, tr("Select playlist", "Выбрать плейлист"))
                        .clicked()
                    {
                        view.timecode_list.clear();
                    }
                });
                let current = self
                    .workspace
                    .playlists
                    .iter()
                    .find(|p| p.id == view.timecode_list);
                egui::ComboBox::from_id_salt("timecode-playlist")
                    .width(318.)
                    .selected_text(current.map_or(tr("No playlist", "Нет плейлиста"), |p| &p.name))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut view.timecode_list,
                            String::new(),
                            tr("No playlist", "Нет плейлиста"),
                        );
                        for p in &self.workspace.playlists {
                            ui.selectable_value(&mut view.timecode_list, p.id.clone(), &p.name);
                        }
                    });
            });
        let list = view.timecode_list.clone();
        view.timecode = open;
        if !list.is_empty() && self.ui_state.library_scope != LibraryScope::Playlist(list.clone()) {
            self.focus_source(LibraryScope::Playlist(list));
        }
    }
}

impl App {
    fn action_palette(&mut self, ctx: &Context) {
        use DropAction::*;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let clear = |layer| Direct(SlideAction::Clear { layer: Some(layer) });
        let mut open = true;
        let mut assign = None;
        let active = self.slide().map(|s| s.id.clone());
        shell(
            tr(
                "Drag an action to a presentation cue",
                "Перетащите действие на слайд презентации",
            ),
            "action-palette",
            ctx,
            760.,
            460.,
        )
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(760.);
            ui.spacing_mut().item_spacing = vec2(1., 3.);
            let mut block =
                |ui: &mut Ui, title: &str, cells: Vec<(Icon, &str, Option<DropAction>)>| {
                    ui.add_space(8.);
                    ui.label(RichText::new(title).size(18.).strong());
                    ui.add_space(5.);
                    ui.horizontal(|ui| {
                        for (icon, label, action) in cells {
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(94., 66.),
                                if action.is_some() {
                                    Sense::click_and_drag()
                                } else {
                                    Sense::hover()
                                },
                            );
                            if r.hovered() && action.is_some() {
                                ui.painter().rect_filled(rect, 3., Color32::from_gray(71));
                            }
                            let color = if action.is_some() {
                                Color32::WHITE
                            } else {
                                MUTED
                            };
                            icon.paint(ui, rect.center_top() + vec2(0., 18.), 18., color);
                            let mut job = egui::text::LayoutJob::simple(
                                label.to_owned(),
                                egui::FontId::proportional(10.),
                                color,
                                90.,
                            );
                            job.wrap.max_rows = 2;
                            job.halign = egui::Align::Center;
                            let text = ui.painter().layout_job(job);
                            ui.painter()
                                .galley(rect.center_top() + vec2(0., 35.), text, color);
                            if let Some(a) = action {
                                r.dnd_set_drag_payload(a.clone());
                                if r.clicked() {
                                    assign = Some(a);
                                }
                                r.on_hover_text(label);
                            } else {
                                r.on_hover_text(tr(
                                    "Source not connected in this build",
                                    "Источник недоступен в этой сборке",
                                ));
                            }
                        }
                    });
                };
            block(
                ui,
                tr("Clear Actions", "Убрать действия"),
                vec![
                    (
                        Icon::Clear,
                        tr("Clear Group", "Очистить группу"),
                        Some(Group),
                    ),
                    (
                        Icon::Audio,
                        tr("Clear Audio", "Убрать аудио"),
                        Some(Direct(SlideAction::ClearAudio)),
                    ),
                    (
                        Icon::Media,
                        tr("Clear Media", "Убрать мультимедиа"),
                        Some(clear(Layer::Media)),
                    ),
                    (
                        Icon::Video,
                        tr("Clear Video Input", "Убрать видеовход"),
                        Some(clear(Layer::VideoInput)),
                    ),
                    (
                        Icon::Props,
                        tr("Clear Overlay", "Убрать оверлей"),
                        Some(clear(Layer::Props)),
                    ),
                    (
                        Icon::Message,
                        tr("Clear Message", "Убрать сообщения"),
                        Some(clear(Layer::Messages)),
                    ),
                    (
                        Icon::Announcements,
                        tr("Clear Announcements", "Убрать оповещения"),
                        Some(clear(Layer::Announcements)),
                    ),
                    (
                        Icon::Monitor,
                        tr("Clear Slide", "Убрать слайд"),
                        Some(clear(Layer::Slide)),
                    ),
                ],
            );
            block(
                ui,
                tr("Media Actions", "Действия с мультимедиа"),
                vec![
                    (Icon::Media, tr("Media", "Мультимедиа"), Some(Media(false))),
                    (Icon::Audio, tr("Audio", "Аудио"), Some(Media(true))),
                    (Icon::Playlist, tr("Media playlist", "Медиаплейлист"), None),
                    (Icon::Audio, tr("Audio playlist", "Звуковой плейлист"), None),
                    (Icon::Video, tr("Video Input", "Видеовход"), None),
                    (Icon::Live, tr("Audio Input", "Аудиовход"), None),
                    (Icon::Live, tr("Video Stream", "Видеопоток"), None),
                    (Icon::Audio, tr("Audio Stream", "Аудиопоток"), None),
                ],
            );
            block(
                ui,
                tr("Interactive Actions", "Интерактивные действия"),
                vec![
                    (Icon::Stage, tr("Stage", "Сцена"), Some(Stage)),
                    (
                        Icon::Target,
                        tr("Slide destination", "Назначение слайда"),
                        None,
                    ),
                    (Icon::Timer, tr("Timer", "Таймер"), Some(Timer)),
                    (Icon::Props, tr("Overlay", "Оверлей"), Some(Overlay)),
                    (
                        Icon::LookDefault,
                        tr("Audience Look", "Вид зала"),
                        Some(Look),
                    ),
                    (Icon::Message, tr("Message", "Сообщение"), Some(Message)),
                    (Icon::Macro, tr("Macro", "Макрос"), Some(Macro)),
                    (Icon::Live, tr("Capture", "Захват"), None),
                ],
            );
            block(
                ui,
                tr("Advanced Actions", "Расширенные действия"),
                vec![(Icon::Globe, tr("Communication", "Коммуникация"), None)],
            );
            if let Some(id) = &active
                && let Some(actions) = self.workspace.settings.cues.get(id)
            {
                let mut remove = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, action) in actions.iter().enumerate() {
                        let name = match action {
                            SlideAction::Clear { .. }
                            | SlideAction::ClearAudio
                            | SlideAction::Group { .. } => tr("Clear", "Очистка"),
                            SlideAction::Media { .. } => tr("Media", "Медиа"),
                            SlideAction::Message { .. } => tr("Message", "Сообщение"),
                            SlideAction::Timer { .. } => tr("Timer", "Таймер"),
                            SlideAction::Overlay { .. } => tr("Overlay", "Оверлей"),
                            SlideAction::Stage { .. } => tr("Stage", "Сцена"),
                            SlideAction::Look { .. } => tr("Look", "Вид зала"),
                            SlideAction::Macro { .. } => tr("Macro", "Макрос"),
                        };
                        if ui.button(format!("{} {name}  ×", i + 1)).clicked() {
                            remove = Some(i);
                        }
                    }
                });
                if let Some(i) = remove {
                    self.checkpoint();
                    if let Some(v) = self.workspace.settings.cues.get_mut(id) {
                        v.remove(i);
                        if v.is_empty() {
                            self.workspace.settings.cues.remove(id);
                        }
                    }
                }
            }
        });
        if let Some(kind) = assign {
            if let Some(id) = active {
                self.begin_slide_action(id, kind);
            } else {
                self.notify(
                    tr("Choose a slide first", "Сначала выберите слайд").into(),
                    true,
                );
            }
        }
        self.ui_state.views.actions = open;
    }

    fn choose_slide_action(&mut self, ctx: &Context) {
        let Some((id, kind)) = self.ui_state.views.action.take() else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut open = true;
        let mut bind = None;
        let conn = self.client.snapshot();
        shell(
            tr("Select an action", "Выберите действие"),
            "select-cue",
            ctx,
            320.,
            235.,
        )
        .open(&mut open)
        .show(ctx, |ui| {
            let mut choices: Vec<(String, SlideAction)> = vec![];
            match &kind {
                DropAction::Group => {
                    for g in &self.ui_state.clear_groups {
                        choices.push((
                            g.name.clone(),
                            SlideAction::Group {
                                layers: g.layers.clone(),
                                audio: g.audio,
                            },
                        ));
                    }
                }
                DropAction::Media(audio) => {
                    for m in &self.workspace.media {
                        if *audio == (m.kind == MediaKind::Audio) {
                            choices.push((m.name.clone(), SlideAction::Media { id: m.id.clone() }));
                        }
                    }
                }
                DropAction::Look => {
                    for look in &self.workspace.settings.looks {
                        choices.push((
                            look.name.clone(),
                            SlideAction::Look {
                                id: look.id.clone(),
                            },
                        ));
                    }
                }
                DropAction::Stage => {
                    for layout in &self.workspace.stage_layouts {
                        choices.push((
                            layout.name.clone(),
                            SlideAction::Stage {
                                layout: layout.id.clone(),
                            },
                        ));
                    }
                }
                DropAction::Timer => {
                    for timer in &conn.state.timers {
                        choices.push((
                            timer.name.clone(),
                            SlideAction::Timer {
                                id: timer.id.clone(),
                            },
                        ));
                    }
                }
                DropAction::Overlay => {
                    for p in self
                        .workspace
                        .presentations
                        .iter()
                        .filter(|p| p.category == "Props")
                    {
                        for s in &p.slides {
                            choices
                                .push((s.name.clone(), SlideAction::Overlay { id: s.id.clone() }));
                        }
                    }
                }
                DropAction::Macro => {
                    for m in conn.automation["macros"].as_array().into_iter().flatten() {
                        if let (Some(key), Some(name)) = (m["id"].as_str(), m["name"].as_str()) {
                            choices.push((name.into(), SlideAction::Macro { id: key.into() }));
                        }
                    }
                }
                DropAction::Message => {
                    ui.text_edit_multiline(&mut self.message);
                    if ui
                        .add_enabled(
                            !self.message.is_empty(),
                            egui::Button::new(tr("Add", "Назначить")),
                        )
                        .clicked()
                    {
                        bind = Some(SlideAction::Message {
                            text: self.message.clone(),
                        });
                    }
                }
                _ => {}
            }
            if choices.is_empty() && kind != DropAction::Message {
                ui.weak(tr(
                    "Create or import an item first.",
                    "Сначала создайте элемент или импортируйте файл.",
                ));
            }
            egui::ScrollArea::vertical()
                .max_height(380.)
                .show(ui, |ui| {
                    for (title, action) in choices {
                        if ui.button(title).clicked() {
                            bind = Some(action);
                        }
                    }
                });
        });
        if let Some(a) = bind {
            self.bind_action(&id, a);
        } else if open {
            self.ui_state.views.action = Some((id, kind));
        }
    }

    fn studio_help(&mut self, ctx: &Context, i: usize) {
        let mut open = true;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let title = [
            tr("Ekkya Studio Support", "Поддержка Ekkya Studio"),
            tr("Knowledge Base", "База знаний"),
            tr("Status", "Статус Ekkya Studio"),
            tr("Report a Problem", "Сообщить о проблеме"),
            tr("Feedback", "Отправить отзыв"),
            tr("What's New", "Что нового"),
            tr("Release Notes", "Примечания к версии"),
            tr("Training Videos", "Обучающие видео"),
        ][i];
        shell(title,"studio-help",ctx,510.,264.).open(&mut open).show(ctx,|ui|{
            let conn=self.client.snapshot();
            ui.horizontal(|ui|{
                let (rect,_)=ui.allocate_exact_size(vec2(40.,40.),Sense::hover());crate::brand::mark(ui,rect,None);
                ui.heading(format!("Ekkya Studio  {}",env!("CARGO_PKG_VERSION")));
            });
            ui.separator();
            match i{
                0=>{
                    ui.label(tr("For a local problem report, describe the last steps you took and what appeared on screen.",
                        "Опишите последние действия и то, что появилось на экране. Отчёт можно сохранить в файл."));
                    if ui.button(tr("Report a problem…","Сообщить о проблеме…")).clicked(){self.ui_state.views.help=Some(3);}
                    if ui.button(tr("Check output status","Проверить состояние экранов")).clicked(){self.ui_state.views.help=Some(2);}
                    if ui.button(tr("Training Videos","Обучающие видео")).clicked(){self.ui_state.views.help=Some(7);}
                }
                1=>{
                    ui.label(tr("Create a presentation with Ctrl+N. Select a slide to send it to the audience. Ctrl+E edits it and Ctrl+S returns to Show.",
                        "Создайте презентацию по Ctrl+N. Щелчок по слайду выводит его в зал. Ctrl+E открывает редактор, Ctrl+S возвращает к показу."));
                    ui.label(tr("Use the Screens menu to assign outputs. Windowed outputs can run with the projectors turned off. Close a window with Esc.",
                        "В меню «Экраны» назначьте выходы. Для репетиции откройте отдельные окна зала и сцены через «Окно». Esc закрывает только выбранное окно вывода."));
                    if ui.button(tr("Key Mappings…","Назначения клавиш…")).clicked(){self.open_keyboard_mapping_editor(ctx);}
                    features_link(ui,ru);
                    if ui.button(tr("Show startup guide","Открыть приветствие")).clicked(){self.show_welcome=true;}
                }
                7=>{
                    ui.label(tr("Offline lessons with Russian captions. Opening a lesson leaves the live slide unchanged.",
                        "Видеоуроки с русскими подписями открываются в отдельном проигрывателе. Показ слайдов продолжится."));
                    ui.add_space(8.);
                    for (filename, label, desc) in [
                        ("slides.mp4",tr("01   Present slides","01   Показ слайдов"),
                            tr("Go forward and back, switch views, clear individual layers.",
                               "Переключение слайдов, режимы просмотра и очистка отдельных слоёв.")),
                        ("outputs.mp4",tr("02   Audience and stage","02   Зал и сцена"),
                            tr("Open two independent output windows and run the timer.",
                               "Как открыть два независимых окна и управлять таймером."))
                    ] {
                        if ui.button(label).clicked() {
                            let path=std::env::current_exe().ok()
                                .and_then(|path|path.parent().map(|p|p.join(if cfg!(target_os="macos"){"../Resources/lessons"}
                                    else if cfg!(target_os="windows"){"resources/lessons"}else{"../share/lessons"})))
                                .map(|dir|dir.join(filename));
                            #[cfg(debug_assertions)]
                            let path=path.filter(|p|p.is_file()).or_else(|| Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/lessons").join(filename)));
                            match path.as_deref().filter(|p|p.is_file()) {
                                Some(p) => if let Err(e)=open::that_detached(p) {
                                    self.notify(format!("{}  {e}",tr("Cannot open the video","Не удалось открыть видео")),true);
                                },
                                None => self.notify(tr("Install the complete application to view these videos.","Для просмотра видео установите полный пакет приложения.").into(),true)
                            }
                        }
                        ui.weak(desc);
                        ui.add_space(6.);
                    }
                }
                2=>{
                    ui.label(if conn.connected{tr("Show connected","Показ подключён")}else{tr("Show disconnected","Показ отключён")});
                    for (id,w)in &conn.displays.windows{
                        let name=conn.state.outputs.iter().find(|o|o.id==*id||Some(&o.id)==w.source.as_ref()).map_or("?",|o|&o.name);
                        ui.label(format!("{name}    {} × {}    {} {}",w.width,w.height,w.frames,tr("frames","кадров")));
                        if let Some(e)=&w.error{ui.colored_label(Color32::LIGHT_RED,e);}
                    }
                    if let Some(e)=conn.error.or(conn.state.last_error){ui.colored_label(Color32::LIGHT_RED,e);}
                    if !conn.connected&&ui.button(tr("Reconnect","Восстановить соединение")).clicked(){self.retry_show();}
                }
                3|4=>{
                    ui.label(tr("Your report stays on this computer. Copy or save it for review.","Текст останется на компьютере. Скопируйте его или сохраните в файл для проверки."));
                    ui.add(egui::TextEdit::multiline(&mut self.ui_state.views.feedback).desired_width(485.).desired_rows(6));
                    let report=format!("Ekkya Studio {} • {}\n{}\n",env!("CARGO_PKG_VERSION"),std::env::consts::OS,self.ui_state.views.feedback);
                    ui.horizontal(|ui|{
                        if ui.button(tr("Copy","Копировать")).clicked(){ctx.copy_text(report.clone());}
                        if ui.button(tr("Save…","Сохранить…")).clicked()&&let Some(path)=rfd::FileDialog::new().set_file_name("Ekkya-Feedback.txt").save_file()
                            &&let Err(e)=presenter_store::atomic_write(&path,report.as_bytes()){self.notify(e.to_string(),true);}
                    });
                }
                6=>release_notes(ui,ru),
                _=>{
                    ui.label(tr("Choose a book, chapter and verse on one screen. Highlight words and set separate styles for the passage and its reference.",
                        "Выбирайте книгу, главу и стих на одном экране. Выделяйте слова и настраивайте стиль отрывка и ссылки по отдельности."));
                    ui.label(tr("Find instructions, shortcuts and examples in Help → All features. You can present offline without signing in.",
                        "Инструкции, сочетания клавиш и примеры доступны в меню «Справка → Все возможности». Показывайте слайды без интернета и входа в аккаунт."));
                    features_link(ui,ru);
                }
            }
        });
        if !open {
            self.ui_state.views.help = None;
        }
    }
}

pub(crate) fn features_link(ui: &mut egui::Ui, ru: bool) {
    let label = if ru {
        "Все возможности ↗"
    } else {
        "All features ↗"
    };
    if ui.link(label).clicked() {
        let _ = open::that_detached(crate::online::FEATURES);
    }
}

pub(crate) fn release_notes(ui: &mut egui::Ui, ru: bool) {
    let tr = |en, russian| if ru { russian } else { en };
    ui.label(tr(
        "Right-click a media cue and choose Inspector to preview it, trim video and audio, or set its scale, rotation and transition.",
        "Щёлкните по медиа правой кнопкой и выберите «Инспектор». Здесь можно просмотреть файл, обрезать видео и звук, настроить масштаб, поворот и переход.",
    ));
    ui.label(tr(
        "Remaining audio time and capture status are available in the stage layout editor.",
        "В схему сцены можно добавить оставшееся время аудио и статус захвата.",
    ));
    ui.label(tr(
        "Compare Bible translations side by side. Style the passage, reference and translation separately.",
        "Сравнивайте переводы Библии рядом. Оформляйте текст, ссылку и название перевода отдельно.",
    ));
    ui.label(tr(
        "Connect your Ekkya profile in Settings and check for verified updates.",
        "В настройках можно подключить профиль Ekkya и проверить наличие обновлений.",
    ));
    features_link(ui, ru);
}
