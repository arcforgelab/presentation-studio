//! Capture presets are local to this operator. URLs and keys are never saved,
//! printed, copied to the workspace or exposed in the status endpoint.
use super::*;
use egui::{ComboBox, Context, Ui, vec2};
use presenter_media::capture::{CaptureRequest, CaptureSpec, Codec, Destination};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const DISK: &[(u32, u32, u32, u32)] = &[
    (640, 360, 30, 4000),
    (854, 480, 30, 4000),
    (1280, 720, 30, 6000),
    (1280, 720, 30, 10000),
    (1280, 720, 30, 14000),
    (1280, 720, 60, 16000),
    (1920, 1080, 30, 20000),
    (1920, 1080, 60, 24000),
];
const LIVE: &[(u32, u32, u32, u32)] = &[
    (640, 360, 30, 800),
    (854, 480, 30, 1500),
    (1280, 720, 30, 2500),
    (1280, 720, 60, 4500),
    (1920, 1080, 30, 6000),
    (1920, 1080, 60, 8500),
];
#[derive(Default, Serialize, Deserialize, Clone)]
pub(crate) struct Profiles {
    pub items: Vec<(String, CaptureSpec)>,
    pub last: Option<CaptureSpec>,
}
#[derive(Default)]
pub(crate) struct CaptureUi {
    pub open: bool,
    pub profiles: Profiles,
    pub draft: CaptureSpec,
    pub address: String,
    pub key: String,
    pub naming: bool,
    pub focus_name: bool,
    pub name: String,
    pub custom: bool,
    pub loaded: bool,
    pub was_running: bool,
    last_error: Option<String>,
}
fn capture_error(error: &str, ru: bool) -> &str {
    if !ru {
        return error;
    }
    match error {
        "Encoder startup timed out" => "Кодировщик не успел запуститься. Повторите попытку.",
        "Encoder could not start" => {
            "Не удалось запустить кодировщик. Проверьте кодек и папку записи."
        }
        "Encoder is not keeping up" | "Capture stalled for over 3 seconds" => {
            "Запись прервана. Снизьте разрешение или частоту кадров и повторите попытку."
        }
        "Encoder stopped accepting frames" | "Capture writer stopped" => {
            "Кодировщик остановился. Проверьте свободное место и параметры записи."
        }
        "Encoder failed. Check the selected codec, output directory or stream endpoint." => {
            "Ошибка кодирования. Проверьте кодек, папку записи или адрес трансляции."
        }
        "Encoder did not finalize in time" => "Кодировщик не успел завершить запись.",
        "Recording source removed" => "Экран для записи был удалён.",
        "Capture renderer startup timed out" | "Capture renderer stopped" => {
            "Не удалось получить изображение для записи. Проверьте источник и параметры экрана."
        }
        "No video recorded" | "No source frame was received" => "Записать видео не удалось.",
        _ => error,
    }
}
fn encoding_label(height: u32, fps: u32, kbps: u32, ru: bool) -> String {
    let rate = format!("{}", kbps as f64 / 1000.);
    format!(
        "{height}p{fps} ({} Mbps)",
        if ru { rate.replace('.', ",") } else { rate }
    )
}
fn recording_label(
    outputs: &[OutputConfig],
    source: &str,
    frames: u64,
    stream: bool,
    ru: bool,
) -> String {
    if frames == 0 {
        return match (stream, ru) {
            (true, true) => "Подготовка трансляции…",
            (false, true) => "Подготовка записи…",
            (true, false) => "Preparing stream…",
            (false, false) => "Preparing recording…",
        }
        .into();
    }
    let screen = outputs
        .iter()
        .find(|o| o.id == source)
        .map_or("", |o| o.name.as_str());
    let label = match (stream, ru) {
        (true, true) => "Эфир",
        (false, true) => "Запись",
        (true, false) => "Live",
        (false, false) => "Recording",
    };
    let unit = if !ru {
        if frames == 1 { "frame" } else { "frames" }
    } else {
        match (frames % 100, frames % 10) {
            (11..=14, _) => "кадров",
            (_, 1) => "кадр",
            (_, 2..=4) => "кадра",
            _ => "кадров",
        }
    };
    let name = if screen.is_empty() {
        String::new()
    } else {
        format!(" · {screen}")
    };
    format!("{label} · {frames} {unit}{name}")
}
fn folders() -> Vec<(&'static str, PathBuf)> {
    let mut dirs = Vec::new();
    if let Some(user) = directories::UserDirs::new() {
        for (name, folder) in [
            ("Documents", user.document_dir()),
            ("Desktop", user.desktop_dir()),
            ("Videos", user.video_dir()),
        ] {
            if let Some(folder) = folder {
                dirs.push((name, folder.to_owned()));
            }
        }
        if dirs.is_empty() {
            dirs.push(("Home", user.home_dir().to_owned()));
        }
    }
    dirs
}
fn row(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    let size = vec2(469., 22.);
    ui.horizontal(|ui| {
        ui.set_width(size.x);
        ui.spacing_mut().item_spacing.x = 9.;
        let (rect, _) = ui.allocate_exact_size(vec2(166., size.y), egui::Sense::hover());
        ui.painter().with_clip_rect(rect).text(
            rect.right_center(),
            egui::Align2::RIGHT_CENTER,
            format!("{label}:"),
            egui::FontId::proportional(11.7),
            Color32::from_gray(232),
        );
        ui.allocate_ui_with_layout(
            vec2(294., size.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(294.);
                contents(ui);
            },
        );
    });
}
fn window_frame(ctx: &Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style())
        .fill(Color32::from_gray(68))
        .inner_margin(egui::Margin::symmetric(20, 9))
        .corner_radius(8.)
}
impl CaptureUi {
    fn request(&self) -> CaptureRequest {
        let stream = self.draft.target == Destination::Rtmp;
        CaptureRequest {
            spec: self.draft.clone(),
            address: if stream {
                self.address.clone()
            } else {
                String::new()
            },
            key: if stream {
                self.key.clone()
            } else {
                String::new()
            },
        }
    }
}
impl App {
    pub(crate) fn prepare_capture(&mut self) {
        let conn = self.client.snapshot();
        let data = &mut self.ui_state.capture;
        let displays = if conn.state.outputs.is_empty() {
            &self.workspace.outputs
        } else {
            &conn.state.outputs
        };
        if !data.loaded {
            if let Some(previous) = data.profiles.last.as_ref() {
                data.draft = previous.clone();
            }
            data.loaded = true;
        }
        if !displays.iter().any(|o| o.id == data.draft.source) {
            data.draft.source = displays.first().map(|o| o.id.clone()).unwrap_or_default();
        }
        if data.draft.directory.as_os_str().is_empty() {
            data.draft.directory = folders()
                .into_iter()
                .rev()
                .find(|(_, dir)| dir.is_dir())
                .map(|v| v.1)
                .unwrap_or_default();
        }
    }
    pub(crate) fn can_toggle_capture(&self) -> bool {
        let conn = self.client.snapshot();
        let draft = &self.ui_state.capture;
        conn.connected
            && !conn.capture.finishing
            && (conn.capture.running
                || draft.loaded
                    && draft.request().validate().is_ok()
                    && conn
                        .state
                        .outputs
                        .iter()
                        .any(|o| o.id == draft.draft.source))
    }
    pub(crate) fn capture_button_text(&self) -> &'static str {
        let status = self.client.snapshot().capture;
        if status.finishing {
            return self.tr("Finishing…", "Завершение…");
        }
        if status.running {
            if status.frames == 0 {
                return self.tr("Cancel", "Отмена");
            }
            if status.streamed {
                self.tr("Stop Streaming", "Остановить трансляцию")
            } else {
                self.tr("Stop Capture", "Остановить захват")
            }
        } else if self.ui_state.capture.loaded
            && self.ui_state.capture.draft.target == Destination::Disk
        {
            self.tr("Start Capture", "Начать захват")
        } else {
            self.tr("Start Streaming", "Начать трансляцию")
        }
    }
    pub(crate) fn toggle_capture(&mut self, _ctx: &Context) {
        if !self.can_toggle_capture() {
            return;
        }
        if self.client.snapshot().capture.running {
            self.client.post("/capture/stop");
        } else {
            let ui = &mut self.ui_state.capture;
            if let Ok(request) = serde_json::to_value(ui.request()) {
                ui.profiles.last = Some(ui.draft.clone());
                self.client.put_json("/capture/start", request);
            }
        }
    }
    pub(crate) fn capture_dialog(&mut self, ctx: &Context) {
        let conn = self.client.snapshot();
        let state = &conn.capture;
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let done = self.ui_state.capture.was_running && !state.running;
        self.ui_state.capture.was_running = state.running;
        // A failed worker may exit in between two operator polls.
        if self.ui_state.capture.last_error != state.error {
            self.ui_state.capture.last_error = state.error.clone();
            if let Some(err) = &state.error {
                let mut message = capture_error(err, ru).to_owned();
                if let Some(path) = &state.path {
                    message.push_str(tr(
                        " Partial recording saved to ",
                        " Часть записи сохранена в ",
                    ));
                    message.push_str(&path.to_string_lossy());
                }
                self.notify(message, true);
            }
        }
        if done && state.error.is_none() {
            if state.frames == 0 {
                self.notify(tr("Cancelled", "Подготовка отменена").into(), false);
            } else if let Some(file) = &state.path {
                self.notify(
                    format!(
                        "{}  {}",
                        tr("Recording saved", "Запись сохранена"),
                        file.display()
                    ),
                    false,
                );
            } else {
                self.notify(tr("Stream stopped", "Трансляция завершена").into(), false);
            }
        }
        if !self.ui_state.capture.open {
            return;
        }
        self.prepare_capture();
        if self.use_tool_viewports(ctx) {
            let target = self.ui_state.capture.draft.target;
            let extra = if state.error.is_some() { 40. } else { 0. }
                + if state.running || state.path.is_some() {
                    26.
                } else {
                    0.
                };
            let height = match target {
                Destination::Disk => 302.,
                Destination::Rtmp => 386.,
                Destination::Resi => 412.,
            } + extra
                + if self.ui_state.capture.custom {
                    46.
                } else {
                    0.
                };
            if !self.tool_window(
                ctx,
                "capture",
                tr("Capture Settings", "Настройки захвата"),
                [512., height],
                Self::capture_dialog,
            ) {
                self.ui_state.capture.open = false;
                self.ui_state.capture.naming = false;
            }
            return;
        }
        let running_button = self.capture_button_text();
        let data = &mut self.ui_state.capture;
        let displays = if conn.state.outputs.is_empty() {
            &self.workspace.outputs
        } else {
            &conn.state.outputs
        };
        let mut open = true;
        let naming_on_entry = data.naming || egui::Popup::is_any_open(ctx);
        let mut start = false;
        let mut keep = None;
        let mut settings = false;
        let height = match data.draft.target {
            Destination::Disk => 302.,
            Destination::Rtmp => 373.,
            Destination::Resi => 405.,
        };
        let bounds = ctx.content_rect();
        let window = egui::Window::new(
            egui::RichText::new(tr("Capture Settings", "Настройки захвата")).size(13.),
        )
        .id("capture-setup".into())
        .open(&mut open)
        .frame(window_frame(ctx))
        .collapsible(false)
        .resizable(false)
        .constrain_to(bounds);
        let window = if ctx.viewport_id() == egui::ViewportId::ROOT {
            window.default_pos(bounds.center() - vec2(255., height / 2. + bounds.height() * 0.036))
        } else {
            window.fixed_rect(bounds)
        };
        window.show(ctx,|ui|{
                ui.set_width(469.);
                ui.spacing_mut().item_spacing=vec2(6.,5.);
                ui.spacing_mut().interact_size.y=22.;
                ui.visuals_mut().widgets.inactive.weak_bg_fill=Color32::from_gray(107);
                ui.visuals_mut().widgets.inactive.corner_radius=egui::CornerRadius::ZERO;
                ui.visuals_mut().widgets.hovered.corner_radius=egui::CornerRadius::ZERO;
                ui.visuals_mut().widgets.open.corner_radius=egui::CornerRadius::ZERO;
                ui.visuals_mut().extreme_bg_color=Color32::from_gray(33);
                ui.style_mut().text_styles.insert(egui::TextStyle::Button,egui::FontId::proportional(12.));
                ui.style_mut().text_styles.insert(egui::TextStyle::Body,egui::FontId::proportional(12.));
                ui.add_enabled_ui(!state.running,|ui|{
                    row(ui,tr("Preset","Предустановка"),|ui|{
                        let none=tr("No preset","Нет предустановки");
                        let current=data.profiles.items.iter().find(|(_,s)|s==&data.draft).map_or(none,|v|v.0.as_str());
                        ComboBox::from_id_salt("capture-preset").selected_text(current).width(294.).show_ui(ui,|ui|{
                            if ui.selectable_label(current==none,none).clicked(){
                                data.draft=CaptureSpec{source:data.draft.source.clone(),directory:data.draft.directory.clone(),..Default::default()};
                                data.custom=false;
                            }
                            for (name,spec)in &data.profiles.items{
                                if ui.selectable_label(name==current,name).clicked(){data.draft=spec.clone();data.custom=false;data.address.clear();data.key.clear();}
                            }
                            if ui.button(tr("Save As…","Сохранить как…")).clicked(){data.name.clear();data.naming=true;data.focus_name=true;ui.close();}
                        });
                    });
                    ui.add(egui::Separator::default().spacing(2.));
                    let source=displays.iter().find(|o|o.id==data.draft.source).map_or(tr("Not configured","Не настроено"),|o|&o.name);
                    row(ui,tr("Source","Источник"),|ui|{
                        ComboBox::from_id_salt("capture-source").width(294.).selected_text(source).show_ui(ui,|ui|{
                            for (role,title)in [(ScreenRole::Audience,tr("Audience","Зрительный зал")),(ScreenRole::Stage,tr("Stage","Сцена"))]{
                                ui.strong(title);
                                for o in displays.iter().filter(|o|o.role==role){ui.selectable_value(&mut data.draft.source,o.id.clone(),&o.name);}
                            }
                        });
                    });
                    row(ui,tr("Destination","Место назначения"),|ui|{
                        let name=|d|match d{Destination::Disk=>tr("Disk","Диск"),Destination::Rtmp=>"RTMP",Destination::Resi=>"Resi"};
                        let old=data.draft.target;
                        ComboBox::from_id_salt("capture-to").width(294.).selected_text(name(old)).show_ui(ui,|ui|{
                            for d in [Destination::Disk,Destination::Rtmp,Destination::Resi]{ui.selectable_value(&mut data.draft.target,d,name(d));}
                        });
                        if old!=data.draft.target{
                            data.custom=false;
                            data.draft.codec=Codec::H264;
                            data.draft.width=1280;data.draft.height=720;data.draft.fps=30;
                            data.draft.kbps=if data.draft.target==Destination::Rtmp{2500}else{10000};
                            data.key.clear();data.address.clear();data.draft.local_copy=false;
                        }
                    });
                    ui.add(egui::Separator::default().spacing(2.));
                    let disk=data.draft.target==Destination::Disk;
                    let rtmp=data.draft.target==Destination::Rtmp;
                    if data.draft.target==Destination::Resi{
                        ui.vertical_centered(|ui|{
                            ui.add_space(22.);ui.label(RichText::new("Resi").size(26.).color(Color32::from_rgb(246,92,95)));
                            ui.add_space(12.);ui.set_max_width(360.);
                            ui.label(tr("Resi requires a separate connector, unavailable in this build. Use Disk or RTMP to capture this output.",
                                "Для Resi требуется отдельный модуль. В этой сборке доступны запись на диск и передача по RTMP."));
                            ui.add_space(30.);
                            settings=ui.button(tr("Integrations…","Интеграции…")).clicked();
                            ui.add_space(26.);
                        });
                        return;
                    }
                    if rtmp{
                        row(ui,tr("Address","Адрес"),|ui|{ui.add_sized([294.,48.],egui::TextEdit::multiline(&mut data.address).desired_rows(2).desired_width(282.).char_limit(2048).hint_text("rtmps://example.com/live"));});
                        row(ui,tr("Key","Ключ"),|ui|{ui.add_sized([294.,22.],egui::TextEdit::singleline(&mut data.key).desired_width(285.).password(true).char_limit(2048));});
                    }
                    if disk{directory_row(ui,ru,&mut data.draft);}
                    if disk{
                        row(ui,tr("Codec","Кодек"),|ui|{
                            ComboBox::from_id_salt("record-codec").width(294.).selected_text(data.draft.codec.name()).show_ui(ui,|ui|{
                                for codec in Codec::ALL{
                                    ui.add_enabled_ui(codec.supported(),|ui|{
                                        ui.selectable_value(&mut data.draft.codec,codec,codec.name());
                                    }).response.on_disabled_hover_text(tr("HAP muxing is unavailable","Контейнер HAP пока не поддерживается"));
                                }
                            });
                        });
                    }
                    row(ui,tr("Encoding","Кодирование"),|ui|{
                        let s=&mut data.draft;
                        let label=encoding_label(s.height,s.fps,s.kbps,ru);
                        ComboBox::from_id_salt("capture-rate").width(294.).selected_text(label).show_ui(ui,|ui|{
                            for &(w,h,f,k) in if disk{DISK}else{LIVE}{
                                if ui.selectable_label((w,h,f,k)==(s.width,s.height,s.fps,s.kbps),encoding_label(h,f,k,ru)).clicked(){
                                    s.width=w;s.height=h;s.fps=f;s.kbps=k;data.custom=false;ui.close();
                                }
                            }
                            ui.separator();if ui.button(tr("Custom Encoding…","Пользовательское кодирование…")).clicked(){data.custom=true;ui.close();}
                        });
                    });
                    if data.custom{row(ui,tr("Size / fps / kbps","Размер / кадры / кбит"),|ui|{
                        let s=&mut data.draft;
                        ui.add(egui::DragValue::new(&mut s.width).range(160..=3840).speed(2.));
                        ui.label("×");ui.add(egui::DragValue::new(&mut s.height).range(90..=2160).speed(2.));
                        ui.add(egui::DragValue::new(&mut s.fps).range(1..=60));
                        ui.add(egui::DragValue::new(&mut s.kbps).range(128..=120000));
                    });}
                    if rtmp{
                        row(ui,tr("Save local copy","Сохранять локальную копию"),|ui|{ui.add(egui::Checkbox::without_text(&mut data.draft.local_copy));});
                        ui.add_enabled_ui(data.draft.local_copy,|ui|directory_row(ui,ru,&mut data.draft));
                    }
                    row(ui,tr("Audio","Аудио"),|ui|{
                        let r=ui.add_sized([294.,22.],egui::Button::new(tr("Routing…","Маршрутизация…")));
                        egui::Popup::menu(&r).show(|ui|{
                            ui.set_min_width(200.);
                            if ui.button(tr("Auto","Авто")).clicked(){data.draft.audio=[[true,false],[false,true]];}
                            egui::Grid::new("record-audio").spacing(vec2(5.,3.)).show(ui,|ui|{
                                ui.label(tr("Output channel","Канал вывода"));ui.label("L");ui.label("R");ui.end_row();
                                for (i,row)in data.draft.audio.iter_mut().enumerate(){
                                    ui.label(format!("{} {}",tr("Channel","Канал"),i+1));
                                    for cell in row{if ui.add_sized([33.,33.],egui::Button::new("").selected(*cell)).clicked(){*cell= !*cell;}}
                                    ui.end_row();
                                }
                            });
                        });
                    });
                });
                ui.add(egui::Separator::default().spacing(3.));
                if let Some(err)=&state.error{ui.colored_label(Color32::LIGHT_RED,capture_error(err,ru)).on_hover_text(err);}
                if state.running{
                    let label = recording_label(displays, &state.source, state.frames, state.streamed, ru);
                    ui.add(egui::Label::new(&label).truncate()).on_hover_text(label);
                }else if let Some(path)=&state.path{
                    ui.add(egui::Label::new(path.to_string_lossy()).truncate()).on_hover_text(path.display().to_string());
                }
                let enabled=conn.connected&&!state.finishing&&(state.running||data.request().validate().is_ok()&&displays.iter().any(|o|o.id==data.draft.source));
                ui.vertical_centered(|ui|{
                    let label=if state.running{running_button}
                        else if data.draft.target==Destination::Disk{tr("Start Capture","Начать захват")}else{tr("Start Streaming","Начать трансляцию")};
                    start=ui.add_enabled(enabled,egui::Button::new(label).stroke(Stroke::new(1.,BLUE)).min_size(vec2(200.,23.))).clicked();
                });
            });
        if data.naming {
            let mut dialog = true;
            egui::Window::new(tr("Save Preset", "Сохранить предустановку"))
                .id("record-preset-name".into())
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .open(&mut dialog)
                .frame(window_frame(ctx).inner_margin(20))
                .show(ctx, |ui| {
                    ui.set_width(250.);
                    let name_response = ui.add_sized(
                        [250., 22.],
                        egui::TextEdit::singleline(&mut data.name)
                            .desired_width(238.)
                            .char_limit(64),
                    );
                    if data.focus_name {
                        name_response.request_focus();
                        data.focus_name = false;
                    }
                    ui.add_space(14.);
                    ui.horizontal(|ui| {
                        ui.add_space(17.);
                        if ui
                            .add_sized([100., 22.], egui::Button::new(tr("Cancel", "Отмена")))
                            .clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            data.naming = false;
                        }
                        let name = data.name.trim();
                        let valid = !name.is_empty()
                            && data.profiles.items.len() < 64
                            && !data
                                .profiles
                                .items
                                .iter()
                                .any(|(k, _)| k.to_lowercase() == name.to_lowercase());
                        if ui
                            .add_enabled(valid, egui::Button::new("OK").min_size(vec2(100., 22.)))
                            .clicked()
                            || valid && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            keep = Some(name.to_owned());
                        }
                    });
                });
            if !dialog {
                data.naming = false;
            }
        }
        if let Some(name) = keep {
            data.profiles.items.push((name, data.draft.clone()));
            data.profiles.last = Some(data.draft.clone());
            data.naming = false;
        }
        if !naming_on_entry
            && !egui::Popup::is_any_open(ctx)
            && !self.ui_state.escape_from_field
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            open = false;
        }
        data.open = open;
        if !open {
            data.naming = false;
        }
        if settings {
            self.open_settings_page(settings::SettingsPage::Integrations);
        }
        if start {
            self.toggle_capture(ctx);
        }
    }
}
fn directory_row(ui: &mut Ui, ru: bool, s: &mut CaptureSpec) {
    let tr = |e, r| if ru { r } else { e };
    row(
        ui,
        tr("Save to", "Каталог сохранения"),
        |ui| {
            let label = if s.target == Destination::Rtmp && !s.local_copy {
                tr("Choose Folder…", "Выбрать каталог…").to_owned()
            } else if let Some((name, _)) = folders().iter().find(|(_, path)| *path == s.directory)
            {
                if *name == "Home" {
                    tr("Home", "Домашняя папка").to_owned()
                } else {
                    name.to_string()
                }
            } else {
                s.directory
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(tr("Choose Folder…", "Выбрать каталог…"))
                    .to_owned()
            };
            ComboBox::from_id_salt("record-path")
                .width(294.)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (title, folder) in folders() {
                        ui.add_enabled_ui(folder.is_dir(), |ui| {
                            ui.selectable_value(&mut s.directory, folder, title);
                        });
                    }
                    if ui
                        .button(tr("Other Location…", "Другое местоположение…"))
                        .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            s.directory = folder;
                        }
                        ui.close();
                    }
                });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_and_encoder_errors_do_not_report_a_recording_or_expose_ids() {
        assert_eq!(
            recording_label(&[], "uuid", 0, false, true),
            "Подготовка записи…"
        );
        assert_eq!(
            recording_label(&[], "uuid", 0, true, false),
            "Preparing stream…"
        );
        assert!(capture_error("Encoder is not keeping up", true).contains("частоту кадров"));
        assert_eq!(
            capture_error("Encoder could not start", false),
            "Encoder could not start"
        );
    }

    #[test]
    fn recording_summary_uses_active_output_name_and_keeps_raw_ids_out_of_labels() {
        let screens = [
            OutputConfig::placeholder("Screen", ScreenRole::Audience),
            OutputConfig::placeholder("Экран сцены", ScreenRole::Stage),
        ];
        let source = &screens[1].id;
        assert_eq!(
            recording_label(&screens, source, 21, false, true),
            "Запись · 21 кадр · Экран сцены"
        );
        assert_eq!(
            recording_label(&screens, source, 23, true, true),
            "Эфир · 23 кадра · Экран сцены"
        );
        assert_eq!(
            recording_label(&screens, "unknown", 112, false, true),
            "Запись · 112 кадров"
        );
        assert_eq!(
            recording_label(&screens, &screens[0].id, 1, true, false),
            "Live · 1 frame · Screen"
        );
    }
}
