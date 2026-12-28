use super::*;
use crate::engine::Sample;
use crate::frame::CanFrame;
use crate::popup::testing::{button_pos, child_frame, pointer_input, press};
use egui::{Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape};

#[test]
fn ui_symbols_render_in_both_font_families() {
    let ctx = Context::default();
    theme(&ctx);
    let _ = ctx.run(RawInput::default(), |ctx| {
        ctx.fonts(|fonts| {
            for id in [
                egui::FontId::proportional(14.),
                egui::FontId::monospace(14.),
            ] {
                for ch in "←→Δµ°×−≤·•…–—’".chars() {
                    assert!(fonts.has_glyph(&id, ch), "{id:?} is missing {ch}");
                }
            }
        });
    });
}

#[test]
fn empty_workspace_offers_offline_tasks_at_minimum_size() {
    let mut desk = Desktop::new();
    desk.size = vec2(760., 560.);
    for name in [
        "Add interface…",
        "Open project…",
        "Load workspace…",
        "Try dashboard example",
        "Open snapshot",
        "MF4 viewer",
        "Open DBC tool…",
        "User manual",
    ] {
        assert!(Rect::from_min_size(Pos2::ZERO, desk.size).contains_rect(desk.locate(name)));
    }
    assert!(desk.app.engine.connected().is_none());
}

#[test]
fn interface_requires_stopping_the_vehicle_even_while_paused() {
    let mut desk = Desktop::new();
    let root = tempfile::tempdir().unwrap();
    desk.size = vec2(760., 560.);
    desk.app.open_example(&desk.ctx, root.path(), true).unwrap();
    desk.click("Interface");
    desk.locate("Demonstration running");
    desk.app.engine.display_paused = true;
    desk.locate("Demonstration paused");
    desk.click("Add interface…");
    assert!(desk.app.demonstration_active());
    assert!(!desk.app.interfaces.managing_bus());
    desk.click("Stop demonstration");
    desk.locate("Disconnected");
    assert!(!desk.app.demonstration_active());
    assert!(!desk.app.engine.display_paused);
    assert!(desk.app.engine.preview.is_empty());
    assert!(desk.app.engine.history.is_empty());
    assert!(desk.app.engine.rows.is_empty());
    assert!(desk.app.engine.last_rx.is_none());
    assert_eq!(desk.app.live.layout().additional_dashboards.len(), 2);
    desk.locate("Try dashboard example");
}

#[test]
fn pair_switch_keeps_per_bus_display_and_single_bus_default() {
    let mut desk = Desktop::new();
    assert!(desk.app.other.is_none());
    desk.click("Enable two buses");
    desk.app.trace.filter = "111".into();
    desk.click("Bus 2 · offline · 0 RX · 0 lost · —");
    assert_eq!(desk.app.engine.slot, Some(2));
    assert!(desk.app.trace.filter.is_empty());
    desk.click("Bus 1 · offline · 0 RX · 0 lost · —");
    assert_eq!(desk.app.trace.filter, "111");
    desk.click("Single bus");
    assert!(desk.app.engine.slot.is_none() && desk.app.other.is_none());
}

struct Desktop {
    app: App,
    ctx: Context,
    size: egui::Vec2,
}
impl Desktop {
    fn new() -> Self {
        let ctx = Context::default();
        let app = App::new(&ctx).unwrap();
        let mut desktop = Self {
            app,
            ctx,
            size: vec2(1120., 740.),
        };
        desktop.frame(vec![]);
        desktop
    }
    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.draw(RawInput {
            events,
            ..Default::default()
        })
    }
    fn draw(&mut self, input: RawInput) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            ..input
        };
        self.ctx.run(input, |ctx| {
            self.app.tx.tick(&mut self.app.engine);
            self.app.live.update(&mut self.app.engine);
            self.app.panels(ctx);
            self.app.dialogs(ctx);
        })
    }
    fn locate(&mut self, label: &str) -> Rect {
        let output = self.frame(vec![]);
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("No visible label {label:?}"))
    }
    fn press(&mut self, label: &str, button: PointerButton) {
        let pos = self.locate(label).center();
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        self.frame(vec![]);
    }
    fn click(&mut self, label: &str) {
        self.press(label, PointerButton::Primary);
    }
    fn open_menu(&mut self) {
        let pos = self
            .ctx
            .read_response(egui::Id::new("main-menu"))
            .unwrap()
            .rect
            .center();
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(pointer_input(pos, pressed));
        }
        self.frame(vec![]);
    }
    fn decoded(&mut self) {
        let engine = &mut self.app.engine;
        engine.load_dbc(Some("tests/transmit.dbc".into())).unwrap();
        let mut frame = CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
        frame.set_timestamp(Some(1_000_000));
        engine.rows.push(Sample {
            frame: frame.clone(),
            hz: 100.,
        });
        engine
            .history
            .push_back(std::sync::Arc::new(crate::history::Entry {
                number: 1,
                bus: "can0".into(),
                frame,
                changed: 0,
            }));
        engine.received = 1;
    }
}

#[test]
fn external_server_prompt_opens_recommended_release_only_on_confirmation() {
    use crate::system_tools::compat;

    for (choice, open) in [("Later", false), ("Open compatible release", true)] {
        let mut desktop = Desktop::new();
        desktop.ctx.set_embed_viewports(false);
        desktop.app.tools_prompt = Some(compat::invalid_override());
        let root = desktop.frame(vec![]);
        let id = egui::ViewportId::from_hash_of("install-can-tools");
        let draw = |events| child_frame(&desktop.ctx, &root, id, events, false);
        let button = button_pos(&draw(vec![]), choice);
        draw(pointer_input(button, true));
        draw(pointer_input(button, false));
        let output = desktop.frame(vec![]);
        assert!(desktop.app.tools_prompt.is_none());
        let urls: Vec<_> = output
            .platform_output
            .commands
            .iter()
            .filter_map(|cmd| {
                if let egui::OutputCommand::OpenUrl(link) = cmd {
                    Some(link.url.as_str())
                } else {
                    None
                }
            })
            .collect();
        if open {
            assert_eq!(
                urls,
                [
                    "https://github.com/cyborg-dynamics-engineering/cyder-can-utils/releases/tag/v0.2.4"
                ]
            );
        } else {
            assert!(urls.is_empty());
        }
    }
}

#[test]
fn install_dialog_draws_a_clickable_arrow_beside_the_command() {
    use crate::system_tools::{APT_INSTALL_COMMAND, InstallPrompt};
    let ctx = Context::default();
    theme(&ctx);
    ctx.set_embed_viewports(false);
    ctx.style_mut(|style| {
        style.interaction.tooltip_delay = 0.;
        style.interaction.show_tooltips_only_when_still = false;
    });
    let mut dialog = Confirm::default();
    let root = ctx.run(RawInput::default(), |ctx| {
        assert_eq!(
            install::show(ctx, &mut dialog, &InstallPrompt::LinuxApt),
            None
        );
    });
    let id = egui::ViewportId::from_hash_of("install-can-tools");
    let draw = |events| child_frame(&ctx, &root, id, events, false);
    let frame = draw(vec![]);
    let command = button_pos(&frame, APT_INSTALL_COMMAND);
    let arrow = frame
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Rect(rect) if rect.fill == ACCENT => Some(rect.rect),
            _ => None,
        })
        .expect("terminal button");
    assert!(arrow.left() > command.x && arrow.y_range().contains(command.y));
    assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
        Shape::Path(path) if path.points.len() == 3 && path.points.iter().all(|p| arrow.contains(*p))
    )));
    draw(vec![Event::PointerMoved(arrow.center())]);
    button_pos(&draw(vec![]), "Open in terminal");
    draw(pointer_input(arrow.center(), true));
    draw(pointer_input(arrow.center(), false));
    assert_eq!(
        install::show(&ctx, &mut dialog, &InstallPrompt::LinuxApt),
        Some(true)
    );
}

#[test]
fn compact_header_keeps_status_and_actions_visible_and_opens_dbc_settings() {
    let mut d = Desktop::new();
    d.size = vec2(760., 560.);
    d.frame(vec![]);
    let menu = d
        .ctx
        .read_response(egui::Id::new("main-menu"))
        .unwrap()
        .rect;
    let mut previous = menu;
    for label in [
        "Disconnected",
        "Report an issue",
        "?",
        crate::updates::VERSION,
    ] {
        let rect = d.locate(label);
        assert!(rect.left() > previous.right() && rect.bottom() <= 36.);
        previous = rect;
    }
    let report = press("Report an issue", |events| d.frame(events));
    assert!(report.platform_output.commands.iter().any(|cmd| matches!(
        cmd, egui::OutputCommand::OpenUrl(link)
            if link.url == "https://github.com/cyborg-dynamics-engineering/cyder-vis/issues/new"
    )));
    d.open_menu();
    d.locate("Load DBC file…");
    d.locate("Check for updates…");
    d.click("DBC settings");
    assert!(d.app.tab == Tab::Dbc);
    d.locate("Live decoding");
}

#[test]
fn mf4_viewer_opens_from_the_menu_without_switching_tabs() {
    let mut d = Desktop::new();
    d.ctx.set_embed_viewports(false);
    d.click("Dashboard");
    let has_viewer_button = |frame: &FullOutput| {
        frame
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "MF4 viewer"))
    };
    assert!(!has_viewer_button(&d.frame(vec![])));
    d.open_menu();
    d.click("MF4 viewer");
    let root = d.frame(vec![]);
    assert!(d.app.tab == Tab::Dashboard);
    assert!(!has_viewer_button(&root));
    let viewer = egui::ViewportId::from_hash_of("mf4-viewer");
    button_pos(
        &child_frame(&d.ctx, &root, viewer, vec![], false),
        "Open MF4…",
    );
}

#[test]
fn about_and_updates_open_as_separate_windows_from_the_title_bar() {
    let mut d = Desktop::new();
    d.ctx.set_embed_viewports(false);
    d.click("?");
    let root = d.frame(vec![]);
    let about = egui::ViewportId::from_hash_of("about-cydervis");
    press("Fonts", |events| {
        child_frame(&d.ctx, &root, about, events, false)
    });
    let fonts = child_frame(&d.ctx, &root, about, vec![], false);
    button_pos(&fonts, "Ubuntu Light");
    d.click(crate::updates::VERSION);
    let root = d.frame(vec![]);
    let updates = egui::ViewportId::from_hash_of("software-updates");
    let window = child_frame(&d.ctx, &root, updates, vec![], false);
    button_pos(&window, "Check now");
    child_frame(&d.ctx, &root, updates, vec![], true);
    let root = d.frame(vec![]);
    assert!(!root.viewport_output.contains_key(&updates));
    assert!(root.viewport_output.contains_key(&about));
}

#[test]
fn stale_receive_rate_is_replaced_by_status_and_timing_shows_the_outage() {
    use crate::timing::{Rule, Timing};
    let mut d = Desktop::new();
    d.decoded();
    let engine = &mut d.app.engine;
    let mut timing = Timing::default();
    timing.connect("bench", &engine.parser, 0);
    let frame = &engine.rows[0].frame;
    timing
        .configure(
            crate::engine::Id::of(frame),
            Some(Some(Rule {
                period_ms: 10,
                timeout_ms: 30,
                grace_ms: 50,
            })),
            0,
        )
        .unwrap();
    timing.receive(frame, 10_000);
    timing.advance(40_001);
    engine.timing = timing.view;
    d.click("Receive");
    d.locate("Missing");
    d.click("Timing (1)");
    d.locate("Arrivals");
    d.locate("Missing");
    d.locate("30.00");
}

#[test]
fn recording_scope_is_explicit_and_pause_does_not_change_it() {
    let mut d = Desktop::new();
    d.click("Trace");
    d.locate("Record all");
    assert_eq!(d.app.engine.recording_scope, Scope::All);
    d.click("Follow filters");
    assert_eq!(d.app.engine.recording_scope, Scope::FollowFilters);
    d.click("Pause view");
    d.click("Receive");
    d.locate("View paused");
    assert!(d.app.engine.display_paused);
    d.click("Resume view");
    assert!(!d.app.engine.display_paused);
    assert_eq!(d.app.engine.recording_scope, Scope::FollowFilters);
}

#[test]
fn stop_all_and_cyclic_count_are_visible_on_every_tab_at_minimum_width() {
    let mut d = Desktop::new();
    d.size = vec2(760., 560.);
    for tab in [
        "Interface",
        "Dashboard",
        "Receive",
        "Timing",
        "Transmit",
        "DBC",
        "Trace",
    ] {
        d.click(tab);
        let trace = d.locate("Trace");
        let count = d.locate("0 cyclic");
        let stop = d.locate("Stop All TX");
        assert!(trace.right() < count.left() && count.right() < stop.left());
        assert!(stop.right() < d.size.x && stop.y_range().intersects(trace.y_range()));
    }
}

#[test]
fn tool_tabs_follow_the_default_order_and_touch_the_divider() {
    let mut d = Desktop::new();
    let pos = d.locate("Dashboard").center();
    for events in [
        vec![],
        vec![Event::PointerMoved(pos)],
        pointer_input(pos, true),
    ] {
        let frame = d.frame(events);
        let mut previous_x = f32::NEG_INFINITY;
        for name in [
            "Interface",
            "Dashboard",
            "Receive",
            "Timing",
            "Transmit",
            "DBC",
            "Trace",
        ] {
            let center = button_pos(&frame, name);
            assert!(center.x > previous_x, "{name} is out of order");
            previous_x = center.x;
            let tab = frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Rect(r) if r.rect.contains(center) && r.rect.width() == 94. => Some(r),
                    _ => None,
                })
                .unwrap();
            assert_eq!((tab.corner_radius.sw, tab.corner_radius.se), (0, 0));
            assert!(tab.corner_radius.nw > 0 && tab.corner_radius.ne > 0);
            assert!(frame.shapes.iter().any(|shape| matches!(
                shape.shape, Shape::LineSegment { points: [a, b], .. }
                    if a.y == tab.rect.bottom() && b.y == a.y && a.x <= center.x && b.x >= center.x
            )));
        }
    }
}

#[test]
fn multiplex_receive_and_trace_switch_branches_and_retain_the_payload() {
    let mut d = Desktop::new();
    d.size.x = 1600.;
    d.click("Receive");
    d.app
        .engine
        .load_dbc(Some("tests/multiplex.dbc".into()))
        .unwrap();
    for (mode, value, active, hidden) in [(0, 42, "A", "B"), (1, 99, "B", "A")] {
        let engine = &mut d.app.engine;
        let frame = CanFrame::new(0x123, &[mode, value, 7, 0, 0, 0, 0, 0]).unwrap();
        engine.rows = vec![Sample {
            frame: frame.clone(),
            hz: 1.,
        }];
        engine.received += 1;
        let details = trace::decoded(&frame, &engine.parser);
        assert!(details.contains(&format!("{active} → {value}")));
        assert!(!details.contains(&format!("{hidden} →")));
        d.locate(active);
        d.locate("Mode");
        d.locate("Common");
        d.locate(&format!("0x{value:02X}"));
        assert!(
            !d.frame(vec![])
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == hidden))
        );
    }
    d.app
        .engine
        .load_dbc(Some("tests/multiplex-extended.dbc".into()))
        .unwrap();
    d.app.engine.rows.push(Sample {
        frame: CanFrame::new(0x123, &[1, 99, 0, 0, 0, 0, 0, 0]).unwrap(),
        hz: 1.,
    });
    d.locate("Unsupported multiplex layout. Showing raw data.");
    d.locate("0x63");
}

#[test]
fn live_table_toggles_a_signal_and_clears_just_that_id() {
    let mut d = Desktop::new();
    d.decoded();
    d.click("Receive");
    d.click("alpha");
    d.click("Dashboard");
    d.locate("alpha");
    d.click("Receive");
    d.click("alpha");
    d.click("Dashboard");
    d.locate("Build your dashboard");
    d.click("Receive");
    d.press("0x00010302", PointerButton::Secondary);
    d.click("Clear 0x00010302");
    assert!(d.app.engine.rows.is_empty());
    assert_eq!(d.app.engine.history.len(), 1);
}

#[test]
fn table_virtualizes_rows_and_keeps_the_tool_panel_stable() {
    let mut d = Desktop::new();
    d.size = vec2(760., 560.);
    d.click("Receive");
    for id in 0..200 {
        d.app.engine.rows.push(Sample {
            frame: CanFrame::new(id, &[0xff; 8]).unwrap(),
            hz: 20.,
        });
    }
    let output = d.frame(vec![]);
    let ids=output.shapes.iter().filter(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text().starts_with("0x0") && t.galley.text().len()==5)).count();
    assert!((1..20).contains(&ids), "{ids} IDs drawn");
    let tabs = d.locate("Dashboard");
    d.click("DBC");
    d.locate("Open DBC tool…");
    d.click("Trace");
    d.locate("Start recording");
    d.click("Transmit");
    d.locate("Float32 calculator");
    d.click("Dashboard");
    assert!((d.locate("Dashboard").top() - tabs.top()).abs() < 2.);
    d.click("Receive");
    d.press("Time (s)", PointerButton::Secondary);
    d.click("Period (ms)");
    d.locate("Period (ms)");
    assert_eq!(d.app.engine.rows.len(), 200);
}

#[test]
fn table_headers_use_the_receive_font_and_fit_on_one_line() {
    let mut d = Desktop::new();
    d.size = vec2(760., 560.);
    d.decoded();
    d.click("Receive");
    d.frame(vec![]);
    let frame = d.frame(vec![]);
    let heading = |name: &str| {
        frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == name => Some(t),
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing table heading {name:?}"))
    };
    let receive = heading("Receive").galley.job.sections[0]
        .format
        .font_id
        .clone();
    for name in [
        "Time (s)",
        "Frequency (Hz)",
        "CAN ID",
        "Message",
        "Data / signals",
    ] {
        let text = &heading(name).galley;
        assert_eq!(text.job.sections[0].format.font_id, receive);
        assert_eq!(text.rows.len(), 1, "{name}");
        assert!(!text.elided, "{name}");
    }
    d.click("Interface");
    // Two-bus mode keeps the table open while both connections are idle.
    d.click("Enable two buses");
    let frame = d.frame(vec![]);
    for name in ["Bitrate", "Bus load", "Connection", "Actions"] {
        let text = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == name => Some(&t.galley),
                _ => None,
            })
            .unwrap();
        assert_eq!(text.job.sections[0].format.font_id, receive);
        assert_eq!(text.rows.len(), 1, "{name}");
        assert!(!text.elided, "{name}");
    }
}

#[test]
fn timeline_links_trace_and_plot_while_view_is_paused() {
    let mut d = Desktop::new();
    d.decoded();
    d.click("Receive");
    d.click("alpha");
    let mut frame = d.app.engine.rows[0].frame.clone();
    frame.trace_number = Some(1);
    d.app.engine.plot_frames.push_back(frame);
    d.click("Trace");
    d.click("Previous");
    d.click("Dashboard");
    d.click("Timeline");
    d.locate("Cursor 1.000000 s (app)");
    d.click("Pause view");
    assert!(d.app.engine.display_paused);
    d.click("Zoom +");
    d.click("Show frame #1");
    assert!(d.app.tab == Tab::Trace);
    d.locate("#1");
    d.click("Resume view");
    assert!(!d.app.engine.display_paused);
}

#[test]
fn trace_table_search_bookmark_eviction_pin_and_copy_through_egui() {
    let mut d = Desktop::new();
    d.size = vec2(1350., 920.);
    let mut history = crate::history::History::default();
    let push = |h: &mut crate::history::History, n: u64| {
        let mut f = CanFrame::new(
            if n.is_multiple_of(2) { 0x123 } else { 0x456 },
            &[0xaa, 0xbb, n as u8],
        )
        .unwrap();
        f.set_timestamp(Some(n * 1000));
        h.push("can7", f);
    };
    for n in 0..1000 {
        push(&mut history, n);
    }
    history.sync(&mut d.app.engine.history);
    d.click("Trace");
    let visible=d.frame(vec![]).shapes.iter().filter(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("µs")&&t.galley.text().contains("can7"))).count();
    assert!((1..40).contains(&visible), "{visible} visible rows");
    d.app.trace.table.id = "123".into();
    d.app.trace.table.data = "AA BB".into();
    d.click("Next");
    d.locate("#1");
    d.click("Pin frame");
    d.click("Bookmark");
    d.click("Next");
    d.locate("#3");
    push(&mut history, 1000);
    history.sync(&mut d.app.engine.history);
    d.locate("#3");
    d.click("Previous");
    d.locate("#1");
    d.click("Pause view");
    assert!(d.app.engine.display_paused);
    d.click("Resume view");
    d.locate("#1001");
    history.trim(5);
    history.sync(&mut d.app.engine.history);
    d.click("Bookmarks");
    d.click("Go to #1");
    d.locate("#1 expired or was removed by a filter or display reset.");
    let output = press("Copy pin", |events| d.frame(events));
    assert!(output.platform_output.commands.iter().any(|cmd|matches!(cmd,egui::OutputCommand::CopyText(text) if text.contains("can7") && text.contains("0000.000000") && text.contains("123   [3]  AA BB 00"))));
}

#[test]
fn live_message_filter_and_trace_controls() {
    let mut d = Desktop::new();
    d.decoded();
    d.click("Trace");
    assert!(
        d.frame(vec![]).shapes.iter().any(
            |s| matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("alpha → 0.001"))
        )
    );
    d.click("System epoch");
    assert!(d.app.engine.timeline.epoch == Epoch::System);
    d.app.trace.filter = "456:7FF".into();
    d.click("Apply filter");
    d.locate("No frames match the current trace.");
    assert_eq!(d.app.engine.rows.len(), 1);
    d.click("DBC");
    d.click("Filter…");
    d.click("Deselect all");
    d.click("Apply");
    let selection = d.app.engine.selection();
    assert!(selection.messages.unwrap().is_empty() && !selection.non_decoded);
    assert!(d.app.engine.rows.is_empty());
    d.click("Clear DBC");
    assert!(d.app.engine.parser.dbc().is_none());
}

#[test]
fn deferred_transmit_windows_accept_input_and_close_independently() {
    use egui::ViewportId;
    let mut d = Desktop::new();
    d.ctx.set_embed_viewports(false);
    d.decoded();
    d.click("Transmit");
    d.click("Float32 calculator");
    d.click("Add DBC message");
    let root = d.frame(vec![]);
    let calc = ViewportId::from_hash_of("float32");
    let choose = ViewportId::from_hash_of("tx-choose");
    for id in [calc, choose] {
        assert_eq!(root.viewport_output[&id].parent, ViewportId::ROOT);
    }
    // Paste on the first active frame while the parent is idle.
    let pasted = child_frame(
        &d.ctx,
        &root,
        calc,
        vec![Event::Paste("0.001".into())],
        false,
    );
    button_pos(&pasted, "6f 12 83 3a");
    press("00010302    SetComplementaryFilter", |events| {
        child_frame(&d.ctx, &root, choose, events, false)
    });
    let root = d.frame(vec![]);
    assert!(!root.viewport_output.contains_key(&choose));
    assert!(root.viewport_output.contains_key(&calc));
    d.locate("SetComplementaryFilter");
    d.click("Trace");
    let root = d.frame(vec![]);
    let closed = child_frame(&d.ctx, &root, calc, vec![], true);
    assert!(
        !closed.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Close)
    );
    assert!(!d.frame(vec![]).viewport_output.contains_key(&calc));
}

#[test]
fn dismissing_native_exit_confirmation_keeps_the_dirty_editor_open() {
    use egui::{ViewportEvent, ViewportId};
    let mut d = Desktop::new();
    d.ctx.set_embed_viewports(false);
    d.click("DBC");
    d.click("Open DBC tool…");
    let root = d.frame(vec![]);
    let editor = ViewportId::from_hash_of("dbc_editor");
    press("+ Message", |events| {
        child_frame(&d.ctx, &root, editor, events, false)
    });
    assert!(d.app.editor.is_dirty());
    assert!(d.app.restart_blocker().is_some());
    let mut close = RawInput::default();
    close
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .events
        .push(ViewportEvent::Close);
    let closing = d.draw(close.clone());
    assert!(
        closing.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    let prompt = ViewportId::from_hash_of("exit");
    child_frame(&d.ctx, &closing, prompt, vec![], true);
    let kept = d.frame(vec![]);
    assert!(!kept.viewport_output.contains_key(&prompt));
    assert!(kept.viewport_output.contains_key(&editor));
    assert!(d.app.editor.is_dirty() && !d.app.exiting);
    let closing = d.draw(close);
    press("Discard and exit", |events| {
        child_frame(&d.ctx, &closing, prompt, events, false)
    });
    let discarded = d.frame(vec![]);
    assert!(
        discarded.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Close)
    );
}

impl Desktop {
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(pointer_input(from, true));
        self.frame(vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(pointer_input(to, false));
        self.frame(vec![]);
    }
    fn widgets(&self) -> serde_json::Value {
        serde_json::to_value(self.app.live.layout()).unwrap()["dashboard"]["widgets"].clone()
    }
    fn choose_signal(&mut self, signal: &str) {
        self.frame(vec![]);
        let frame = self.frame(vec![]);
        let label = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains(signal) => Some(t.galley.text()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("No picker signal {signal}"));
        self.click(label);
        self.frame(vec![]);
    }
}

#[test]
fn dragging_tabs_creates_one_split_moves_between_groups_and_merges() {
    let mut d = Desktop::new();
    d.click("Receive");
    let origin = d.locate("Receive").center();
    let to = egui::pos2(310., 540.);
    let dashboard = d.locate("Dashboard").center();
    d.drag(dashboard, to);
    assert!(d.app.visible(Tab::Receive) && d.app.visible(Tab::Dashboard));
    let lower = d.locate("Dashboard").center();
    assert!(lower.y > origin.y + 120.);
    let trace = d.locate("Trace").center();
    d.drag(trace, lower);
    assert_eq!(
        d.app.project.split.as_ref().unwrap().tabs,
        [Tab::Dashboard, Tab::Trace]
    );
    assert!(d.app.visible(Tab::Trace) && d.app.visible(Tab::Receive));
    let old = d.app.project.panel;
    let divider = egui::pos2(510., d.size.y - old - 4.);
    d.drag(divider, divider + vec2(0., 48.));
    assert!((d.app.project.panel - (old - 48.)).abs() < 1.);
    let dashboard = d.locate("Dashboard").center();
    d.drag(dashboard, origin);
    assert!(d.app.visible(Tab::Dashboard) && d.app.visible(Tab::Trace));
    let trace = d.locate("Trace").center();
    d.drag(trace, origin);
    assert!(d.app.project.split.is_none() && d.app.visible(Tab::Trace));
    d.press("Timing", PointerButton::Secondary);
    d.click("Split below");
    d.locate("Arrivals");
    d.click("Merge tabs");
    assert!(d.app.project.split.is_none());
}

#[test]
fn dashboard_drag_resize_and_edit_text_on_a_snapped_sheet() {
    let mut d = Desktop::new();
    d.click("Dashboard");
    d.click("+ Text");
    d.frame(vec![]);
    d.click("Done");
    let edit = d.locate("Text").center();
    d.drag(edit, edit + vec2(87., 53.));
    let widgets = d.widgets();
    assert_eq!(widgets[0]["position"], serde_json::json!([96.0, 64.0]));
    let sheet = d.frame(vec![]);
    let top = sheet
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "Text" => Some(t.pos - vec2(6., 5.)),
            _ => None,
        })
        .unwrap();
    let corner = top + vec2(314., 58.);
    d.drag(corner, corner + vec2(62., 41.));
    assert_eq!(d.widgets()[0]["size"], serde_json::json!([384.0, 112.0]));
    d.click("Snap");
    let edit = d.locate("Text").center();
    d.drag(edit, edit + vec2(43., 23.));
    assert_eq!(d.widgets()[0]["position"], serde_json::json!([139.0, 87.0]));
    d.press("Text", PointerButton::Secondary);
    d.frame(vec![]);
    d.click("Remove");
    assert!(d.widgets().as_array().unwrap().is_empty());
}

#[test]
fn chart_editor_combines_and_stacks_signals_and_controls_only_one_chart() {
    let mut d = Desktop::new();
    d.size = vec2(1440., 920.);
    d.decoded();
    d.click("Dashboard");
    d.click("+ Add widget");
    d.choose_signal("SetComplementaryFilter.alpha");
    d.locate("Pause");
    d.click("Edit");
    d.frame(vec![]);
    d.click("+ Overlay");
    d.choose_signal("SetComplementaryFilter.odr");
    d.click("+ Stacked row");
    d.choose_signal("SetComplementaryFilter.output_type");
    d.click("Duplicate");
    d.click("Done");
    let widgets = d.widgets();
    let first = &widgets[0];
    assert_eq!(first["rows"][0]["lines"].as_array().unwrap().len(), 2);
    assert_eq!(first["rows"][1]["lines"].as_array().unwrap().len(), 1);
    assert_eq!(d.app.live.layout().plots.len(), 3);
    d.click("+");
    let start = d.locate("Pause").center() + vec2(-215., 88.);
    d.drag(start, start + vec2(47., 0.));
    d.locate("Latest");
    d.click("Latest");
    d.click("Pause");
    d.locate("Resume");
    d.locate("Pause");
    assert!(!d.app.engine.display_paused);
    let widgets = d.widgets();
    assert_eq!(widgets[0]["span_us"], 5_000_000);
    assert_eq!(widgets[1]["span_us"], 10_000_000);
    d.click("Fit");
    assert_eq!(d.widgets()[0]["span_us"], 30_000_000);
    d.click("Resume");
    d.click("Edit");
    d.frame(vec![]);
    d.click("Remove");
    assert_eq!(d.widgets().as_array().unwrap().len(), 1);
    assert_eq!(d.app.live.layout().plots.len(), 3);
}

#[test]
fn dashboard_drawer_manages_independent_sheets_and_restores_active_sheet() {
    let mut d = Desktop::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("views.cyderworkspace");
    d.click("Dashboard");
    d.click("+ Text");
    d.frame(vec![]);
    d.click("Done");
    let original = d.widgets();
    d.click("Dashboard 1");
    d.click("+ New dashboard");
    d.click("Save");
    assert_eq!(d.app.live.layout().active_dashboard, 1);
    d.click("Dashboard 2");
    d.click("Dashboard 1");
    d.click("Dashboard 1");
    d.click("Duplicate");
    d.click("Save");
    let layout = serde_json::to_value(d.app.live.layout()).unwrap();
    assert_eq!(layout["active_dashboard"], 2);
    assert_eq!(
        layout["additional_dashboards"][0]["widgets"],
        serde_json::json!([])
    );
    assert_eq!(layout["additional_dashboards"][1]["widgets"], original);
    d.app.export_workspace(&d.ctx, &path).unwrap();
    d.click("Dashboard 3");
    d.click("Delete");
    d.click("Delete");
    assert_eq!(d.app.live.layout().additional_dashboards.len(), 1);
    d.app.load_workspace(&d.ctx, &path, dir.path()).unwrap();
    assert_eq!(serde_json::to_value(d.app.live.layout()).unwrap(), layout);
}

#[test]
fn saved_filters_share_order_and_deletion_but_keep_view_selections() {
    let mut d = Desktop::new();
    let dir = tempfile::tempdir().unwrap();
    d.app.open_example(&d.ctx, dir.path(), false).unwrap();
    d.click("Trace");
    for (label, id) in [("Angles", "00080302"), ("Acceleration", "00080202")] {
        d.app.trace.filter = id.into();
        d.click("Save filter");
        d.frame(vec![]);
        d.click("e.g. Motor speed");
        d.frame(vec![Event::Text(label.into())]);
        d.click("Save");
        d.frame(vec![]);
        d.click(label);
        d.click("Done");
    }
    assert_eq!(d.app.trace.applied, "00080302 | 00080202");
    assert_eq!(d.app.engine.history.len(), 1202);
    d.click("Receive");
    d.click("Saved filters");
    d.frame(vec![]);
    d.click("Angles");
    assert_eq!(d.app.trace.filters.library.receive, "00080302");
    assert_eq!(d.app.engine.history.len(), 1202);
    assert_eq!(d.app.engine.rows.len(), 3);
    let first = d.locate("Angles").center();
    let last = d.locate("Acceleration").center();
    let x = d.locate("Deselect all").left() - 90.;
    d.drag(egui::pos2(x, first.y), egui::pos2(x, last.y));
    assert!(d.locate("Angles").top() > d.locate("Acceleration").top());
    d.click("Done");
    d.locate("1 of 3 IDs");
    let path = dir.path().join("signals.cyderworkspace");
    d.app.export_workspace(&d.ctx, &path).unwrap();
    d.app.load_workspace(&d.ctx, &path, dir.path()).unwrap();
    assert_eq!(d.app.trace.applied, "00080202 | 00080302");
    assert_eq!(d.app.trace.filters.library.receive, "00080302");
    d.click("Saved filters");
    d.frame(vec![]);
    d.click("X");
    assert_eq!(d.app.trace.applied, "00080302");
    d.click("Deselect all");
    assert!(d.app.engine.receive_filter.is_none());
    assert_eq!(d.app.trace.applied, "00080302");
}
