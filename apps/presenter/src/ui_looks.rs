//! Separate saved looks, editable draft and confirmed output routing.
use super::*;
use egui::{Align, Context, Layout, Ui, vec2};
pub(crate) struct LookDraft {
    items: Vec<AudienceLook>,
    selected: usize,
    edit: Option<usize>,
    focus: bool,
    error: Option<String>,
}
impl App {
    pub(super) fn look_presets(&self) -> Vec<AudienceLook> {
        let mut items = self.workspace.settings.looks.clone();
        let actual = AudienceLook::from_outputs(&self.workspace.outputs);
        if items.is_empty() {
            items.push(actual.clone());
        }
        for item in &mut items {
            item.screens.retain(|id, _| actual.screens.contains_key(id));
            for (id, screen) in &actual.screens {
                item.screens
                    .entry(id.clone())
                    .or_insert_with(|| screen.clone());
            }
        }
        items
    }
    pub(crate) fn active_look_title(&self) -> &str {
        let settings = &self.workspace.settings;
        settings
            .looks
            .iter()
            .find(|l| l.id == settings.active_look)
            .map_or("Default", |l| &l.name)
    }
    fn save_look(
        &mut self,
        items: &[AudienceLook],
        i: usize,
        activate: bool,
    ) -> Result<(), String> {
        let selected = items.get(i).ok_or("Choose an audience look")?;
        let mut candidate = self.workspace.clone();
        candidate.settings.looks = items.to_vec();
        if activate {
            selected.apply(&mut candidate.outputs);
            candidate.settings.active_look = selected.id.clone();
        }
        candidate.validate()?;
        if let Some(error) = &self.storage_error {
            return Err(error.clone());
        }
        if let Some(store) = self.store.as_ref() {
            store
                .save_workspace(&candidate)
                .map_err(|e| e.to_string())?;
        }
        if self.workspace.outputs != candidate.outputs
            || self.workspace.settings != candidate.settings
        {
            self.checkpoint();
        }
        self.workspace = candidate;
        self.dirty = self.store.is_none();
        self.client.workspace(&self.workspace);
        if activate && self.client.connected() {
            self.client.command(Command::ApplyLook {
                look: selected.clone(),
            });
        }
        Ok(())
    }
    pub(crate) fn audience_look_menu(&mut self, ui: &mut Ui) {
        let items = self.look_presets();
        ui.set_min_width(106.);
        for (i, item) in items.iter().enumerate() {
            let current = self.workspace.settings.active_look == item.id
                || self.workspace.settings.active_look.is_empty() && i == 0;
            let clicked = if self.ui_state.desktop_layout {
                toolbar::popovers::row(ui, &item.name, "", current, true).clicked()
            } else {
                ui.add_enabled(!current, egui::Button::new(&item.name).selected(current))
                    .clicked()
            };
            if clicked {
                if let Err(e) = self.save_look(&items, i, true) {
                    self.notify(e, true);
                }
                self.ui_state.application_menu_open = false;
                ui.close();
            }
        }
    }
    fn active_layout(&self) -> Option<&StageLayout> {
        let id = self
            .workspace
            .outputs
            .iter()
            .find(|o| o.role == ScreenRole::Stage)
            .and_then(|o| self.workspace.stage_assignments.get(&o.id));
        self.workspace
            .stage_layouts
            .iter()
            .find(|l| Some(&l.id) == id)
    }
    pub(crate) fn active_stage_title(&self) -> &str {
        self.active_layout().map_or("Default", |l| &l.name)
    }
    pub(crate) fn stage_layout_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(283.);
        if ui
            .button(self.tr("Edit selected layout…", "Редактировать выбранный макет…"))
            .clicked()
        {
            self.features.stage_selection = self.active_layout().map(|l| l.id.clone());
            self.show_stage_editor = true;
            self.ui_state.application_menu_open = false;
            ui.close();
        }
        ui.separator();
        let mut choice = None;
        let current = self.active_layout().map(|l| l.id.clone());
        let connection = self.client.snapshot();
        let ru = self.workspace.language == "ru";
        let mut sample = connection.state.clone();
        if sample.current.is_none() {
            sample.current = Some(Slide::text(
                "Current",
                if ru {
                    "Текущий слайд\nТекст"
                } else {
                    "Current Slide\nText"
                },
                "",
            ));
            sample.next = Some(Slide::text(
                "Next",
                if ru {
                    "Следующий слайд Текст"
                } else {
                    "Next Slide Text"
                },
                "",
            ));
        }
        egui::ScrollArea::vertical()
            .max_height(411.)
            .show(ui, |ui| {
                for layout in &self.workspace.stage_layouts {
                    let (rect, r) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::click());
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 0., BLUE);
                    }
                    if current.as_ref() == Some(&layout.id) {
                        ui.painter().text(
                            rect.left_center() + vec2(14., 0.),
                            egui::Align2::CENTER_CENTER,
                            "✓",
                            egui::FontId::proportional(15.),
                            Color32::WHITE,
                        );
                    }
                    let preview =
                        egui::Rect::from_min_size(rect.min + vec2(30., 4.), vec2(125., 70.));
                    crate::stage_editor::StageScreens {
                        workspace: &self.workspace,
                        connection: &connection,
                        planes: &mut self.stage_preview_planes,
                    }
                    .paint(
                        &mut self.renderer,
                        ui,
                        preview,
                        layout,
                        &sample,
                        StageClock {
                            hour24: 13,
                            minute: 23,
                            second: 0,
                        },
                    );
                    ui.painter().with_clip_rect(rect).text(
                        rect.left_center() + vec2(162., 0.),
                        egui::Align2::LEFT_CENTER,
                        &layout.name,
                        egui::FontId::proportional(11.5),
                        Color32::WHITE,
                    );
                    if r.clicked() {
                        choice = Some(layout.id.clone());
                        ui.close();
                    }
                }
            });
        let adding = self.workspace.stage_layouts.is_empty()
            && ui
                .button(self.tr("Add Current + Next Text", "Добавить Current + Next Text"))
                .clicked();
        if adding {
            let layout = current_next_layout();
            self.checkpoint();
            choice = Some(layout.id.clone());
            self.workspace.stage_layouts.push(layout);
            ui.close();
        }
        if let Some(id) = choice {
            if !adding {
                self.checkpoint();
            }
            for stage in self
                .workspace
                .outputs
                .iter()
                .filter(|o| o.role == ScreenRole::Stage)
            {
                self.workspace
                    .stage_assignments
                    .insert(stage.id.clone(), id.clone());
            }
            self.features.stage_selection = Some(id);
            self.client.command(Command::SetStageLayouts {
                layouts: self.workspace.stage_layouts.clone(),
                assignments: self.workspace.stage_assignments.clone(),
            });
            self.ui_state.application_menu_open = false;
        }
    }
    pub(super) fn looks_dialog(&mut self, ctx: &Context) {
        if !self.ui_state.looks_open {
            return;
        }
        if self.use_tool_viewports(ctx) {
            let extra = self
                .workspace
                .outputs
                .iter()
                .filter(|o| o.role == ScreenRole::Audience)
                .count()
                .saturating_sub(2);
            let width = (537. + extra as f32 * 105.).min(ctx.content_rect().width().max(537.));
            if !self.tool_window(
                ctx,
                "audience-looks",
                self.tr("Audience Looks", "Виды зала"),
                [width, 417.],
                Self::looks_dialog,
            ) {
                self.ui_state.looks_open = false;
                self.ui_state.look_editor = None;
            }
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut open = true;
        let mut draft = self.ui_state.look_editor.take().unwrap_or_else(|| {
            let items = self.look_presets();
            let selected = items
                .iter()
                .position(|l| l.id == self.workspace.settings.active_look)
                .unwrap_or(0);
            LookDraft {
                items,
                selected,
                edit: None,
                focus: false,
                error: None,
            }
        });
        let active = draft
            .items
            .iter()
            .position(|l| l.id == self.workspace.settings.active_look)
            .unwrap_or(0);
        let mut save = None;
        let mut next = None;
        let mut identify = None;
        let hp = ctx.content_rect().height().min(435.);
        let mut remove = None;
        let outputs = self
            .workspace
            .outputs
            .iter()
            .filter(|o| o.role == ScreenRole::Audience)
            .cloned()
            .collect::<Vec<_>>();
        let conn = self.client.snapshot();
        let width = (384. + (outputs.len().saturating_sub(2) * 105) as f32)
            .min((ctx.content_rect().width() - 174.).max(340.));
        egui::Window::new(egui::RichText::new(tr("Audience Looks","Виды зала")).size(13.)).id("audience-looks".into()).open(&mut open)
            .default_pos(ctx.content_rect().center()-vec2((width+150.)*0.5,206.)).collapsible(false).resizable(false)
            .frame(egui::Frame::window(&ctx.global_style()).fill(HEADER).inner_margin(3))
            .show(ctx,|ui|{
                ui.spacing_mut().item_spacing=vec2(2.,1.);
                ui.style_mut().text_styles.insert(egui::TextStyle::Button,egui::FontId::proportional(12.));
                ui.visuals_mut().widgets.inactive.bg_stroke=Stroke::new(1.,Color32::from_gray(105));
                ui.horizontal_top(|ui|{
                    ui.allocate_ui_with_layout(vec2(148.,hp-56.),Layout::top_down(Align::Min),|ui|{
                    egui::Frame::new().fill(Color32::from_gray(34)).inner_margin(3).show(ui,|ui|{
                        ui.set_width(142.);ui.set_min_height(hp-63.);
                        let live=format!("{}    {}",tr("Live","Вживую"),self.active_look_title());
                        if ui.add_sized([142.,22.],egui::Button::new(live).truncate()).clicked(){draft.selected=active;}
                        ui.horizontal(|ui|{
                            ui.label(tr("Presets","Предустановки"));
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                if ui.add_enabled(draft.items.len()<128,egui::Button::new(Icon::Plus.text(14.)).frame(false)).clicked(){
                                    let mut item=draft.items[draft.selected].clone();
                                    item.id=new_id();item.transition_ms=1000;
                                    let prefix=tr("Audience Look","Вид зала");
                                    item.name=prefix.into();
                                    for n in 2..=130{if !draft.items.iter().any(|p|p.name==item.name){break;}item.name=format!("{prefix} {n}");}
                                    draft.selected=draft.items.len();draft.edit=Some(draft.selected);draft.focus=true;draft.items.push(item);
                                }
                            });
                        });
                        egui::ScrollArea::vertical().id_salt("look-presets").max_height(hp-126.).show(ui,|ui|{
                            for(i,item) in draft.items.iter_mut().enumerate(){
                                if draft.edit==Some(i){
                                    let r=ui.add(egui::TextEdit::singleline(&mut item.name).desired_width(138.).char_limit(50));
                                    if draft.focus{creation::select_name(ctx,&r,&item.name);draft.focus=false;}
                                    else if r.lost_focus(){draft.edit=None;}
                                }else{
                                    let r=ui.add_sized([142.,22.],egui::Button::new(&item.name).selected(i==draft.selected).frame(i==draft.selected).corner_radius(0.).truncate());
                                    if r.clicked(){draft.selected=i;}
                                    if r.double_clicked(){draft.edit=Some(i);draft.focus=true;}
                                    r.context_menu(|ui|{
                                        if ui.button(tr("Rename","Переименовать")).clicked(){draft.edit=Some(i);draft.focus=true;ui.close();}
                                        if ui.add_enabled(active!=i,egui::Button::new(tr("Delete","Удалить"))).clicked(){remove=Some(i);ui.close();}
                                    });
                                }
                            }
                        });
                    });
                    });
                    ui.vertical(|ui|{
                        ui.set_width(width);
                        let item=&mut draft.items[draft.selected];
                        ui.horizontal(|ui|{
                            ui.add_space(6.);
                            ui.add_sized([width-244.,36.],egui::Label::new(RichText::new(&item.name).size(15.).strong()).truncate());
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                if draft.selected==active{
                                    if ui.add_sized([80.,23.],egui::Button::new(tr("Save","Сохранить"))).clicked(){save=Some(true);}
                                    if ui.add_enabled(conn.connected,egui::Button::new(if conn.state.test.identify{tr("Stop Identifying","Скрыть опознание")}else{tr("Identify","Включить опознание")})).clicked(){identify=Some(!conn.state.test.identify);}
                                }else{
                                    if ui.button(tr("Make Active","Сделать активным")).clicked(){save=Some(true);}
                                    if ui.button(tr("Save","Сохранить")).clicked(){save=Some(false);}
                                }
                            });
                        });
                        egui::Frame::new().fill(Color32::from_gray(35)).inner_margin(5).show(ui,|ui|{
                            ui.set_min_height(hp-141.);
                            ui.set_width(width-10.);
                            if outputs.is_empty()&&ui.button(tr("Configure screens…","Настроить экраны…")).clicked(){self.open_screen_configuration();}
                            egui::ScrollArea::both().max_height(hp-136.).id_salt("looks-layers").show(ui,|ui|{
                                egui::Grid::new("look-columns").num_columns(outputs.len()+1).spacing(vec2(8.,4.)).min_col_width(65.).show(ui,|ui|{
                                    ui.label("");
                                    for output in &outputs{ui.add_sized([97.,19.],egui::Label::new(&output.name).truncate());}
                                    ui.end_row();
                                    for (kind,en,rus)in [
                                        (Some(Layer::Mask),"Mask","Маска"),
                                        (Some(Layer::Messages),"Messages","Сообщения"),
                                        (Some(Layer::Props),"Overlays","Оверлеи"),
                                        (Some(Layer::Announcements),"Announcements","Оповещения"),
                                        (None,"Presentation","Презентация"),
                                        (Some(Layer::Slide),"Slide","Слайд"),
                                        (Some(Layer::Media),"Media","Мультимедиа"),
                                        (Some(Layer::VideoInput),"Video Input","Видеовход")
                                    ]{
                                        ui.add_sized([101.,28.],egui::Label::new(tr(en,rus)));
                                        for o in &outputs{
                                            let slot=item.screens.entry(o.id.clone()).or_default();
                                            ui.push_id((&o.id,en),|ui|{
                                                if let Some(l)=kind.filter(|l|*l!=Layer::Mask){
                                                    ui.checkbox(slot.layers.entry(l).or_insert(true),"");
                                                }else{
                                                    let mask=kind.is_some();
                                                    let category=if mask{"Mask"}else{"Theme"};
                                                    let choice=if mask{&mut slot.mask}else{&mut slot.theme};
                                                    let title=choice.as_ref().and_then(|key|self.workspace.look_slide(key,category)).map(|s|s.name.clone()).unwrap_or_else(||"⊘".into());
                                                    ui.menu_button(title,|ui|{
                                                        if ui.selectable_label(choice.is_none(),tr("None","Ничего")).clicked(){*choice=None;ui.close();}
                                                        let mut count=0;
                                                        egui::ScrollArea::vertical().max_height(340.).show(ui,|ui|{
                                                            egui::Grid::new("look-choice").num_columns(3).spacing(vec2(5.,4.)).show(ui,|ui|{
                                                                for doc in self.workspace.presentations.iter().filter(|p|p.category==category){
                                                                    for s in &doc.slides{
                                                                        ui.vertical(|ui|{
                                                                            ui.set_width(115.);
                                                                            let (rect,r)=ui.allocate_exact_size(vec2(114.,64.),Sense::click());
                                                                            checkerboard(ui,rect);
                                                                            paint_thumbnail(&mut self.renderer,ui,rect,s,&Default::default());
                                                                            if ui.add_sized([113.,18.],egui::Button::new(&s.name).selected(choice.as_ref()==Some(&s.id)).truncate()).clicked()||r.clicked(){*choice=Some(s.id.clone());ui.close();}
                                                                        });
                                                                        count+=1;
                                                                        if count%3==0{ui.end_row();}
                                                                    }
                                                                }
                                                            });
                                                        });
                                                        if mask&&ui.button(tr("Edit Masks","Редактировать маски")).clicked(){next=Some(0);ui.close();}
                                                        let label=if mask{tr("Add New Mask","Добавить новую маску")}else{tr("Add Theme","Добавить тему")};
                                                        if ui.button(label).clicked(){next=Some(if mask{1}else{2});ui.close();}
                                                    });
                                                }
                                            });
                                        }
                                        ui.end_row();
                                    }
                                });
                            });
                        });
                        ui.horizontal(|ui|{
                            ui.add_space(5.);ui.label(Icon::Transition.text(16.));
                            let mut seconds=item.transition_ms as f32/1000.;
                            if ui.add(egui::Slider::new(&mut seconds,0.0..=10.).fixed_decimals(1).suffix(" s")).changed(){
                                item.transition_ms=(seconds*1000.).round()as u32;
                            }
                            if let Some(error)=&draft.error{ui.colored_label(Color32::LIGHT_RED,error);}
                        });
                    });
                });
            });
        if let Some(index) = remove {
            draft.items.remove(index);
            draft.selected = draft
                .items
                .iter()
                .position(|l| l.id == self.workspace.settings.active_look)
                .unwrap_or(0);
            draft.edit = None;
            save = Some(false);
        }
        if let Some(activate) = save {
            draft.error = self.save_look(&draft.items, draft.selected, activate).err();
        }
        if let Some(value) = identify {
            let mut test = conn.state.test;
            test.identify = value;
            if value && !test.shown {
                test.target = "@audience".into();
            }
            self.client.command(Command::ScreenTest { test });
        }
        if let Some(action) = next {
            match action {
                0 => self.open_overlay_editor(Layer::Mask),
                1 => self.create_document_kind("Mask", tr("Mask", "Маска")),
                _ => self.create_document_kind("Theme", tr("New theme", "Новая тема")),
            }
            self.ui_state.looks_open = false;
            self.ui_state.look_editor = Some(draft);
            return;
        }
        if !egui::Popup::is_any_open(ctx)
            && !self.ui_state.capture.open
            && !self.show_settings
            && !self.ui_state.escape_from_field
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            open = false;
        }
        self.ui_state.looks_open = open;
        if open {
            self.ui_state.look_editor = Some(draft);
        }
    }
}
