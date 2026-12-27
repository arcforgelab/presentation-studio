//! Preview, measured audio meters, real media transport and Show Controls.
use super::*;
use presenter_media::transport::{Channel, TransportAction, TransportStatus};

impl App {
    pub(crate) fn clear_selected_layers(&self) {
        self.client.command(Command::ClearGroup {
            layers: self.ui_state.clear_group_layers.clone(),
            audio: self.ui_state.clear_group_audio,
        });
    }
    pub(crate) fn preview_panel(&mut self, root: &mut egui::Ui) {
        let desktop = self.ui_state.desktop_layout;
        let panel = egui::Panel::right("output_preview")
            .default_size(self.ui_state.right_width)
            .min_size(280.0).max_size(((root.available_width()-950.)*0.55+293.).clamp(280.,800.)).resizable(true)
            .frame(egui::Frame::new().fill(HEADER))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(1.0, 0.0);
                let snapshot = self.client.snapshot();
                let mut state = snapshot.state.clone();
                let chosen = state.outputs.iter().find(|o| o.id == self.ui_state.preview_output).cloned().or_else(|| state.outputs.iter().find(|o| o.role == ScreenRole::Audience).cloned());
                if let Some(output) = &chosen {
                    self.ui_state.preview_output = output.id.clone();
                    if output.role==ScreenRole::Audience{self.workspace.compose_look(&mut state,output);}
                    if let Some(background)=output.calibration.background{state.screen_color=background;}
                    for (layer, visible) in &output.layers {
                        let global = state.layers.get(layer).copied().unwrap_or(true);
                        state.layers.insert(*layer, global && *visible);
                    }
                }
                let preview_baseline = ((ui.available_width() - if desktop{62.}else{74.}).max(100.0) * 9.0 / 16.0).max(150.0);
                let scale = if self.ui_state.preview_height_fraction.is_finite() { (self.ui_state.preview_height_fraction / 0.5).clamp(0.6, 1.5) } else { 1.0 };
                let preview_height = (preview_baseline * scale).clamp(140.,(ui.available_height()-390.).max(140.));
                let frame_height = preview_height + if desktop{58.}else{35.};
                ui.horizontal_top(|ui| {
                    let width = (ui.available_width() - if desktop{62.}else{72.}).max(100.0);
                    let (outer, _) = ui.allocate_exact_size(Vec2::new(width, frame_height), Sense::hover());
                    ui.painter().rect_filled(outer, 0.0, if desktop{Color32::from_gray(66)}else{DETAIL});
                    let image_bounds = egui::Rect::from_min_max(outer.min + Vec2::new(0.0,if desktop{29.}else{17.}), egui::pos2(outer.right(), outer.bottom()-if desktop{29.}else{18.}));
                    ui.painter().rect_filled(image_bounds, 0.0, Color32::BLACK);
                    let meter_width = 13.0;
                    let rect=if let Some(output)=chosen.as_ref(){
                        let [w,h]=output.logical_size();
                        presenter_render::fit_rect(image_bounds, w as f32,h as f32)
                    }else{image_bounds};
                    if chosen.as_ref().is_some_and(|o| o.role == ScreenRole::Stage) {
                        let now = chrono::Local::now();
                        let clock = StageClock { hour24: chrono::Timelike::hour(&now) as u8, minute: chrono::Timelike::minute(&now) as u8, second: chrono::Timelike::second(&now) as u8 };
                        if let Some(layout) = chosen.as_ref().and_then(|o| state.stage_assignments.get(&o.id)).and_then(|id| state.stage_layouts.iter().find(|l| &l.id == id)) { crate::stage_editor::StageScreens { workspace: &self.workspace, connection: &snapshot, planes: &mut self.stage_preview_planes }.paint(&mut self.renderer, ui, rect, layout, &state, clock); }
                        else { self.renderer.paint_builtin_stage(ui, rect, &state, clock); }
                    } else { Self::paint_output_preview(&mut self.renderer, &mut self.preview_planes, ui, rect, &snapshot, &state); }
                    if let Some(config)=&chosen && state.test.matches(config)&&(state.test.shown||state.test.identify){
                        self.renderer.test_card(ui,rect,&state.test,config,ui.input(|i|i.time as f32));
                        if state.test.shown&&state.test.pattern.animated(){ui.ctx().request_repaint_after(Duration::from_millis(32));}
                    }
                    paint_meters(ui, egui::Rect::from_min_size(image_bounds.min, Vec2::new(meter_width, image_bounds.height())),snapshot.transport(self.ui_state.transport),self.workspace.language=="ru");
                    let (group_slot,_) = ui.allocate_exact_size(Vec2::new(if desktop{26.}else{28.},frame_height),Sense::hover());
                    ui.painter().rect_filled(group_slot,0.0,if desktop&&(state.media.is_some()||state.current.is_some()||state.audio.is_some()||!state.message.is_empty()||!state.overlays.is_empty()){Color32::from_rgb(86,26,30)}else{Color32::from_gray(18)});
                    self.clear_group_control(ui,group_slot.center());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (layer, icon, en, ru) in [
                            (None, Icon::Audio, "Clear audio", "Остановить аудио"),
                            (Some(Layer::Messages), Icon::Message, "Clear messages", "Очистить титры"),
                            (Some(Layer::Props), Icon::Props, "Clear props", "Очистить объекты"),
                            (Some(Layer::Announcements), Icon::Announcements, "Clear announcements", "Очистить объявления"),
                            (Some(Layer::Slide), Icon::Slide, "Clear slide", "Очистить слайд"),
                            (Some(Layer::Media), Icon::Media, "Clear media", "Очистить медиа"),
                            (Some(Layer::VideoInput), Icon::Video, "Clear live video", "Очистить видеовход"),
                        ] {
                            let (rect,response)=ui.allocate_exact_size(Vec2::new(if desktop{34.}else{41.},frame_height/7.),Sense::click());
                            let occupied=match layer{
                                None=>state.audio.is_some(),
                                Some(Layer::Media)=>state.media.is_some(),
                                Some(Layer::Slide)=>state.current.is_some(),
                                Some(Layer::Messages)=>!state.message.is_empty(),
                                Some(layer)=>state.overlays.get(&layer).is_some_and(|slides|!slides.is_empty()),
                            };
                            ui.painter().rect_filled(rect,0.,if desktop&&occupied{Color32::from_rgb(87,27,30)}else{Color32::from_gray(if response.hovered(){52}else{18})});
                            ui.painter().hline(rect.x_range(),rect.bottom(),Stroke::new(1.,LINE));
                            let icon=if desktop&&layer==Some(Layer::Slide){Icon::Monitor}else{icon};
                            icon.paint(ui,rect.center(),if desktop{16.}else{18.},if response.hovered()||desktop&&occupied{Color32::WHITE}else if occupied{BLUE}else if desktop{Color32::from_gray(93)}else{MUTED});
                            if response.on_hover_text(self.tr(en,ru)).clicked() && snapshot.connected{
                                self.client.command(layer.map_or(Command::ClearAudio,|l|Command::Clear{layer:Some(l)}));
                            }
                        }
                    });
                });
                egui::Frame::new().fill(Color32::from_rgb(18,18,18)).show(ui,|ui| { ui.set_width(ui.available_width()); ui.horizontal(|ui| {
                    ui.set_min_height(if desktop{28.}else{22.});
                    if desktop{ui.add_space(22.);}
                    let style = ui.style_mut();
                    style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    egui::ComboBox::from_id_salt("preview_screen_selector")
                        .selected_text(chosen.as_ref().map(|o| o.name.as_str()).unwrap_or(self.tr("Screen", "Экран")))
                        .width(100.0)
                        .show_ui(ui, |ui| { for output in &snapshot.state.outputs { ui.selectable_value(&mut self.ui_state.preview_output, output.id.clone(), &output.name); } });

                }); });
                let separator = egui::Rect::from_min_size(ui.cursor().min - Vec2::new(0.0,2.0), Vec2::new(ui.available_width(),5.0));
                let response = ui.interact(separator,ui.id().with("preview_size_handle"),Sense::drag());
                let response = response.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text(self.tr("Resize preview · double-click to reset", "Размер предпросмотра · двойной щелчок для сброса"));
                if response.dragged() { self.ui_state.preview_height_fraction = (self.ui_state.preview_height_fraction + ui.ctx().input(|i| i.pointer.delta().y) / preview_baseline * 0.5).clamp(0.3, 0.75); }
                if response.double_clicked() { self.ui_state.preview_height_fraction = 0.5; }
                if response.hovered() || response.dragged() { ui.painter().rect_filled(separator, 0.0, LINE); }
                self.media_transport_controls(ui, &snapshot);
            let tab=self.show_control_tabs(ui,desktop);
            if desktop {
                match tab {
                    ShowControl::Timers=>return self.timers_panel(ui,&snapshot),
                    ShowControl::Stage=>return self.desktop_stage_panel(ui,&snapshot),
                    ShowControl::Audio=>return self.audio_bin(ui),
                    ShowControl::Macros=>return self.macro_panel(ui,&snapshot),
                    ShowControl::Props=>return self.props_panel(ui,&snapshot),
                    ShowControl::Messages=>return self.messages_panel(ui,&snapshot),
                }
            }
            ui.add_space(3.0);
            egui::ScrollArea::vertical().id_salt(("show_controls",tab as u8)).auto_shrink([false,false]).show(ui,|ui|{
                egui::Frame::new().fill(HEADER).inner_margin(if tab == ShowControl::Audio { 0 } else { 7 }).show(ui,|ui|{
                    ui.set_min_width(ui.available_width());
                    match tab{
                        ShowControl::Audio=>self.audio_bin(ui),
                        ShowControl::Stage=>{
                            section_header(ui,self.tr("STAGE","СЦЕНА"));ui.label(self.tr("Stage message","Сообщение на сцену"));ui.add(egui::TextEdit::multiline(&mut self.stage_message).desired_rows(3).desired_width(f32::INFINITY));
                            ui.horizontal(|ui|{if ui.button(self.tr("Show","Показать")).clicked(){self.client.command(Command::SetStageMessage{text:self.stage_message.clone()});}
if ui.button(self.tr("Clear","Скрыть")).clicked(){self.client.command(Command::SetStageMessage{text:String::new()});}});
                            ui.separator();
                            self.stage_assignment_controls(ui, &snapshot);
                            if ui.button(self.tr("Stage Editor…", "Редактор сцены…")).clicked() { self.show_stage_editor = true; }
                            if ui.button(self.tr("Configure Stage…","Настроить сцену…")).clicked(){self.open_screen_configuration();}
                        }
                        ShowControl::Timers=>{
                            section_header(ui,self.tr("TIMERS","ТАЙМЕРЫ"));
                            self.existing_countdown_rows(ui, &state.timers, snapshot.connected);
                            ui.separator();ui.text_edit_singleline(&mut self.timer_name);ui.add(egui::DragValue::new(&mut self.timer_seconds).range(0.0..=86400.0).suffix(" s"));if ui.add_enabled(snapshot.connected && self.timer_seconds>0.0 && !self.timer_name.trim().is_empty(),egui::Button::new(self.tr("Start countdown","Запустить отсчёт"))).clicked(){self.client.command(Command::SetTimer{timer:ShowTimer{timing: Default::default(), local_minute:None,id:new_id(),name:self.timer_name.clone(),duration_seconds:self.timer_seconds,remaining_seconds:self.timer_seconds,running:true}});}
                        }
                        ShowControl::Messages=>{
                            section_header(ui,self.tr("MESSAGES","ТИТРЫ"));ui.add(egui::TextEdit::multiline(&mut self.message).desired_rows(4).desired_width(f32::INFINITY));ui.horizontal(|ui|{if ui.button(self.tr("Show","Показать")).clicked(){self.client.command(Command::SetMessage{text:self.message.clone()});}
if ui.button(self.tr("Clear","Скрыть")).clicked(){self.client.command(Command::Clear{layer:Some(Layer::Messages)});}});
                        }
                        ShowControl::Props=>{
                            section_header(ui,self.tr("PROPS / OVERLAYS","ОБЪЕКТЫ / НАЛОЖЕНИЯ"));
                            for(layer,en,ru)in[(Layer::Props,"Props","Объекты"),(Layer::Announcements,"Announcements","Объявления"),(Layer::Mask,"Mask","Маска")]{ui.horizontal(|ui|{if ui.button(self.tr(en,ru)).on_hover_text(self.tr("Show selected slide on this layer","Показать выбранный слайд на этом слое")).clicked()&&let Some(slide)=self.slide(){self.client.command(Command::SetOverlay{layer,slides:vec![slide.clone()]});}
if Icon::Clear.button(ui,self.tr("Clear layer","Очистить слой")).clicked(){self.client.command(Command::Clear{layer:Some(layer)});}});}
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                if ui.button(self.tr("Props Editor…", "Редактор объектов…")).clicked(){self.open_overlay_editor(Layer::Props);}
                                if ui.button(self.tr("Masks Editor…", "Редактор масок…")).clicked(){self.open_overlay_editor(Layer::Mask);}
                            });
                            if ui.button(self.tr("Edit Looks / layer routing…","Looks / маршрутизация слоёв…")).clicked(){self.open_audience_looks();}
                        }
                        ShowControl::Macros=>{
                            section_header(ui,self.tr("MACROS","МАКРОСЫ"));
                            let macros=snapshot.automation["macros"].as_array().cloned().unwrap_or_default();for item in &macros{let name=item["name"].as_str().unwrap_or("Macro");if ui.add_enabled(snapshot.can_control_automation(),egui::Button::new(name).min_size(Vec2::new(ui.available_width(),38.0))).clicked()&&let Some(id)=item["id"].as_str(){self.client.post(&format!("/automation/macros/{id}/trigger"));}}
                            if macros.is_empty(){ui.label(self.tr("Create a macro from the selected slide or message.","Создайте макрос из выбранного слайда или титра."));}
if ui.button(self.tr("Edit macros and timeline…","Макросы и таймлайн…")).clicked(){self.show_automation=true;}
                        }
                    }
                    if let Some(error)=&state.last_error{ui.colored_label(Color32::LIGHT_RED,error);}
                });
            });
            });
        self.ui_state.right_width = panel.response.rect.width();
    }

    fn clear_group_control(&mut self, ui: &mut egui::Ui, center: egui::Pos2) {
        let rect = egui::Rect::from_center_size(center, Vec2::splat(18.0));
        let response = ui
            .interact(rect, ui.id().with("preview_clear_group"), Sense::click())
            .on_hover_text(self.tr(
                "Clear group · right-click to configure",
                "Очистить группу · настройка правой кнопкой",
            ));
        let preset = self.ui_state.selected_group();
        let color = if response.hovered() {
            Color32::WHITE
        } else {
            preset.tint.map_or(Color32::from_gray(205), |[r, g, b]| {
                Color32::from_rgb(r, g, b)
            })
        };
        if preset.icon != 0 {
            preset.icon().paint(ui, center, 16., color);
        } else {
            ui.painter().circle_filled(center, 8.0, color);
            for sign in [-1.0, 1.0] {
                ui.painter().line_segment(
                    [
                        center + Vec2::new(-3.5, -3.5 * sign),
                        center + Vec2::new(3.5, 3.5 * sign),
                    ],
                    Stroke::new(1.5, Color32::from_rgb(42, 42, 42)),
                );
            }
        }
        if response.clicked() {
            self.clear_selected_layers();
        }
        response.context_menu(|ui| {
            if ui
                .button(self.tr("Configure Clear Groups…", "Настроить очистку групп…"))
                .clicked()
            {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("clear-group-menu-settings"), true));
                ui.close();
            }
            for i in 0..self.ui_state.clear_groups.len() {
                if ui
                    .selectable_label(
                        self.ui_state.clear_index == i,
                        &self.ui_state.clear_groups[i].name,
                    )
                    .clicked()
                {
                    self.ui_state.remember_group();
                    self.ui_state.choose_group(i);
                    ui.close();
                }
            }
            ui.separator();
            ui.label(self.tr("Clear group layers", "Слои группы очистки"));
            let audio = self.tr("Audio", "Аудио");
            ui.checkbox(&mut self.ui_state.clear_group_audio, audio);
            for layer in Layer::ALL.into_iter().filter(|l| *l != Layer::ScreenColor) {
                let mut enabled = self.ui_state.clear_group_layers.contains(&layer);
                if ui
                    .checkbox(
                        &mut enabled,
                        layer_name(layer, self.workspace.language == "ru"),
                    )
                    .changed()
                {
                    if enabled {
                        self.ui_state.clear_group_layers.push(layer);
                    } else {
                        self.ui_state.clear_group_layers.retain(|l| *l != layer);
                    }
                }
            }
        });
    }

    pub(crate) fn media_transport_action(
        &self,
        expected_id: Option<&str>,
        action: TransportAction,
    ) {
        let snapshot = self.client.snapshot();
        let channel = self.ui_state.transport;
        let status = snapshot.transport(channel);
        if snapshot.connected
            && (status.available
                || (matches!(action, TransportAction::Play) && status.error.is_some()))
            && status.media_id.as_deref() == expected_id
            && snapshot.asset(channel).map(|m| m.id.as_str()) == expected_id
            && let Some(id) = expected_id
        {
            let mut value = serde_json::to_value(action).unwrap();
            value["media_id"] = id.into();
            self.client.put_json(channel.transport(), value);
        }
    }
    fn media_transport_controls(&mut self, ui: &mut egui::Ui, snapshot: &client::Connection) {
        egui::Frame::new()
            .fill(Color32::from_rgb(47, 47, 47))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(if self.ui_state.desktop_layout {
                    155.
                } else {
                    143.
                });
                let body_origin = ui.cursor().min;
                let channel_bg = egui::Rect::from_min_size(
                    ui.cursor().min - Vec2::new(8.0, 5.0),
                    Vec2::new(ui.available_width() + 16.0, 30.0),
                );
                ui.painter()
                    .rect_filled(channel_bg, 0.0, Color32::from_rgb(35, 35, 35));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.;
                    ui.add_space((ui.available_width() - 78.).max(0.) * 0.5);
                    for (channel, icon, en, ru) in [
                        (
                            Channel::Background,
                            Icon::Monitor,
                            "Slide media",
                            "Медиа слайда",
                        ),
                        (
                            Channel::Announcements,
                            Icon::Announcements,
                            "Announcement media",
                            "Медиа объявлений",
                        ),
                        (Channel::Audio, Icon::Audio, "Audio", "Аудио"),
                    ] {
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::new(25., 19.), Sense::click());
                        if response.clicked() {
                            self.ui_state.transport = channel;
                        }
                        let selected = self.ui_state.transport == channel;
                        let color = if selected {
                            BLUE
                        } else if response.hovered() {
                            Color32::WHITE
                        } else {
                            MUTED
                        };
                        icon.paint(ui, rect.center(), 17., color);
                        if snapshot.asset(channel).is_some() {
                            ui.painter().circle_filled(
                                rect.right_top(),
                                2.,
                                if snapshot.transport(channel).error.is_some() {
                                    ORANGE
                                } else {
                                    GREEN
                                },
                            );
                        }
                        response.on_hover_text(self.tr(en, ru));
                    }
                });
                let channel = self.ui_state.transport;
                let status = snapshot.transport(channel);
                let asset = snapshot.asset(channel);
                let active = snapshot.connected
                    && status.available
                    && asset.is_some_and(|m| Some(&m.id) == status.media_id.as_ref());
                let name = asset.map(|m| m.name.as_str()).unwrap_or("");
                let preparing = snapshot.connected
                    && !active
                    && status.error.is_none()
                    && asset.is_some_and(|m| {
                        m.kind != MediaKind::Image && Some(&m.id) == status.media_id.as_ref()
                    });
                let label = if preparing {
                    format!("{} · {name}", self.tr("Loading…", "Загрузка…"))
                } else {
                    name.to_owned()
                };
                let width = ui.available_width();
                // The reference keeps the seek line and buttons at stable positions
                // even when no asset name or time labels are present.
                let name_rect = egui::Rect::from_min_size(
                    body_origin + Vec2::new(0.0, 30.0),
                    Vec2::new(width, 16.0),
                );
                ui.put(
                    name_rect,
                    egui::Label::new(RichText::new(label).size(11.0).color(MUTED)).truncate(),
                );
                let duration = status.duration_seconds.unwrap_or(0.0).max(0.0);
                let mut position = status.position_seconds.min(duration).max(0.0);
                let timeline_rect = egui::Rect::from_min_size(
                    body_origin + Vec2::new(0.0, 56.0),
                    Vec2::new(width, 17.0),
                );
                if active && duration > 0.0 {
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt(("media_transport_seek", channel, status.media_id.as_deref()))
                            .max_rect(timeline_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        |ui| {
                            ui.set_clip_rect(timeline_rect.intersect(ui.clip_rect()));
                            ui.spacing_mut().slider_width = width;
                            ui.spacing_mut().interact_size.y = 17.0;
                            let response = ui.add_sized(
                                [width, 17.0],
                                egui::Slider::new(&mut position, 0.0..=duration.max(0.001))
                                    .show_value(false),
                            );
                            if let Some(asset) = asset {
                                media::markers::ticks(ui, response.rect, asset, duration);
                            }
                            let draft_id = ui.id().with((
                                "media_seek_draft",
                                channel,
                                status.media_id.as_deref(),
                            ));
                            if response.dragged() {
                                ui.data_mut(|data| data.insert_temp(draft_id, position));
                            }
                            if response.drag_stopped()
                                || response.clicked()
                                || (response.changed() && !response.dragged())
                            {
                                let seconds = if response.drag_stopped() {
                                    ui.data_mut(|data| data.remove_temp::<f64>(draft_id))
                                        .unwrap_or(position)
                                } else {
                                    position
                                };
                                self.media_transport_action(
                                    status.media_id.as_deref(),
                                    TransportAction::Seek { seconds },
                                );
                            }
                        },
                    );
                } else {
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(timeline_rect.center(), Vec2::new(width, 6.0)),
                        3.0,
                        Color32::from_rgb(65, 65, 65),
                    );
                }
                if asset.is_some_and(|m| m.kind != MediaKind::Image) {
                    let time_y = body_origin.y + 82.0;
                    ui.painter().text(
                        egui::pos2(body_origin.x, time_y),
                        egui::Align2::LEFT_CENTER,
                        media_time(status.position_seconds),
                        egui::FontId::proportional(9.0),
                        MUTED,
                    );
                    let remaining = if duration > 0.0 {
                        format!(
                            "−{}",
                            media_time((duration - status.position_seconds).max(0.0).ceil())
                        )
                    } else {
                        "—:—".into()
                    };
                    ui.painter().text(
                        egui::pos2(body_origin.x + width, time_y),
                        egui::Align2::RIGHT_CENTER,
                        remaining,
                        egui::FontId::proportional(9.0),
                        MUTED,
                    );
                }
                let buttons_rect = egui::Rect::from_min_size(
                    body_origin + Vec2::new(0.0, 80.0),
                    Vec2::new(width, 35.0),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("media_transport_buttons")
                        .max_rect(buttons_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_clip_rect(buttons_rect.intersect(ui.clip_rect()));
                        ui.add_enabled_ui(active, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space((ui.available_width() - 206.0).max(0.0) * 0.5);
                                if transport_button(
                                    ui,
                                    TransportGlyph::Back,
                                    self.tr("Back 15 seconds", "Назад на 15 секунд"),
                                )
                                .clicked()
                                {
                                    self.media_transport_action(
                                        status.media_id.as_deref(),
                                        TransportAction::SeekRelative { seconds: -15.0 },
                                    );
                                }
                                if transport_button(
                                    ui,
                                    if status.playing {
                                        TransportGlyph::Pause
                                    } else {
                                        TransportGlyph::Play
                                    },
                                    self.tr("Play / pause media", "Воспроизведение / пауза медиа"),
                                )
                                .clicked()
                                {
                                    self.media_transport_action(
                                        status.media_id.as_deref(),
                                        if status.playing {
                                            TransportAction::Pause
                                        } else {
                                            TransportAction::Play
                                        },
                                    );
                                }
                                if transport_button(
                                    ui,
                                    TransportGlyph::Forward,
                                    self.tr("Forward 15 seconds", "Вперёд на 15 секунд"),
                                )
                                .clicked()
                                {
                                    self.media_transport_action(
                                        status.media_id.as_deref(),
                                        TransportAction::SeekRelative { seconds: 15.0 },
                                    );
                                }
                                let end = transport_button(
                                    ui,
                                    TransportGlyph::End(self.ui_state.go_to_end_seconds),
                                    self.tr(
                                        "Go to end · right-click to set remaining seconds",
                                        "К концу · настройка остатка правой кнопкой",
                                    ),
                                );
                                if end.clicked() {
                                    self.media_transport_action(
                                        status.media_id.as_deref(),
                                        TransportAction::GoToEnd {
                                            seconds_before: self.ui_state.go_to_end_seconds,
                                        },
                                    );
                                }
                                end.context_menu(|ui| {
                                    ui.label(self.tr("Seconds before end", "Секунд до конца"));
                                    ui.add(
                                        egui::DragValue::new(&mut self.ui_state.go_to_end_seconds)
                                            .range(0.0..=3600.0)
                                            .speed(1.0),
                                    );
                                });
                                if let Some(asset) = asset
                                    && let Some(seconds) = media::markers::jump_menu(
                                        ui,
                                        asset,
                                        duration,
                                        self.workspace.language == "ru",
                                    )
                                {
                                    self.media_transport_action(
                                        Some(&asset.id),
                                        TransportAction::Seek { seconds },
                                    );
                                }
                            });
                        });
                    },
                );
                if let Some(error) = &status.error {
                    let retry = egui::Rect::from_min_size(
                        body_origin + Vec2::new((width - 90.).max(0.), 118.),
                        Vec2::new(90., 22.),
                    );
                    if ui
                        .put(retry, egui::Button::new(self.tr("Retry", "Повторить")))
                        .clicked()
                    {
                        self.media_transport_action(
                            status.media_id.as_deref(),
                            TransportAction::Play,
                        );
                    }
                    let error_rect = egui::Rect::from_min_size(
                        body_origin + Vec2::new(0.0, 120.0),
                        Vec2::new((width - 96.).max(20.), 18.0),
                    );
                    ui.put(
                        error_rect,
                        egui::Label::new(RichText::new(error).size(10.0).color(Color32::LIGHT_RED))
                            .truncate(),
                    )
                    .on_hover_text(error);
                }
            });
    }
    pub(crate) fn paint_output_preview(
        renderer: &mut Renderer,
        planes: &mut [media_surface::LiveSurface; 2],
        ui: &mut egui::Ui,
        rect: egui::Rect,
        snapshot: &client::Connection,
        state: &LiveState,
    ) {
        if state.layers.get(&Layer::ScreenColor) != Some(&false) {
            let [r, g, b, a] = state.screen_color;
            ui.painter()
                .rect_filled(rect, 0., Color32::from_rgba_unmultiplied(r, g, b, a));
        }
        let clock = ui.input(|i| i.time);
        let media = state.media.is_some() && state.layers.get(&Layer::Media) != Some(&false);
        // Both decoded streams are shared by the logical outputs. Keep their
        // textures across layer changes, but never draw a disabled plane.
        let source = if state.media.is_some() {
            snapshot.preview.as_ref()
        } else {
            None
        };
        planes[0].select(source, state.media_transition_ms, clock);
        if media {
            planes[0].paint(ui, rect, false);
        }
        if !state.stage_only
            && state.layers.get(&Layer::Slide).copied().unwrap_or(true)
            && let Some(slide) = &state.current
        {
            renderer.paint_slide(
                ui,
                rect,
                slide,
                &RenderOptions {
                    transparent_background: state.ignore_background,
                    build_opacity: slide.build_factors(&state.builds).0,
                    ..Default::default()
                },
            );
        }
        if media {
            planes[0].paint(ui, rect, true);
        }
        let source = if state.announcement_media.is_some() {
            snapshot.announcement_preview.as_ref()
        } else {
            None
        };
        planes[1].select(source, 0, clock);
        if state.layers.get(&Layer::Announcements) != Some(&false) {
            planes[1].paint(ui, rect, false);
            planes[1].paint(ui, rect, true);
        }
        for layer in [Layer::Announcements, Layer::Props] {
            if state.layers.get(&layer).copied().unwrap_or(true)
                && let Some(slides) = state.overlays.get(&layer)
            {
                for slide in slides {
                    renderer.paint_slide(
                        ui,
                        rect,
                        slide,
                        &RenderOptions {
                            opacity: if layer == Layer::Props {
                                state.prop_opacity(&slide.id)
                            } else {
                                1.
                            },
                            ..Default::default()
                        },
                    );
                }
            }
        }
        let messages = state.layers.get(&Layer::Messages).copied().unwrap_or(true);
        if messages && let Some(slide) = state.message_slide() {
            renderer.paint_slide(ui, rect, &slide, &RenderOptions::default());
        } else if !state.message.is_empty() && messages {
            let banner = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - rect.height() * 0.14),
                rect.right_bottom(),
            );
            ui.painter()
                .rect_filled(banner, 0.0, Color32::from_black_alpha(210));
            renderer.paint_text(
                ui,
                banner.shrink(3.0),
                &presenter_core::RichText {
                    text: state.message.clone(),
                    font_size: banner.height() * 0.4,
                    ..Default::default()
                },
                1.0,
            );
        }
        if !state.stage_only
            && state.layers.get(&Layer::Slide) != Some(&false)
            && state.current.is_some()
            && !state.credit.is_empty()
        {
            if let Some(credit) = &state.credit_slide {
                renderer.paint_slide(
                    ui,
                    rect,
                    credit,
                    &RenderOptions {
                        opacity: 1.,
                        transparent_background: true,
                        ..Default::default()
                    },
                );
            } else {
                ui.painter().text(
                    rect.right_bottom() - Vec2::splat(rect.height() * 0.022),
                    egui::Align2::RIGHT_BOTTOM,
                    &state.credit,
                    egui::FontId::proportional(rect.height() * 0.023),
                    Color32::WHITE,
                );
            }
        }
        if state.layers.get(&Layer::Mask).copied().unwrap_or(true)
            && let Some(slides) = state.overlays.get(&Layer::Mask)
        {
            for slide in slides {
                renderer.paint_slide(ui, rect, slide, &RenderOptions::default());
            }
        }
    }
}

pub(super) fn media_time(seconds: f64) -> String {
    let seconds = seconds.max(0.0).floor() as u64;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}
pub(super) fn paint_meters(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    status: &TransportStatus,
    russian: bool,
) {
    let tooltip = match (status.audio_peak_db.is_empty(), russian) {
        (true, false) => "Audio level unavailable (−∞)",
        (true, true) => "Уровень звука недоступен (−∞)",
        (false, false) => "Measured decoded audio peak (dBFS)",
        (false, true) => "Измеренный пиковый уровень декодированного звука (dBFS)",
    };
    ui.interact(rect, ui.id().with("audio_meters"), Sense::hover())
        .on_hover_text(tooltip);
    for channel in 0..2 {
        let bar = egui::Rect::from_min_max(
            rect.min + Vec2::new(channel as f32 * 6.0 + 1.0, 14.0),
            egui::pos2(
                rect.left() + channel as f32 * 6.0 + 4.0,
                rect.bottom() - 14.0,
            ),
        );
        ui.painter()
            .rect_filled(bar, 0.0, Color32::from_rgb(17, 22, 14));
        if let Some(db) = status
            .audio_peak_db
            .get(channel)
            .filter(|_| status.playing && status.available)
        {
            let fraction = ((*db as f32 + 60.0) / 60.0).clamp(0.0, 1.0);
            let filled = egui::Rect::from_min_max(
                egui::pos2(bar.left(), bar.bottom() - bar.height() * fraction),
                bar.max,
            );
            ui.painter().rect_filled(
                filled,
                0.0,
                if *db > -3.0 {
                    Color32::from_rgb(206, 46, 36)
                } else if *db > -12.0 {
                    Color32::from_rgb(176, 151, 32)
                } else {
                    Color32::from_rgb(58, 123, 24)
                },
            );
        }
        ui.painter().text(
            egui::pos2(bar.center().x, rect.bottom() - 6.0),
            egui::Align2::CENTER_CENTER,
            channel + 1,
            egui::FontId::proportional(5.0),
            MUTED,
        );
    }
}
#[derive(Clone, Copy)]
pub(super) enum TransportGlyph {
    Back,
    Play,
    Pause,
    Forward,
    End(f64),
}
pub(super) fn transport_button(
    ui: &mut egui::Ui,
    icon: TransportGlyph,
    title: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(45.0, 35.0), Sense::click());
    let color = if !ui.is_enabled() {
        Color32::from_gray(82)
    } else if response.hovered() {
        Color32::WHITE
    } else {
        MUTED
    };
    let center = rect.center();
    match icon {
        TransportGlyph::Play => {
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    center + Vec2::new(-5.0, -8.0),
                    center + Vec2::new(8.0, 0.0),
                    center + Vec2::new(-5.0, 8.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        TransportGlyph::Pause => {
            for x in [-5.0, 3.0] {
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(center + Vec2::new(x, 0.0), Vec2::new(4.0, 16.0)),
                    0.0,
                    color,
                );
            }
        }
        TransportGlyph::Back | TransportGlyph::Forward => {
            let forward = matches!(icon, TransportGlyph::Forward);
            ui.painter()
                .circle_stroke(center, 11.0, Stroke::new(1.4, color));
            ui.painter().text(
                center + Vec2::new(0.0, 1.0),
                egui::Align2::CENTER_CENTER,
                "15",
                egui::FontId::proportional(10.0),
                color,
            );
            let tip = center + Vec2::new(if forward { 9.0 } else { -9.0 }, -8.0);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    tip,
                    tip + Vec2::new(if forward { -6.0 } else { 6.0 }, -1.0),
                    tip + Vec2::new(if forward { -1.0 } else { 1.0 }, 6.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        TransportGlyph::End(seconds) => {
            ui.painter().text(
                center + Vec2::new(-4.0, -5.0),
                egui::Align2::CENTER_CENTER,
                format!("−{seconds:.0}"),
                egui::FontId::proportional(10.0),
                color,
            );
            ui.painter().line_segment(
                [center + Vec2::new(-8.0, 8.0), center + Vec2::new(8.0, 8.0)],
                Stroke::new(1.4, color),
            );
            ui.painter().line_segment(
                [center + Vec2::new(8.0, 3.0), center + Vec2::new(8.0, 13.0)],
                Stroke::new(1.4, color),
            );
        }
    }
    response.on_hover_text(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transport_time_formats_long_clips_and_clamps_negative_values() {
        assert_eq!(media_time(-1.0), "0:00");
        assert_eq!(media_time(61.0), "1:01");
        assert_eq!(media_time(0.999), "0:00");
        assert_eq!(media_time(3661.0), "1:01:01");
    }
}
