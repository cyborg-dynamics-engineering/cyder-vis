use super::*;
use crate::{fd::Rates, provenance::Event};
use std::sync::atomic::AtomicBool;

#[test]
fn fd_mixed_mdf_export_slice_and_playback() {
    let dir = tempfile::tempdir().unwrap();
    let cancel = &AtomicBool::new(false);
    let rates = Rates {
        nominal: 500_000,
        data: 2_000_000,
    };
    let mut parser = CanParser::new();
    parser.open_dbc("tests/fd.dbc".into()).unwrap();
    let mut writer = Recorder::start(
        dir.path(),
        2,
        "mf4",
        parser.clone(),
        Origin {
            epoch_ns: 1_710_000_000_000_000_000,
            offset_us: 0,
        },
    )
    .unwrap();
    let mut raw = Recorder::start(dir.path(), 0, "csv", parser.clone(), Origin::default()).unwrap();
    let data = (0..64).collect::<Vec<u8>>();
    let mut frames = [
        CanFrame::new(291, &[9, 8]).unwrap(),
        CanFrame::fd(291, false, 0, &[1, 2]).unwrap(),
        CanFrame::fd(291, true, 3, &data[..12]).unwrap(),
        CanFrame::fd(291, false, 5, &data).unwrap(),
        CanFrame::fd(291, false, 1, &data).unwrap(),
    ];
    for (i, frame) in frames.iter_mut().enumerate() {
        frame.set_timestamp(Some(i as u64 * 10000));
        frame.meta.event = if i == 4 { Event::Submitted } else { Event::Rx };
        if frame.fd_flags.is_some() {
            frame.rates = Some(rates);
        }
        writer.record(frame, "bench", None).unwrap();
        raw.record(frame, "bench", None).unwrap();
    }
    writer.finish().unwrap();
    raw.finish().unwrap();
    let csv = std::fs::read_to_string(&raw.paths[0]).unwrap();
    assert!(
        csv.contains("00000123##3000102030405060708090A0B")
            && csv.contains("123##50001")
            && csv.contains("3D3E3F")
    );
    let path = &writer.paths[0];
    let mut capture = reader::Capture::open(path, cancel).unwrap();
    for (i, (g, r)) in [(0, 0), (1, 0), (1, 1), (1, 2), (2, 0)]
        .into_iter()
        .enumerate()
    {
        let row = capture.row(g, r, &parser).unwrap();
        let f = row.frame.unwrap();
        assert_eq!(
            (
                f.id(),
                f.is_extended(),
                f.data(),
                f.fd_flags,
                f.rates,
                f.meta.event
            ),
            (
                291,
                i == 2,
                frames[i].data(),
                frames[i].fd_flags,
                frames[i].rates,
                frames[i].meta.event
            )
        );
        assert_eq!(f.dlc(), [2, 2, 9, 15, 15][i]);
        match i {
            2 => assert_eq!(row.samples[0].value, 2826.),
            3 => {
                assert_eq!(row.samples[0].value, 8095.);
                assert_eq!(row.samples[1].value, 2057.);
            }
            _ => assert!(row.samples.is_empty()),
        }
    }
    let csv = export_test_csv(&mut capture, &parser, path, cancel);
    assert!(csv.contains("Long.End") && csv.contains("2000000"));
    let selected =
        offline::Selection::build(&mut capture, &parser, &Default::default(), cancel).unwrap();
    let replay = selected
        .replay(&mut capture, &parser, None, cancel)
        .unwrap();
    assert_eq!(replay.events.len(), 5);
    assert!(
        replay
            .lanes
            .iter()
            .any(|l| l.points.iter().any(|p| p.value == 8095.))
    );
    let slice = dir.path().join("slice.mf4");
    selected
        .slice(&mut capture, &parser, path, &slice, (0, 40000), cancel)
        .unwrap();
    let mut sliced = reader::Capture::open(&slice, cancel).unwrap();
    let long = sliced.row(1, 2, &parser).unwrap().frame.unwrap();
    assert_eq!(long.data(), data);
    assert_eq!(long.fd_flags, Some(5));
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            std::process::Command::new(python)
                .arg("tests/verify_fd.py")
                .args([path, &slice, &writer.paths[1]])
                .status()
                .unwrap()
                .success()
        );
    }
}
