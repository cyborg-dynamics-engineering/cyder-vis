use super::*;

fn attach(engine: &mut Engine, name: &str) -> mpsc::UnboundedReceiver<Command> {
    let (commands, observer) = mpsc::unbounded_channel();
    let (stops, mut stop) = mpsc::unbounded_channel::<oneshot::Sender<()>>();
    engine.interface = name.into();
    engine.generation += 1;
    engine.connection = Some(Connection {
        commands,
        stops,
        stopping: None,
        task: engine.runtime.spawn(async move {
            while let Some(ack) = stop.recv().await {
                let _ = ack.send(());
            }
            Ok(())
        }),
    });
    if let Some(tap) = &mut engine.capture.lock().unwrap().tap {
        tap.reconnect();
    }
    observer
}
#[test]
fn fd_arm_is_bound_to_the_adapter_stop_epoch_and_verified_rates() {
    use crate::fd::Rates;
    let rates = Rates {
        nominal: 500_000,
        data: 2_000_000,
    };
    let mut e = Engine::new().unwrap();
    let other = e.dual_engine().unwrap();
    let mut observer = attach(&mut e, "fd0");
    let mut frame = CanFrame::fd(0x123, true, 1, &[7; 64]).unwrap();
    frame.rates = Some(rates);
    let token = (e.generation, e.tx_epoch);
    assert!(e.send_fd(token, frame.clone()).is_err());
    e.permit_tx(&other).unwrap();
    assert!(e.send_fd(token, frame.clone()).is_err());
    e.fd = Some(rates);
    assert!(e.send(Command::SendFd(frame.clone())).is_err());
    for bad in [
        Rates {
            nominal: 250_000,
            ..rates
        },
        Rates {
            data: 4_000_000,
            ..rates
        },
    ] {
        let mut invalid = frame.clone();
        invalid.rates = Some(bad);
        assert!(e.send_fd(token, invalid).is_err());
    }
    let mut esi = frame.clone();
    esi.fd_flags = Some(3);
    assert!(e.send_fd(token, esi).is_err() && observer.try_recv().is_err());
    e.send_fd(token, frame.clone()).unwrap();
    assert!(matches!(observer.try_recv(),Ok(Command::SendFd(f)) if f==frame));
    e.stop_all_tx();
    assert!(e.send_fd(token, frame.clone()).is_err());
    e.disconnect();
    let mut next = attach(&mut e, "fd0");
    e.permit_tx(&other).unwrap();
    e.fd = Some(rates);
    assert!(e.send_fd(token, frame).is_err() && next.try_recv().is_err());
}

fn feed(e: &Engine, c: &mut Clock, source: u64, arrival: u64, ext: bool, v: u8) {
    let bytes = [0, v, 1, 2, 3, 4, 5, 6];
    let mut f = if ext {
        CanFrame::new_eff(291, &bytes)
    } else {
        CanFrame::new(291, &bytes)
    }
    .unwrap();
    f.set_timestamp(Some(source));
    f.meta = Metadata {
        event: Kind::Rx,
        source: Source::Hardware,
        change: Change::Stable,
    };
    c.application(&mut f, arrival);
    e.capture
        .lock()
        .unwrap()
        .receive_at(e.interface(), arrival, f);
}

#[test]
fn joined_recording_preserves_collisions_drift_and_reconnect() {
    let mut a = Engine::new().unwrap();
    a.load_dbc(Some("tests/timeline.dbc".into())).unwrap();
    let mut b = a.dual_engine().unwrap();
    b.load_dbc(Some("tests/multiplex.dbc".into())).unwrap();
    let mut left = attach(&mut a, "can0");
    let mut right = attach(&mut b, "can1");
    let d = tempfile::tempdir().unwrap();
    let path = b.start_pair(&a, d.path()).unwrap();
    let (mut ca, mut cb) = (Clock::default(), Clock::default());
    for n in 0..3 {
        feed(&b, &mut cb, 78_000 + n * 101, 1_000 + n * 100, n == 1, 42);
        feed(&a, &mut ca, 6_000_000 + n * 100, 1_000 + n * 100, n == 1, 7);
    }
    a.capture.lock().unwrap().update_health(Metrics {
        local_drops: Some(1),
        rx_errors: Some(2),
        ..Default::default()
    });
    a.tick();
    b.tick();
    assert_eq!(
        (a.received, b.received, a.rows.len(), b.rows.len()),
        (3, 3, 2, 2)
    );
    assert_eq!((a.health.lost(), b.health.lost()), (1, 0));
    assert_eq!((a.residual_us, b.residual_us), (Some(0), Some(2)));
    assert!(
        a.history.iter().all(|r| r.bus.as_ref() == "can0")
            && b.history.iter().all(|r| r.bus.as_ref() == "can1")
    );
    a.select_messages(Selection {
        messages: Some(["Power".into()].into()),
        non_decoded: false,
    })
    .unwrap();
    assert_eq!((a.rows.len(), b.rows.len()), (1, 2));
    assert!(left.try_recv().is_err() && right.try_recv().is_err());
    a.disconnect();
    assert!(a.connect("wrong").is_err());
    feed(&b, &mut cb, 78_303, 1_300, false, 43);
    b.tick();
    assert_eq!(b.received, 4);
    let _left = attach(&mut a, "can0");
    feed(&a, &mut Clock::default(), 1, 1_400, false, 9);
    a.stop_pair(&b).unwrap();
    let info = incident::Info::read(&path).unwrap();
    assert!(info.complete && info.markers[0].reason.contains("uncalibrated"));
    assert_eq!((info.frames, info.gaps.len()), (8, 3));
    let cancel = AtomicBool::new(false);
    let mut file = reader::Capture::open(&path, &cancel).unwrap();
    let parser = CanParser::paired(&a.parser, &b.parser);
    for (group, bus, name, signal) in [(0, 2, "can1", "Mux.A"), (1, 1, "can0", "Power.Voltage")] {
        let row = file.row(group, 0, &parser).unwrap();
        assert_eq!((row.bus, row.interface.as_str()), (Some(bus), name));
        let value = row.samples.iter().find(|s| s.name == signal).unwrap().value;
        assert_eq!(value, if bus == 2 { 42.0 } else { 1792.0 * 0.001 });
        let ext = file.row(group, 1, &parser).unwrap();
        assert!(ext.samples.is_empty() && ext.frame.unwrap().is_extended());
    }
    assert_eq!(file.row(1, 3, &parser).unwrap().meta.change, Change::Reset);
    let csv = crate::recording::export_test_csv(&mut file, &parser, &path, &cancel);
    for field in [
        "can0,1,RX",
        "can1,2,RX",
        "Mux.A,42",
        "Power.Voltage",
        "extended",
        "restart",
    ] {
        assert!(csv.contains(&field.replace(',', "\",\"")), "{csv}");
    }
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            std::process::Command::new(python)
                .arg("tests/verify_pair.py")
                .arg(path)
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn only_selected_generation_transmits_no_automatic_forwarding() {
    let mut a = Engine::new().unwrap();
    let mut b = a.dual_engine().unwrap();
    let mut left = attach(&mut a, "can0");
    b.update_peer(&a);
    assert!(b.connect("can0").is_err());
    let mut right = attach(&mut b, "can1");
    let send = |e: &Engine| {
        e.send(Command::Send(
            crosscan::can::CanFrame::new(291, &[1]).unwrap(),
        ))
    };
    assert!(send(&a).is_err() && send(&b).is_err());
    a.permit_tx(&b).unwrap();
    assert!(b.permit_tx(&a).is_err());
    send(&a).unwrap();
    assert!(left.try_recv().is_ok() && right.try_recv().is_err());
    a.stop_all_tx();
    assert!(b.permit_tx(&a).is_err());
    for _ in 0..100 {
        a.tick();
        if !a.tx_stopping() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    b.permit_tx(&a).unwrap();
    assert!(send(&a).is_err());
    send(&b).unwrap();
    assert!(left.try_recv().is_err() && right.try_recv().is_ok());
    b.disconnect();
    let mut replacement = attach(&mut b, "can1");
    assert!(send(&b).is_err() && replacement.try_recv().is_err());
    b.permit_tx(&a).unwrap();
    b.connection.as_ref().unwrap().task.abort();
    for _ in 0..100 {
        b.tick();
        if b.connected().is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(b.connected().is_none() && !b.tx_enabled() && !a.tx_enabled());
}

#[test]
fn web_requires_explicit_selection_after_loading_projects_and_switching_buses() {
    let mut a = Engine::new().unwrap();
    a.use_browser();
    a.replace_offline(Engine::new().unwrap());
    let mut b = a.dual_engine().unwrap();
    assert!(b.is_browser());
    b = Engine::new().unwrap();
    a.restore_pair(&mut b, 1);
    for (engine, name) in [(&mut a, "can0"), (&mut b, "can1")] {
        let mut observer = attach(engine, name);
        assert!(engine.is_browser() && !engine.tx_enabled());
        assert!(engine.enable_web_tx().is_err());
        let frame = crosscan::can::CanFrame::new(0x123, &[1]).unwrap();
        assert!(engine.send(Command::Send(frame.clone())).is_err());
        assert!(
            engine
                .send(Command::Schedule {
                    key: 1,
                    frame,
                    period: Duration::from_millis(10)
                })
                .is_err()
        );
        assert!(observer.try_recv().is_err());
    }
    a.permit_tx(&b).unwrap();
    assert!(a.tx_enabled() && !b.tx_enabled());
    assert!(b.permit_tx(&a).is_err());
    a.browser_frame(false);
    assert!(!a.tx_enabled());
    a.disconnect();
    b.disconnect();
}

#[test]
fn web_needs_a_new_tx_selection_after_stop_reload_or_reconnect() {
    let mut engine = Engine::new().unwrap();
    engine.use_browser();
    assert!(engine.enable_web_tx().is_err());
    let mut observer = attach(&mut engine, "can0");
    let send = |e: &Engine| {
        e.send(Command::Send(
            crosscan::can::CanFrame::new(0x123, &[1, 2]).unwrap(),
        ))
    };
    assert!(send(&engine).is_err());
    engine.enable_web_tx().unwrap();
    engine.browser_frame(true);
    send(&engine).unwrap();
    assert!(matches!(observer.try_recv(), Ok(Command::Send(_))));
    engine.browser_frame(false);
    engine.browser_frame(true);
    assert!(send(&engine).is_err() && observer.try_recv().is_err());
    engine.disconnect();
    let mut next = attach(&mut engine, "can0");
    assert!(!engine.tx_enabled() && send(&engine).is_err());
    engine.enable_web_tx().unwrap();
    engine.stop_all_tx();
    assert!(send(&engine).is_err() && next.try_recv().is_err());
}
