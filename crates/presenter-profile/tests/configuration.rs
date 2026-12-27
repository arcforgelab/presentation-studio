use presenter_compat::wire::Message;
use presenter_core::{Layer, OutputTarget};
use presenter_profile::{
    Arrangement, ConfigurationFile as File, NativeProfile, NativeTimerKind, StageDataLink,
};

fn uuid(s: &str) -> Message {
    let mut m = Message::default();
    m.set_text(1, s);
    m
}
fn wrap(field: u32, child: &Message) -> Message {
    let mut m = Message::default();
    m.set_child(field, child);
    m
}
fn size(width: f64, height: f64) -> Message {
    let mut m = Message::default();
    m.set_double(1, width);
    m.set_double(2, height);
    m
}
fn output(id: &str, width: f64, height: f64) -> Message {
    let mut m = wrap(1, &uuid(id));
    m.set_child(4, &wrap(2, &size(width, height)));
    let mut mode = Message::default();
    mode.set_double(4, 59.94);
    let mut display = Message::default();
    display.set_text(1, "Example display");
    display.set_text(10, "PRIVATE-DEVICE-IDENTIFIER");
    display.set_uint(8, 1);
    display.set_child(9, &mode);
    m.set_child(14, &display);
    m
}
fn screen(arrangement_field: u32) -> Message {
    let mut s = wrap(7, &uuid("screen-audience"));
    s.set_text(1, "Audience");
    s.set_uint(2, 1);
    let mut a = Message::default();
    a.set_child(
        if arrangement_field == 5 { 2 } else { 1 },
        &output("physical-output", 1920.0, 1080.0),
    );
    s.set_child(arrangement_field, &a);
    s
}
fn workspace() -> Message {
    wrap(1, &screen(3))
}
fn profile(m: Message) -> NativeProfile {
    NativeProfile::from_files([(File::Workspace, m.encode())]).unwrap()
}
fn timer(id: &str, kind: u32, value: f64) -> Message {
    let mut t = wrap(1, &uuid(id));
    t.set_text(2, "Test timer");
    let mut data = Message::default();
    data.set_double(1, value);
    t.set_child(10, &wrap(kind, &data));
    t
}
fn timers(items: &[Message]) -> Message {
    let mut m = Message::default();
    for t in items {
        m.push(3, 2, t.encode());
    }
    m
}
fn look() -> Message {
    let mut s = wrap(1, &uuid("screen-audience"));
    s.set_uint(3, 1);
    s.set_uint(4, 1);
    s.set_uint(7, 1);
    s.set_uint(11, 1);
    let mut m = wrap(1, &uuid("look"));
    m.set_text(2, "Minimal");
    m.set_child(3, &s);
    m
}
fn stage() -> Message {
    let mut g = wrap(1, &uuid("element"));
    g.set_text(2, "Next slide notes");
    let mut frame = wrap(1, &size(10.0, 20.0));
    frame.set_child(2, &size(900.0, 400.0));
    g.set_child(3, &frame);
    let mut font = Message::default();
    font.set_text(9, "DejaVu Sans");
    font.set_double(2, 90.0);
    let mut attributes = wrap(1, &font);
    let mut fill = Message::default();
    for component in 1..=4 {
        fill.set_float(component, 1.0);
    }
    attributes.set_child(3, &fill);
    let mut text = wrap(3, &attributes);
    text.set(5, 2, b"{\\rtf1 Placeholder}".to_vec());
    g.set_child(13, &text);
    let mut link = Message::default();
    link.set_uint(1, 1);
    link.set_uint(2, 1);
    link.set_uint(5, 2);
    let mut e = wrap(1, &g);
    e.set_child(6, &wrap(10, &link));
    let mut slide = wrap(1, &e);
    slide.set_child(6, &size(1920.0, 1080.0));
    let mut l = wrap(1, &uuid("layout"));
    l.set_text(2, "Example layout");
    l.set_child(3, &slide);
    wrap(2, &l)
}

#[test]
fn supported_screens_project_as_disabled_placeholders() {
    let profile = profile(workspace());
    let outputs = profile.to_core_outputs();
    assert_eq!(outputs.len(), 1);
    assert!(!outputs[0].enabled);
    assert!(matches!(outputs[0].target, OutputTarget::Placeholder));
    assert_eq!((outputs[0].width, outputs[0].height), (1920, 1080));
    assert_eq!(
        profile.summary().screens[0].outputs[0].refresh_rate,
        Some(59.94)
    );
}
#[test]
fn inspection_omits_machine_identifiers_and_document_names() {
    let mut w = workspace();
    w.set_text(8, "PRIVATE-LIBRARY-NAME");
    let json = serde_json::to_string(&profile(w).inspection()).unwrap();
    assert!(!json.contains("PRIVATE"));
    assert!(!json.contains("Example display"));
    assert!(!json.contains("1920"));
}
#[test]
fn unmodified_configuration_export_preserves_unknown_wire_fields_exactly() {
    let mut w = workspace();
    w.set_text(50000, "unknown future field");
    w.set_uint(50001, 1904);
    let bytes = w.encode();
    let p = NativeProfile::from_files([(File::Workspace, bytes.clone())]).unwrap();
    assert_eq!(p.original_file(File::Workspace), Some(bytes.as_slice()));
    assert!(p.original_file(File::Stage).is_none());
}
#[test]
fn stage_patch_preserves_opaque_links_and_every_unedited_native_field() {
    use presenter_core::{ObjectContent, TextInsets, TextVerticalAlign};
    let mut original = stage();
    original.set_text(888, "future root data");
    let mut native = original.child(2).unwrap();
    native.set_text(887, "future layout data");
    let mut base = native.child(3).unwrap();
    base.set_text(886, "future slide data");
    let mut element = base.child(1).unwrap();
    element.push(6, 2, wrap(999, &wrap(123, &uuid("opaque"))).encode());
    let original_links: Vec<_> = element.all(6).map(|field| field.raw.clone()).collect();
    let mut graphic = element.child(1).unwrap();
    let mut text = graphic.child(13).unwrap();
    let raw_rtf = br"{\rtf1\ansi\vendorUnknown Placeholder}".to_vec();
    text.set(5, 2, raw_rtf.clone());
    text.set_child(8, &wrap(885, &uuid("future margins")));
    graphic.set_child(13, &text);
    element.set_child(1, &graphic);
    base.set_child(1, &element);
    native.set_child(3, &base);
    original.set_child(2, &native);
    let bytes = original.encode();
    let p = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Stage, bytes.clone()),
    ])
    .unwrap();
    let mut layouts = p.to_core_stage_layouts();
    assert_eq!(p.export_stage(&layouts).unwrap(), bytes);
    layouts[0].name = "Edited layout".into();
    layouts[0].slide.objects[0].rect.x = 44.;
    let ObjectContent::Text { text } = &mut layouts[0].slide.objects[0].content else {
        panic!()
    };
    text.vertical_align = TextVerticalAlign::Bottom;
    text.capitalization = presenter_core::TextCapitalization::AllCaps;
    text.insets = TextInsets {
        top: 11.,
        right: 12.,
        bottom: 13.,
        left: 14.,
    };
    let out = p.export_stage(&layouts).unwrap();
    let check = Message::parse(&out).unwrap();
    assert_eq!(
        check.field(888).unwrap().raw,
        original.field(888).unwrap().raw
    );
    let result_layout = check.child(2).unwrap();
    assert_eq!(result_layout.text(2), "Edited layout");
    assert_eq!(
        result_layout.field(887).unwrap().raw,
        native.field(887).unwrap().raw
    );
    let result_base = result_layout.child(3).unwrap();
    assert!(result_base.field(7).is_none());
    assert_eq!(
        result_base.field(886).unwrap().raw,
        base.field(886).unwrap().raw
    );
    let result_element = result_base.child(1).unwrap();
    assert_eq!(
        result_element
            .all(6)
            .map(|f| f.raw.clone())
            .collect::<Vec<_>>(),
        original_links
    );
    let result_text = result_element.child(1).unwrap().child(13).unwrap();
    assert_eq!(result_text.field(5).unwrap().value, raw_rtf);
    assert_eq!(
        result_text.child(8).unwrap().child(885).unwrap().text(1),
        "future margins"
    );
    let reopened =
        NativeProfile::from_files([(File::Workspace, workspace().encode()), (File::Stage, out)])
            .unwrap();
    let reimported = reopened.to_core_stage_layouts();
    assert_eq!(reimported[0].name, layouts[0].name);
    assert_eq!(reimported[0].slide.objects, layouts[0].slide.objects);
    layouts[0].bindings.clear();
    assert!(p.export_stage(&layouts).is_err());
    assert!(p.export_stage(&[]).is_err());
}
#[test]
fn live_look_preserves_layer_switches_and_manual_apply_matches_screen_ids() {
    let mut w = workspace();
    let l = look();
    w.set_child(2, &l);
    w.set_child(3, &l);
    let p = profile(w);
    let mut outputs = p.to_core_outputs();
    assert!(outputs[0].layers[&Layer::Slide]);
    assert!(!outputs[0].layers[&Layer::Announcements]);
    outputs[0].layers.insert(Layer::Slide, false);
    assert_eq!(p.apply_look("look", &mut outputs).unwrap(), 1);
    assert!(outputs[0].layers[&Layer::Slide]);
    assert!(p.apply_look("missing", &mut outputs).is_err());
    outputs[0].id = "unrelated".into();
    assert_eq!(p.apply_look("look", &mut outputs).unwrap(), 0);
}
#[test]
fn newer_props_switch_overrides_legacy_switch() {
    let mut w = workspace();
    let mut l = look();
    let mut s = l.child(3).unwrap();
    s.set_uint(2, 1);
    s.set_uint(10, 0);
    l.set_child(3, &s);
    w.set_child(3, &l);
    assert!(!profile(w).to_core_outputs()[0].layers[&Layer::Props]);
}
#[test]
fn grouped_and_edge_blend_are_retained_but_not_silently_flattened() {
    for field in [4, 5] {
        let p = profile(wrap(1, &screen(field)));
        assert!(p.to_core_outputs().is_empty());
        assert_eq!(
            p.summary().screens[0].arrangement,
            if field == 4 {
                Arrangement::Grouped
            } else {
                Arrangement::EdgeBlend
            }
        );
        assert!(
            p.summary()
                .warnings
                .iter()
                .any(|w| w.contains("cannot yet"))
        );
    }
}
#[test]
fn mirrored_devices_keep_one_logical_placeholder() {
    let mut s = screen(3);
    let mut a = s.child(3).unwrap();
    a.push(1, 2, output("second-device", 1920.0, 1080.0).encode());
    s.set_child(3, &a);
    let p = profile(wrap(1, &s));
    assert_eq!(p.summary().screens[0].arrangement, Arrangement::Mirror);
    assert_eq!(p.summary().screens[0].outputs.len(), 2);
    assert_eq!(p.to_core_outputs().len(), 1);
}
#[test]
fn countdowns_pause_and_other_kinds_remain_typed() {
    let ts = timers(&[
        timer("countdown", 1, 300.0),
        timer("wall-clock", 2, 18000.0),
        timer("elapsed", 3, 40.0),
    ]);
    let p = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Timers, ts.encode()),
    ])
    .unwrap();
    assert_eq!(p.summary().timers.len(), 3);
    let projected = p.paused_timers();
    assert_eq!(projected.len(), 3);
    assert!(projected.iter().all(|t| t.ready() && !t.running));
    assert_eq!(projected[1].local_minute, Some(300));
    assert!(projected[2].timing.elapsed);
    assert_eq!(projected[2].remaining_seconds, 40.);
    assert!(!projected[0].running);
    assert_eq!(projected[0].remaining_seconds, 300.0);
    assert!(matches!(
        p.summary().timers[1].timer,
        NativeTimerKind::CountdownToTime {
            time_of_day_seconds: 18000.0,
            ..
        }
    ));
}
#[test]
fn time_of_day_elapsed_and_overrun_round_trip_without_replacing_unknown_fields() {
    let mut deadline = timer("clock", 2, 18005.);
    let mut config = deadline.child(10).unwrap();
    let mut payload = config.child(2).unwrap();
    payload.set_uint(2, 1);
    payload.set_text(230, "unknown");
    config.set_child(2, &payload);
    deadline.set_child(10, &config);
    let bytes = timers(&[deadline, timer("elapsed", 3, 3.)]).encode();
    let load = |data| {
        NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Timers, data),
        ])
        .unwrap()
    };
    let profile = load(bytes.clone());
    let mut edits = profile.paused_timers();
    assert_eq!(edits[0].local_minute, Some(1020));
    assert_eq!(edits[0].timing.local_second, 5);
    assert!(edits[1].timing.elapsed);
    assert_eq!(profile.export_countdowns(&edits).unwrap(), bytes);
    edits[0].local_minute = Some(25);
    edits[0].timing.local_second = 7;
    edits[1].timing.end_seconds = Some(6.);
    edits[1].timing.allow_overrun = true;
    let next = profile.export_countdowns(&edits).unwrap();
    assert!(next.windows(7).any(|v| v == b"unknown"));
    assert_eq!(load(next).paused_timers(), edits);
    edits[0].local_minute = None;
    assert!(profile.export_countdowns(&edits).is_err());
}

#[test]
fn malformed_or_conflicting_timers_are_rejected() {
    for invalid in [f64::NAN, f64::INFINITY, -1.0, 4e9] {
        let p = NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Timers, timers(&[timer("bad", 1, invalid)]).encode()),
        ]);
        assert!(p.is_err());
    }
    let mut t = timer("bad", 1, 60.0);
    let mut config = t.child(10).unwrap();
    config.set_child(3, &Message::default());
    t.set_child(10, &config);
    assert!(
        NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Timers, timers(&[t]).encode())
        ])
        .is_err()
    );
}
#[test]
fn duplicate_screen_and_timer_ids_are_rejected() {
    let mut w = workspace();
    w.push(1, 2, screen(3).encode());
    assert!(NativeProfile::from_files([(File::Workspace, w.encode())]).is_err());
    let ts = timers(&[timer("duplicate", 1, 60.0), timer("duplicate", 1, 60.0)]);
    assert!(
        NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Timers, ts.encode())
        ])
        .is_err()
    );
}
#[test]
fn invalid_dimensions_or_missing_identity_are_rejected() {
    let mut s = screen(3);
    s.set_child(3, &wrap(1, &output("bad", f64::NAN, 1080.0)));
    assert!(NativeProfile::from_files([(File::Workspace, wrap(1, &s).encode())]).is_err());
    let mut s = screen(3);
    s.set_child(7, &uuid(""));
    assert!(NativeProfile::from_files([(File::Workspace, wrap(1, &s).encode())]).is_err());
}
#[test]
fn stage_geometry_and_dynamic_binding_are_read_without_execution() {
    let p = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Stage, stage().encode()),
    ])
    .unwrap();
    let layout = &p.summary().stage_layouts[0];
    assert_eq!(layout.slide.name, "Example layout");
    assert_eq!(layout.elements[0].rect.x, 10.0);
    assert_eq!(
        layout.elements[0].links[0],
        StageDataLink::SlideText {
            next: true,
            notes: true,
            matching_name: None,
            transform: 2
        }
    );
    assert_eq!(p.inspection().stage_elements, 1);
    assert_eq!(p.inspection().stage_data_links, 1);
}
#[test]
fn key_mappings_read_packed_and_unpacked_modifiers() {
    let mut keyboard = Message::default();
    keyboard.set_text(1, "a");
    keyboard.set(2, 2, vec![0, 1, 3]);
    let mut key = wrap(1, &keyboard);
    key.set_text(100, "NextSlide");
    let mut keys = wrap(4, &key);
    keyboard.set_uint(2, 4);
    key.set_child(1, &keyboard);
    keys.set_child(2, &key);
    let p = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::KeyMappings, keys.encode()),
    ])
    .unwrap();
    assert_eq!(p.summary().key_mappings.len(), 2);
    assert_eq!(p.summary().key_mappings[0].modifier_flags, vec![4]);
    assert_eq!(p.summary().key_mappings[1].modifier_flags, vec![0, 1, 3]);
}
#[test]
fn load_accepts_workspace_or_configuration_folder_and_keeps_originals() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("Configuration");
    std::fs::create_dir(&config).unwrap();
    let bytes = workspace().encode();
    std::fs::write(config.join("Workspace"), &bytes).unwrap();
    for root in [dir.path(), config.as_path()] {
        let p = NativeProfile::load(root).unwrap();
        assert_eq!(p.original_file(File::Workspace), Some(bytes.as_slice()));
    }
}
#[test]
fn missing_workspace_duplicate_files_and_malformed_wire_are_rejected() {
    assert!(NativeProfile::from_files([]).is_err());
    assert!(
        NativeProfile::from_files([(File::Workspace, vec![]), (File::Workspace, vec![])]).is_err()
    );
    assert!(NativeProfile::from_files([(File::Workspace, vec![0xff])]).is_err());
}
#[test]
fn screen_and_stage_item_limits_are_enforced() {
    let mut w = Message::default();
    for _ in 0..65 {
        w.push(1, 2, screen(3).encode());
    }
    assert!(NativeProfile::from_files([(File::Workspace, w.encode())]).is_err());
    let mut s = Message::default();
    for _ in 0..4097 {
        s.push(2, 2, Message::default().encode());
    }
    assert!(
        NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Stage, s.encode())
        ])
        .is_err()
    );
}
#[cfg(unix)]
#[test]
fn symlinked_configuration_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    std::fs::write(real.join("Workspace"), workspace().encode()).unwrap();
    let root = dir.path().join("symlink-root");
    std::fs::create_dir(&root).unwrap();
    std::os::unix::fs::symlink(&real, root.join("Configuration")).unwrap();
    assert!(NativeProfile::load(&root).is_err());
}

#[test]
fn duplicate_look_screen_or_layout_ids_are_rejected() {
    let mut w = workspace();
    w.set_child(2, &look());
    w.push(2, 2, look().encode());
    assert!(NativeProfile::from_files([(File::Workspace, w.encode())]).is_err());
    let mut w = workspace();
    let mut l = look();
    l.push(3, 2, l.child(3).unwrap().encode());
    w.set_child(3, &l);
    assert!(NativeProfile::from_files([(File::Workspace, w.encode())]).is_err());
    let mut s = stage();
    s.push(2, 2, s.child(2).unwrap().encode());
    assert!(
        NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Stage, s.encode())
        ])
        .is_err()
    );
}

#[test]
fn native_stage_projection_uses_shared_style_and_live_text_binding() {
    let p = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Stage, stage().encode()),
    ])
    .unwrap();
    let layouts = p.to_core_stage_layouts();
    assert_eq!(layouts.len(), 1);
    assert_eq!(layouts[0].bindings.len(), 1);
    assert_eq!(layouts[0].slide.objects[0].rect.width, 900.0);
    let mut next = presenter_core::Slide::text("Next", "next slide", "");
    next.notes = "Important next notes".into();
    let live = presenter_core::LiveState {
        next: Some(next),
        ..Default::default()
    };
    let resolved =
        presenter_core::resolve_stage(&layouts[0], &live, presenter_core::StageClock::default());
    assert_eq!(resolved.slide.plain_text(), "Important\nnext\nnotes");
    if let presenter_core::ObjectContent::Text { text } = &resolved.slide.objects[0].content {
        assert_eq!(text.font_size, 90.0);
        assert_eq!(text.color, [255; 4]);
    } else {
        panic!("expected native text");
    }
    assert_eq!(p.inspection().projected_stage_bindings, 1);
}
#[test]
fn native_stage_assignments_require_matching_stable_ids() {
    let mut screen = screen(3);
    screen.set_uint(2, 2);
    screen.set_child(7, &uuid("stage-screen"));
    let mut w = wrap(1, &screen);
    let assignment = {
        let screen = wrap(1, &uuid("stage-screen"));
        let layout = wrap(1, &uuid("layout"));
        let mut a = wrap(1, &screen);
        a.set_child(2, &layout);
        a
    };
    w.set_child(6, &assignment);
    let p = NativeProfile::from_files([
        (File::Workspace, w.encode()),
        (File::Stage, stage().encode()),
    ])
    .unwrap();
    assert_eq!(
        p.to_core_stage_assignments()
            .get("stage-screen")
            .map(String::as_str),
        Some("layout")
    );
    let mut assignment = assignment;
    assignment.set_child(2, &wrap(1, &uuid("unknown-layout")));
    w.set_child(6, &assignment);
    let p = NativeProfile::from_files([
        (File::Workspace, w.encode()),
        (File::Stage, stage().encode()),
    ])
    .unwrap();
    assert!(p.to_core_stage_assignments().is_empty());
}

#[test]
#[ignore = "requires the private Windows configuration supplied by the user"]
fn genuine_stage_font_fit_and_proto3_black_text_are_projected() {
    use presenter_core::{ObjectContent, TextFit};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/windows/workspace/ProPresenter");
    let profile = NativeProfile::load(&root).unwrap();
    let layouts = profile.to_core_stage_layouts();
    let texts: Vec<_> = layouts
        .iter()
        .flat_map(|l| &l.slide.objects)
        .filter_map(|o| match &o.content {
            ObjectContent::Text { text } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texts.iter().filter(|t| t.fit == TextFit::Down).count(), 4);
    assert_eq!(
        texts
            .iter()
            .filter(|t| t.font_size == 300.0 && t.fit == TextFit::Down)
            .count(),
        2
    );
    assert!(texts.iter().filter(|t| t.color == [0, 0, 0, 255]).count() >= 7);
}

#[test]
fn stage_reordering_is_refused_instead_of_silently_ignored() {
    let mut stage = stage();
    let mut second = stage.child(2).unwrap();
    second.set_child(1, &uuid("second-layout"));
    stage.push(2, 2, second.encode());
    let profile = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Stage, stage.encode()),
    ])
    .unwrap();
    let mut layouts = profile.to_core_stage_layouts();
    assert_eq!(layouts.len(), 2);
    layouts.reverse();
    assert!(profile.export_stage(&layouts).is_err());
}

#[test]
#[ignore = "requires the private Windows configuration supplied by the user"]
fn supplied_stage_layout_edits_roundtrip_with_all_native_data_links_untouched() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/windows/workspace/ProPresenter");
    let profile = NativeProfile::load(&path).unwrap();
    let mut layouts = profile.to_core_stage_layouts();
    assert_eq!(layouts.len(), 2);
    assert_eq!(
        profile.export_stage(&layouts).unwrap(),
        profile.original_file(File::Stage).unwrap()
    );
    for layout in &mut layouts {
        layout.name.push_str(" edited");
        for object in &mut layout.slide.objects {
            object.rect.x += 1.;
        }
    }
    let edited = profile.export_stage(&layouts).unwrap();
    let original = Message::parse(profile.original_file(File::Stage).unwrap()).unwrap();
    let patched = Message::parse(&edited).unwrap();
    for (old, new) in original.all(2).zip(patched.all(2)) {
        let old = Message::parse(&old.value).unwrap().child(3).unwrap();
        let new = Message::parse(&new.value).unwrap().child(3).unwrap();
        for (old, new) in old.all(1).zip(new.all(1)) {
            let old = Message::parse(&old.value).unwrap();
            let new = Message::parse(&new.value).unwrap();
            assert_eq!(
                old.all(6).map(|f| f.raw.clone()).collect::<Vec<_>>(),
                new.all(6).map(|f| f.raw.clone()).collect::<Vec<_>>()
            );
        }
    }
    let reopened = NativeProfile::from_files([
        (
            File::Workspace,
            profile.original_file(File::Workspace).unwrap().to_vec(),
        ),
        (File::Stage, edited),
    ])
    .unwrap()
    .to_core_stage_layouts();
    for (want, got) in layouts.iter().zip(reopened) {
        assert_eq!(want.name, got.name);
        assert_eq!(want.slide.objects, got.slide.objects);
        assert_eq!(want.bindings, got.bindings);
    }
}

#[test]
fn countdown_export_preserves_other_timer_kinds_and_opaque_fields() {
    let mut one = timer("countdown", 1, 60.);
    one.set_text(910, "future timer data");
    let mut config = one.child(10).unwrap();
    config.set_uint(4, 1);
    config.set_text(911, "future configuration");
    let mut countdown = config.child(1).unwrap();
    countdown.set_text(912, "future countdown");
    config.set_child(1, &countdown);
    one.set_child(10, &config);
    let elapsed = timer("elapsed", 3, 0.);
    let mut original = timers(&[one.clone(), elapsed.clone()]);
    original.set_text(913, "future document");
    let bytes = original.encode();
    let profile = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Timers, bytes.clone()),
    ])
    .unwrap();
    let mut edits = profile.paused_timers();
    assert_eq!(profile.export_countdowns(&edits).unwrap(), bytes);
    edits[0].name = "Проповедь".into();
    edits[0].duration_seconds = 125.5;
    edits[0].remaining_seconds = 8.;
    edits[0].running = true;
    let out = profile.export_countdowns(&edits).unwrap();
    let check = Message::parse(&out).unwrap();
    assert_eq!(
        check.field(913).unwrap().raw,
        original.field(913).unwrap().raw
    );
    assert_eq!(check.all(3).nth(1).unwrap().value, elapsed.encode());
    let new = check.child(3).err(); // repeated messages must never be silently merged
    assert!(new.is_some());
    let new = Message::parse(&check.all(3).next().unwrap().value).unwrap();
    assert_eq!(new.text(2), "Проповедь");
    assert_eq!(new.field(910).unwrap().raw, one.field(910).unwrap().raw);
    assert_eq!(
        new.child(10).unwrap().field(911).unwrap().raw,
        config.field(911).unwrap().raw
    );
    assert_eq!(new.child(10).unwrap().uint(4), 1);
    assert_eq!(
        new.child(10).unwrap().child(1).unwrap().text(912),
        "future countdown"
    );
    assert_eq!(
        new.child(10).unwrap().child(1).unwrap().double(1, 0.),
        125.5
    );
    edits[0].duration_seconds = f64::NAN;
    assert!(profile.export_countdowns(&edits).is_err());
    edits[0].duration_seconds = 20.;
    edits[0].id = "elapsed".into();
    assert!(profile.export_countdowns(&edits).is_err());
    assert_eq!(profile.original_file(File::Timers).unwrap(), bytes);
}

#[test]
fn native_configuration_scalar_wire_collisions_are_preserved_or_refused() {
    let mut countdown = timer("countdown", 1, 0.);
    countdown.set_uint(2, 12345); // Unknown same-number field, not a native string.
    let mut config = countdown.child(10).unwrap();
    let mut duration = config.child(1).unwrap();
    duration.set_uint(1, 777); // Unknown same-number field, not a native double.
    config.set_child(1, &duration);
    countdown.set_child(10, &config);
    let bytes = timers(&[countdown]).encode();
    let profile = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Timers, bytes.clone()),
    ])
    .unwrap();
    let mut edits = profile.paused_timers();
    assert_eq!(profile.export_countdowns(&edits).unwrap(), bytes);
    edits[0].name = "Edited".into();
    assert!(profile.export_countdowns(&edits).is_err());
    edits[0].name.clear();
    edits[0].duration_seconds = 5.;
    assert!(profile.export_countdowns(&edits).is_err());
    let mut original = stage();
    let mut layout = original.child(2).unwrap();
    layout.set_uint(2, 12345);
    original.set_child(2, &layout);
    let bytes = original.encode();
    let profile = NativeProfile::from_files([
        (File::Workspace, workspace().encode()),
        (File::Stage, bytes.clone()),
    ])
    .unwrap();
    let mut edits = profile.to_core_stage_layouts();
    assert_eq!(profile.export_stage(&edits).unwrap(), bytes);
    edits[0].name = "Renamed".into();
    assert!(profile.export_stage(&edits).is_err());
}

#[test]
fn stage_media_and_capture_bindings_do_not_switch_sources() {
    use presenter_core::StageSource;
    let mut announcement = Message::default();
    announcement.set_uint(5, 1);
    for (property, config, expected) in [
        (12, Message::default(), Some(StageSource::VideoRemaining)),
        (12, announcement, None),
        (23, Message::default(), Some(StageSource::AudioRemaining)),
        (
            20,
            wrap(1, &Message::default()),
            Some(StageSource::CaptureStatus),
        ),
        (20, wrap(2, &Message::default()), None),
    ] {
        let mut layout = stage().child(2).unwrap();
        let mut base = layout.child(3).unwrap();
        let mut element = base.child(1).unwrap();
        element.set_child(6, &wrap(property, &config));
        base.set_child(1, &element);
        layout.set_child(3, &base);
        let p = NativeProfile::from_files([
            (File::Workspace, workspace().encode()),
            (File::Stage, wrap(2, &layout).encode()),
        ])
        .unwrap();
        let projected = p.to_core_stage_layouts();
        let binding = projected[0].bindings.first().map(|b| &b.source);
        assert_eq!(binding, expected.as_ref());
    }
}
