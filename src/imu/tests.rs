use super::*;
use crate::recording::reader::Capture;
use std::{path::Path, sync::atomic::AtomicBool};

fn parser() -> CanParser {
    let mut p = CanParser::new();
    p.open_dbc("examples/imu.dbc".into()).unwrap();
    assert!(Inspector::compatible(&p));
    p
}

fn event(id: u32, data: &[u8], kind: Event) -> CanFrame {
    let mut f = CanFrame::new_eff(id, data).unwrap();
    f.meta.event = kind;
    f
}

#[test]
fn imu_simulator_permits_only_two_empty_reads_and_checks_the_complete_reply_set() {
    let p = parser();
    let mut input = Capture::open(
        Path::new("examples/imu-simulator.log"),
        &AtomicBool::new(false),
    )
    .unwrap();
    let mut inspector = Inspector::default();
    let mut writes = Vec::new();
    let mut results = Vec::new();
    for i in 0..input.info().groups[0].records {
        let mut f = input.row(0, i, &p).unwrap().frame.unwrap();
        if f.meta.event == Event::Tx {
            let r = match f.id() {
                0xfff02 => Read::Product,
                0x40802 => Read::Config,
                _ => panic!("unexpected TX"),
            };
            let cmd = inspector.start(r, i * 1000).unwrap();
            assert_eq!(&*f, &cmd);
            assert!(cmd.data().is_empty() && cmd.is_extended() && !cmd.is_rtr());
            writes.push(cmd.id());
            f.meta.event = Event::Accepted;
        }
        let pending = inspector.view.busy;
        inspector.observe(&p, &f, i * 1000);
        if i == 2 {
            assert!(inspector.view.ack && inspector.view.busy);
        }
        if pending && !inspector.view.busy {
            results.push((i, inspector.view.result.clone()));
        }
    }
    assert_eq!(writes, [0xfff02, 0x40802]);
    assert_eq!(results.len(), 2);
    assert!(
        results[0].0 == 3
            && results[1].0 == 14
            && results.iter().all(|(_, r)| r.contains("Success"))
    );
    let profile: Profile = serde_json::from_value(
        serde_json::from_str::<serde_json::Value>(include_str!("../../examples/imu.cydervis"))
            .unwrap()["imu"]
            .clone(),
    )
    .unwrap();
    let mismatches: Vec<_> = profile
        .baseline
        .iter()
        .filter(|(key, value)| inspector.view.values[*key] != **value)
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(mismatches, ["GyroFilter.odr_div"]);
    assert_eq!(inspector.view.values["GyroFilter.odr_div"], "5");
}

#[test]
fn imu_replies_require_rx_acceptance_identity_and_deadline() {
    let parser = parser();
    for (id, data, label) in [
        (NACK, vec![6], "Device NACK"),
        (ACK, vec![1; 4], "Mismatched ACK"),
        (0x40502, vec![1], "Mismatched response"),
        (INFO, vec![0; 3], "Mismatched response"),
        (0x003, vec![0; 8], "Timeout"),
    ] {
        let mut i = Inspector::default();
        let read = i.start(Read::Product, 0).unwrap();
        assert!(i.start(Read::Config, 0).is_err());
        i.observe(&parser, &event(INFO, &[0; 8], Event::Rx), 1);
        assert!(i.view.busy);
        i.observe(&parser, &event(read.id(), &[], Event::Accepted), 2);
        for kind in [Event::Unknown, Event::Local, Event::Submitted, Event::Tx] {
            i.observe(&parser, &event(INFO, &[0; 8], kind), 3);
            assert!(i.view.busy);
        }
        i.observe(&parser, &event(id, &data, Event::Rx), 4);
        i.advance(TIMEOUT + 2);
        assert!(i.view.result.contains(label));
        i.observe(&parser, &event(INFO, &[0; 8], Event::Rx), TIMEOUT + 3);
        assert!(i.view.result.contains(label) && !i.view.busy);
        assert!(i.start(Read::Product, TIMEOUT + 4).is_err());
    }
}

#[test]
fn imu_silence_disconnect_stop_and_failed_write_are_terminal() {
    let p = parser();
    for reason in [
        "Timeout",
        "Disconnected",
        "Stopped",
        "Transport write failed",
    ] {
        let mut i = Inspector::default();
        let f = i.start(Read::Product, 0).unwrap();
        match reason {
            "Timeout" => i.advance(TIMEOUT),
            "Transport write failed" => i.observe(&p, &event(f.id(), &[], Event::Failed), 1),
            _ => i.cancel(reason),
        }
        i.observe(&p, &event(INFO, &[0; 8], Event::Rx), TIMEOUT + 1);
        assert!(i.view.result.contains(reason) && !i.view.busy);
    }
}
