//! Clear presets belong to the local operator. F1 runs the first group and
//! the preview's shortcut runs the current one. Neither changes the output look.
use super::*;
use egui::{Context, Id, Ui, vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ClearPreset {
    pub name: String,
    pub icon: u8,
    pub tint: Option<[u8; 3]>,
    pub layers: Vec<Layer>,
    pub audio: bool,
}
impl Default for ClearPreset {
    fn default() -> Self {
        Self {
            name: "Clear All".into(),
            icon: 0,
            tint: None,
            layers: Layer::ALL
                .into_iter()
                .filter(|l| !matches!(l, Layer::ScreenColor | Layer::Mask))
                .collect(),
            audio: true,
        }
    }
}
impl ClearPreset {
    pub fn icon(&self) -> Icon {
        [
            Icon::Clear,
            Icon::Audio,
            Icon::Message,
            Icon::Props,
            Icon::Announcements,
            Icon::Monitor,
            Icon::Media,
            Icon::Video,
        ]
        .get(self.icon as usize)
        .copied()
        .unwrap_or(Icon::Clear)
    }
    pub fn command(&self) -> Command {
        Command::ClearGroup {
            layers: self.layers.clone(),
            audio: self.audio,
        }
    }
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() < 512
            && self.layers.len() < 9
            && !self.layers.contains(&Layer::ScreenColor)
    }
}
impl UiState {
    pub(crate) fn selected_group(&self) -> ClearPreset {
        let mut preset = self
            .clear_groups
            .get(self.clear_index)
            .cloned()
            .unwrap_or_default();
        preset.layers = self.clear_group_layers.clone();
        preset.audio = self.clear_group_audio;
        preset
    }
    pub(crate) fn remember_group(&mut self) {
        let group = self.selected_group();
        if let Some(g) = self.clear_groups.get_mut(self.clear_index) {
            *g = group;
        }
    }
    pub(crate) fn choose_group(&mut self, i: usize) {
        if let Some(g) = self.clear_groups.get(i) {
            self.clear_group_layers = g.layers.clone();
            self.clear_group_audio = g.audio;
            self.clear_index = i;
        }
    }
}
impl App {
    pub(crate) fn clear_groups_menu(&mut self, ui: &mut Ui) {
        self.ui_state.remember_group();
        ui.set_min_width(208.);
        let conn = self.client.snapshot();
        let state = &conn.state;
        for (i, g) in self.ui_state.clear_groups.iter().enumerate() {
            let has_content = (g.audio && state.audio.is_some())
                || g.layers.iter().any(|l| match l {
                    Layer::Slide => state.current.is_some(),
                    Layer::Messages => !state.message.is_empty(),
                    Layer::Media => state.media.is_some(),
                    _ => state.overlays.get(l).is_some_and(|v| !v.is_empty()),
                });
            let color = g.tint.map_or(Color32::from_gray(231), |[r, g, b]| {
                Color32::from_rgb(r, g, b)
            });
            let shortcut = if i == 0 {
                self.clear_shortcut(ui.ctx())
            } else {
                String::new()
            };
            if ui
                .add_enabled(
                    conn.connected && has_content,
                    egui::Button::new(RichText::new(&g.name).color(color))
                        .left_text(g.icon().text(14.))
                        .right_text(shortcut),
                )
                .clicked()
            {
                self.client.command(g.command());
                self.ui_state.application_menu_open = false;
                ui.close();
            }
        }
    }

    pub(crate) fn clear_groups_dialog(&mut self, ctx: &Context) {
        let key = Id::new("clear-group-menu-settings");
        let mut open = ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
        if !open {
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let state = &mut self.ui_state;
        state.remember_group();
        let current = state.clear_index;
        egui::Window::new(tr("Clear Groups","Очистить группы")).id(key).open(&mut open)
            .default_pos(ctx.content_rect().center()-vec2(208.,215.)).collapsible(false).resizable(false)
            .frame(egui::Frame::window(&ctx.global_style()).inner_margin(6).fill(HEADER))
            .show(ctx,|ui|{
                ui.spacing_mut().item_spacing=vec2(3.,2.);
                ui.horizontal_top(|ui|{
                    ui.allocate_ui_with_layout(vec2(156.,390.),egui::Layout::top_down(egui::Align::Min),|ui|{
                        ui.set_width(156.);
                        ui.horizontal(|ui|{
                            ui.strong(tr("Clear Groups","Очистить группы"));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                if ui.add_enabled(state.clear_groups.len()<32,egui::Button::new(Icon::Plus.text(15.)).frame(false)).clicked(){
                                    let index=state.clear_groups.len();
                                    let name=format!("{} {index}",tr("Group","Группа"));
                                    state.clear_groups.push(ClearPreset{name,..Default::default()});state.choose_group(index);
                                }
                            });
                        });
                        egui::ScrollArea::vertical().id_salt("preset-list").max_height(324.).show(ui,|ui|{
                            let mut select=None;
                            for (i,g) in state.clear_groups.iter().enumerate(){
                                let b=egui::Button::new(&g.name).left_text(g.icon().text(14.)).selected(i==state.clear_index).truncate().corner_radius(0.);
                                if ui.add_sized([156.,23.],b).clicked(){select=Some(i);}
                            }
                            if let Some(i)=select{state.choose_group(i);}
                        });
                        if state.clear_index!=0 && ui.button(tr("Remove","Удалить")).clicked(){
                            state.clear_groups.remove(state.clear_index);
                            state.choose_group(0);
                        }
                    });
                    let Some(g)=state.clear_groups.get_mut(state.clear_index)else{return};
                    ui.vertical(|ui|{
                        ui.set_width(247.);
                        egui::Frame::new().fill(DETAIL).inner_margin(8).show(ui,|ui|{
                            ui.horizontal(|ui|{
                                ui.label(tr("Name","Название"));
                                let r=ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(150.).char_limit(40));
                                if r.lost_focus() && g.name.trim().is_empty(){g.name=format!("{} {}",tr("Group","Группа"),state.clear_index+1);}
                            });
                            ui.horizontal(|ui|{
                                ui.label(tr("Icon","Значок"));
                                egui::ComboBox::from_id_salt("clear-icon").width(45.).selected_text(g.icon().text(15.)).show_ui(ui,|ui|{
                                    for i in 0..8{
                                        let icon=ClearPreset{icon:i,..Default::default()}.icon();
                                        ui.selectable_value(&mut g.icon,i,icon.text(16.));
                                    }
                                });
                                let mut color=g.tint.is_some();
                                if ui.checkbox(&mut color,tr("Color","Цвет")).changed(){g.tint=color.then_some([250,137,55]);}
                                if let Some(c)=&mut g.tint{ui.color_edit_button_srgb(c);}
                            });
                        });
                        egui::Frame::new().fill(Color32::from_gray(35)).inner_margin(8).show(ui,|ui|{
                            ui.set_width(231.);
                            for (layer,icon,en,rus) in [
                                (None,Icon::Audio,"Music","Музыка"),
                                (None,Icon::Live,"Sound Effects","Звуковые эффекты"),
                                (Some(Layer::Messages),Icon::Message,"Messages","Сообщения"),
                                (Some(Layer::Props),Icon::Props,"Overlays","Оверлеи"),
                                (Some(Layer::Announcements),Icon::Announcements,"Announcements","Оповещения"),
                                (Some(Layer::Slide),Icon::Monitor,"Presentation","Презентация"),
                                (Some(Layer::Media),Icon::Media,"Presentation Media","Мультимедиа презентации"),
                                (Some(Layer::VideoInput),Icon::Video,"Video Input","Видеовход"),
                                (Some(Layer::Mask),Icon::Target,"Mask","Маска"),
                            ]{
                                let mut value=layer.map_or(g.audio,|l|g.layers.contains(&l));
                                ui.allocate_ui_with_layout(vec2(229.,32.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                    ui.add_space(5.);
                                    let b=ui.add_enabled_ui(en!="Sound Effects",|ui|{
                                        let changed=ui.checkbox(&mut value,"").changed();
                                        if ui.add(egui::Button::new(tr(en,rus)).left_text(icon.text(15.)).frame(false)).clicked(){value = !value; true}else{changed}
                                    });
                                    if en=="Sound Effects"{b.response.on_disabled_hover_text(tr("Effects share the music output in this build","Звуковые эффекты используют тот же канал, что и музыка"));}
                                    if b.inner{
                                        if let Some(l)=layer{g.layers.retain(|a|*a!=l);if value{g.layers.push(l);}}
                                        else{g.audio=value;}
                                    }
                                });
                            }
                        });
                    });
                    if current==state.clear_index{state.choose_group(current);}
                });
            });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            open = false;
        }
        ctx.data_mut(|d| d.insert_temp(key, open));
    }
}
