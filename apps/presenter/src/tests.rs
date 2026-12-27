use super::*;
fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/presenter-compat/tests/fixtures/schema-basic.pro")
}
fn open(directory: &std::path::Path) -> App {
    App::open(
        &egui::Context::default(),
        directory.to_owned(),
        0,
        false,
        None,
        false,
        false,
    )
}

#[test]
fn embedded_fonts_follow_bundle_undo_restart_and_workspace_switch() {
    let source = tempfile::tempdir().unwrap();
    let store = presenter_store::Store::open(source.path()).unwrap();
    let mut workspace = Workspace::demo();
    let bytes = include_bytes!("../assets/fonts/Roboto-Regular.ttf");
    let id = new_id();
    store.save_native(&id, bytes).unwrap();
    workspace.native_sources.push(NativeSource {
        id,
        name: "Roboto.ttf".into(),
        kind: "font".into(),
    });
    let bundle = source.path().join("fonts.presenter");
    store.export_bundle(&bundle, &workspace).unwrap();
    let destination = tempfile::tempdir().unwrap();
    let mut app = open(destination.path());
    app.open_bundle(bundle);
    assert_eq!(app.renderer.workspace_fonts()[0].as_slice(), bytes);
    app.undo();
    assert!(app.renderer.workspace_fonts().is_empty());
    app.redo();
    assert_eq!(app.renderer.workspace_fonts()[0].as_slice(), bytes);
    app.save();
    drop(app);
    let mut app = open(destination.path());
    assert_eq!(app.renderer.workspace_fonts()[0].as_slice(), bytes);
    let other = app
        .store
        .as_ref()
        .unwrap()
        .add_slot(&Workspace::default())
        .unwrap();
    app.switch_workspace(&other).unwrap();
    assert!(app.renderer.workspace_fonts().is_empty());
}

#[test]
fn unreadable_workspace_is_never_replaced_by_empty_autosave_or_import() {
    let dir = tempfile::tempdir().unwrap();
    let mut future = Workspace::demo();
    future.version = 99;
    let original = serde_json::to_vec(&future).unwrap();
    std::fs::write(dir.path().join("workspace.json"), &original).unwrap();
    let mut app = open(dir.path());
    assert!(app.storage_error.is_some());
    app.add_presentation();
    app.save();
    let before = app.workspace.presentations.len();
    app.import_path(fixture());
    assert_eq!(app.workspace.presentations.len(), before);
    assert_eq!(
        std::fs::read(dir.path().join("workspace.json")).unwrap(),
        original
    );
    let native = presenter_compat::ProDocument::parse(&std::fs::read(fixture()).unwrap()).unwrap();
    assert!(
        app.store
            .as_ref()
            .unwrap()
            .load_native(&native.presentation().id)
            .unwrap()
            .is_none()
    );
}
#[test]
fn duplicate_import_preserves_existing_document_and_native_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(dir.path());
    app.import_path(fixture());
    app.save();
    let before = app.workspace.clone();
    let id = &before.presentations[0].id;
    let native = app
        .store
        .as_ref()
        .unwrap()
        .load_native(id)
        .unwrap()
        .unwrap();
    app.import_path(fixture());
    assert_eq!(app.workspace.presentations, before.presentations);
    assert_eq!(
        app.store
            .as_ref()
            .unwrap()
            .load_native(id)
            .unwrap()
            .unwrap(),
        native
    );
    app.save();
    assert!(!app.dirty);
}
#[test]
fn rapid_output_switches_keep_pending_changes_until_the_show_acknowledges_them() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = open(directory.path());
    let stale = LiveState {
        outputs: app.workspace.outputs.clone(),
        ..Default::default()
    };
    {
        let mut connection = app.client.connection.lock().unwrap();
        connection.connected = true;
        connection.state = stale.clone();
    }
    app.toggle_output(ScreenRole::Audience);
    app.toggle_output(ScreenRole::Stage);
    assert!(app.workspace.outputs.iter().all(|o| o.enabled));
    app.reconcile_output_switches(&stale);
    assert!(app.workspace.outputs.iter().all(|o| o.enabled));
    assert_eq!(app.features.pending_outputs.len(), 2);
    let mut confirmed = stale;
    for output in &mut confirmed.outputs {
        output.enabled = true;
    }
    app.reconcile_output_switches(&confirmed);
    assert!(app.features.pending_outputs.is_empty());
    confirmed.outputs[0].enabled = false;
    app.reconcile_output_switches(&confirmed);
    assert!(!app.workspace.outputs[0].enabled);
    assert!(app.workspace.outputs[1].enabled);
}

#[test]
fn reimport_cannot_replace_a_native_source_still_reachable_by_undo() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(dir.path());
    app.import_path(fixture());
    let original = std::fs::read(fixture()).unwrap();
    let presentation = app.workspace.presentations[0].clone();
    app.save();
    app.checkpoint();
    app.workspace.presentations.clear();
    let mut different = original.clone();
    different.extend_from_slice(&[0xf8, 0x07, 0x01]); // Unknown field 127.
    let changed = dir.path().join("same-id-different-source.pro");
    std::fs::write(&changed, different).unwrap();
    app.import_path(changed);
    assert!(app.workspace.presentations.is_empty());
    assert!(
        app.status
            .contains("conflicts with a preserved native source")
    );
    app.undo();
    app.native.clear();
    assert_eq!(app.workspace.presentations[0], presentation);
    assert_eq!(app.native_bytes(&presentation).unwrap(), original);
}

#[test]
fn native_export_after_undo_or_cache_loss_uses_persisted_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(dir.path());
    app.import_path(fixture());
    let original = std::fs::read(fixture()).unwrap();
    let presentation = app.workspace.presentations[0].clone();
    app.save();
    app.checkpoint();
    app.workspace = Workspace::demo();
    app.native.clear();
    app.undo();
    let restored = &app.workspace.presentations[0];
    assert_eq!(restored.id, presentation.id);
    assert_eq!(app.native_bytes(restored).unwrap(), original);
    app.store
        .as_ref()
        .unwrap()
        .save_native(&restored.id, b"not protobuf")
        .unwrap();
    assert!(app.native_bytes(restored).is_err());
}
#[test]
fn normal_exit_saves_edits_before_autosave_interval() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(dir.path());
    app.add_presentation();
    assert!(app.last_save.elapsed() < Duration::from_secs(4));
    eframe::App::on_exit(&mut app);
    let loaded = app
        .store
        .as_ref()
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(loaded.presentations.len(), 1);
    assert!(!app.dirty);
}
#[test]
fn all_operator_views_emit_draw_shapes_without_native_windows() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(dir.path());
    app.workspace = Workspace::demo();
    app.selected_presentation = 1;
    let context = egui::Context::default();
    ui::configure_style(&context);
    for mode in [Mode::Show, Mode::Edit, Mode::Reflow] {
        app.mode = mode;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            ui.set_min_size(egui::vec2(1440.0, 920.0));
            app.top(ui);
            if mode != Mode::Edit {
                app.preview_panel(ui);
                app.bottom(ui);
                app.sidebar(ui);
            }
            egui::CentralPanel::default().show(ui, |ui| match mode {
                Mode::Show => app.slide_grid(ui),
                Mode::Edit => app.editor(ui),
                Mode::Reflow => app.reflow(ui),
            });
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

#[test]
#[ignore = "requires the private Windows Documents reference supplied by the user"]
fn provided_windows_workspace_survives_operator_restart_and_portable_export() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/windows/workspace/ProPresenter");
    assert!(
        source.join("Configuration/Workspace").is_file(),
        "Private reference corpus is absent"
    );
    let directory = tempfile::tempdir().unwrap();
    let mut app = open(directory.path());
    app.import_path(source);
    assert_eq!(app.workspace.presentations.len(), 33, "{}", app.status);
    assert_eq!(app.workspace.playlists.len(), 4);
    assert_eq!(app.workspace.native_sources.len(), 2);
    app.save();
    assert!(!app.dirty, "{}", app.status);
    drop(app);
    let app = open(directory.path());
    for p in &app.workspace.presentations {
        let bytes = app
            .native_bytes(p)
            .unwrap_or_else(|e| panic!("{}: {e}", p.name));
        let document = presenter_compat::ProDocument::parse(&bytes).unwrap();
        assert_eq!(document.presentation().slides.len(), p.slides.len());
    }
    let bundle = directory.path().join("reference-roundtrip.presenter");
    app.store
        .as_ref()
        .unwrap()
        .export_bundle(&bundle, &app.workspace)
        .unwrap();
    let relocated = tempfile::tempdir().unwrap();
    let mut destination = open(relocated.path());
    destination.open_bundle(bundle);
    assert!(!destination.dirty, "{}", destination.status);
    assert_eq!(destination.workspace.native_sources.len(), 2);
    for descriptor in &app.workspace.native_sources {
        assert_eq!(
            app.store
                .as_ref()
                .unwrap()
                .load_native(&descriptor.id)
                .unwrap(),
            destination
                .store
                .as_ref()
                .unwrap()
                .load_native(&descriptor.id)
                .unwrap()
        );
    }
    for p in &destination.workspace.presentations {
        destination
            .native_bytes(p)
            .unwrap_or_else(|e| panic!("{}: {e}", p.name));
    }
}

#[test]
fn recovery_workspace_cannot_be_published_to_connected_runtime() {
    let directory = tempfile::tempdir().unwrap();
    let mut future = Workspace::demo();
    future.version = 99;
    std::fs::write(
        directory.path().join("workspace.json"),
        serde_json::to_vec(&future).unwrap(),
    )
    .unwrap();
    let mut app = open(directory.path());
    assert!(app.storage_error.is_some());
    assert!(!app.should_sync_workspace(true));
    assert!(!app.should_sync_workspace(false));
    app.storage_error = None;
    assert!(app.should_sync_workspace(true));
    app.workspace_synced = true;
    assert!(!app.should_sync_workspace(true));
}

#[test]
fn failed_native_source_persistence_aborts_import_before_workspace_mutation() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = open(directory.path());
    app.workspace = Workspace::demo();
    app.save();
    let original = app.workspace.clone();
    let undo_len = app.undo.len();
    let selected = app.selected_presentation;
    let connection = rusqlite::Connection::open(directory.path().join("library.sqlite3")).unwrap();
    connection.execute_batch("CREATE TRIGGER reject_native_for_test BEFORE INSERT ON native_sources BEGIN SELECT RAISE(FAIL,'native source test write failure'); END;").unwrap();
    app.import_path(fixture());
    assert_eq!(app.workspace.presentations, original.presentations);
    assert_eq!(app.workspace.media, original.media);
    assert_eq!(app.undo.len(), undo_len);
    assert_eq!(app.selected_presentation, selected);
    assert!(app.native.is_empty());
    assert!(!app.dirty);
    assert!(app.status.contains("Import stopped"));
    assert!(app.status.contains("native source test write failure"));
    assert!(!app.status.contains("Imported"));
    let id = presenter_compat::ProDocument::parse(&std::fs::read(fixture()).unwrap())
        .unwrap()
        .presentation()
        .id;
    assert!(
        app.store
            .as_ref()
            .unwrap()
            .load_native(&id)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        app.store
            .as_ref()
            .unwrap()
            .load_workspace()
            .unwrap()
            .unwrap()
            .presentations,
        original.presentations
    );
}

#[test]
fn selected_arrangement_survives_native_import_edit_restart_and_portable_roundtrip() {
    use presenter_compat::wire::Message;
    let source = tempfile::tempdir().unwrap();
    let mut p = Workspace::demo().presentations.remove(1);
    p.arrangements = vec![
        Arrangement {
            id: "first".into(),
            name: "First".into(),
            groups: vec!["Verse 1".into(), "Chorus".into()],
        },
        Arrangement {
            id: "second".into(),
            name: "Second".into(),
            groups: vec!["Chorus".into(), "Verse 1".into()],
        },
    ];
    p.selected_arrangement = Some("first".into());
    let input = source.path().join("selected.pro");
    std::fs::write(&input, presenter_compat::export_presentation(&p).unwrap()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut app = open(directory.path());
    app.import_path(input);
    assert_eq!(app.play_order(), [0, 1, 3]);
    app.checkpoint();
    app.workspace.presentations[0].selected_arrangement = Some("second".into());
    app.features.playback_selection = None;
    app.save();
    assert!(!app.dirty);
    assert_eq!(app.play_order(), [1, 3, 0]);
    drop(app);
    let mut reopened = open(directory.path());
    assert_eq!(reopened.play_order(), [1, 3, 0]);
    assert_eq!(
        Message::parse(&reopened.native_bytes(reopened.selected().unwrap()).unwrap())
            .unwrap()
            .child(10)
            .unwrap()
            .text(1),
        "second"
    );
    let archive = source.path().join("selected.presenter");
    reopened
        .store
        .as_ref()
        .unwrap()
        .export_bundle(&archive, &reopened.workspace)
        .unwrap();
    let destination = tempfile::tempdir().unwrap();
    let mut imported = open(destination.path());
    imported.open_bundle(archive);
    assert_eq!(imported.play_order(), [1, 3, 0]);
    assert_eq!(
        imported.selected().unwrap().selected_arrangement.as_deref(),
        Some("second")
    );
    let out = imported.native_bytes(imported.selected().unwrap()).unwrap();
    assert_eq!(
        presenter_compat::ProDocument::parse(&out)
            .unwrap()
            .presentation()
            .selected_arrangement
            .as_deref(),
        Some("second")
    );
    reopened.checkpoint();
    reopened.workspace.presentations[0].selected_arrangement = None;
    reopened.save();
    assert_eq!(reopened.play_order(), [0, 1, 2, 3, 4, 5]);
    let out = reopened.native_bytes(reopened.selected().unwrap()).unwrap();
    assert!(
        presenter_compat::ProDocument::parse(&out)
            .unwrap()
            .presentation()
            .selected_arrangement
            .is_none()
    );
}

#[test]
fn interactive_import_routes_copy_without_losing_unknown_fields_or_undo() {
    use presenter_compat::wire::Message;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repeat.pro");
    let mut root = Message::parse(&std::fs::read(fixture()).unwrap()).unwrap();
    root.push(33333, 2, b"untouched".to_vec());
    let mut original_id = root.child(2).unwrap();
    original_id.set_text(33333, "inner");
    root.set_child(2, &original_id);
    std::fs::write(&path, root.encode()).unwrap();
    let mut app = open(dir.path());
    app.ui_state.desktop_layout = true;
    app.workspace.libraries.push(Library {
        id: "target".into(),
        name: "Целевая".into(),
        presentation_ids: vec![],
    });
    app.workspace.playlists.push(Playlist {
        id: "event".into(),
        name: "План".into(),
        presentation_ids: vec![],
        sections: vec![],
    });
    let dest = ui::import::Destination {
        library: Some("target".into()),
        playlist: Some("event".into()),
    };
    app.import_path_to(path.clone(), Some(&dest));
    let first = app.workspace.presentations[0].clone();
    assert_eq!(app.workspace.library_of(&first.id), Some("target"));
    let before = app.workspace.clone();
    for n in 1..=2 {
        app.import_path_to(path.clone(), Some(&dest));
        let copy = &app.workspace.presentations[n];
        assert_eq!(copy.name, format!("{}-{n}", first.name));
        assert_ne!(first.id, copy.id);
        assert_eq!(copy.slides.len(), first.slides.len());
        for (a, b) in first.slides.iter().zip(&copy.slides) {
            assert_ne!(a.id, b.id);
            assert_eq!(a.behavior, b.behavior);
            assert_eq!(a.objects, b.objects);
        }
        assert_eq!(app.workspace.library_of(&copy.id), Some("target"));
        assert_eq!(
            app.workspace.playlists.last().unwrap().presentation_ids[n],
            copy.id
        );
        let raw = app.native[&copy.id].export(copy).unwrap();
        let parsed = Message::parse(&raw).unwrap();
        assert_eq!(parsed.child(2).unwrap().text(33333), "inner");
        assert_eq!(parsed.text(33333), "untouched");
        assert_eq!(
            presenter_compat::ProDocument::parse(&raw)
                .unwrap()
                .presentation()
                .name,
            copy.name
        );
    }
    app.undo();
    app.undo();
    assert_eq!(app.workspace.presentations, before.presentations);
    assert_eq!(app.workspace.libraries, before.libraries);
    assert_eq!(app.workspace.playlists, before.playlists);
    app.redo();
    app.save();
    assert_eq!(
        app.store
            .as_ref()
            .unwrap()
            .load_native(&first.id)
            .unwrap()
            .unwrap(),
        root.encode()
    );
    drop(app);
    let reopened = open(dir.path());
    assert_eq!(reopened.workspace.presentations.len(), 2);
    assert_eq!(reopened.workspace.presentations[0], first);
    let copy = &reopened.workspace.presentations[1];
    assert_eq!(reopened.native[&copy.id].presentation().id, copy.id);
    assert_eq!(
        reopened.native[&copy.id].presentation().slides[0].id,
        copy.slides[0].id
    );
}

#[test]
fn interactive_import_waits_for_destination_and_rejects_stale_targets() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = open(dir.path());
    app.ui_state.desktop_layout = true;
    let before = app.workspace.clone();
    app.begin_file_import(fixture());
    assert!(app.operator_dialog_open());
    assert_eq!(app.workspace.presentations, before.presentations);
    let bad = ui::import::Destination {
        library: None,
        playlist: Some(new_id()),
    };
    app.import_path_to(fixture(), Some(&bad));
    assert_eq!(app.workspace.presentations, before.presentations);
    assert!(app.native.is_empty());
}
