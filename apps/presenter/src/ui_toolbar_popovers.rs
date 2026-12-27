//! The toolbar owns its dropdowns. Editing a preset, opening a workspace and
//! starting a recording are separate actions from opening the corresponding menu.
use super::*;
use egui::{Align2, FontId, RectAlign, Response, Ui, vec2};

pub(crate) fn dropdown<'a>(button: &Response, width: f32) -> egui::Popup<'a> {
    egui::Popup::menu(button)
        .frame(menu::menu_frame_for(true))
        .width(width - 10.)
        .gap(-2.)
}

pub(crate) fn row(
    ui: &mut Ui,
    title: &str,
    shortcut: &str,
    checked: bool,
    enabled: bool,
) -> Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 21.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    if enabled && (response.hovered() || response.has_focus()) {
        painter.rect_filled(r, 0., Color32::from_rgb(86, 113, 142));
    }
    let c = if enabled {
        Color32::from_gray(244)
    } else {
        Color32::from_gray(177)
    };
    if checked {
        let mark = egui::Rect::from_min_size(r.min, vec2(21., 21.));
        painter.rect_filled(mark, 0., Color32::from_rgb(56, 112, 168));
        let pos = mark.center();
        painter.add(egui::Shape::line(
            vec![
                pos + vec2(-4., 0.),
                pos + vec2(-1., 3.),
                pos + vec2(4., -5.),
            ],
            Stroke::new(1.8, Color32::from_gray(238)),
        ));
    }
    let font = FontId::proportional(12.);
    let end = if !shortcut.is_empty() {
        painter
            .text(
                r.right_center() - vec2(7., 0.),
                Align2::RIGHT_CENTER,
                shortcut,
                font.clone(),
                Color32::from_gray(191),
            )
            .left()
            - 5.
    } else {
        r.right()
    };
    let start = r.left_center() + vec2(32., 0.);
    painter
        .with_clip_rect(
            egui::Rect::from_min_max(r.min, egui::pos2(end, r.bottom())).intersect(ui.clip_rect()),
        )
        .text(start, Align2::LEFT_CENTER, title, font, c);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, checked, title)
    });
    response
}

// egui has one memory-tracked popup per viewport. Tracking an inner
// menu there would evict the account card that owns it on the next frame.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum StatusPanel {
    Workspaces,
    Diagnostics,
}
impl App {
    fn toggle_status_panel(&mut self, panel: StatusPanel) {
        self.ui_state.status_panel = (self.ui_state.status_panel != Some(panel)).then_some(panel);
    }
    pub(super) fn toolbar_looks(&mut self, button: &Response) {
        dropdown(button, 260.).show(|ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(250.);
            self.audience_look_menu(ui);
            ui.add(egui::Separator::default().spacing(2.));
            if row(
                ui,
                self.tr("Edit Audience Looks…", "Редактировать вид зала…"),
                "Ctrl+!",
                false,
                true,
            )
            .clicked()
            {
                self.open_audience_looks();
                ui.close();
            }
            menu::desktop_menu_divider(ui);
        });
    }
    pub(super) fn toolbar_capture(&mut self, button: &Response) {
        dropdown(button, 172.).show(|ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(162.);
            self.prepare_capture();
            let status = self.client.snapshot().capture;
            let enabled = self.can_toggle_capture();
            if row(ui, self.capture_button_text(), "", false, !status.finishing).clicked() {
                if enabled {
                    self.toggle_capture(ui.ctx())
                } else {
                    self.open_capture_settings();
                }
                ui.close();
            }
            if row(
                ui,
                self.tr("Capture Settings…", "Настройки захвата…"),
                "",
                false,
                true,
            )
            .clicked()
            {
                self.open_capture_settings();
                ui.close();
            }
            menu::desktop_menu_divider(ui);
        });
    }
    pub(super) fn toolbar_status(&mut self, button: &Response) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let snapshot = self.client.snapshot();
        if button.clicked() {
            self.ui_state.status_panel = None;
            self.ui_state.status_workspaces = self
                .store
                .as_ref()
                .and_then(|s| s.workspaces().ok())
                .unwrap_or_default();
        }
        let mut activate = None;
        let mut manage = false;
        egui::Popup::from_toggle_button_response(button)
            .align(RectAlign::BOTTOM_END)
            .gap(-1.)
            .frame(
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .fill(Color32::from_gray(48))
                    .corner_radius(5)
                    .stroke(Stroke::new(1., Color32::from_gray(80)))
                    .shadow(button.ctx.global_style().visuals.popup_shadow),
            )
            .layout(egui::Layout::top_down(egui::Align::Min))
            .width(246.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(246.);
                ui.spacing_mut().item_spacing = vec2(1., 3.);
                let (r, account) = ui.allocate_exact_size(vec2(246., 43.), Sense::click());
                if account.hovered() {
                    ui.painter().rect_filled(r, 4., Color32::from_gray(62));
                }
                let icon =
                    egui::Rect::from_center_size(r.left_center() + vec2(16., 0.), Vec2::splat(31.));
                brand::mark(ui, icon, None);
                ui.painter().text(
                    r.left_center() + vec2(43., -8.),
                    Align2::LEFT_CENTER,
                    tr("Account", "Учётная запись"),
                    brand::font(13., true),
                    Color32::WHITE,
                );
                ui.painter().text(
                    r.left_center() + vec2(43., 10.),
                    Align2::LEFT_CENTER,
                    tr("Local mode", "Локальный режим"),
                    FontId::proportional(12.),
                    Color32::from_gray(202),
                );
                if account.clicked()
                    && account
                        .interact_pointer_pos()
                        .is_some_and(|p| p.x < r.right() - 35.)
                {
                    self.open_settings_page(settings::SettingsPage::Account);
                    ui.close();
                }
                ui.add(egui::Separator::default().spacing(2.));
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [118., 29.],
                        egui::Label::new(
                            egui::RichText::new(tr("Workspace", "Раб. пространство"))
                                .strong()
                                .size(12.),
                        ),
                    );
                    let workspace = ui.add_sized(
                        [123., 27.],
                        egui::Button::new(
                            egui::RichText::new(format!(
                                "{}  ▾",
                                ellipsize(&self.workspace.name, 13)
                            ))
                            .size(12.),
                        )
                        .frame(false)
                        .truncate(),
                    );
                    if workspace.clicked() {
                        self.toggle_status_panel(StatusPanel::Workspaces);
                    }
                    egui::Popup::menu(&workspace)
                        .open(self.ui_state.status_panel == Some(StatusPanel::Workspaces))
                        .align(RectAlign::BOTTOM_END)
                        .anchor(workspace.rect.right_bottom() + vec2(4., 0.))
                        .frame(menu::menu_frame_for(true))
                        .width(280.)
                        .show(|ui| {
                            menu::desktop_menu_style(ui);
                            ui.set_width(280.);
                            if self.ui_state.status_workspaces.is_empty() {
                                row(ui, &self.workspace.name, "", true, true);
                            }
                            for entry in &self.ui_state.status_workspaces {
                                if row(ui, &entry.name, "", entry.active, true).clicked() {
                                    if !entry.active {
                                        activate = Some(entry.id.clone());
                                    }
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if row(
                                ui,
                                tr("Manage Workspaces…", "Управление рабочими пространствами…"),
                                "",
                                false,
                                true,
                            )
                            .clicked()
                            {
                                manage = true;
                                ui.close();
                            }
                            menu::desktop_menu_divider(ui);
                        });
                });
                if self.ui_state.settings.manager || activate.is_some() || manage {
                    ui.close();
                }
                // Keep transport diagnostics accessible without occupying a second
                // permanent toolbar slot or introducing another modal dialog.
                let detail = if snapshot.connected {
                    tr("Show connected", "Показ подключён")
                } else {
                    tr("Show offline", "Нет связи с показом")
                };
                let status = egui::Rect::from_center_size(
                    r.right_center() - vec2(17., 0.),
                    Vec2::splat(25.),
                );
                let button = ui.interact(status, ui.id().with("show-controls"), Sense::click());
                if button.hovered() {
                    ui.painter().rect_filled(status, 3., Color32::from_gray(80));
                }
                Icon::More.paint(ui, status.center(), 17., MUTED);
                ui.painter().circle_filled(
                    status.left_center() - vec2(4., 0.),
                    3.5,
                    if snapshot.connected { GREEN } else { ORANGE },
                );
                button.clone().on_hover_text(detail);
                if button.clicked() {
                    self.toggle_status_panel(StatusPanel::Diagnostics);
                }
                egui::Popup::menu(&button)
                    .open(self.ui_state.status_panel == Some(StatusPanel::Diagnostics))
                    .align(RectAlign::BOTTOM_END)
                    .anchor(r.right_bottom() + vec2(0., 39.))
                    .width(295.)
                    .show(|ui| {
                        self.show_process_controls(ui, &snapshot);
                        ui.separator();
                        self.notification_list(ui, &snapshot);
                    });
            });
        if let Some(id) = activate {
            if let Err(e) = self.switch_workspace(&id) {
                self.notify(e, true);
            } else {
                self.ui_state.reset_panels = true;
                self.show_settings = false;
            }
        }
        if manage {
            self.ui_state.settings.manager = true;
        }
    }
}
fn ellipsize(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(max - 1).collect::<String>())
    }
}
