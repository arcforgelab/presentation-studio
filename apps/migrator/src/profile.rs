//! Convert a Documents/ProPresenter configuration for a new, offline Studio profile.
use anyhow::{Context, Result, ensure};
use presenter_compat::{ProDocument, wire::Message};
use presenter_core::{
    AudienceLook, AudioMix, Command, InputSlot, Layer, LiveState, MAX_SCREEN_DEVICES,
    MessagePreset, NativeSource, OutputConfig, PhysicalDevice, ScreenLook, ScreenRole, SplitMode,
    StageSource, Swatch, Workspace, new_id,
};
use presenter_profile::{
    Arrangement, ConfigurationFile, NativeProfile, NativeScreen, PhysicalOutput,
};
use presenter_store::Store;
use std::{fs, io::Read, path::Path};

const KIND: &str = "propresenter-configuration";
const MAX_FILE: u64 = 32 * 1024 * 1024;

fn read_file(dir: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let path = dir.join(name);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_file(),
        "Configuration/{name} должен быть обычным файлом"
    );
    ensure!(
        meta.len() <= MAX_FILE,
        "Configuration/{name} превышает 32 МиБ"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_FILE,
        "Configuration/{name} превышает 32 МиБ"
    );
    Ok(Some(bytes))
}

fn keep(ws: &mut Workspace, store: &Store, name: &str, bytes: &[u8], parsed: bool) -> Result<()> {
    let id = format!("native-config-{}-{name}", new_id());
    store.save_native(&id, bytes)?;
    ws.native_sources.push(NativeSource {
        id,
        name: if parsed {
            name.into()
        } else {
            format!("Configuration/{name}")
        },
        kind: if parsed {
            KIND
        } else {
            "propresenter-original"
        }
        .into(),
    });
    Ok(())
}

// Keep unsupported formats recoverable, but do not route them back to
// Features::restore_sources. A single bad file would prevent the operator
// from loading any of the other native sources on the next startup.
fn unsupported(name: &str, err: anyhow::Error, warnings: &mut Vec<String>) -> Result<()> {
    // The shared wire/profile readers reject nested structures exceeding
    // their limits. Do not downgrade those failures to a partial conversion.
    if err.to_string().contains("limit") {
        return Err(err.context(format!("Превышен лимит при чтении Configuration/{name}")));
    }
    warnings.push(format!("Файл Configuration/{name} повреждён или имеет неизвестный формат. Оригинал сохранён без применения настроек."));
    Ok(())
}

fn load_profile(
    dir: &Path,
    ws: &mut Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
) -> Result<NativeProfile> {
    let mut files = Vec::new();
    for kind in ConfigurationFile::ALL {
        let Some(bytes) = read_file(dir, kind.filename())? else {
            continue;
        };
        files.push((kind, bytes));
    }
    // Timers, Props and Stage are usable independently. Never attach a synthetic
    // file to the native source list when the user supplied only a partial copy.
    let parse = |files: Vec<(ConfigurationFile, Vec<u8>)>| {
        let absent = files
            .iter()
            .all(|(kind, _)| *kind != ConfigurationFile::Workspace);
        let empty = absent.then(|| (ConfigurationFile::Workspace, Vec::new()));
        NativeProfile::from_files(files.into_iter().chain(empty))
    };
    let has_workspace = files
        .iter()
        .any(|(k, _)| *k == ConfigurationFile::Workspace);
    if !has_workspace {
        warnings.push(
            "Нет Configuration/Workspace. Экраны, привязки Stage и виды нужно настроить вручную."
                .into(),
        );
    }
    match parse(files.clone()) {
        Ok(profile) => {
            for (kind, bytes) in files {
                keep(ws, store, kind.filename(), &bytes, true)?;
            }
            Ok(profile)
        }
        Err(_) => {
            let mut valid = Vec::new();
            for (kind, bytes) in files {
                let parsed = parse(vec![(kind, bytes.clone())]);
                keep(ws, store, kind.filename(), &bytes, parsed.is_ok())?;
                match parsed {
                    Ok(_) => valid.push((kind, bytes)),
                    Err(err) => unsupported(kind.filename(), err.into(), warnings)?,
                }
            }
            parse(valid).context("Не удалось прочитать Configuration")
        }
    }
}

pub fn migrate(
    root: &Path,
    ws: &mut Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let dir = root.join("Configuration");
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            warnings.push(
                "Папки Configuration нет. Экраны, виды и сценические макеты не импортированы."
                    .into(),
            );
            return Ok(());
        }
        Err(e) => return Err(e.into()),
        Ok(meta) => ensure!(meta.is_dir(), "Configuration должна быть папкой без ссылок"),
    }
    let profile = load_profile(&dir, ws, store, warnings)?;
    let summary = profile.summary();
    let native = Message::parse(
        profile
            .original_file(ConfigurationFile::Workspace)
            .unwrap_or_default(),
    )?;
    if summary.screens.is_empty()
        && ws
            .native_sources
            .iter()
            .any(|s| s.kind == KIND && s.name == "Workspace")
    {
        ws.outputs.clear();
        warnings.push("В файле Workspace нет экранов. Настройте их в Ekkya перед показом.".into());
    }
    if !summary.screens.is_empty() {
        ws.outputs = summary
            .screens
            .iter()
            .filter_map(|s| screen(s, warnings))
            .take(16)
            .collect();
        if ws.outputs.len() < summary.screens.len() {
            warnings.push(format!("Перенесено экранов {} из {}. Проверьте роли, размеры сетки и ограничение в 16 экранов и 16 устройств на экран.", ws.outputs.len(), summary.screens.len()));
        }
        warnings.push("Экраны отключены. В Ekkya назначьте физические выходы и проверьте разрешения, обрезку и калибровку перед включением.".into());
    }
    ws.settings.auto_screens = false;
    ws.settings.starter_timers = false;
    ws.stage_layouts = profile.to_core_stage_layouts();
    ws.stage_layouts.truncate(256);
    ws.stage_assignments = profile.to_core_stage_assignments();
    ws.stage_assignments.retain(|id, layout| {
        ws.outputs
            .iter()
            .any(|o| o.role == ScreenRole::Stage && o.id == *id)
            && ws.stage_layouts.iter().any(|l| l.id == *layout)
    });
    if ws.stage_layouts.len() != summary.stage_layouts.len()
        || ws.stage_assignments.len() != summary.stage_assignments.len()
    {
        warnings.push(format!("Перенесено сценических макетов {} из {}, назначений на экраны {} из {}. Проверьте привязки Stage.", ws.stage_layouts.len(), summary.stage_layouts.len(), ws.stage_assignments.len(), summary.stage_assignments.len()));
    }
    if !ws.stage_layouts.is_empty() {
        warnings.push("Проверьте оформление и динамические поля Stage. Сложные эффекты и правила видимости сохранены в исходнике.".into());
    }
    for layout in &summary.stage_layouts {
        let title = &layout.slide.name;
        if let Some(saved) = ws.stage_layouts.iter().find(|l| l.id == layout.slide.id) {
            let links = layout.elements.iter().map(|e| e.links.len()).sum::<usize>();
            if saved.bindings.len() != links || saved.slide.objects.len() != layout.elements.len() {
                warnings.push(format!("Макет Stage «{title}» · перенесено объектов {} из {}, динамических связей {} из {}. Проверьте макет на экране сцены.",
                    saved.slide.objects.len(), layout.elements.len(), saved.bindings.len(), links));
            }
        } else {
            warnings.push(format!(
                "Макет сцены «{title}» доступен только в оригинале Stage."
            ));
        }
    }
    if !summary.key_mappings.is_empty() {
        warnings.push(format!("Назначения клавиш и MIDI ({}) сохранены в KeyMappings. Проверьте и назначьте их в Ekkya.", summary.key_mappings.len()));
    }
    if native.field(9).is_some() {
        warnings.push("Адреса и ключи трансляции не применяются. В оригинале Workspace они могут сохраниться. Храните профиль и пакет в закрытом доступе.".into());
    }
    audio(&native, ws, warnings)?;
    if let Err(err) = inputs(&native, ws, warnings) {
        unsupported("Workspace (входы)", err, warnings)?;
    }
    if let Err(err) = overlays(&native, &profile, ws, warnings) {
        unsupported("Props", err, warnings)?;
    }
    if let Err(err) = looks(&native, &profile, ws, warnings) {
        unsupported("Workspace (виды)", err, warnings)?;
    }
    for name in ["Groups", "Labels", "Messages"] {
        if let Some(bytes) = read_file(&dir, name)? {
            let parsed = (|| -> Result<()> {
                let doc = Message::parse(&bytes)?;
                match name {
                    "Messages" => messages(&doc, ws, warnings)?,
                    "Groups" => ws.settings.groups = palette(&doc, name, warnings)?,
                    _ => ws.settings.labels = palette(&doc, name, warnings)?,
                }
                Ok(())
            })();
            keep(ws, store, name, &bytes, parsed.is_ok())?;
            if let Err(e) = parsed {
                unsupported(name, e, warnings)?;
            }
        }
    }
    Ok(())
}

/// A .bundle carries Timers as a native source. The Studio show process reads
/// timer presets from its own checkpoint, independent of the operator database.
/// Build that checkpoint after all paths have been relocated to their final root.
pub fn write_show_state(
    ws: &Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
) -> Result<usize> {
    let mut sources = ws
        .native_sources
        .iter()
        .filter(|s| s.kind == KIND && s.name == "Timers");
    let Some(source) = sources.next() else {
        if ws
            .stage_layouts
            .iter()
            .flat_map(|l| &l.bindings)
            .any(|b| matches!(b.source, StageSource::Timer { .. }))
        {
            warnings.push("В Stage используются таймеры, но нет пригодного файла Timers. Проверьте привязки вручную.".into());
        }
        return Ok(0);
    };
    ensure!(
        sources.next().is_none(),
        "В профиле несколько оригиналов Timers"
    );
    let bytes = store
        .load_native(&source.id)?
        .context("В хранилище отсутствует Timers")?;
    let profile = NativeProfile::from_files([
        (ConfigurationFile::Workspace, Vec::new()),
        (ConfigurationFile::Timers, bytes),
    ])?;
    let mut live = LiveState {
        outputs: ws.outputs.clone(),
        stage_layouts: ws.stage_layouts.clone(),
        stage_assignments: ws.stage_assignments.clone(),
        ..Default::default()
    };
    for timer in profile.paused_timers() {
        if let Err(err) = live.apply(Command::SetTimer { timer }) {
            warnings.push(format!("Таймер остался в оригинале Timers ({err})."));
        }
    }
    if live.timers.len() != profile.summary().timers.len() {
        warnings.push(format!(
            "Настроено таймеров {} из {}. Неизвестные типы остались в оригинале.",
            live.timers.len(),
            profile.summary().timers.len()
        ));
    }
    for layout in &ws.stage_layouts {
        if layout.bindings.iter().any(|b| matches!(&b.source, StageSource::Timer { timer_id, .. } if !live.timers.iter().any(|t| &t.id == timer_id))) {
            warnings.push(format!("Макет «{}» ссылается на отсутствующий таймер.", layout.name));
        }
    }
    let path = store.directory().join("show-state/show-state.json");
    ensure!(
        !path.try_exists()?,
        "Профиль уже содержит сохранённое состояние показа"
    );
    ws.validate().map_err(anyhow::Error::msg)?;
    presenter_store::atomic_write(&path, &serde_json::to_vec(&(&live, ws))?)?;
    Ok(live.timers.len())
}

fn device(src: &PhysicalOutput) -> PhysicalDevice {
    let mut d = PhysicalDevice {
        name: if src.display_name.is_empty() {
            src.name.clone()
        } else {
            src.display_name.clone()
        },
        size: [src.width, src.height],
        ..Default::default()
    };
    d.name.truncate(d.name.floor_char_boundary(1024));
    if let Some(hz) = src.refresh_rate.filter(|hz| *hz <= 240.0) {
        d.calibration.refresh_millihertz = (hz * 1000.).round() as u32;
    }
    d
}

fn screen(s: &NativeScreen, warnings: &mut Vec<String>) -> Option<OutputConfig> {
    let mut o = OutputConfig::placeholder(&s.name, s.role?);
    let n = s.outputs.len();
    let first = s.outputs.first()?;
    if n > MAX_SCREEN_DEVICES {
        return None;
    }
    let (mode, rows, cols) = match s.arrangement {
        Arrangement::Single => (SplitMode::Single, 1, 1),
        Arrangement::Mirror => (SplitMode::Mirror, 1, n),
        Arrangement::Grouped if s.rows.checked_mul(s.columns) == Some(n as u32) => {
            (SplitMode::Grouped, s.rows as usize, s.columns as usize)
        }
        Arrangement::EdgeBlend => {
            warnings.push(format!("Экран «{}» перенесён как горизонтальный Edge Blend. Настройте перекрытие и кривые сшивки вручную.", s.name));
            (SplitMode::EdgeBlend, 1, n)
        }
        _ => return None,
    };
    o.id.clone_from(&s.id);
    o.set_primary(device(first));
    o.configure_grid(mode, rows, cols);
    for (port, physical) in o.routing.extra.iter_mut().zip(s.outputs.iter().skip(1)) {
        port.fill = Some(device(physical));
    }
    for edge in &mut o.routing.edges {
        edge.width = 0;
    }
    o.layers
        .insert(Layer::ScreenColor, s.background_color_enabled);
    o.calibration.background = s.background_color_enabled.then_some(s.background_color);
    Some(o)
}

// Studio uses a square input-by-output matrix, with mute and solo per input.
// ProPresenter also allows these switches on individual physical outputs.
// For non-identity maps the latter can only be represented by removing routes.
fn physical_switches(mix: &mut AudioMix, channels: &[(bool, bool)], warnings: &mut Vec<String>) {
    if !channels.iter().any(|(mute, solo)| *mute || *solo) {
        return;
    }
    let soloed = channels.iter().any(|(_, solo)| *solo);
    let identity = mix
        .matrix
        .iter()
        .enumerate()
        .all(|(i, row)| row.iter().enumerate().all(|(j, &on)| on == (i == j)));
    if identity && !(soloed && mix.solo.iter().any(|s| *s)) {
        for (i, &(mute, solo)) in channels.iter().enumerate() {
            mix.mute[i] |= mute;
            mix.solo[i] |= solo;
        }
    } else {
        for row in &mut mix.matrix {
            for (i, &(mute, solo)) in channels.iter().enumerate() {
                row[i] &= !mute && (!soloed || solo);
            }
        }
        warnings.push("Mute и Solo физических выходов учтены в матрице маршрутов. Проверьте её перед воспроизведением.".into());
    }
}

fn index(m: &Message, field: u32, count: usize) -> Result<usize> {
    let i = m.uint(field);
    ensure!(
        i < count as u64 && m.all(field).all(|f| f.kind == 0),
        "некорректный индекс канала"
    );
    Ok(i as usize)
}

fn digital_output(
    mut mix: AudioMix,
    device: Message,
    warnings: &mut Vec<String>,
) -> Result<AudioMix> {
    let routing = device.child(4)?;
    let n = mix.channels;
    let count = routing.all(1).count();
    ensure!(
        count == 0 || count == n,
        "разное число шин и физических каналов"
    );
    if routing.uint(3) != 0 || routing.field(2).is_some() {
        mix.matrix = vec![vec![false; n]; n];
        let mut seen = [false; 8];
        for entry in routing.all(2) {
            let map = Message::parse(&entry.value)?;
            let input = index(&map, 1, n)?;
            ensure!(!seen[input], "дублирование входного канала");
            seen[input] = true;
            for field in map.all(2) {
                // mapped_indices is a repeated uint32. Every supported value
                // (0..=7) fits a single byte in both packed and unpacked form.
                ensure!(matches!(field.kind, 0 | 2), "неизвестный тип назначения");
                for &value in &field.value {
                    let output = usize::from(value);
                    ensure!(output < n, "назначение за пределами матрицы");
                    mix.matrix[input][output] = true;
                }
            }
        }
    }
    let mut switches = Vec::new();
    for field in routing.all(1) {
        let channel = Message::parse(&field.value)?;
        switches.push((channel.uint(1) != 0, channel.uint(2) != 0));
    }
    physical_switches(&mut mix, &switches, warnings);
    if routing.child(4)?.uint(1) != 0 {
        mix.mute.fill(true);
    }
    Ok(mix)
}

fn audio_mixes(native: &Message, warnings: &mut Vec<String>) -> Result<(AudioMix, AudioMix)> {
    let mut mix = AudioMix::default();
    let digital = native.child(10)?;
    if digital.field(1).is_some() {
        let n = digital.all(1).count();
        ensure!(n <= 8, "больше 8 цифровых шин");
        mix.resize(n);
        for (i, field) in digital.all(1).enumerate() {
            let bus = Message::parse(&field.value)?;
            mix.mute[i] = bus.uint(2) != 0;
            mix.solo[i] = bus.uint(3) != 0;
        }
        let mut main = digital_output(mix.clone(), digital.child(3)?, warnings)?;
        if digital.uint(7) != 0 {
            main.mute.fill(true);
            warnings.push("В ProPresenter был выключен основной аудиовыход. Для него включён Mute на всех каналах.".into());
        }
        let monitor = if digital.uint(6) != 0 {
            main.clone()
        } else {
            digital_output(mix, digital.child(2)?, warnings)?
        };
        return Ok((main, monitor));
    }

    // Legacy Audio.SettingsDocument identifies its logical channels by index.
    let setup = native.child(7)?.child(1)?;
    let n = setup.all(3).count();
    ensure!(
        (1..=8).contains(&n),
        "ожидалось от 1 до 8 логических каналов"
    );
    mix.resize(n);
    let mut seen = [false; 8];
    let mut has_routes = false;
    for field in setup.all(3) {
        let channel = Message::parse(&field.value)?;
        let i = index(&channel, 3, n)?;
        ensure!(!seen[i], "дублирование логического канала");
        seen[i] = true;
        mix.mute[i] = channel.uint(4) != 0;
        mix.solo[i] = channel.uint(6) != 0;
        if channel.field(5).is_some() && !has_routes {
            mix.matrix = vec![vec![false; n]; n];
            has_routes = true;
        }
        for item in channel.all(5) {
            let output = Message::parse(&item.value)?;
            ensure!(output.uint(3) == 0, "Solo на отдельном соединении");
            mix.matrix[i][index(&output, 1, n)?] = output.uint(2) == 0;
        }
    }
    let mut switches = vec![(false, false); n];
    for field in setup.all(6) {
        let channel = Message::parse(&field.value)?;
        switches[index(&channel, 1, n)?] = (channel.uint(2) != 0, channel.uint(3) != 0);
    }
    physical_switches(&mut mix, &switches, warnings);
    Ok((mix.clone(), mix))
}

fn audio(native: &Message, ws: &mut Workspace, warnings: &mut Vec<String>) -> Result<()> {
    if native.field(7).is_none() && native.field(10).is_none() {
        return Ok(());
    }
    match audio_mixes(native, warnings) {
        Ok((main, monitor)) => {
            ws.settings.main_audio = main;
            ws.settings.inspector_audio = monitor;
            warnings.push("Проверьте аудиоканалы, Mute и Solo. Выберите устройства, настройте уровни и задержки. Тестовые сигналы отключены.".into());
        }
        Err(e) if e.to_string().contains("limit") => return Err(e),
        Err(e) => {
            // Never substitute an audible default for an unknown native route.
            ws.settings.main_audio.mute.fill(true);
            ws.settings.inspector_audio.mute.fill(true);
            warnings.push(format!("Проверьте аудиомаршруты вручную ({e}). До настройки в Ekkya включён Mute на всех каналах."));
        }
    }
    Ok(())
}

fn inputs(native: &Message, ws: &mut Workspace, warnings: &mut Vec<String>) -> Result<()> {
    for (field, slots) in [
        (5, &mut ws.settings.video_inputs),
        (11, &mut ws.settings.audio_inputs),
    ] {
        for source in native.all(field).take(32) {
            let slot = Message::parse(&source.value)?;
            let mut name = slot.text(2);
            name.truncate(name.floor_char_boundary(512));
            let mode = if field == 11 {
                match slot.child(5)?.fields.last().map(|f| f.number) {
                    Some(1) => 1,
                    Some(3) => 3,
                    Some(4) => 2,
                    _ => 0,
                }
            } else {
                0
            };
            slots.push(InputSlot {
                name,
                mode,
                ..Default::default()
            });
        }
        if native.all(field).count() > 32 {
            warnings.push("Из списка входов перенесены только первые 32.".into());
        }
    }
    if native.field(12).is_some() {
        let seconds = native.double(12, -1.);
        if (0.0..=10.0).contains(&seconds) {
            ws.settings.input_fade = seconds as f32;
        } else {
            warnings.push("Проверьте длительность перехода между аудиовходами.".into());
        }
    }
    if [5, 11].iter().any(|n| native.field(*n).is_some()) {
        warnings.push("Назначьте устройства ввода и проверьте аудиомаршруты. Аппаратные привязки и связи автовключения сохранены только в оригинале.".into());
    }
    Ok(())
}

// Both ProMask and PropSlide contain a normal base_slide. Feed only that slide
// through the existing graphics parser, keeping unknown fields in the original.
fn overlay(
    base: Message,
    name: &str,
    kind: &str,
    ws: &mut Workspace,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let mut template = Message::default();
    template.set_child(1, &base);
    template.set_text(2, name);
    let mut doc = Message::default();
    doc.set_child(3, &template);
    let parsed = ProDocument::parse_theme(&doc.encode(), name)?;
    let mut p = parsed.presentation();
    let slide = p.slides.first().context("Не удалось прочитать слайд")?;
    if parsed.warnings().len() > 2 || slide.objects.len() != base.all(1).count() {
        warnings.push(format!("Проверьте графику и текст «{name}» ({kind}). Часть оформления сохранена только в оригинале."));
    }
    p.id = new_id();
    p.category = kind.into();
    ws.presentations.push(p);
    Ok(())
}

fn overlays(
    native: &Message,
    profile: &NativeProfile,
    ws: &mut Workspace,
    warnings: &mut Vec<String>,
) -> Result<()> {
    for field in native.all(4) {
        let mask = Message::parse(&field.value)?;
        let name = mask.text(2);
        if let Err(e) = overlay(mask.child(1)?, &name, "Mask", ws, warnings) {
            warnings.push(format!(
                "Маска «{name}» доступна только в оригинале Workspace ({e})."
            ));
        }
    }
    if let Some(bytes) = profile.original_file(ConfigurationFile::Props) {
        let props = Message::parse(bytes)?;
        for field in props.all(2) {
            let cue = Message::parse(&field.value)?;
            let name = cue.text(2);
            let mut count = 0;
            for action in cue.all(10) {
                let slide = Message::parse(&action.value)?.child(23)?.child(3)?;
                if slide.field(1).is_none() {
                    continue;
                }
                match overlay(slide.child(1)?, &name, "Props", ws, warnings) {
                    Ok(()) => count += 1,
                    Err(e) => {
                        warnings.push(format!("Объект «{name}» доступен в оригинале Props ({e})."))
                    }
                }
            }
            if count == 0 || count != cue.all(10).count() {
                warnings.push(format!(
                    "Объект «{name}» содержит неподдерживаемые действия. Проверьте исходник Props."
                ));
            }
        }
        if props.field(2).is_some() {
            warnings.push(
                "Объекты Props перенесены по слайдам. Проверьте коллекции и переходы.".into(),
            );
        }
    }
    Ok(())
}

/// Studio stores only a slide ID for a mask/theme. Duplicated template IDs are
/// possible in copied folders, so never silently select the first match.
fn link(
    ws: &Workspace,
    kind: &str,
    id: &str,
    title: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    if id.is_empty() {
        return None;
    }
    let mut matches = ws
        .presentations
        .iter()
        .filter(|p| p.category == kind)
        .flat_map(|p| &p.slides)
        .filter(|s| s.id.eq_ignore_ascii_case(id));
    if let Some(slide) = matches.next()
        && matches.next().is_none()
        && slide.id.len() <= 256
    {
        return Some(slide.id.clone());
    }
    warnings.push(format!(
        "«{title}» — назначьте {kind} вручную. Не найдено однозначное соответствие для {id}."
    ));
    None
}

fn project_look(
    ws: &Workspace,
    src: &presenter_profile::AudienceLook,
    warnings: &mut Vec<String>,
) -> AudienceLook {
    let mut look = AudienceLook {
        id: src.id.clone(),
        name: src.name.trim().into(),
        transition_ms: 0,
        screens: Default::default(),
    };
    for entry in &src.screens {
        let Some(target) = ws
            .outputs
            .iter()
            .find(|o| o.role == ScreenRole::Audience && o.id == entry.screen_id)
        else {
            warnings.push(format!(
                "Для вида «{}» не найден экран {}.",
                src.name, entry.screen_id
            ));
            continue;
        };
        let mut layers = target.layers.clone();
        layers.extend(entry.layers.clone());
        if entry.theme_slide_id.is_empty() && !entry.theme_path.is_empty() {
            warnings.push(format!(
                "Для вида «{}» укажите слайд темы на экране «{}».",
                src.name, target.name
            ));
        }
        look.screens.insert(
            target.id.clone(),
            ScreenLook {
                layers,
                theme: link(ws, "Theme", &entry.theme_slide_id, &src.name, warnings),
                mask: link(ws, "Mask", &entry.mask_id, &src.name, warnings),
            },
        );
    }
    look
}

fn append_look(mut next: AudienceLook, ws: &mut Workspace, warnings: &mut Vec<String>) -> String {
    if next.name.is_empty() {
        next.name = "Вид".into();
    }
    next.name.truncate(next.name.floor_char_boundary(480));
    let title = next.name.clone();
    for n in 2.. {
        if !ws
            .settings
            .looks
            .iter()
            .any(|l| l.name.trim().to_lowercase() == next.name.trim().to_lowercase())
        {
            break;
        }
        next.name = format!("{title} ({n})");
    }
    if next.name != title {
        warnings.push(format!(
            "Вид «{title}» переименован в «{}» из-за совпадения названий.",
            next.name
        ));
    }
    if ws.settings.looks.iter().any(|l| l.id == next.id) {
        next.id = new_id();
    }
    let id = next.id.clone();
    ws.settings.looks.push(next);
    id
}

fn looks(
    native: &Message,
    profile: &NativeProfile,
    ws: &mut Workspace,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let summary = profile.summary();
    ws.settings.looks.clear();
    ws.settings.active_look.clear();
    for src in summary.looks.iter().take(128) {
        let look = project_look(ws, src, warnings);
        append_look(look, ws, warnings);
    }
    let mut lost = summary.looks.len().saturating_sub(128);
    if let Some(src) = &summary.live_look {
        let current = project_look(ws, src, warnings);
        current.apply(&mut ws.outputs);
        let original = native.child(3)?.child(4)?.text(1);
        if let Some(existing) = ws
            .settings
            .looks
            .iter()
            .find(|l| (l.id == current.id || l.id == original) && l.screens == current.screens)
        {
            ws.settings.active_look.clone_from(&existing.id);
        } else {
            // A modified live look must not overwrite the saved preset.
            if ws.settings.looks.len() == 128 {
                ws.settings.looks.pop();
                lost += 1;
            }
            ws.settings.active_look = append_look(current, ws, warnings);
        }
    }
    if lost > 0 {
        warnings.push(format!(
            "Превышен предел в 128 видов. Только в оригинале Workspace осталось {lost}."
        ));
    }
    Ok(())
}

fn palette(doc: &Message, kind: &str, warnings: &mut Vec<String>) -> Result<Vec<Swatch>> {
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for field in doc.all(1).take(512) {
        let item = Message::parse(&field.value)?;
        let name = item.text(2);
        if name.trim().is_empty() || name.len() > 320 || !seen.insert(name.trim().to_lowercase()) {
            continue;
        }
        let color = item.child(3)?;
        let key = match item.child(4)?.uint(1) {
            code @ 1..=26 => char::from(b'A' + (code - 1) as u8).to_string(),
            code @ 27..=36 => char::from(b'0' + (code - 27) as u8).to_string(),
            _ => String::new(),
        };
        entries.push(Swatch {
            name,
            color: std::array::from_fn(|i| {
                (color.float(i as u32 + 1, 0.).clamp(0., 1.) * 255.).round() as u8
            }),
            key,
        });
    }
    if entries.len() != doc.all(1).count() {
        warnings.push(format!(
            "{kind} · перенесено {} из {} названий. Проверьте дубликаты и ограничения длины.",
            entries.len(),
            doc.all(1).count()
        ));
    }
    Ok(entries)
}

fn messages(doc: &Message, ws: &mut Workspace, warnings: &mut Vec<String>) -> Result<()> {
    for field in doc.all(2).take(256) {
        let msg = Message::parse(&field.value)?;
        let mut preset = MessagePreset::new(&msg.text(2));
        preset.body = msg.text(10);
        preset.id = msg.child(1)?.text(1);
        if msg.uint(9) == 1 {
            preset.seconds = Some(msg.double(3, 0.).round() as u32);
        }
        if msg.field(11).is_some() || msg.field(12).is_some() || msg.uint(9) == 2 {
            warnings.push(format!("В сообщении «{}» проверьте подстановки и очистку по таймеру. Перенесён текст без автоматизации.", preset.name));
        }
        preset.theme = link(
            ws,
            "Theme",
            &msg.child(6)?.child(3)?.text(1),
            &preset.name,
            warnings,
        );
        if preset.validate().is_ok()
            && !ws
                .settings
                .message_presets
                .iter()
                .any(|m| m.id == preset.id)
        {
            ws.settings.message_presets.push(preset);
        }
    }
    if ws.settings.message_presets.len() != doc.all(2).count() {
        warnings.push(format!(
            "Перенесено сообщений {} из {}. Остальные доступны в оригинале Messages.",
            ws.settings.message_presets.len(),
            doc.all(2).count()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::{OutputTarget, Slide};

    fn child(number: u32, value: &Message) -> Message {
        let mut msg = Message::default();
        msg.set_child(number, value);
        msg
    }
    fn id(value: &str) -> Message {
        let mut msg = Message::default();
        msg.set_text(1, value);
        msg
    }
    fn size() -> Message {
        let mut msg = Message::default();
        msg.set_double(1, 1920.);
        msg.set_double(2, 1080.);
        msg
    }
    fn slide(name: &str) -> Message {
        let mut msg = child(7, &id(name));
        msg.set_child(6, &size());
        msg
    }

    #[test]
    fn partial_config_and_bundle_restore_timers_without_any_source_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store::open(&temp.path().join("profile"))?;
        let config = temp.path().join("Configuration");
        fs::create_dir(&config)?;
        let mut timer = child(1, &id("timer"));
        timer.set_text(2, "Начало");
        let mut duration = Message::default();
        duration.set_double(1, 310.);
        timer.set_child(10, &child(1, &duration));
        let timers = child(3, &timer).encode();
        fs::write(config.join("Timers"), &timers)?;
        let mut ws = Workspace::default();
        let mut warnings = vec![];
        migrate(temp.path(), &mut ws, &store, &mut warnings)?;
        assert_eq!(ws.native_sources.len(), 1);
        assert_eq!(
            store.load_native(&ws.native_sources[0].id)?.unwrap(),
            timers
        );
        let bundle = temp.path().join("portable.presenter");
        store.export_bundle(&bundle, &ws)?;
        fs::remove_dir_all(config)?;
        let other = Store::open(&temp.path().join("relocated"))?;
        let ws = other.import_bundle(&bundle)?;
        assert_eq!(write_show_state(&ws, &other, &mut warnings)?, 1);
        let bytes = fs::read(other.directory().join("show-state/show-state.json"))?;
        let (live, _) = serde_json::from_slice::<(LiveState, Workspace)>(&bytes)?;
        assert_eq!(live.timers[0].remaining_seconds, 310.);
        assert!(live.timers[0].ready());
        assert!(write_show_state(&ws, &other, &mut warnings).is_err());
        Ok(())
    }

    #[test]
    fn bad_timer_is_kept_as_an_original_only_while_valid_configuration_survives() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store::open(&temp.path().join("profile"))?;
        let config = temp.path().join("Configuration");
        fs::create_dir(&config)?;
        let mut native = Message::default();
        let mut input = Message::default();
        input.set_text(2, "Камера");
        native.set_child(5, &input);
        fs::write(config.join("Workspace"), native.encode())?;
        fs::write(config.join("Timers"), [0xff])?;
        let mut ws = Workspace::default();
        let mut warnings = vec![];
        migrate(temp.path(), &mut ws, &store, &mut warnings)?;
        assert_eq!(ws.settings.video_inputs[0].name, "Камера");
        assert!(ws.settings.video_inputs[0].device.is_none());
        let original = ws
            .native_sources
            .iter()
            .find(|s| s.name == "Configuration/Timers")
            .unwrap();
        assert_ne!(original.kind, KIND);
        assert_eq!(store.load_native(&original.id)?.unwrap(), vec![0xff]);
        assert!(warnings.iter().any(|w| w.contains("Configuration/Timers")));
        assert_eq!(write_show_state(&ws, &store, &mut warnings)?, 0);

        fs::File::create(config.join("Timers"))?.set_len(MAX_FILE + 1)?;
        assert!(
            migrate(
                temp.path(),
                &mut Workspace::default(),
                &store,
                &mut warnings
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn digital_buses_and_packed_mappings_keep_controls_without_selecting_devices() -> Result<()> {
        let mut one = Message::default();
        one.set_uint(2, 1);
        one.set_uint(4, 1); // Never enable the test tone.
        let mut two = Message::default();
        two.set_uint(3, 1);
        let mut setup = child(1, &one);
        setup.push(1, 2, two.encode());
        let mut routing = Message::default();
        routing.set_uint(3, 1);
        let mut left = Message::default();
        left.set(2, 2, vec![0, 1]); // packed
        let mut right = Message::default();
        right.set_uint(1, 1);
        right.set_uint(2, 0); // unpacked
        routing.push(2, 2, left.encode());
        routing.push(2, 2, right.encode());
        let mut device = child(4, &routing);
        device.set_text(1, "Old device");
        device.set_text(2, "Old hardware ID");
        setup.set_child(3, &device);
        let mut ws = Workspace::default();
        let mut warnings = vec![];
        audio(&child(10, &setup), &mut ws, &mut warnings)?;
        let mix = &ws.settings.main_audio;
        assert_eq!(mix.mute, [true, false]);
        assert_eq!(mix.solo, [false, true]);
        assert_eq!(mix.matrix, [vec![true, true], vec![true, false]]);
        assert_eq!(mix.coefficients(), [vec![0., 1.], vec![0., 0.]]);
        assert!(mix.device.is_none());
        assert!(ws.settings.inspector_audio.device.is_none());
        setup.set_uint(7, 1);
        audio(&child(10, &setup), &mut ws, &mut warnings)?;
        assert_eq!(ws.settings.main_audio.mute, [true, true]);
        Ok(())
    }

    #[test]
    fn legacy_logical_channel_order_and_physical_mute_are_preserved() -> Result<()> {
        let mut l = Message::default();
        l.set_uint(6, 1);
        let mut r = Message::default();
        r.set_uint(3, 1);
        let mut setup = child(3, &r);
        setup.push(3, 2, l.encode());
        let mut second = Message::default();
        second.set_uint(1, 1);
        second.set_uint(2, 1);
        setup.set_child(6, &second);
        let mut ws = Workspace::default();
        audio(&child(7, &child(1, &setup)), &mut ws, &mut vec![])?;
        assert_eq!(ws.settings.main_audio.solo, [true, false]);
        assert_eq!(ws.settings.main_audio.mute, [false, true]);
        setup.push(3, 2, r.encode());
        let mut warnings = vec![];
        audio(&child(7, &child(1, &setup)), &mut ws, &mut warnings)?;
        assert!(ws.settings.main_audio.mute.iter().all(|m| *m));
        assert!(warnings.iter().any(|w| w.contains("вручную")));
        Ok(())
    }

    #[test]
    #[ignore = "requires a local private ProPresenter Documents copy"]
    fn windows_profile_has_a_live_look_mask_and_stage_and_all_timers() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter");
        let temp = tempfile::tempdir()?;
        let store = Store::open(temp.path())?;
        let mut ws = Workspace::default();
        let mut warnings = vec![];
        migrate(&root, &mut ws, &store, &mut warnings)?;
        assert_eq!(ws.outputs.len(), 2);
        assert_eq!(ws.settings.main_audio, AudioMix::default());
        assert!(ws.settings.inspector_audio.device.is_none());
        assert!(
            ws.outputs
                .iter()
                .all(|o| !o.enabled && matches!(o.target, OutputTarget::Placeholder))
        );
        assert_eq!(ws.stage_layouts.len(), 2);
        assert_eq!(ws.stage_assignments.len(), 1);
        assert_eq!(ws.settings.looks.len(), 1);
        assert_eq!(ws.settings.active_look, ws.settings.looks[0].id);
        assert_eq!(
            ws.presentations
                .iter()
                .filter(|p| p.category == "Mask")
                .count(),
            1
        );
        assert_eq!(ws.native_sources.len(), 5);
        for src in &ws.native_sources {
            assert_eq!(
                store.load_native(&src.id)?.unwrap(),
                fs::read(root.join("Configuration").join(&src.name))?
            );
        }
        assert_eq!(write_show_state(&ws, &store, &mut warnings)?, 3);
        Ok(())
    }

    #[test]
    fn active_look_keeps_layer_switches_and_links_without_overwriting_saved_preset() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store::open(&temp.path().join("out"))?;
        let config = temp.path().join("Configuration");
        fs::create_dir(&config)?;
        let mut physical = child(1, &id("port1"));
        physical.set_child(4, &child(2, &size()));
        let mut mode = Message::default();
        mode.set_double(4, 59.94);
        physical.set_child(14, &child(9, &mode));
        let mut devices = child(1, &physical);
        physical.set_child(1, &id("port2"));
        devices.push(1, 2, physical.encode());
        devices.set_uint(2, 1);
        devices.set_uint(3, 2);
        let mut display = child(7, &id("hall"));
        display.set_text(1, "Зал");
        display.set_uint(2, 1);
        display.set_child(4, &devices);
        let mut native = child(1, &display);
        let mut mask = child(1, &slide("mask"));
        mask.set_text(2, "Маска");
        native.set_child(4, &mask);

        let mut prop = child(1, &id("cue"));
        prop.set_text(2, "Логотип");
        prop.set_child(10, &child(23, &child(3, &child(1, &slide("logo")))));
        fs::write(config.join("Props"), child(2, &prop).encode())?;
        let mut entry = child(1, &id("hall"));
        entry.set_uint(7, 1);
        let mut saved = child(1, &id("main"));
        saved.set_text(2, "Основной");
        saved.set_child(3, &entry);
        native.set_child(2, &saved);
        entry.set_uint(7, 0);
        entry.set_uint(9, 1);
        entry.set_child(8, &id("mask"));
        entry.set_child(6, &id("theme"));
        saved.set_child(3, &entry);
        native.set_child(3, &saved);
        fs::write(config.join("Workspace"), native.encode())?;
        let mut ws = Workspace::demo();
        ws.presentations[0].category = "Theme".into();
        let mut theme = Slide::text("Образец", "Пример", "");
        theme.id = "theme".into();
        ws.presentations[0].slides = vec![theme];
        let mut warnings = vec![];
        migrate(temp.path(), &mut ws, &store, &mut warnings)?;
        ws.validate().map_err(anyhow::Error::msg)?;
        assert_eq!(ws.settings.looks.len(), 2);
        assert_eq!(ws.settings.looks[0].id, "main");
        assert_eq!(ws.settings.active_look, ws.settings.looks[1].id);
        let out = &ws.outputs[0];
        assert_eq!(out.logical_size(), [3840, 1080]);
        assert_eq!(out.calibration.refresh_millihertz, 59940);
        assert!(!out.enabled);
        assert!(matches!(out.target, OutputTarget::Placeholder));
        assert!(matches!(
            out.routing.extra[0].fill.as_ref().unwrap().target,
            OutputTarget::Placeholder
        ));
        assert_eq!(out.theme.as_deref(), Some("theme"));
        assert_eq!(out.mask.as_deref(), Some("mask"));
        assert!(!out.layers[&Layer::Slide]);
        assert!(out.layers[&Layer::Announcements]);
        assert!(ws.settings.looks[0].screens["hall"].layers[&Layer::Slide]);
        assert!(ws.look_slide("mask", "Mask").is_some());
        assert!(ws.look_slide("logo", "Props").is_some());
        Ok(())
    }
}
