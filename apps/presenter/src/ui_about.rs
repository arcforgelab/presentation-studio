//! About and local package information use the same presentation in a native
//! child window and when captured by the interface regression suite.
use super::*;
use egui::{Align2, FontId, Rect, Sense, vec2};

fn bundle_file(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let folder = exe.parent()?;
    let parent = folder.parent().unwrap_or(folder);
    [
        folder.to_owned(),
        parent.to_owned(),
        parent.join("share"),
        folder.join("resources"),
        parent.join("Resources"),
    ]
    .into_iter()
    .map(|dir| dir.join(name))
    .find(|p| p.is_file())
}
impl App {
    fn open_readme(&mut self, doc: &str) {
        if let Some(path) = bundle_file(doc) {
            if let Err(e) = open::that_detached(path) {
                self.notify(e.to_string(), true);
            }
        } else {
            self.notify(
                self.tr(
                    "Document not found in this installation.",
                    "Документ отсутствует в этой установке.",
                )
                .into(),
                true,
            );
        }
    }
    pub(super) fn about_dialog(&mut self, ctx: &egui::Context) {
        if !self.ui_state.about_open {
            return;
        }
        if self.use_tool_viewports(ctx) {
            if !self.tool_window(
                ctx,
                "about",
                self.tr("About Ekkya Studio", "О приложении Ekkya Studio"),
                [536., 266.],
                Self::about_dialog,
            ) {
                self.ui_state.about_open = false;
            }
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut open = true;
        let mut file = None;
        egui::Window::new(tr("About Ekkya Studio", "О приложении Ekkya Studio"))
            .id("studio-about-window".into())
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(Color32::from_gray(68))
                    .inner_margin(0)
                    .corner_radius(8.),
            )
            .show(ctx, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(534., 264.), Sense::hover());
                let at = |x, y| area.min + vec2(x, y);
                let close = ui.interact(
                    Rect::from_center_size(at(509., 18.), Vec2::splat(27.)),
                    ui.id().with("close"),
                    Sense::click(),
                );
                Icon::Clear.paint(ui, close.rect.center(), 14., Color32::LIGHT_GRAY);
                if close.clicked() {
                    open = false;
                }
                brand::mark(
                    ui,
                    Rect::from_min_size(at(20., 57.), Vec2::splat(89.)),
                    None,
                );
                brand::lockup(ui, at(328., 78.), 54.);
                let line = |y, s: &str| {
                    ui.painter().text(
                        at(145., y),
                        Align2::LEFT_TOP,
                        s,
                        FontId::proportional(12.),
                        Color32::from_gray(229),
                    );
                };
                line(
                    115.,
                    &format!("{} {}", tr("Version", "Версия"), env!("CARGO_PKG_VERSION")),
                );
                line(
                    156.,
                    tr(
                        "Ekkya Studio · Development build",
                        "Ekkya Studio · Предварительная сборка",
                    ),
                );
                line(180., "Rust, egui, wgpu, Parley, GStreamer");
                line(195., "Inter, Roboto, DejaVu Sans, Phosphor");
                for (i, (title, doc)) in [
                    (
                        tr("Third-party licenses", "Лицензии сторонних разработчиков"),
                        "third-party/THIRD-PARTY-NOTICES.txt",
                    ),
                    (
                        tr("License agreement", "Лицензионное соглашение"),
                        "licenses/Ekkya-Studio.txt",
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let rect =
                        Rect::from_min_size(at(145. + i as f32 * 185., 221.), vec2(176., 22.));
                    let hit = ui.put(
                        rect,
                        egui::Button::new(RichText::new(title).size(12.))
                            .truncate()
                            .corner_radius(0.)
                            .fill(Color32::from_gray(110)),
                    );
                    if hit.on_hover_text(title).clicked() {
                        file = Some(doc);
                    }
                }
            });
        self.ui_state.about_open = open && !ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if let Some(doc) = file {
            self.open_readme(doc);
        }
    }

    pub(crate) fn update_notice(&mut self, ctx: &egui::Context) {
        if !self.ui_state.check_update {
            return;
        }
        if self.use_tool_viewports(ctx) {
            if !self.tool_window(
                ctx,
                "check-updates",
                self.tr("Check for Updates", "Проверить обновления"),
                [478., 249.],
                Self::update_notice,
            ) {
                self.ui_state.check_update = false;
            }
            return;
        }
        let ru = self.workspace.language == "ru";
        let mut open = true;
        let mut done = false;
        egui::Window::new(self.tr("Studio updates", "Обновления Studio"))
            .id("studio-update-check".into())
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(430.);
                ui.set_min_height(178.);
                done = self
                    .updates
                    .show(ui, ru, self.workspace.settings.beta_updates);
            });
        self.ui_state.check_update =
            open && !done && !ctx.input(|i| i.key_pressed(egui::Key::Escape));
    }
}
