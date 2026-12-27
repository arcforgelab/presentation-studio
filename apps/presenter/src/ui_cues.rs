//! Show and Reflow operate on the same source slides. A context menu changes
//! selection but never performs a Take. Actions are run only by the cue path.
use super::*;
use egui::{Align2, FontId, Ui, vec2};
use toolbar::menu::{self, Action};
use toolbar::popovers::row;
use views::DropAction;
#[derive(Clone)]
pub(crate) enum CueAction {
    Quick,
    Editor,
    Toggle,
    Theme(String),
    Transition,
    HotKey,
    Advance,
    Bind(DropAction),
    Unbind(usize),
    Media,
    RemoveMedia,
    InspectMedia,
    Label(String),
    Group(String),
    Command(Action),
}
#[derive(Clone)]
pub(crate) enum CueDialog {
    Quick {
        slide: String,
        focus: bool,
    },
    Transition {
        slide: String,
        ms: u32,
    },
    HotKey {
        slide: String,
        key: String,
        focus: bool,
    },
    Advance {
        slide: String,
        seconds: f32,
        repeat: bool,
    },
}
pub(crate) struct Advance {
    pub presentation: String,
    pub source: String,
    pub destination: String,
    pub position: usize,
    pub occurrence: Option<(String, usize)>,
    pub armed: Instant,
    pub delay: Duration,
    pub observed: bool,
}
pub(super) fn cue_badges(ui: &egui::Ui, s: &Slide, body: egui::Rect) {
    if !ui.is_rect_visible(body) {
        return;
    }
    let painter = ui.painter().with_clip_rect(body.intersect(ui.clip_rect()));
    if s.behavior.disabled {
        painter.rect_filled(body, 0., Color32::from_black_alpha(168));
        painter.line_segment(
            [body.left_bottom(), body.right_top()],
            Stroke::new(2., Color32::from_gray(165)),
        );
    }
    if s.has_builds() {
        let center = body.center_bottom() - vec2(0., 7.);
        painter.circle_filled(center, 5., Color32::from_gray(56));
        painter.circle_stroke(center, 4., Stroke::new(1., Color32::from_gray(228)));
    }
    if let Some(c) = s.behavior.hot_key {
        let badge = egui::Rect::from_min_size(
            body.min + vec2(if s.media.is_some() { 22. } else { 4. }, 3.),
            Vec2::splat(16.),
        );
        painter.rect_filled(badge, 2., Color32::from_rgb(255, 172, 8));
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            c,
            FontId::proportional(13.),
            Color32::BLACK,
        );
    }
    if let Some(ms) = s.behavior.advance_ms {
        let label = format!("{}s", ms as f32 / 1000.);
        let badge = egui::Rect::from_min_size(body.right_bottom() - vec2(54., 22.), vec2(51., 18.));
        painter.rect_filled(badge, 2., Color32::from_black_alpha(210));
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.),
            Color32::WHITE,
        );
    }
}
fn sep(ui: &mut Ui) {
    ui.add(egui::Separator::default().spacing(1.));
}
impl App {
    pub(super) fn slide_popup(
        &self,
        r: &egui::Response,
        s: &Slide,
        count: usize,
    ) -> Option<CueAction> {
        let mut command = None;
        egui::Popup::context_menu(r)
            .frame(menu::menu_frame_for(true))
            .width(334.)
            .show(|ui| {
                command = self.cue_menu_body(ui, s, count, true);
            });
        command
    }
    pub(crate) fn cue_menu_body(
        &self,
        ui: &mut Ui,
        s: &Slide,
        count: usize,
        quick: bool,
    ) -> Option<CueAction> {
        use CueAction::*;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut result = None;
        menu::desktop_menu_style(ui);
        ui.set_width(334.);
        macro_rules! entry {
            ($title:expr,$key:expr,$on:expr,$action:expr) => {
                if row(ui, $title, $key, false, $on).clicked() {
                    result = Some($action);
                    ui.close();
                }
            };
        }
        if quick {
            entry!(
                tr("Quick Edit", "Быстрое редактирование"),
                "",
                s.objects.iter().any(
                    |o| matches!(o.content, ObjectContent::Text { .. }) && !o.appearance.locked
                ),
                Quick
            );
        }
        entry!(tr("Edit Slide", "Редактировать слайд"), "", true, Editor);
        sep(ui);
        entry!(
            if s.behavior.disabled {
                tr("Enable", "Включить")
            } else {
                tr("Disable", "Отключить")
            },
            "",
            true,
            Toggle
        );
        sep(ui);
        ui.menu_button(tr("         Themes", "         Темы"), |ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(226.);
            for p in self
                .workspace
                .presentations
                .iter()
                .filter(|p| p.category == "Theme")
                .chain(themes::original_layouts(&self.workspace.language).iter())
            {
                ui.menu_button(&p.name, |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_min_width(211.);
                    for slide in &p.slides {
                        if ui.button(&slide.name).clicked() {
                            result = Some(Theme(slide.id.clone()));
                            ui.close();
                        }
                    }
                });
            }
        });
        entry!(tr("Transitions…", "Переходы…"), "", true, Transition);
        entry!(tr("Hot Key…", "Горячая клавиша…"), "", true, HotKey);
        entry!(
            tr("Go to Next Timer…", "К следующему таймеру…"),
            "",
            true,
            Advance
        );
        sep(ui);
        ui.menu_button(
            tr("         Add Action", "         Добавить действие"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(251.);
                ui.menu_button(tr("Clear", "Убрать"), |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_width(205.);
                    for (label, action) in [
                        (tr("Clear group", "Очистить группу"), DropAction::Group),
                        (
                            tr("Audio", "Аудио"),
                            DropAction::Direct(SlideAction::ClearAudio),
                        ),
                        (
                            tr("All layers", "Все слои"),
                            DropAction::Direct(SlideAction::Clear { layer: None }),
                        ),
                    ] {
                        if ui.button(label).clicked() {
                            result = Some(Bind(action));
                            ui.close();
                        }
                    }
                    for layer in Layer::ALL {
                        if ui.button(layer_name(layer, ru)).clicked() {
                            result = Some(Bind(DropAction::Direct(SlideAction::Clear {
                                layer: Some(layer),
                            })));
                            ui.close();
                        }
                    }
                });
                for (label, action) in [
                    (
                        tr("Audience Look", "Вид зрительного зала"),
                        DropAction::Look,
                    ),
                    (tr("Stage", "Сцена"), DropAction::Stage),
                    (tr("Timer", "Таймер"), DropAction::Timer),
                    (tr("Overlays", "Оверлеи"), DropAction::Overlay),
                    (tr("Message", "Сообщение"), DropAction::Message),
                    (tr("Media", "Мультимедиа"), DropAction::Media(false)),
                    (tr("Audio", "Аудио"), DropAction::Media(true)),
                    (tr("Macro", "Макрос"), DropAction::Macro),
                ] {
                    if ui.button(label).clicked() {
                        result = Some(Bind(action));
                        ui.close();
                    }
                }
                if let Some(actions) = self.workspace.settings.cues.get(&s.id) {
                    ui.separator();
                    for (i, a) in actions.iter().enumerate() {
                        let title = match a {
                            SlideAction::Clear { .. }
                            | SlideAction::ClearAudio
                            | SlideAction::Group { .. } => tr("Clear", "очистка"),
                            SlideAction::Media { .. } => tr("Media", "мультимедиа"),
                            SlideAction::Message { .. } => tr("Message", "сообщение"),
                            SlideAction::Overlay { .. } => tr("Overlay", "оверлей"),
                            SlideAction::Timer { .. } => tr("Timer", "таймер"),
                            SlideAction::Stage { .. } => tr("Stage", "сцена"),
                            SlideAction::Look { .. } => tr("Look", "вид зала"),
                            SlideAction::Macro { .. } => tr("Macro", "макрос"),
                        };
                        if ui
                            .button(format!("{} {} · {title}", tr("Remove", "Удалить"), i + 1))
                            .clicked()
                        {
                            result = Some(Unbind(i));
                            ui.close();
                        }
                    }
                }
            },
        );
        ui.menu_button(
            tr(
                "         Add Media Action",
                "         Добавить действие с мультимедиа",
            ),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(215.);
                if ui
                    .button(tr("From file browser…", "Из файлового менеджера…"))
                    .clicked()
                {
                    result = Some(Media);
                    ui.close();
                }
                if ui.button(tr("Media Bin…", "Медиакорзина…")).clicked() {
                    result = Some(Bind(DropAction::Media(false)));
                    ui.close();
                }
                if s.media.is_some() && ui.button(tr("Inspector…", "Инспектор…")).clicked()
                {
                    result = Some(InspectMedia);
                    ui.close();
                }
                if ui
                    .add_enabled(
                        s.media.is_some(),
                        egui::Button::new(tr("Remove media", "Убрать мультимедиа")),
                    )
                    .clicked()
                {
                    result = Some(RemoveMedia);
                    ui.close();
                }
            },
        );
        for group in [true, false] {
            ui.menu_button(
                if group {
                    tr("         Group", "         Группа")
                } else {
                    tr("         Label", "         Ярлык")
                },
                |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_width(215.);
                    let value = if group { &s.group } else { &s.name };
                    if ui.button(tr("Edit…", "Правка…")).clicked() {
                        result = Some(Command(Action::SettingsSection(if group {
                            settings::SettingsPage::Groups
                        } else {
                            settings::SettingsPage::Labels
                        })));
                        ui.close();
                    }
                    if row(
                        ui,
                        if group {
                            tr("Ungroup", "Разгруппировать")
                        } else {
                            tr("None", "Ничего")
                        },
                        "",
                        value.is_empty(),
                        true,
                    )
                    .clicked()
                    {
                        result = Some(if group {
                            Group(String::new())
                        } else {
                            Label(String::new())
                        });
                        ui.close();
                    }
                    sep(ui);
                    let colors = if group {
                        &self.workspace.settings.groups
                    } else {
                        &self.workspace.settings.labels
                    };
                    egui::ScrollArea::vertical()
                        .max_height(552.)
                        .show(ui, |ui| {
                            for swatch in colors {
                                let hit =
                                    row(ui, &swatch.name, &swatch.key, &swatch.name == value, true);
                                ui.painter().rect_filled(
                                    egui::Rect::from_center_size(
                                        hit.rect.left_center() + vec2(25., 0.),
                                        Vec2::splat(9.),
                                    ),
                                    1.,
                                    Color32::from_rgba_unmultiplied(
                                        swatch.color[0],
                                        swatch.color[1],
                                        swatch.color[2],
                                        swatch.color[3],
                                    ),
                                );
                                if hit.clicked() {
                                    result = Some(if group {
                                        Group(swatch.name.clone())
                                    } else {
                                        Label(swatch.name.clone())
                                    });
                                    ui.close();
                                }
                            }
                        });
                },
            );
        }
        sep(ui);
        for (a, label, key) in [
            (
                Action::CopyStyle,
                tr("Copy Text Style", "Копировать стиль текста"),
                "Alt+Shift+C",
            ),
            (
                Action::PasteStyle,
                tr("Paste Text Style", "Вставить стиль текста"),
                "Alt+Shift+V",
            ),
        ] {
            entry!(
                label,
                key,
                self.menu_action_enabled(ui.ctx(), a),
                Command(a)
            );
        }
        sep(ui);
        for (a, label, key) in [
            (Action::Cut, tr("Cut", "Вырезать"), "Ctrl+X"),
            (Action::Copy, tr("Copy", "Копировать"), "Ctrl+C"),
            (Action::Paste, tr("Paste", "Вставить"), "Ctrl+V"),
            (Action::Delete, tr("Delete", "Удалить"), "Delete"),
        ] {
            entry!(
                label,
                key,
                if matches!(a, Action::Delete | Action::Cut) {
                    count > 1
                } else {
                    self.menu_action_enabled(ui.ctx(), a)
                },
                Command(a)
            );
        }
        menu::desktop_menu_divider(ui);
        result
    }
    fn update_selected_slides(&mut self, mut f: impl FnMut(&mut Slide)) {
        let indices = self.selected_slide_indices();
        if indices.is_empty() {
            return;
        }
        self.checkpoint();
        let p = &mut self.workspace.presentations[self.selected_presentation];
        for i in indices {
            if let Some(s) = p.slides.get_mut(i) {
                f(s);
            }
        }
    }
    pub(crate) fn cue_action(&mut self, ctx: &egui::Context, action: CueAction) {
        use CueAction::*;
        let Some(s) = self.slide().cloned() else {
            return;
        };
        match action {
            Quick => {
                self.ui_state.activate_tool = Some("quick-text");
                self.ui_state.cue_dialog = Some(CueDialog::Quick {
                    slide: s.id,
                    focus: true,
                })
            }
            Editor => {
                self.mode = Mode::Edit;
                self.selected_object = None;
                self.ui_state.slide_selection.clear();
            }
            HotKey => {
                self.ui_state.cue_dialog = Some(CueDialog::HotKey {
                    slide: s.id,
                    key: s
                        .behavior
                        .hot_key
                        .map(|k| k.to_string())
                        .unwrap_or_default(),
                    focus: true,
                })
            }
            Advance => {
                self.ui_state.cue_dialog = Some(CueDialog::Advance {
                    slide: s.id,
                    seconds: s.behavior.advance_ms.unwrap_or(5000) as f32 / 1000.,
                    repeat: s.behavior.loop_to_first,
                })
            }
            Transition => {
                self.ui_state.cue_dialog = Some(CueDialog::Transition {
                    slide: s.id,
                    ms: s.transition_ms,
                })
            }
            Toggle => {
                self.update_selected_slides(|next| next.behavior.disabled = !s.behavior.disabled)
            }
            Theme(id) => {
                if let Some(template) = self.find_template(&id) {
                    self.update_selected_slides(|s| {
                        *s = themed_slide(s, &template, template.media.is_some())
                    });
                }
            }
            Group(name) => self.update_selected_slides(|s| s.group = name.clone()),
            Label(name) => self.update_selected_slides(|s| s.name = name.clone()),
            Bind(a) => self.begin_slide_action(s.id, a),
            Unbind(index) => {
                self.checkpoint();
                if let Some(list) = self.workspace.settings.cues.get_mut(&s.id)
                    && index < list.len()
                {
                    list.remove(index);
                }
            }
            Media => {
                if let Some(path) = rfd::FileDialog::new().pick_file()
                    && let Some(kind) = media::media_kind(&path)
                {
                    let asset = MediaAsset {
                        markers: Vec::new(),
                        presentation: Default::default(),
                        id: new_id(),
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        path: path.display().to_string(),
                        kind,
                        looping: false,
                        muted: false,
                    };
                    self.update_selected_slides(|s| s.media = Some(asset.clone()));
                }
            }
            InspectMedia => self.inspect_slide_media(),
            RemoveMedia => self.update_selected_slides(|s| s.media = None),
            Command(Action::Delete) => self.delete_selected_slides(),
            Command(Action::Cut) => {
                self.menu_copy(ctx);
                self.delete_selected_slides();
            }
            Command(a) => self.execute_menu_action(ctx, a),
        }
    }

    pub(super) fn cue_dialog(&mut self, ctx: &egui::Context) {
        if matches!(self.ui_state.cue_dialog, Some(CueDialog::Quick { .. }))
            && self.use_tool_viewports(ctx)
        {
            if !self.tool_window(
                ctx,
                "quick-text",
                self.tr("Quick Edit", "Быстрое редактирование"),
                [250., 146.],
                Self::cue_dialog,
            ) {
                self.ui_state.cue_dialog = None;
            }
            return;
        }
        let Some(mut dialog) = self.ui_state.cue_dialog.take() else {
            return;
        };
        let id = match &dialog {
            CueDialog::Quick { slide, .. }
            | CueDialog::Transition { slide, .. }
            | CueDialog::HotKey { slide, .. }
            | CueDialog::Advance { slide, .. } => slide.clone(),
        };
        let Some(s) = self.slide().filter(|s| s.id == id).cloned() else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut apply = false;
        let mut reset = false;
        if let CueDialog::Quick { focus, .. } = &mut dialog {
            let mut edit = None;
            let mut open = true;
            let response = egui::Window::new("Quick Edit")
                .id(egui::Id::new(("quick-edit", &s.id)))
                .title_bar(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .resizable(false)
                .frame(
                    egui::Frame::window(&ctx.global_style())
                        .inner_margin(3)
                        .fill(Color32::BLACK),
                )
                .show(ctx, |ui| {
                    ui.set_width(240.);
                    ui.set_min_height(135.);
                    ui.allocate_ui_with_layout(
                        vec2(240., 22.),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if Icon::Clear.button(ui, tr("Close", "Закрыть")).clicked() {
                                open = false;
                            }
                        },
                    );
                    egui::ScrollArea::vertical()
                        .max_height(108.)
                        .show(ui, |ui| {
                            for (i, o) in s.objects.iter().enumerate() {
                                if o.appearance.locked {
                                    continue;
                                }
                                if let ObjectContent::Text { text } = &o.content {
                                    let mut value = text.text.clone();
                                    let r = ui.add(
                                        egui::TextEdit::multiline(&mut value)
                                            .id_salt(&o.id)
                                            .desired_width(236.)
                                            .desired_rows(1)
                                            .horizontal_align(match text.align {
                                                TextAlign::Left | TextAlign::Justify => {
                                                    egui::Align::Min
                                                }
                                                TextAlign::Center => egui::Align::Center,
                                                TextAlign::Right => egui::Align::Max,
                                            })
                                            .text_color(Color32::WHITE)
                                            .frame(egui::Frame::NONE),
                                    );
                                    if *focus {
                                        r.request_focus();
                                        *focus = false;
                                    }
                                    if r.changed() {
                                        edit = Some((i, value));
                                    }
                                }
                            }
                        });
                });
            if let Some((i, value)) = edit {
                self.checkpoint();
                if let Some(ObjectContent::Text { text }) = self.workspace.presentations
                    [self.selected_presentation]
                    .slides[self.selected_slide]
                    .objects
                    .get_mut(i)
                    .map(|o| &mut o.content)
                {
                    presenter_render::update_rich_text(text, &value);
                }
            }
            close |= !open || response.is_some_and(|r| r.response.clicked_elsewhere());
        } else {
            let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
            let modal=egui::Modal::new(egui::Id::new("slide-options-modal")).backdrop_color(Color32::TRANSPARENT)
                .frame(egui::Frame::window(&ctx.global_style()).fill(Color32::from_gray(68)).inner_margin(12).corner_radius(8.))
                .show(ctx,|ui|{
                    ui.spacing_mut().item_spacing=vec2(6.,7.);
                    let width=match dialog{CueDialog::HotKey{..}=>361.,CueDialog::Advance{..}=>427.,_=>408.};
                    ui.set_width(width);
                    ui.horizontal(|ui|{
                        let name=match dialog{CueDialog::Advance{..}=>tr("Slide timer","Таймер слайда"),CueDialog::Transition{..}=>tr("Transition","Переход"),_=>""};
                        let (rect,_)=ui.allocate_exact_size(vec2(width-30.,16.),Sense::hover());
                        ui.painter().text(rect.center()+vec2(12.,0.),Align2::CENTER_CENTER,name,FontId::proportional(13.),Color32::from_gray(232));
                        if ui.small_button("×").clicked(){close=true;}
                    });
                    ui.horizontal_top(|ui|{
                        let (logo,_)=ui.allocate_exact_size(Vec2::splat(52.),Sense::hover());brand::mark(ui,logo,None);
                        ui.vertical(|ui|{
                            match &mut dialog{
                                CueDialog::HotKey{key,focus,..}=>{
                                    ui.label(tr("Enter a hot key to trigger this slide","Введите горячую клавишу для запуска слайда"));
                                    ui.horizontal(|ui|{
                                        let response=ui.add_sized([23.,23.],egui::TextEdit::singleline(key).char_limit(2));
                                        if *focus {creation::select_name(ui.ctx(),&response,key);*focus=false;}
                                        if response.changed(){*key=key.chars().rev().find(|c|c.is_ascii_alphabetic()).map(|c|c.to_ascii_uppercase().to_string()).unwrap_or_default();}
                                        ui.weak(tr("Allowed keys A–Z","Допустимые символы A–Z"));
                                    });
                                }
                                CueDialog::Advance{seconds,repeat,..}=>{
                                    ui.label(tr("Set how many seconds this slide remains on screen.","Задайте время в секундах, в течение которого этот слайд будет отображаться на экране."));
                                    ui.horizontal_wrapped(|ui|{
                                        ui.label(tr("Duration","Продолжительность"));
                                        ui.add(egui::DragValue::new(seconds).speed(0.1).range(0.1..=86400.).suffix("s").fixed_decimals(1));
                                        ui.checkbox(repeat,tr("Loop to beginning","Циклически повторять с начала"));
                                    });
                                }
                                CueDialog::Transition{ms,..}=>{
                                    ui.horizontal(|ui|{
                                        if ui.selectable_label(*ms==0,tr("Cut","Стык")).clicked(){*ms=0;}
                                        if ui.selectable_label(*ms!=0,tr("Dissolve","Наплыв")).clicked(){*ms=600;}
                                    });
                                    ui.add(egui::Slider::new(ms,0..=60000).suffix(" ms").logarithmic(true));
                                }
                                _=>{}
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        let size=[80.,22.];
                        apply=ui.add_sized(size,egui::Button::new("OK").stroke(Stroke::new(1.,BLUE))).clicked() || enter;
                        if !matches!(dialog,CueDialog::Advance{..}) || s.behavior.advance_ms.is_some(){
                            reset=ui.add_sized(size,egui::Button::new(tr("Remove","Убрать"))).clicked();
                        }
                        if ui.add_sized(size,egui::Button::new(tr("Cancel","Отмена"))).clicked(){close=true;}
                    });
                });
            close |= modal.should_close() && !apply;
        }
        if apply || reset {
            match &dialog {
                CueDialog::HotKey { key, .. } => {
                    let key = if reset { None } else { key.chars().next() };
                    if let Some(k) = key
                        && self.selected().is_some_and(|p| {
                            p.slides
                                .iter()
                                .any(|s| s.id != id && s.behavior.hot_key == Some(k))
                        })
                    {
                        self.notify(
                            tr(
                                "That key is assigned to another slide",
                                "Клавиша уже назначена другому слайду",
                            )
                            .into(),
                            true,
                        );
                        self.ui_state.cue_dialog = Some(dialog);
                        return;
                    }
                    if key != s.behavior.hot_key {
                        self.checkpoint();
                        self.workspace.presentations[self.selected_presentation].slides
                            [self.selected_slide]
                            .behavior
                            .hot_key = key;
                    }
                }
                CueDialog::Transition { ms, .. } => {
                    self.update_selected_slides(|s| s.transition_ms = if reset { 0 } else { *ms })
                }
                CueDialog::Advance {
                    seconds, repeat, ..
                } => self.update_selected_slides(|s| {
                    s.behavior.advance_ms = (!reset)
                        .then_some((*seconds * 1000.).round().clamp(100., 86_400_000.) as u32);
                    s.behavior.loop_to_first = *repeat && !reset;
                }),
                _ => {}
            }
            close = true;
        }
        if !close {
            self.ui_state.cue_dialog = Some(dialog);
        }
    }
    pub(crate) fn poll_slide_advance(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.ui_state.advance.take() else {
            return;
        };
        let snapshot = self.client.snapshot();
        let live = &snapshot.state;
        if !snapshot.connected || live.stage_only {
            return;
        }
        let seen = live
            .current
            .as_ref()
            .is_some_and(|s| s.id == pending.source);
        if !seen && (pending.observed || pending.armed.elapsed() > Duration::from_secs(2)) {
            return;
        }
        pending.observed |= seen;
        if !seen || pending.armed.elapsed() < pending.delay {
            ctx.request_repaint_after(
                pending
                    .delay
                    .saturating_sub(pending.armed.elapsed())
                    .max(Duration::from_millis(16)),
            );
            self.ui_state.advance = Some(pending);
            return;
        }
        let Some(pi) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.id == pending.presentation)
        else {
            return;
        };
        let p = &self.workspace.presentations[pi];
        let order = features::arrangement_order(p, p.selected_arrangement.as_deref());
        let Some(idx) = order.get(pending.position).copied() else {
            return;
        };
        if p.slides[idx].id != pending.destination || p.slides[idx].behavior.disabled {
            return;
        }
        let preserve = self.mode != Mode::Show
            || self.show_bible
            || self.show_stage_editor
            || self.selected_presentation != pi
            || self.slide().is_none_or(|s| s.id != pending.source);
        let saved = (
            self.selected_presentation,
            self.selected_slide,
            self.selected_object,
            self.ui_state.slide_selection.clone(),
            self.ui_state.library_occurrence.clone(),
            self.features.playback_selection.clone(),
        );
        self.selected_presentation = pi;
        self.ui_state.library_occurrence = pending.occurrence;
        self.take_order_position(pending.position);
        if preserve {
            (
                self.selected_presentation,
                self.selected_slide,
                self.selected_object,
                self.ui_state.slide_selection,
                self.ui_state.library_occurrence,
                self.features.playback_selection,
            ) = saved;
        }
    }
}
