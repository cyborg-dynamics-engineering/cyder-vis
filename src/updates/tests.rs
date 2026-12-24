use super::*;
use crate::popup::testing::{button_pos, child_frame, press};
use egui::{Event, FullOutput, RawInput, Shape};

fn desktop() -> (Context, Updates) {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    (ctx, Updates::default())
}

fn root(ctx: &Context, updates: &Updates, blocker: Option<&'static str>) -> FullOutput {
    ctx.run(RawInput::default(), |ctx| {
        assert!(updates.show(ctx, blocker).is_none());
    })
}

fn child(ctx: &Context, root: &FullOutput, input: Vec<Event>) -> FullOutput {
    child_frame(ctx, root, WINDOW.id(), input, false)
}

fn visible(output: &FullOutput, label: &str) -> bool {
    output
        .shapes
        .iter()
        .any(|s| matches!(&s.shape, Shape::Text(text) if text.galley.text() == label))
}

#[test]
fn background_checks_stay_quiet_and_schedule_a_retry_or_the_next_day() {
    let (ctx, updates) = desktop();
    for (result, delay) in [
        (Err("Offline".to_owned()), RETRY),
        (Ok(Outcome::Checked(Some(release::example()))), DAY),
    ] {
        let (send, recv) = mpsc::channel();
        updates.0.lock().job = Some(recv);
        updates.tick(&ctx);
        assert!(updates.0.lock().job.is_some());
        send.send(result).unwrap();
        let before = Instant::now();
        updates.tick(&ctx);
        let state = updates.0.lock();
        assert!(!state.open && state.job.is_none());
        let scheduled = state.next_check.unwrap();
        assert!((before + delay..=Instant::now() + delay).contains(&scheduled));
        assert_eq!(state.available_update().is_some(), delay == DAY);
    }

    // A worker which exits without a reply must not hang the updater.
    let (send, recv) = mpsc::channel();
    updates.0.lock().job = Some(recv);
    drop(send);
    updates.tick(&ctx);
    let state = updates.0.lock();
    assert!(state.error.is_some() && state.job.is_none());
    assert!(state.next_check.unwrap() <= Instant::now() + RETRY);
}

#[test]
fn manual_only_builds_do_not_poll_at_startup_and_show_offline_notes() {
    let (ctx, updates) = desktop();
    {
        let mut state = updates.0.lock();
        state.next_check = Some(Instant::now());
        assert!(state.preferences.automatic && state.target.is_none());
    }
    updates.tick(&ctx);
    assert!(updates.0.lock().job.is_none());

    // Simulate opening the window during a manual check without contacting GitHub.
    let (send, recv) = mpsc::channel();
    updates.0.lock().job = Some(recv);
    updates.open(&ctx, true);
    let parent = root(&ctx, &updates, None);
    assert!(visible(
        &child(&ctx, &parent, vec![]),
        "Checking for updates…"
    ));
    send.send(Err("Offline".into())).unwrap();
    let output = child(&ctx, &parent, vec![]);
    assert!(visible(&output, "Offline"));
    assert!(visible(&output, "Check now"));
    assert!(!visible(&output, "Check for updates automatically"));
    assert!(!visible(&output, "CyderVis is up to date."));
    assert!(!visible(&output, "No newer stable release is available."));
    assert!(visible(&output, &format!("Release notes   {VERSION}")));
    let notes = bundled_notes();
    assert!(!notes.is_empty() && !notes.contains("\n## "));
    let first = notes.lines().next().unwrap().trim_start_matches("- ");
    assert!(visible(&output, first));
    let (send, recv) = mpsc::channel();
    {
        let mut state = updates.0.lock();
        state.error = None;
        state.job = Some(recv);
    }
    send.send(Ok(Outcome::Checked(None))).unwrap();
    let output = child(&ctx, &parent, vec![]);
    assert!(visible(&output, "No newer stable release is available."));
    assert!(visible(&output, first));
    child_frame(&ctx, &parent, WINDOW.id(), vec![], true);
    assert!(!updates.0.lock().open);
}

#[test]
fn portable_checks_can_be_disabled_and_preferences_survive_reopening() {
    let (ctx, updates) = desktop();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile/updates.json");
    let app = dir.path().join("cydervis");
    fs::write(&app, b"test executable").unwrap();
    {
        let mut state = updates.0.lock();
        state.target = Some(Target::at(app, [7; 32]).unwrap());
        state.settings = Some(path.clone());
        state.release = Some(release::example());
        state.next_check = Some(Instant::now());
    }
    updates.open(&ctx, false);
    let parent = root(&ctx, &updates, None);
    let draw = |events| child(&ctx, &parent, events);
    assert!(visible(&draw(vec![]), "Update now"));
    press("Check for updates automatically", draw);
    assert!(!updates.0.lock().preferences.automatic);
    updates.tick(&ctx);
    assert!(updates.0.lock().job.is_none());
    press("Skip this version", draw);
    let read = || serde_json::from_slice::<Preferences>(&fs::read(&path).unwrap()).unwrap();
    let prefs = read();
    assert!(!prefs.automatic && prefs.hidden("1.10.0", now()));
    assert!(!prefs.hidden("1.11.0", now()));
    assert!(!updates.0.lock().open);
    assert!(updates.0.lock().available_update().is_none());

    // Opening a skipped release manually still shows the notes and actions.
    updates.open(&ctx, false);
    let parent = root(&ctx, &updates, None);
    let draw = |events| child(&ctx, &parent, events);
    assert!(visible(&draw(vec![]), "Updated CAN tools"));
    let start = now();
    press("Remind me later", draw);
    let prefs = read();
    assert!(prefs.skipped.is_none() && !prefs.automatic);
    assert!(prefs.hidden("1.10.0", start + 3 * DAY.as_secs() - 1));
    assert!(!prefs.hidden("1.10.0", now() + 3 * DAY.as_secs()));
    assert!(!prefs.hidden("1.11.0", start));
}

#[test]
fn available_update_highlights_the_running_version_without_moving_it() {
    let (ctx, updates) = desktop();
    let draw = |events| {
        ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| updates.version_button(ui));
            },
        )
    };
    let highlighted = |output: &FullOutput| {
        let pos = button_pos(output, VERSION);
        let color = ctx.style().visuals.selection.bg_fill;
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::Rect(r) if r.rect.contains(pos) && r.fill == color)
        })
    };
    let before = draw(vec![]);
    assert!(!highlighted(&before));
    updates.0.lock().release = Some(release::example());
    let after = draw(vec![]);
    assert!(highlighted(&after));
    assert_eq!(button_pos(&before, VERSION), button_pos(&after, VERSION));
    press(VERSION, draw);
    let parent = root(&ctx, &updates, None);
    let window = child(&ctx, &parent, vec![]);
    assert!(visible(&window, "CyderVis v1.10.0 is available"));
    assert!(!visible(&window, "Update now"));
    assert!(visible(&window, "View release on GitHub"));
}

#[test]
fn restart_is_rechecked_by_the_main_window_and_never_queued_while_blocked() {
    let (ctx, updates) = desktop();
    let app = PathBuf::from("cydervis");
    updates.0.lock().installed = Some(app.clone());
    updates.open(&ctx, false);
    let blocked = Some("Disconnect from CAN before restarting.");
    let parent = root(&ctx, &updates, blocked);
    let output = child(&ctx, &parent, vec![]);
    assert!(visible(&output, "Update installed"));
    assert!(!visible(&output, "Restart now"));

    let parent = root(&ctx, &updates, None);
    press("Restart now", |events| child(&ctx, &parent, events));
    assert!(updates.0.lock().restart);
    // A connection might have opened after the deferred window drew.
    root(&ctx, &updates, blocked);
    let parent = root(&ctx, &updates, None);
    press("Restart now", |events| child(&ctx, &parent, events));
    let mut request = None;
    let _ = ctx.run(RawInput::default(), |ctx| request = updates.show(ctx, None));
    assert_eq!(request, Some(app));
    root(&ctx, &updates, None);
}
