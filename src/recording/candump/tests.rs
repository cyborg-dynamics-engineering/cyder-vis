use super::*;
use crate::recording::{
    Recorder,
    offline::{FilterSpec, Selection},
    reader::Capture,
};
use std::{fs, path::Path, process::Command};

const LOG: &str = "(1710000000.123456789) can0 123#0000000000002000
(1710000000.123456790) can1 00000123#FFDFFFFFFFFFFFFF T
(1710000000.123456790) can0 124#R8 R
(1710000000.123456788) can1 777##3000102030405060708090A0B
(1710000000.124456789) can0 123#0100000000002000
";
static ACTIVE: AtomicBool = AtomicBool::new(false);
const CANCEL: &AtomicBool = &ACTIVE;

#[test]
fn classical_raw_dlc_survives_import_and_mf4_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let parser = CanParser::new();
    let mut recorder =
        Recorder::start(dir.path(), 0, "mf4", parser.clone(), Default::default()).unwrap();
    let cases = [("123#1122334455667788_C", 12, 8), ("456#R8_F", 15, 0)];
    for (body, raw, payload_len) in cases {
        let line = format!("(100.0) can0 {body}");
        let (_, bus, mut frame) = parse(line.as_bytes()).unwrap();
        assert_eq!(frame.dlc(), raw);
        assert_eq!(
            if frame.is_rtr() {
                0
            } else {
                frame.data().len()
            },
            payload_len
        );
        frame.set_timestamp(Some(1));
        recorder.record(&frame, bus, None).unwrap();
    }
    recorder.finish().unwrap();
    let mut mf4 = Capture::open(&recorder.paths[0], CANCEL).unwrap();
    for (group, (body, raw, _)) in cases.into_iter().enumerate() {
        let row = mf4.row(group, 0, &parser).unwrap();
        assert_eq!(row.raw, body);
        assert_eq!(row.frame.unwrap().dlc(), raw);
    }
    for malformed in [
        "123#1122_C",
        "456#R7_F",
        "123##1AABB_F",
        "123#1122334455667788_8",
    ] {
        let line = format!("(100) can0 {malformed}");
        assert!(parse(line.as_bytes()).is_err());
    }
}

fn export(path: &Path, parser: &CanParser, dest: &Path) -> String {
    let mut capture = Capture::open(path, CANCEL).unwrap();
    let mut sel = Selection::build(&mut capture, parser, &FilterSpec::default(), CANCEL).unwrap();
    sel.structured = true;
    let estimate = sel.estimate(&mut capture, parser, CANCEL).unwrap();
    assert_eq!(
        sel.export(&mut capture, parser, path, dest, CANCEL)
            .unwrap(),
        estimate
    );
    fs::read_to_string(dest).unwrap()
}

#[test]
fn interleaved_logs_and_mdf_groups_preserve_clocks_flags_and_integer_values() {
    let d = tempfile::tempdir().unwrap();
    let log = d.path().join("capture.log");
    fs::write(&log, LOG).unwrap();
    let mut parser = CanParser::new();
    parser.open_dbc("tests/wide.dbc".into()).unwrap();
    let csv = export(&log, &parser, &d.path().join("log.csv"));
    let rows: Vec<_> = csv.lines().skip(1).collect();
    assert_eq!(rows.len(), 5);
    assert!(rows[0].starts_with("\"1710000000.123456788\",\"can1\""));
    assert!(rows[0].contains("\"true\",\"true\",\"true\",\"9\",\"12\""));
    assert!(rows[1].contains("\"unknown\",\"unknown\",\"unknown\""));
    assert!(rows[1].contains("\"Width.Counter\",\"9007199254740992\",\"ticks\""));
    assert!(
        rows[2].contains("\"TX\"")
            && rows[2].contains("\"extended\"")
            && rows[2].contains("\"-9007199254740993\"")
    );
    assert!(rows[3].contains("\"RX\"") && rows[3].contains("\"8\",\"0\",\"\""));
    assert!(rows[4].contains("\"9007199254740993\""));
    let mut rec = Recorder::start(d.path(), 2, "mf4", parser.clone(), Default::default()).unwrap();
    for (id, t, bus, counter) in [
        (0x123, 2, "can0", 0),
        (0x124, 1, "can1", 0),
        (0x125, 2, "can1", 0),
        (0x123, 3, "can0", 1),
    ] {
        let mut f = CanFrame::new(id, &((1u64 << 53) + counter).to_le_bytes()).unwrap();
        f.set_timestamp(Some(t));
        rec.record(&f, bus, None).unwrap();
    }
    rec.finish().unwrap();
    let groups = export(&rec.paths[0], &parser, &d.path().join("groups.csv"));
    let ids: Vec<_> = groups
        .lines()
        .skip(1)
        .map(|r| r.split(',').nth(7).unwrap())
        .collect();
    assert_eq!(ids, ["\"124\"", "\"123\"", "\"125\"", "\"123\""]);
    let decoded = export(
        &rec.paths[1],
        &CanParser::new(),
        &d.path().join("decoded.csv"),
    );
    assert!(decoded.contains("9007199254740992") && decoded.contains("9007199254740993"));
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            Command::new(python)
                .arg("tests/verify_interchange.py")
                .arg(d.path())
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn time_range_and_filter_intersect_and_failed_conversions_are_atomic() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("capture.log");
    let out = d.path().join("output.csv");
    fs::write(&path, LOG).unwrap();
    let mut capture = Capture::open(&path, CANCEL).unwrap();
    let parser = CanParser::new();
    let mut sel = Selection::build(
        &mut capture,
        &parser,
        &FilterSpec {
            candump: "can0,123:C00007FF".into(),
            ..Default::default()
        },
        CANCEL,
    )
    .unwrap();
    let replay = sel.replay(&mut capture, &parser, None, CANCEL).unwrap();
    assert_eq!(replay.range(), (0, 1000));
    sel.range = Some((1000, 1000));
    sel.structured = true;
    assert_eq!(
        sel.export(&mut capture, &parser, &path, &out, CANCEL)
            .unwrap()
            .rows,
        1
    );
    let saved = fs::read_to_string(&out).unwrap();
    assert!(saved.contains("0100000000002000"));
    assert!(
        sel.export(&mut capture, &parser, &path, &out, &AtomicBool::new(true))
            .is_err()
    );
    fs::write(&path, "bad").unwrap();
    assert!(
        sel.export(&mut capture, &parser, &path, &out, CANCEL)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&out).unwrap(), saved);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
}

#[test]
fn malformed_and_unsupported_entries_identify_physical_line() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("bad.log");
    for entry in [
        "123#0",
        "00000123##1FF0",
        "123##1AABBCCDDEEFF001122",
        "124#R9",
        "xyz#",
        "FFF#00",
        "123#GG",
        "123##",
        "12#",
    ] {
        fs::write(&path, format!("(0) vcan0 000#\r\n\r\n(1) vcan0 {entry}")).unwrap();
        assert!(
            Capture::open(&path, CANCEL)
                .err()
                .unwrap()
                .contains("line 3")
        );
    }
}
