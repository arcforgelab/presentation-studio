//! The six show-control tools share a tab strip, but each owns its scroll
//! viewport. Headers, actions and filters remain outside scrolling lists.
use super::{toolbar::menu, *};
use egui::{Align2, FontId, Rect as Area, Response, Ui, vec2};

pub(super) const SURFACE: Color32 = Color32::from_gray(69);
pub(super) const SELECTED: Color32 = Color32::from_rgb(20, 100, 181);

pub(super) fn button(ui: &mut Ui, center: egui::Pos2, icon: Icon, id: &str, tip: &str) -> Response {
    let r = Area::from_center_size(center, Vec2::splat(21.));
    let hit = ui.interact(r, ui.id().with(id), Sense::click());
    icon.paint(
        ui,
        center,
        17.,
        if hit.hovered() { Color32::WHITE } else { MUTED },
    );
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tip));
    hit.on_hover_text(tip)
}

pub(super) fn selector_arrows(ui: &Ui, center: egui::Pos2) {
    for sign in [-1., 1.] {
        ui.painter().line(
            vec![
                center + vec2(-4., sign * 2.),
                center + vec2(0., sign * 6.),
                center + vec2(4., sign * 2.),
            ],
            Stroke::new(1.1, MUTED),
        );
    }
}

pub(super) fn title(ui: &Ui, r: Area, label: &str) {
    ui.painter().text(
        r.left_center() + vec2(7., 0.),
        Align2::LEFT_CENTER,
        label,
        brand::font(11.4, true),
        MUTED,
    );
}

pub(super) fn empty(ui: &mut Ui, rect: Area, label: &str) -> Response {
    let size = 80.0_f32.min((rect.height() - 33.).max(24.));
    let center = rect.center() - vec2(0., 13.);
    let r = Area::from_center_size(center, Vec2::splat(size));
    let hit = ui.interact(r, ui.id().with(("empty-add", label)), Sense::click());
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    ui.painter().rect(
        r,
        10.,
        Color32::from_gray(if hit.hovered() { 101 } else { 89 }),
        Stroke::new(1., Color32::from_gray(113)),
        egui::StrokeKind::Inside,
    );
    for d in [Vec2::X, Vec2::Y] {
        let len = d * (size * 0.2);
        ui.painter().line_segment(
            [center - len, center + len],
            Stroke::new(2.65, Color32::from_gray(217)),
        );
    }
    ui.painter().text(
        r.center_bottom() + vec2(0., 11.),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(13.5),
        MUTED,
    );
    hit.on_hover_text(label)
}

impl App {
    pub(super) fn show_control_tabs(&mut self, ui: &mut Ui, desktop: bool) -> ShowControl {
        let (bar, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), if desktop { 22. } else { 25. }),
            Sense::hover(),
        );
        ui.painter().rect_filled(bar, 0., Color32::from_gray(61));
        for (i, (tab, icon, en, ru)) in [
            (ShowControl::Audio, Icon::Audio, "Audio Bin", "Аудиокорзина"),
            (ShowControl::Stage, Icon::Stage, "Stage", "Сцена"),
            (ShowControl::Timers, Icon::Timer, "Timers", "Таймеры"),
            (
                ShowControl::Messages,
                Icon::Message,
                "Messages",
                "Сообщения",
            ),
            (ShowControl::Props, Icon::Props, "Overlays", "Оверлеи"),
            (ShowControl::Macros, Icon::Macro, "Macros", "Макросы"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = |n: usize| bar.left() + (n as f32 * bar.width() / 6.).round();
            let r = Area::from_min_max(
                egui::pos2(x(i) + if i > 0 { 1. } else { 0. }, bar.top()),
                egui::pos2(x(i + 1), bar.bottom()),
            );
            let hit = ui.interact(r, ui.id().with(("show-control", i)), Sense::click());
            let selected = self.ui_state.show_control == tab;
            let tip = self.tr(en, ru);
            ui.painter().rect_filled(
                r,
                0.,
                if selected && desktop {
                    Color32::from_rgb(37, 90, 145)
                } else if selected {
                    BLUE
                } else {
                    Color32::from_gray(if hit.hovered() { 101 } else { 84 })
                },
            );
            icon.paint(
                ui,
                r.center(),
                if desktop { 16. } else { 19. },
                if selected {
                    Color32::from_rgb(154, 183, 212)
                } else if desktop {
                    MUTED
                } else {
                    Color32::from_gray(215)
                },
            );
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, tip)
            });
            if hit.on_hover_text(tip).clicked() {
                self.ui_state.show_control = tab;
                self.ui_state.macro_bin.focused = tab == ShowControl::Macros;
                self.ui_state.props_bin.focused = tab == ShowControl::Props;
                self.ui_state.message_bin.focused = tab == ShowControl::Messages;
            }
        }
        if self.ui_state.show_control != ShowControl::Macros {
            self.ui_state.macro_bin.close_menus();
        }
        if self.ui_state.show_control != ShowControl::Props {
            self.ui_state.props_bin.close_menus();
        }
        self.ui_state.show_control
    }

    pub(super) fn desktop_stage_panel(&mut self, ui: &mut Ui, conn: &client::Connection) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let bounds = ui.available_rect_before_wrap();
        ui.painter().rect_filled(bounds, 0., SURFACE);
        let width = bounds.width();
        let (head, _) = ui.allocate_exact_size(vec2(width, 23.), Sense::hover());
        title(ui, head, tr("STAGE", "СЦЕНА"));
        let plus = button(
            ui,
            head.right_center() - vec2(15., 0.),
            Icon::Plus,
            "add-stage",
            tr("Add Stage screen", "Добавить экран сцены"),
        );
        egui::Popup::menu(&plus)
            .frame(menu::menu_frame_for(true))
            .show(|ui| self.stage_add_menu(ui, &conn.displays));
        let pencil = button(
            ui,
            head.right_center() - vec2(43., 0.),
            Icon::Edit,
            "edit-stage",
            tr("Stage Editor", "Редактор сцены"),
        );
        if pencil.clicked() {
            self.show_stage_editor = true;
        }
        let footer_height = 120.0_f32.min((bounds.height() - 60.).max(70.));
        let list = Area::from_min_max(head.left_bottom(), bounds.max - vec2(0., footer_height));
        let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt("stage-list"));
        sub.set_clip_rect(ui.clip_rect().intersect(list));
        let sample = crate::stage_editor::desktop::preview(ru);
        let clock = StageClock {
            hour24: 13,
            minute: 23,
            second: 0,
        };
        let mut preview =
            |renderer: &mut Renderer, ui: &mut Ui, area: Area, layout: &StageLayout| {
                ui.painter().rect_filled(area, 0., Color32::BLACK);
                crate::stage_editor::StageScreens {
                    workspace: &self.workspace,
                    connection: conn,
                    planes: &mut self.stage_preview_planes,
                }
                .paint(renderer, ui, area, layout, &sample, clock);
                ui.painter().rect_stroke(
                    area,
                    0.,
                    Stroke::new(1., Color32::from_gray(112)),
                    egui::StrokeKind::Outside,
                );
            };
        let mut change = None;
        let mut edit = None;
        egui::ScrollArea::vertical()
            .id_salt("stage-outputs")
            .max_height(list.height())
            .auto_shrink([false, false])
            .show(&mut sub, |ui| {
                for output in self
                    .workspace
                    .outputs
                    .iter()
                    .filter(|o| o.role == ScreenRole::Stage)
                {
                    let (r, hit) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 67.), Sense::click());
                    ui.painter().hline(
                        r.x_range(),
                        r.bottom() - 0.5,
                        Stroke::new(1., Color32::from_gray(102)),
                    );
                    let active = self.workspace.stage_assignments.get(&output.id);
                    let layout = self
                        .workspace
                        .stage_layouts
                        .iter()
                        .find(|l| Some(&l.id) == active)
                        .unwrap_or_else(|| default_stage_text());
                    let px =
                        Area::from_center_size(r.right_center() - vec2(68., 0.), vec2(89., 50.));
                    let text = ui.painter().with_clip_rect(
                        Area::from_min_max(r.min, px.left_bottom() - vec2(6., 0.))
                            .intersect(ui.clip_rect()),
                    );
                    text.text(
                        r.left_center() + vec2(9., -10.),
                        Align2::LEFT_CENTER,
                        &output.name,
                        FontId::proportional(12.),
                        Color32::from_gray(238),
                    );
                    text.text(
                        r.left_center() + vec2(9., 10.),
                        Align2::LEFT_CENTER,
                        &layout.name,
                        FontId::proportional(12.),
                        Color32::from_gray(144),
                    );
                    preview(&mut self.renderer, ui, px, layout);
                    selector_arrows(ui, r.right_center() - vec2(13., 0.));
                    egui::Popup::menu(&hit)
                        .frame(menu::menu_frame_for(true))
                        .width(260.)
                        .align(egui::RectAlign::BOTTOM_END)
                        .show(|ui| {
                            menu::desktop_menu_style(ui);
                            ui.set_width(260.);
                            if ui
                                .button(tr(
                                    "Edit selected layout…",
                                    "Редактировать выбранный макет…",
                                ))
                                .clicked()
                            {
                                edit = Some(active.cloned());
                                ui.close();
                            }
                            ui.separator();
                            let extra = active.is_none().then_some(default_stage_text());
                            for candidate in
                                extra.into_iter().chain(self.workspace.stage_layouts.iter())
                            {
                                let (rect, response) =
                                    ui.allocate_exact_size(vec2(260., 58.), Sense::click());
                                if response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        0.,
                                        Color32::from_rgb(84, 111, 140),
                                    );
                                }
                                let is_default = std::ptr::eq(candidate, default_stage_text());
                                if is_default || Some(&candidate.id) == active {
                                    ui.painter().rect_filled(
                                        Area::from_center_size(
                                            rect.left_center() + vec2(12., 0.),
                                            vec2(22., 22.),
                                        ),
                                        0.,
                                        SELECTED,
                                    );
                                    ui.painter().text(
                                        rect.left_center() + vec2(12., 0.),
                                        Align2::CENTER_CENTER,
                                        "✓",
                                        FontId::proportional(14.),
                                        Color32::WHITE,
                                    );
                                }
                                preview(
                                    &mut self.renderer,
                                    ui,
                                    Area::from_min_size(rect.min + vec2(32., 4.), vec2(89., 50.)),
                                    candidate,
                                );
                                ui.painter()
                                    .with_clip_rect(rect.intersect(ui.clip_rect()))
                                    .text(
                                        rect.left_center() + vec2(127., 0.),
                                        Align2::LEFT_CENTER,
                                        &candidate.name,
                                        FontId::proportional(12.),
                                        Color32::WHITE,
                                    );
                                if response.clicked() {
                                    change = Some((
                                        output.id.clone(),
                                        if is_default {
                                            String::new()
                                        } else {
                                            candidate.id.clone()
                                        },
                                    ));
                                    ui.close();
                                }
                            }
                        });
                }
            });
        if let Some(id) = edit {
            self.features.stage_selection = id;
            self.show_stage_editor = true;
        }
        if let Some((output, layout)) = change
            && conn.connected
            && self.storage_error.is_none()
        {
            self.assign_stage(&output, layout);
        }
        let foot = Area::from_min_max(list.left_bottom(), bounds.max);
        let title_bar = Area::from_min_size(foot.min, vec2(width, 19.));
        ui.painter().rect_filled(foot, 0., DETAIL);
        ui.painter()
            .rect_filled(title_bar, 0., Color32::from_gray(18));
        title(ui, title_bar, tr("STAGE MESSAGE", "СООБЩЕНИЕ СЦЕНЫ"));
        let field = Area::from_min_max(foot.min + vec2(7., 24.), foot.max - vec2(7., 36.));
        ui.visuals_mut().extreme_bg_color = Color32::from_gray(34);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., Color32::from_gray(96));
        ui.place(
            field,
            egui::TextEdit::multiline(&mut self.stage_message)
                .id(ui.id().with("stage-message"))
                .desired_width(field.width())
                .min_size(field.size())
                .font(FontId::proportional(12.))
                .char_limit(8192),
        );
        let btn = Area::from_min_size(foot.right_bottom() - vec2(85., 30.), vec2(80., 22.));
        let active = !conn.state.stage_message.is_empty();
        let clear = active
            && (self.stage_message == conn.state.stage_message
                || self.stage_message.trim().is_empty());
        let label = if clear {
            tr("Clear", "Скрыть")
        } else {
            tr("Show", "Показать")
        };
        let tip = tr(
            "Appears in objects linked to Stage Message",
            "Появляется в объектах с привязанным текстом «Сообщение сцены»",
        );
        ui.painter()
            .with_clip_rect(
                Area::from_min_max(field.left_bottom(), btn.left_bottom() + vec2(-5., 7.))
                    .intersect(ui.clip_rect()),
            )
            .text(
                field.left_bottom() + vec2(0., 5.),
                Align2::LEFT_TOP,
                if ru {
                    "Появляется в объектах с привязанным текстом\n«Сообщение сцены»"
                } else {
                    "Appears in objects linked to\nStage Message"
                },
                FontId::proportional(11.5),
                MUTED,
            );
        let send = ui
            .place(
                btn,
                egui::Button::new(label)
                    .fill(Color32::from_gray(108))
                    .min_size(btn.size()),
            )
            .on_hover_text(tip);
        if send.clicked() && conn.connected {
            self.client.command(Command::SetStageMessage {
                text: if clear {
                    String::new()
                } else {
                    self.stage_message.clone()
                },
            });
        }
    }
}
