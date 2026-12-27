mod common;
use std::{fs, path::Path, process::Command};

fn check(a: &Path, b: &Path, align: &str, out: &Path) -> i32 {
    Command::new(common::executable())
        .arg("compare")
        .arg(a)
        .arg(b)
        .args(["--align", align, "--json"])
        .arg(out)
        .output()
        .unwrap()
        .status
        .code()
        .unwrap()
}

#[test]
fn compare_process_statuses_and_three_second_offset() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (
        d.path().join("reference.log"),
        d.path().join("candidate.log"),
    );
    let input = "(0.00) can0 123#00\n(0.01) can0 456#FF\n(0.02) can0 123#FF\n";
    fs::write(&a, input).unwrap();
    fs::write(&b, input.replace("(0.", "(3.")).unwrap();
    let out = d.path().join("pass.json");
    assert_eq!(check(&a, &b, "can0/123", &out), 0);
    let result: serde_json::Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(result["offset_ns"], 3_000_000_000u64);
    assert_eq!(check(&a, &b, "can0/123", &out), 3);
    assert_eq!(
        check(&a, &b, "can0/555", &d.path().join("inconclusive.json")),
        2
    );
    fs::write(&b, "(3.00) can0 123#00\n(3.02) can0 123#FF\n").unwrap();
    assert_eq!(check(&a, &b, "can0/123", &d.path().join("fail.json")), 1);
    fs::write(
        b.with_extension("capture.jsonl"),
        "{\"event\":\"finish\",\"local_loss\":1}\n",
    )
    .unwrap();
    assert_eq!(check(&a, &b, "can0/123", &d.path().join("loss.json")), 2);
    assert_eq!(check(&a, &b, "invalid", &d.path().join("invalid.json")), 3);
}

#[test]
fn compare_offset_keeps_nanoseconds() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("reference.log");
    let b = d.path().join("candidate.log");
    let out = d.path().join("report.json");
    let input = "(1700000000.000000000) can0 456#00\n\
                 (1700000000.000001100) can0 123#00\n\
                 (1700000000.010000000) can0 456#FF\n";
    fs::write(&a, input).unwrap();
    fs::write(&b, input.replace("000001100", "000001900")).unwrap();
    assert_eq!(check(&a, &b, "can0/123", &out), 0);
    let report: serde_json::Value = serde_json::from_slice(&fs::read(out).unwrap()).unwrap();
    assert_eq!(report["offset_ns"], 800);
}
