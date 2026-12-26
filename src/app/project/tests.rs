use super::*;
use crate::engine::MOCK_IO;

#[test]
fn retired_device_tab_migrates_without_opening_a_bus() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.cydervis");
    fs::copy("examples/imu.dbc", dir.path().join("imu.dbc")).unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx).unwrap();
    let mut old: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/imu-dashboard.cydervis")).unwrap();
    old["imu"] = json!({"baseline":{"Status.status":"0"}});
    old["tab"] = json!("Imu");
    old["split"] = json!({"tabs":["Receive","Trace"],"active":"Receive"});
    MOCK_IO.set(Some((0, 0)));
    fs::write(&path, old.to_string()).unwrap();
    app.open_project(&ctx, path.clone(), None).unwrap();
    assert_eq!(app.tab, Tab::Receive);
    assert!(app.visible(Tab::Trace));
    assert_eq!(app.live.layout().plots.len(), 8);
    old["tab"] = json!("Dashboard");
    old["split"] = json!({"tabs":["Imu","Timing"],"active":"Imu"});
    fs::write(&path, old.to_string()).unwrap();
    app.open_project(&ctx, path.clone(), None).unwrap();
    assert!(app.visible(Tab::Timing));
    assert_eq!(app.tab, Tab::Dashboard);
    old["split"] = json!({"tabs":["Imu"],"active":"Imu"});
    fs::write(&path, old.to_string()).unwrap();
    app.open_project(&ctx, path.clone(), None).unwrap();
    assert!(app.project.split.is_none());
    app.save_project(&ctx, &path, None).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(saved.get("imu").is_none());
    assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
}

#[test]
fn project_database_assignments_resolutions_and_changed_source() {
    use crate::databases::Draft;
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = bench(&ctx, dir.path());
    let first = app.engine.dbc_path.clone().unwrap();
    let second = dir.path().join("imu.dbc");
    fs::copy("tests/multiplex.dbc", &second).unwrap();
    let draft = Draft {
        active: 1,
        files: vec![(1, first.clone()), (1, second.clone()), (2, second.clone())],
        choices: [((1, 291), Some(0)), ((1, 292), None)].into(),
    };
    app.engine
        .apply_map(draft.stage().unwrap().finish().unwrap())
        .unwrap();
    app.tx.tick(&mut app.engine);
    assert!(app.tx.templates()[0].obsolete);
    let project = dir.path().join("mapped.cydervis");
    app.save_project(&ctx, &project, None).unwrap();
    let mut reopened = App::new(&ctx).unwrap();
    reopened.open_project(&ctx, project.clone(), None).unwrap();
    assert!(reopened.project.warning.is_none());
    assert_eq!(
        reopened.engine.databases.draft.choices,
        [((1, 291), Some(0))].into()
    );
    assert_eq!(reopened.engine.databases.draft.files, draft.files);
    assert_eq!(
        reopened.engine.databases.buses[&2].dbc().unwrap().messages[0].name,
        "Mux"
    );
    let exported = tempfile::tempdir().unwrap();
    app.project.include.insert(first);
    app.save_project(&ctx, &exported.path().join("one.cydervis"), Some(false))
        .unwrap();
    assert_eq!(fs::read_dir(exported.path()).unwrap().count(), 2);
    assert!(exported.path().join("1-power.dbc").exists());
    fs::write(
        &second,
        fs::read_to_string(&second)
            .unwrap()
            .replace("Mux:", "NewMux:"),
    )
    .unwrap();
    reopened.open_project(&ctx, project, None).unwrap();
    assert!(reopened.project.warning.unwrap().contains("imu.dbc"));
    assert!(reopened.engine.parser.dbc().is_none());
}

fn bench(ctx: &Context, base: &Path) -> App {
    let mut app = App::new(ctx).unwrap();
    let dbc = base.join("devices/power.dbc");
    fs::create_dir_all(dbc.parent().unwrap()).unwrap();
    fs::copy("tests/timeline.dbc", &dbc).unwrap();
    fs::write(base.join("unrelated.txt"), b"private").unwrap();
    app.engine.load_dbc(Some(dbc)).unwrap();
    let id = Id(291, false);
    let selection = Selection {
        messages: Some(["Power".into()].into()),
        non_decoded: false,
    };
    app.engine.select_messages(selection.clone()).unwrap();
    app.project.watches.insert("Battery".into(), selection);
    app.project.panel = 323.;
    app.live = Live::restore(
        &mut app.engine,
        Layout {
            plots: vec![(id, "Voltage".into())],
            span_us: 120000,
            decimal_id: true,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    app.engine
        .load_expectations(vec![(
            id,
            Some(Rule {
                period_ms: 10,
                timeout_ms: 25,
                grace_ms: 80,
            }),
        )])
        .unwrap();
    app.trace.applied = "localSerial7,123:7FF".into();
    app.engine.filter_trace(&app.trace.applied).unwrap();
    app.engine.resize_history(1234);
    app.engine.recording_scope = Scope::FollowFilters;
    app.engine.set_epoch(Epoch::Recording);
    app.trace.triggers.heartbeat = Some(id);
    app.trace.triggers.pre_ms = 3456;
    app.trace.directory = base.join("private-folder").display().to_string();
    app.tx = Transmit::restore(
        &mut app.engine,
        vec![Template {
            id: "123".into(),
            extended: false,
            data: String::new(),
            period: "10".into(),
            message: Some("Power".into()),
            fields: vec!["48".into(), "6000".into()],
            obsolete: false,
        }],
        false,
    )
    .unwrap();
    app.tab = Tab::Dashboard;
    app
}

#[test]
fn project_relocates_across_path_conventions_without_local_identity_or_io() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let app = bench(&ctx, dir.path());
    let original = dir.path().join("source.cydervis");
    app.save_project(&ctx, &original, None).unwrap();
    let text = fs::read_to_string(&original).unwrap();
    assert!(text.contains("devices/power.dbc"));
    for local in [
        "localSerial7",
        "private-folder",
        "unrelated.txt",
        "scheduled",
    ] {
        assert!(!text.contains(local));
    }
    let templates = app.tx.templates();
    drop(app);
    let dest = tempfile::tempdir().unwrap();
    let path = dest.path().join("moved.cydervis");
    let linked = dest.path().join("devices/power.dbc");
    fs::create_dir_all(linked.parent().unwrap()).unwrap();
    fs::write(
        &path,
        text.replace("devices/power.dbc", r"devices\\power.dbc"),
    )
    .unwrap();
    let source = fs::read_to_string("tests/timeline.dbc")
        .unwrap()
        .replace("\r\n", "\n");
    fs::write(&linked, source.replace('\n', "\r\n")).unwrap();
    let mut app = App::new(&ctx).unwrap();
    MOCK_IO.set(Some((0, 0)));
    app.open_project(&ctx, path.clone(), None).unwrap();
    assert!(app.project.warning.is_none());
    assert!(app.tab == Tab::Dashboard && app.live.layout().decimal_id);
    assert_eq!(
        app.live.layout().plots,
        [(Id(291, false), "Voltage".into())]
    );
    assert_eq!(app.trace.applied, "123:7FF");
    assert_eq!(app.engine.recording_scope, Scope::FollowFilters);
    assert!(app.engine.timeline.epoch == Epoch::Recording);
    assert_eq!(app.project.panel, 323.);
    assert_eq!(app.project.watches.len(), 1);
    assert_eq!(app.engine.history_limit, 1234);
    assert_eq!(app.trace.triggers.pre_ms, 3456);
    assert_eq!(app.engine.expectations()[0].1.unwrap().timeout_ms, 25);
    assert_eq!(app.tx.templates(), templates);
    assert!(
        !app.engine.incident.armed && !app.engine.recording && app.engine.connected().is_none()
    );
    assert_eq!(app.tx.active_count(), 0);
    fs::write(&linked, source.replace("0.001", "0.002")).unwrap();
    app.open_project(&ctx, path.clone(), None).unwrap();
    assert!(app.project.warning.as_ref().unwrap().contains("Changed"));
    assert!(app.tx.templates()[0].obsolete);
    assert!(app.live.layout().plots.is_empty());
    app.open_project(&ctx, path, Some(dir.path().join("devices/power.dbc")))
        .unwrap();
    assert!(app.project.warning.is_none() && !app.tx.templates()[0].obsolete);
    assert_eq!(app.engine.interface(), "");
    assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
}

#[test]
fn project_portable_export_includes_only_chosen_files() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let app = bench(&ctx, dir.path());
    for include in [true, false] {
        let target = tempfile::tempdir().unwrap();
        let path = target.path().join("bench.cydervis");
        app.save_project(&ctx, &path, Some(include)).unwrap();
        assert_eq!(
            target.path().read_dir().unwrap().count(),
            if include { 2 } else { 1 }
        );
        assert_eq!(target.path().join("power.dbc").exists(), include);
        let mut copy = App::new(&ctx).unwrap();
        copy.open_project(&ctx, path.clone(), None).unwrap();
        assert_eq!(copy.project.warning.is_some(), !include);
        assert_eq!(copy.tx.templates()[0].obsolete, !include);
        assert!(app.save_project(&ctx, &path, Some(include)).is_err());
    }
}

#[test]
fn project_invalid_open_and_failed_save_preserve_existing_settings_and_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = bench(&ctx, dir.path());
    let path = dir.path().join("original.cydervis");
    app.save_project(&ctx, &path, None).unwrap();
    let original = fs::read(&path).unwrap();
    let before = app.tx.templates();
    let temp = dir.path().join("invalid.cydervis");
    for (key, value) in [
        ("version", serde_json::json!(99)),
        ("capacity", serde_json::json!(0)),
        ("trace", serde_json::json!("???")),
        ("templates", serde_json::json!([{"scheduled":true}])),
    ] {
        let mut json: serde_json::Value = serde_json::from_slice(&original).unwrap();
        json[key] = value;
        fs::write(&temp, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(app.open_project(&ctx, temp.clone(), None).is_err());
        assert!(app.tab == Tab::Dashboard);
        assert_eq!(app.tx.templates(), before);
    }
    app.trace.triggers.capacity = 0;
    assert!(app.save_project(&ctx, &path, None).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(resolve(dir.path(), "C:\\devices\\power.dbc").is_err());
    assert!(resolve(dir.path(), "/other/power.dbc").is_err());
}

#[test]
fn legacy_plots_and_split_dashboard_round_trip_offline() {
    use serde_json::json;
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let mut app = bench(&ctx, dir.path());
    let path = dir.path().join("layout.cydervis");
    let mut old = serde_json::to_value(app.snapshot(&ctx, dir.path(), false).unwrap()).unwrap();
    old["tab"] = json!("Plot");
    old["layout"].as_object_mut().unwrap().remove("dashboard");
    old["layout"]["plots"] = json!([[[291, false], "Voltage"]]);
    old["layout"]["timing"] = json!(true);
    fs::write(&path, old.to_string()).unwrap();
    app.open_project(&ctx, path.clone(), None).unwrap();
    assert_eq!(app.tab, Tab::Dashboard);
    assert!(app.project.split.is_none());
    let mut saved = serde_json::to_value(app.snapshot(&ctx, dir.path(), false).unwrap()).unwrap();
    saved["split"] = json!({"active":"Timing","tabs":["Timing","Receive"]});
    let sheet = &mut saved["layout"]["dashboard"];
    sheet["grid"] = json!(24);
    sheet["snap"] = json!(false);
    let widget = &mut sheet["widgets"][0];
    widget["size"] = json!([700.0, 375.0]);
    widget["position"] = json!([155.0, 67.0]);
    widget["label"] = json!("Battery overview");
    let speed = json!({"source":[[291,false],"Speed"],"color":[13,101,220],"label":"Motor"});
    widget["rows"][0]["lines"]
        .as_array_mut()
        .unwrap()
        .push(speed.clone());
    widget["rows"]
        .as_array_mut()
        .unwrap()
        .push(json!({"lines":[speed],"bounds":[0.0,6500.0]}));
    fs::write(&path, saved.to_string()).unwrap();
    app.open_project(&ctx, path.clone(), None).unwrap();
    app.save_project(&ctx, &path, None).unwrap();
    let mut next = App::new(&ctx).unwrap();
    next.open_project(&ctx, path.clone(), None).unwrap();
    assert!(next.visible(Tab::Dashboard) && next.visible(Tab::Timing));
    assert_eq!(next.project.panel, 323.);
    assert_eq!(next.live.layout().plots.len(), 2);
    let layout = serde_json::to_value(next.live.layout()).unwrap();
    assert_eq!(layout["dashboard"], saved["layout"]["dashboard"]);
    for (pointer, bad) in [
        ("/split/tabs/0", json!("Dashboard")),
        ("/layout/dashboard/grid", json!(0)),
        ("/layout/dashboard/widgets/0/size/0", json!(-1.0)),
        ("/layout/dashboard/widgets/0/rows/0/lines", json!([])),
        ("/layout/dashboard/widgets/0/rows/1/bounds", json!([3, 1])),
        (
            "/layout/dashboard/widgets/0/rows/1/lines/0/source/1",
            json!("Missing"),
        ),
    ] {
        let mut invalid = saved.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        fs::write(&path, invalid.to_string()).unwrap();
        assert!(
            next.open_project(&ctx, path.clone(), None).is_err(),
            "{pointer}"
        );
        assert_eq!(serde_json::to_value(next.live.layout()).unwrap(), layout);
    }
}

#[test]
fn dashboard_example_opens_offline_with_shared_signal_history() {
    let ctx = Context::default();
    let mut app = App::new(&ctx).unwrap();
    app.open_project(&ctx, "examples/imu-dashboard.cydervis".into(), None)
        .unwrap();
    assert!(app.project.warning.is_none() && app.engine.connected().is_none());
    assert_eq!(app.tab, Tab::Dashboard);
    assert_eq!(app.live.layout().plots.len(), 8);
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1280., 800.),
            )),
            ..Default::default()
        },
        |ctx| app.panels(ctx),
    );
    let output = ctx.run(egui::RawInput::default(), |ctx| app.panels(ctx));
    let edits = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Edit" => Some(&t.galley),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(edits.len(), 7);
    assert!(edits.iter().all(|g| g.rows.len() == 1 && !g.elided));
}

#[test]
fn workspace_transports_databases_and_both_buses_without_connecting() {
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let incoming = tempfile::tempdir().unwrap();
    let path = incoming.path().join("portable.cyderworkspace");
    let mut app = bench(&ctx, dir.path());
    let first = app.engine.dbc_path.clone().unwrap();
    let second = dir.path().join("second.dbc");
    fs::copy("examples/imu.dbc", &second).unwrap();
    let mut draft = app.engine.databases.draft.clone();
    draft.files.push((2, second));
    app.engine
        .apply_map(draft.stage().unwrap().finish().unwrap())
        .unwrap();
    app.enable_pair();
    app.switch_bus();
    assert_eq!(app.engine.slot, Some(2));
    app.tab = Tab::Timing;
    app.export_workspace(&ctx, &path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("private-folder") && !text.contains(dir.path().to_str().unwrap()));
    fs::write(first, b"changed").unwrap();
    assert!(app.export_workspace(&ctx, &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    drop(dir);
    let mut dest = App::new(&ctx).unwrap();
    MOCK_IO.set(Some((0, 0)));
    dest.load_workspace(&ctx, &path, incoming.path()).unwrap();
    assert_eq!(dest.engine.slot, Some(2));
    assert_eq!(dest.tab, Tab::Timing);
    assert_eq!(dest.engine.databases.draft.active, 2);
    assert!(dest.engine.connected().is_none());
    dest.switch_bus();
    assert_eq!(dest.engine.slot, Some(1));
    assert_eq!(dest.engine.databases.draft.active, 1);
    let dbcs = &dest.engine.databases.draft.files;
    assert_eq!(
        fs::read(&dbcs[0].1).unwrap(),
        include_bytes!("../../../tests/timeline.dbc")
    );
    assert_eq!(
        fs::read(&dbcs[1].1).unwrap(),
        include_bytes!("../../../examples/imu.dbc")
    );
    assert_eq!(dest.engine.history_limit, 1234);
    assert_eq!(dest.trace.applied, "localSerial7,123:7FF");
    assert!(dest.project.watches.contains_key("Battery"));
    assert_eq!(dest.tx.templates().len(), 1);
    assert!(!dest.engine.recording && dest.engine.connected().is_none());
    assert_eq!(MOCK_IO.replace(None), Some((0, 0)));
}

#[test]
fn invalid_workspace_cannot_replace_the_open_session() {
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("corrupt.cyderworkspace");
    let mut app = bench(&ctx, dir.path());
    app.enable_pair();
    app.export_workspace(&ctx, &path).unwrap();
    let valid: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut dest = App::new(&ctx).unwrap();
    dest.tab = Tab::Receive;
    for (key, bad) in [
        ("/version", serde_json::json!(99)),
        (
            "/primary/project/dbc/path",
            serde_json::json!("../unsafe.dbc"),
        ),
        ("/secondary/databases/0", serde_json::json!("YWJj")),
        (
            "/primary/project/layout/active_dashboard",
            serde_json::json!(3),
        ),
        ("/interfaces/setup/bitrate", serde_json::json!(0)),
    ] {
        let mut object = valid.clone();
        *object.pointer_mut(key).unwrap() = bad;
        fs::write(&path, serde_json::to_vec(&object).unwrap()).unwrap();
        assert!(
            dest.load_workspace(&ctx, &path, dir.path()).is_err(),
            "{key}"
        );
        assert_eq!(dest.tab, Tab::Receive);
        assert!(dest.other.is_none() && dest.engine.dbc_path.is_none());
        assert!(dest.tx.templates().is_empty());
    }
    assert!(!dir.path().join("unsafe.dbc").exists());
}
