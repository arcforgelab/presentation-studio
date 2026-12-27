//! A diagnostic overlay is routed independently, leaving the slide and output
//! state untouched even when a cue changes while the overlay is visible.
use super::settings::controls::{option, row, setting};
use super::*;

const PATTERN_SIZE: Vec2 = Vec2::new(346., 637.);

fn send_if_changed(app: &App, old: &ScreenTest, new: &ScreenTest, connected: bool) {
    if connected && new != old && (new.shown || new.identify || old.shown || old.identify) {
        app.client
            .command(Command::ScreenTest { test: new.clone() });
    }
}

impl App {
    pub(crate) fn open_test_patterns(&mut self) {
        self.ui_state.test_patterns_open = true;
        self.ui_state.activate_tool = Some("test-card");
    }
    pub(crate) fn test_patterns_dialog(&mut self, ctx: &egui::Context) {
        if !self.ui_state.test_patterns_open {
            return;
        }
        if self.use_tool_viewports(ctx) {
            let available = crate::startup::work_area(ctx).map_or_else(
                || {
                    ctx.input(|i| i.viewport().monitor_size)
                        .unwrap_or(PATTERN_SIZE)
                        .y
                },
                |rect| rect.height() - 8.,
            );
            if !self.tool_window(
                ctx,
                "test-card",
                self.tr("Test Patterns", "Тестовые паттерны"),
                [PATTERN_SIZE.x, available.clamp(320., PATTERN_SIZE.y)],
                Self::test_patterns_dialog,
            ) {
                self.ui_state.test_patterns_open = false;
                let mut test = self.client.snapshot().state.test;
                if test.identify || test.shown {
                    test.identify = false;
                    test.shown = false;
                    self.client.command(Command::ScreenTest { test });
                }
            }
            return;
        }
        let live = self.client.snapshot();
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let key = egui::Id::new("test-pattern-draft");
        let mut draft = ctx
            .data(|d| d.get_temp::<ScreenTest>(key))
            .unwrap_or_else(|| live.state.test.clone());
        let previous = draft.clone();
        let mut open = true;
        let width = 314.;
        let native = ctx.viewport_id() != egui::ViewportId::ROOT;
        let bounds = ctx.content_rect();
        let window =
            egui::Window::new(RichText::new(tr("Test Patterns", "Тестовые паттерны")).size(13.))
                .id(egui::Id::new("studio-test-patterns"))
                .resizable(false)
                .collapsible(false)
                .open(&mut open);
        let window = if native {
            window.fixed_rect(bounds).constrain_to(bounds)
        } else {
            let size = PATTERN_SIZE.min(bounds.shrink(3.).size());
            window
                .default_rect(egui::Rect::from_center_size(bounds.center(), size))
                .constrain_to(bounds.shrink(3.))
        };
        window
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(Color32::from_gray(65))
                    .inner_margin(egui::Margin::symmetric(15, 9)),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = Vec2::new(5., 2.);
                let screens = if live.state.outputs.is_empty() {
                    self.workspace.outputs.clone()
                } else {
                    live.state.outputs.clone()
                };
                let mut selected = screens
                    .iter()
                    .find(|o| o.id == draft.target)
                    .or_else(|| screens.iter().find(|o| draft.matches(o)))
                    .cloned()
                    .unwrap_or_else(|| OutputConfig::placeholder("Screen", ScreenRole::Audience));
                selected.width = selected.width.max(1);
                selected.height = selected.height.max(1);
                let mut sample = draft.clone();
                sample.shown = true;
                sample.identify = false;
                let time = ui.input(|i| i.time as f32);
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(220., 124.), Sense::hover());
                    self.renderer.test_card(ui, rect, &sample, &selected, time);
                    if sample.pattern.animated() {
                        ctx.request_repaint_after(Duration::from_millis(32));
                    }
                    ui.add_space(8.);
                    if ui
                        .add_enabled(
                            live.connected,
                            egui::Button::new(if draft.shown {
                                tr("Hide", "Скрыть")
                            } else {
                                tr("Show", "Показать")
                            })
                            .min_size(Vec2::new(230., 22.)),
                        )
                        .clicked()
                    {
                        draft.shown = !draft.shown;
                    }
                });
                ui.add_space(6.);
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(ui.available_height().max(1.))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        row(ui, 33., |ui| {
                            setting(ui, tr("Screen", "Экран"), |ui| {
                                let mut destinations = vec![
                                    (String::new(), tr("All screens", "Все экраны").to_string()),
                                    (
                                        "@audience".into(),
                                        tr("All Audience screens", "Все экраны зрительного зала")
                                            .into(),
                                    ),
                                    (
                                        "@stage".into(),
                                        tr("All Stage screens", "Все экраны сцены").into(),
                                    ),
                                ];
                                destinations
                                    .extend(screens.iter().map(|o| (o.id.clone(), o.name.clone())));
                                let title = destinations
                                    .iter()
                                    .find(|(id, _)| *id == draft.target)
                                    .map(|(_, name)| name.as_str())
                                    .unwrap_or(tr("Unavailable", "Недоступен"));
                                egui::ComboBox::from_id_salt("card-target")
                                    .width(177.)
                                    .selected_text(title)
                                    .show_ui(ui, |ui| {
                                        for (id, text) in destinations {
                                            ui.selectable_value(&mut draft.target, id, text);
                                        }
                                    });
                            });
                        });
                        option(
                            ui,
                            tr("Identify screens", "Определить экраны"),
                            "",
                            &mut draft.identify,
                        );
                        row(ui, 33., |ui| {
                            setting(ui, tr("Logo", "Логотип"), |ui| {
                                let text = match draft.logo.as_deref() {
                                    Some("@ekkya") => "Ekkya Studio",
                                    None => tr("None", "Нет"),
                                    _ => tr("Custom", "Свой"),
                                };
                                egui::ComboBox::from_id_salt("pattern-logo")
                                    .selected_text(text)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut draft.logo,
                                            None,
                                            tr("None", "Нет"),
                                        );
                                        ui.selectable_value(
                                            &mut draft.logo,
                                            Some("@ekkya".into()),
                                            "Ekkya Studio",
                                        );
                                        if ui
                                            .button(tr("Import logo…", "Импортировать логотип…"))
                                            .clicked()
                                        {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .add_filter(
                                                    "Image",
                                                    &["png", "jpg", "webp", "jpeg"],
                                                )
                                                .pick_file()
                                            {
                                                match self.manage_asset(&path) {
                                                    Ok(p) => {
                                                        draft.logo =
                                                            Some(p.to_string_lossy().into_owned())
                                                    }
                                                    Err(e) => self.notify(e, true),
                                                }
                                            }
                                            ui.close();
                                        }
                                    });
                            });
                        });
                        ui.add_space(9.);
                        row(ui, 74., |ui| {
                            let area = ui.max_rect();
                            ui.painter().text(
                                area.left_center() - Vec2::new(0., 10.),
                                egui::Align2::LEFT_CENTER,
                                tr("Test pattern", "Тестовый паттерн"),
                                egui::FontId::proportional(12.5),
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                area.left_center() + Vec2::new(0., 11.),
                                egui::Align2::LEFT_CENTER,
                                draft.pattern.label(ru),
                                egui::FontId::proportional(11.),
                                MUTED,
                            );
                            let preview = egui::Rect::from_center_size(
                                area.right_center() - Vec2::new(66., 0.),
                                Vec2::new(100., 56.),
                            );
                            self.renderer
                                .test_card(ui, preview, &sample, &selected, time);
                            Icon::ChevronDown.paint(
                                ui,
                                area.right_center() - Vec2::new(7., 0.),
                                12.,
                                MUTED,
                            );
                            let button =
                                ui.interact(area, ui.id().with("choose-pattern"), Sense::click());
                            egui::Popup::menu(&button).width(322.).show(|ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(472.)
                                    .show(ui, |ui| {
                                        for pattern in CardKind::ALL {
                                            let (rect, r) = ui.allocate_exact_size(
                                                Vec2::new(308., 61.),
                                                Sense::click(),
                                            );
                                            if r.hovered() || draft.pattern == pattern {
                                                ui.painter().rect_filled(
                                                    rect,
                                                    1.,
                                                    Color32::from_rgb(56, 101, 147),
                                                );
                                            }
                                            if draft.pattern == pattern {
                                                ui.painter().text(
                                                    rect.left_center() + Vec2::new(11., 0.),
                                                    egui::Align2::CENTER_CENTER,
                                                    "✓",
                                                    egui::FontId::proportional(15.),
                                                    Color32::WHITE,
                                                );
                                            }
                                            let thumb = egui::Rect::from_min_size(
                                                rect.min + Vec2::new(26., 2.),
                                                Vec2::new(100., 56.),
                                            );
                                            sample.pattern = pattern;
                                            self.renderer
                                                .test_card(ui, thumb, &sample, &selected, time);
                                            ui.painter().text(
                                                rect.left_center() + Vec2::new(133., 0.),
                                                egui::Align2::LEFT_CENTER,
                                                pattern.label(ru),
                                                egui::FontId::proportional(11.4),
                                                Color32::WHITE,
                                            );
                                            if r.clicked() {
                                                draft.pattern = pattern;
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        });
                        ui.add_space(9.);
                        if draft.pattern == CardKind::Grid {
                            option(
                                ui,
                                tr("Show circles", "Показывать окружности"),
                                "",
                                &mut draft.circles,
                            );
                            option(
                                ui,
                                tr("Show diagonals", "Показывать диагонали"),
                                "",
                                &mut draft.diagonals,
                            );
                        }
                        if matches!(draft.pattern, CardKind::Grid | CardKind::Radar) {
                            option(ui, tr("Show grid", "Показывать сетку"), "", &mut draft.grid);
                            row(ui, 36., |ui| {
                                setting(
                                    ui,
                                    tr("Grid spacing", "Интервалы сетки"),
                                    |ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut draft.spacing)
                                                .range(8..=1000),
                                        )
                                    },
                                );
                            });
                        }
                        option(
                            ui,
                            tr("Invert colors", "Инвертировать цвета"),
                            "",
                            &mut draft.invert,
                        );
                        if draft.pattern == CardKind::Sync {
                            ui.weak(tr(
                                "Visual time marker only. No speaker test tone.",
                                "Маркер времени без звукового сигнала.",
                            ));
                        }
                    });
            });
        if !open {
            draft.shown = false;
            draft.identify = false;
        }
        send_if_changed(self, &previous, &draft, live.connected);
        ctx.data_mut(|d| d.insert_temp(key, draft));
        self.ui_state.test_patterns_open = open;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_diagnostic_pattern_keeps_current_next_and_media_intact() {
        let mut live = LiveState::default();
        let ws = Workspace::demo();
        let p = &ws.presentations[0];
        live.apply(p.cue(&p.slides[0], Some(&p.slides[1]))).unwrap();
        for pattern in CardKind::ALL {
            let test = ScreenTest {
                shown: true,
                pattern,
                target: "@stage".into(),
                ..Default::default()
            };
            assert!(!test.matches(&ws.outputs[0]));
            assert!(test.matches(&ws.outputs[1]));
            live.apply(Command::ScreenTest { test }).unwrap();
            assert_eq!(live.current.as_ref(), Some(&p.slides[0]));
            assert_eq!(live.next.as_ref(), Some(&p.slides[1]));
        }
        live.apply(Command::Clear { layer: None }).unwrap();
        assert!(!live.test.shown);
    }
}
