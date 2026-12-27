use crate::migration::{self, DATA, REPORT, Report, Request};
use anyhow::{Context, Result, ensure};
use egui::{
    Align, Button, Color32 as Color, FontFamily, FontId, Frame, RichText, Stroke, Ui, vec2,
};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    time::Duration,
};

const PURPLE: Color = Color::from_rgb(92, 66, 205);
const INK: Color = Color::from_rgb(32, 34, 54);
const MUTED: Color = Color::from_rgb(83, 88, 112);
const LINE: Color = Color::from_rgb(218, 220, 233);
const BG: Color = Color::from_rgb(245, 246, 251);

pub fn start() -> eframe::Result {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../presenter/assets/app-icon.png"))
            .unwrap();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon.clone())
            .with_inner_size([760., 675.])
            .with_min_inner_size([570., 490.]),
        #[cfg(windows)]
        renderer: eframe::Renderer::Wgpu,
        #[cfg(target_os = "macos")]
        renderer: eframe::Renderer::Glow,
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Ekkya Migrator",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_theme(egui::Theme::Light);
            let mut fonts = egui::FontDefinitions::default();
            for (key, bytes) in [
                (
                    "inter",
                    include_bytes!("../../presenter/assets/inter/latin-440.ttf").as_slice(),
                ),
                (
                    "inter-ru",
                    include_bytes!("../../presenter/assets/inter/cyrillic-440.ttf").as_slice(),
                ),
                (
                    "inter-b",
                    include_bytes!("../../presenter/assets/inter/latin-670.ttf").as_slice(),
                ),
                (
                    "inter-ru-b",
                    include_bytes!("../../presenter/assets/inter/cyrillic-670.ttf").as_slice(),
                ),
            ] {
                fonts
                    .font_data
                    .insert(key.into(), egui::FontData::from_static(bytes).into());
            }
            let list = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
            list.splice(0..0, ["inter".into(), "inter-ru".into()]);
            let mut bold = list.clone();
            bold.splice(0..0, ["inter-b".into(), "inter-ru-b".into()]);
            fonts.families.insert(FontFamily::Name("bold".into()), bold);
            ctx.set_fonts(fonts);
            ctx.all_styles_mut(|s| {
                s.spacing.item_spacing = vec2(9., 8.);
                s.spacing.interact_size.y = 28.;
                s.spacing.button_padding = vec2(12., 7.);
                s.visuals.override_text_color = Some(INK);
                s.visuals.selection.bg_fill = Color::from_rgb(224, 218, 255);
                s.visuals.hyperlink_color = PURPLE;
                s.visuals.extreme_bg_color = BG;
                s.visuals.widgets.inactive.weak_bg_fill = BG;
                s.visuals.widgets.hovered.weak_bg_fill = Color::from_rgb(235, 233, 254);
                for kind in [egui::TextStyle::Body, egui::TextStyle::Button] {
                    s.text_styles.insert(kind, FontId::proportional(14.));
                }
            });
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            let logo = ctx.load_texture("Ekkya", image, egui::TextureOptions::LINEAR);
            Ok(Box::new(Wizard::new(logo)))
        }),
    )
}

enum Update {
    Status(&'static str),
    Done(Result<Report>),
}

struct Wizard {
    logo: egui::TextureHandle,
    source: String,
    package: String,
    parent: String,
    media: String,
    fonts: String,
    transfer: bool,
    system_fonts: bool,
    from_package: bool,
    busy: Option<mpsc::Receiver<Update>>,
    status: &'static str,
    result: Option<Report>,
    output: PathBuf,
    error: String,
}

fn title(s: &str, size: f32) -> RichText {
    RichText::new(s).font(FontId::new(size, FontFamily::Name("bold".into())))
}
fn note(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(13.).color(MUTED));
}
fn card() -> Frame {
    Frame::new()
        .fill(Color::WHITE)
        .corner_radius(12)
        .stroke(Stroke::new(1., LINE))
        .inner_margin(17)
}
fn primary(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        Button::new(title(text, 14.).color(Color::WHITE))
            .min_size(vec2(158., 39.))
            .corner_radius(8)
            .fill(PURPLE),
    )
    .clicked()
}
fn path_input(ui: &mut Ui, label: &str, value: &mut String, file: bool) {
    ui.label(title(label, 14.));
    ui.horizontal(|ui| {
        let hint = if file {
            "Выберите файл .presenter"
        } else {
            "Выберите папку или вставьте путь"
        };
        ui.add_sized(
            [ui.available_width() - 106., 34.],
            egui::TextEdit::singleline(value)
                .hint_text(hint)
                .margin(vec2(8., 7.)),
        );
        if ui
            .add_sized([96., 34.], Button::new("Обзор…").corner_radius(7))
            .clicked()
        {
            let dialog = rfd::FileDialog::new().set_title(label);
            let path = if file {
                dialog
                    .add_filter("Ekkya Studio", &["presenter"])
                    .pick_file()
            } else {
                dialog.pick_folder()
            };
            if let Some(p) = path {
                *value = p.to_string_lossy().into_owned();
            }
        }
    });
}
fn as_path(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"');
    (!text.is_empty()).then(|| PathBuf::from(text))
}

// Only explicitly selected or installed copies of Studio can be started.
// Never discover an executable in an imported folder or the current directory.
fn launch(root: &Path) -> Result<()> {
    let data =
        dunce::canonicalize(root.join(DATA)).context("Выберите папку результата миграции")?;
    ensure!(
        data.join("library.sqlite3").is_file() && root.join("Migration.json").is_file(),
        "Выберите папку с отчётом Migration.json и подпапкой Studio"
    );
    #[cfg(windows)]
    let mut cmd = {
        let mut exe = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|base| base.join("Programs/Ekkya Studio/presenter.exe"))
            .filter(|p| p.is_absolute() && p.is_file());
        if exe.is_none() {
            exe = rfd::FileDialog::new()
                .set_title("Выберите presenter.exe установленной Ekkya Studio")
                .add_filter("Ekkya Studio", &["exe"])
                .pick_file();
        }
        let exe = exe.context("Нужна установленная Ekkya Studio")?;
        ensure!(
            exe.file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case("presenter.exe")),
            "Выберите presenter.exe"
        );
        Command::new(exe)
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("/usr/bin/open");
        c.args(["-n", "-b", "ru.ekkya.Studio", "--args"]);
        c
    };
    cmd.arg("--data-dir")
        .arg(data)
        .args(["--port", "18186"])
        .spawn()
        .context("Не удалось запустить Ekkya Studio")?;
    Ok(())
}

impl Wizard {
    fn new(logo: egui::TextureHandle) -> Self {
        let dir = directories::UserDirs::new()
            .and_then(|d| d.document_dir().map(Path::to_owned))
            .filter(|d| d.is_dir())
            .unwrap_or_default();
        let source = ["ProPresenter", "ProPresenter 7"]
            .iter()
            .map(|s| dir.join(s))
            .find(|p| !dir.as_os_str().is_empty() && p.is_dir())
            .unwrap_or_default();
        Self {
            logo,
            source: source.to_string_lossy().into_owned(),
            parent: dir.to_string_lossy().into_owned(),
            media: String::new(),
            fonts: String::new(),
            package: String::new(),
            transfer: false,
            system_fonts: false,
            from_package: false,
            busy: None,
            status: "",
            result: None,
            output: PathBuf::new(),
            error: String::new(),
        }
    }
    fn begin(&mut self, check: bool, ctx: &egui::Context) -> Result<()> {
        let source = as_path(if self.from_package {
            &self.package
        } else {
            &self.source
        })
        .context("Сначала выберите источник")?;
        let parent = as_path(&self.parent).context("Укажите папку для результата")?;
        let parent = dunce::canonicalize(parent).context("Папка назначения недоступна")?;
        let output = (1..=9999)
            .map(|i| {
                parent.join(if i == 1 {
                    "Ekkya - ProPresenter".to_owned()
                } else {
                    format!("Ekkya - ProPresenter ({i})")
                })
            })
            .find(|p| !p.exists())
            .context("Укажите другую папку назначения")?;
        let mut job = Request {
            source,
            output: output.clone(),
            check,
            ..Default::default()
        };
        if !self.from_package {
            job.media = as_path(&self.media);
            job.fonts = as_path(&self.fonts);
            job.bundle = self.transfer;
            job.system_fonts = self.system_fonts;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("migration".into())
            .spawn(move || {
                let result = migration::run(&job, |s| {
                    let _ = tx.send(Update::Status(s));
                    ctx.request_repaint();
                });
                let _ = tx.send(Update::Done(result));
                ctx.request_repaint();
            })?;
        self.busy = Some(rx);
        self.result = None;
        self.output = output;
        self.error.clear();
        self.status = "Подготовка";
        Ok(())
    }
    fn poll(&mut self) {
        while let Some(rx) = self.busy.as_ref() {
            match rx.try_recv() {
                Ok(Update::Status(s)) => self.status = s,
                Ok(Update::Done(r)) => {
                    self.busy = None;
                    match r {
                        Ok(report) => self.result = Some(report),
                        Err(e) => self.error = format!("{e:#}"),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.busy = None;
                    self.error =
                        "Перенос прерван. Проверьте свободное место и исходные файлы.".into();
                }
            }
        }
    }
    fn form(&mut self, ui: &mut Ui) {
        ui.label(title("Переход в Ekkya Studio", 26.));
        note(
            ui,
            "Закройте ProPresenter. Мастер создаст отдельный профиль и оставит текущую библиотеку Studio без изменений.",
        );
        ui.add_space(4.);
        card().show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal(|ui|{
                ui.selectable_value(&mut self.from_package,false,"Из ProPresenter");
                ui.selectable_value(&mut self.from_package,true,"Из пакета .presenter");
            });
            if self.from_package {
                path_input(ui,"Пакет с другого компьютера",&mut self.package,true);
                note(ui,"Мастер восстановит медиа, настройки, таймеры и шаблоны из пакета.");
            } else {
                path_input(ui,"Папка данных ProPresenter",&mut self.source,false);
                note(ui,"Обычно это «Документы / ProPresenter». Внутри находятся Libraries, Playlists, Themes и Configuration.");
                ui.checkbox(&mut self.system_fonts, "Добавить используемые шрифты с этого компьютера");
                if self.system_fonts { note(ui,"Отметьте только при наличии прав на перенос шрифтов. Мастер проверяет ограничения встраивания."); }
                egui::CollapsingHeader::new(title("Дополнительные папки медиа и шрифтов",14.).color(PURPLE))
                    .default_open(!self.fonts.is_empty()||!self.media.is_empty()).show(ui,|ui|{
                        path_input(ui,"Дополнительные медиа",&mut self.media,false);
                        note(ui,"Все поддерживаемые фото, аудио и видео из этой папки и подпапок попадут в профиль.");
                        path_input(ui,"Шрифты для используемых гарнитур",&mut self.fonts,false);
                        note(ui,"Используйте только разрешённые для переноса файлы. Системная установка не требуется для Studio с поддержкой шрифтов профиля.");
                    });
            }
        });
        ui.add_space(3.);
        card().show(ui,|ui|{
            ui.set_width(ui.available_width());
            path_input(ui,"Куда сохранить новый профиль",&mut self.parent,false);
            note(ui,"Внутри появится новая папка «Ekkya - ProPresenter». После переноса оставьте её на месте.");
            if !self.from_package {
                ui.checkbox(&mut self.transfer,"Создать также пакет для другого компьютера");
                if self.transfer {note(ui,"Пакету понадобится дополнительное место на диске. Храните его вместе с отчётом в закрытом доступе.");}
            }
        });
        ui.add_space(4.);
        note(
            ui,
            "Проверка использует временную папку. В оригиналах могут быть ключи трансляции. Храните профиль и пакет в закрытом доступе.",
        );
        ui.horizontal(|ui| {
            if primary(ui, "Создать профиль")
                && let Err(e) = self.begin(false, ui.ctx())
            {
                self.error = format!("{e:#}")
            }
            if ui.button("Проверить").clicked()
                && let Err(e) = self.begin(true, ui.ctx())
            {
                self.error = format!("{e:#}")
            }
        });
    }
    fn summary(&mut self, ui: &mut Ui) {
        let report = self.result.as_ref().unwrap();
        let preview = report.preview;
        ui.label(title(
            if preview {
                "Результат проверки"
            } else {
                "Профиль создан"
            },
            25.,
        ));
        if preview {
            note(
                ui,
                "Временная копия удалена. При создании профиля данные будут прочитаны заново.",
            );
        } else {
            ui.label(self.output.display().to_string());
            if report.package {
                note(
                    ui,
                    "Для другого компьютера скопируйте Ekkya.presenter и Migration.txt. На нём выберите «Из пакета .presenter».",
                );
            }
        }
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let counts: Vec<_> = report.counts.iter().filter(|(_, n)| **n > 0).collect();
            ui.columns(2, |cols| {
                for (i, (k, v)) in counts.iter().enumerate() {
                    cols[i % 2].horizontal(|ui| {
                        ui.add_sized(
                            [34., 18.],
                            egui::Label::new(title(&v.to_string(), 15.).color(PURPLE)),
                        );
                        ui.label(**k);
                    });
                }
            });
        });
        ui.add_space(3.);
        ui.label(title(
            &format!("Что проверить  ·  {}", report.warnings.len()),
            16.,
        ));
        note(
            ui,
            "Назначьте мониторы зала и сцены вручную. До служения проверьте показ, текст и звук.",
        );
        egui::ScrollArea::vertical()
            .id_salt("warnings")
            .max_height(144.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for text in &report.warnings {
                    ui.label(RichText::new(format!("• {text}")).size(13.));
                }
            });
        ui.add_space(6.);
        let mut again = false;
        ui.horizontal_wrapped(|ui| {
            if preview {
                if primary(ui, "Создать профиль")
                    && let Err(e) = self.begin(false, ui.ctx())
                {
                    self.error = format!("{e:#}")
                }
            } else {
                if primary(ui, "Открыть в Ekkya")
                    && let Err(e) = launch(&self.output)
                {
                    self.error = format!("{e:#}")
                }
                for (name, path) in [
                    ("Отчёт", self.output.join(REPORT)),
                    ("Папка", self.output.clone()),
                ] {
                    if ui.button(name).clicked()
                        && let Err(e) = open::that(path)
                    {
                        self.error = e.to_string()
                    }
                }
            }
            again = ui.button("Назад").clicked();
        });
        if again {
            self.result = None;
            self.error.clear();
        }
    }
}

impl eframe::App for Wizard {
    fn ui(&mut self, root: &mut Ui, _: &mut eframe::Frame) {
        self.poll();
        if self.busy.is_some() {
            root.ctx().request_repaint_after(Duration::from_millis(120));
            if root.input(|i| i.viewport().close_requested()) {
                root.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(22)).show(root,|ui|{
            ui.horizontal(|ui|{
                ui.image((self.logo.id(),vec2(34.,34.)));
                ui.label(title("Ekkya Migrator",17.));
                ui.with_layout(egui::Layout::right_to_left(Align::Center),|ui|{
                    if self.busy.is_none() && ui.link("Открыть готовый профиль…").clicked()
                        && let Some(p)=rfd::FileDialog::new().set_title("Папка с отчётом Migration.json").pick_folder()
                        && let Err(e)=launch(&p) {self.error=format!("{e:#}");}
                });
            });
            ui.separator();
            if !self.error.is_empty() {
                ui.colored_label(Color::from_rgb(166,43,57),&self.error);
            }
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                ui.add_space(6.);
                if self.busy.is_some() {
                    ui.vertical_centered(|ui|{
                        ui.add_space(105.);
                        ui.add(egui::Spinner::new().size(36.).color(PURPLE));
                        ui.add_space(10.);
                        ui.label(title(self.status,19.));
                        note(ui,"До завершения оставьте мастер открытым и не меняйте исходные файлы.");
                    });
                } else if self.result.is_some() {self.summary(ui);} else {self.form(ui);}
            });
        });
    }
}
