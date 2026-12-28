//! Real CLI processes with no display, transport service or external network.
mod common;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn setup(base: &Path) {
    let mut p: Value =
        serde_json::from_str(include_str!("../examples/imu-dashboard.cydervis")).unwrap();
    // A malformed TX template would be rejected by desktop restore. This
    // entry point must not even try to construct a transmit row.
    p["templates"] = json!([{"unsupported":true}]);
    p["triggers"] = json!({"pre_ms":10,"post_ms":20,"capacity":100,"keep":1,"rearm":true,
        "heartbeat":null,"bus_changes":false,"level":{"id":[0x90002,true],"signal":"status","limit":1.0,"hysteresis":0.5}});
    p["trace"] = json!("00090002:9FFFFFFF");
    p["scope"] = json!("FollowFilters");
    fs::write(base.join("test.cydervis"), p.to_string()).unwrap();
    fs::copy("examples/imu.dbc", base.join("imu.dbc")).unwrap();
    let mut frames = String::new();
    for i in 0..10 {
        let status = u8::from(i == 2 || i == 6);
        frames.push_str(&format!(
            "(100.{:03}) vcan0 00090002#{status:02X} R\n",
            i * 10
        ));
        frames.push_str(&format!("(100.{:03}) vcan0 100#{i:02X} R\n", i * 10 + 1));
        frames.push_str(&format!("(100.{:03}) vcan1 00090002#00 R\n", i * 10 + 2));
    }
    fs::write(base.join("input.log"), frames).unwrap();
}
fn command(base: &Path) -> Command {
    let mut c = Command::new(common::executable());
    c.current_dir(base)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .args([
            "record",
            "--interface",
            "vcan0",
            "--project",
            "test.cydervis",
            "--output",
            "out",
            "--simulate",
            "input.log",
        ]);
    c
}
fn paths(root: &Path) -> Vec<PathBuf> {
    if !root.is_dir() {
        return Vec::new();
    }
    fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect()
}
fn verify(root: &Path) {
    if let Some(python) = std::env::var_os("CYDERVIS_MF4_VERIFY_PYTHON") {
        assert!(
            Command::new(python)
                .arg("tests/verify_headless.py")
                .arg(root)
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn headless_rotation_trigger_preservation_and_quota_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    setup(root);
    let check = command(root)
        .args(["--triggers", "--check"])
        .output()
        .unwrap();
    assert!(check.status.success() && !root.join("out").exists());
    let log = String::from_utf8_lossy(&check.stderr);
    assert!(log.contains("vcan0") && log.contains("Follow filters"));
    let run = command(root)
        .args(["--rotate-frames", "4", "--triggers"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let continuous = root.join("out/cydervis-continuous");
    let protected = root.join("out/cydervis-protected");
    assert_eq!(paths(&continuous).len(), 5);
    let total: u64 = paths(&continuous)
        .iter()
        .map(|p| {
            assert!(p.join(".complete").exists());
            let summary = paths(p)
                .into_iter()
                .find(|p| p.extension().is_some_and(|e| e == "jsonl"))
                .unwrap();
            let text = fs::read_to_string(summary).unwrap();
            let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
            assert_eq!(last["event"], "finish");
            assert_eq!(last["written"], 2);
            paths(p)
                .iter()
                .map(|f| f.metadata().unwrap().len())
                .sum::<u64>()
        })
        .sum();
    let clips: Vec<_> = paths(&protected)
        .iter()
        .map(|p| (p.clone(), fs::read(p).unwrap()))
        .collect();
    assert_eq!(clips.len(), 4);
    let size: u64 = clips.iter().map(|(_, v)| v.len() as u64).sum();
    verify(root);
    let rotate = command(root)
        .args([
            "--rotate-frames",
            "4",
            "--quota-bytes",
            &(size + total * 3 / 5).to_string(),
        ])
        .output()
        .unwrap();
    assert!(
        rotate.status.success(),
        "{}",
        String::from_utf8_lossy(&rotate.stderr)
    );
    assert!(String::from_utf8_lossy(&rotate.stderr).contains("Rotated"));
    assert!(paths(&continuous).len() <= 3);
    let occupied: u64 = paths(&continuous)
        .iter()
        .flat_map(|p| paths(p))
        .map(|p| p.metadata().unwrap().len())
        .sum();
    assert!(occupied <= total * 3 / 5);
    let full = command(root)
        .args(["--quota-bytes", &size.to_string()])
        .output()
        .unwrap();
    assert!(
        !full.status.success()
            && String::from_utf8_lossy(&full.stderr).contains("protected incidents")
    );
    for (p, original) in clips {
        assert_eq!(fs::read(p).unwrap(), original);
    }
    verify(root);
    fs::write(root.join("imu.dbc"), "broken").unwrap();
    assert!(
        !command(root)
            .arg("--check")
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn simulated_silence_finishes_heartbeat_incident_before_duration_limit() {
    for realtime in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        setup(root);
        let project = root.join("test.cydervis");
        let mut config: Value = serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
        config["scope"] = json!("All");
        config["expectations"] = json!([[[0x123, false], {
            "period_ms": 100, "timeout_ms": 250, "grace_ms": 250
        }]]);
        config["triggers"]["heartbeat"] = json!([0x123, false]);
        config["triggers"]["level"] = Value::Null;
        config["triggers"]["post_ms"] = json!(200);
        fs::write(project, config.to_string()).unwrap();
        fs::write(
            root.join("input.log"),
            "(100.0) vcan0 123#00\n(100.1) vcan0 123#01\n(102.0) vcan0 123#02\n",
        )
        .unwrap();
        let mut run = command(root);
        run.args(["--triggers", "--duration-seconds", "1"]);
        if realtime {
            run.arg("--realtime");
        }
        let output = run.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let notes = paths(&root.join("out/cydervis-protected"))
            .into_iter()
            .find(|p| p.extension().is_some_and(|e| e == "json"))
            .unwrap();
        let clip: Value = serde_json::from_slice(&fs::read(notes).unwrap()).unwrap();
        assert_eq!(clip["markers"][0]["time_us"], 350_000);
        assert_eq!(clip["end_us"], 550_000);
        assert_eq!(clip["short_post"], false);
        assert_eq!(clip["complete"], true);
    }
}

#[test]
fn headless_interruption_restart_and_unique_completed_files() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    setup(root);
    let folder = root.join("out/cydervis-continuous");
    assert!(command(root).output().unwrap().status.success());
    let completed = paths(&folder).pop().unwrap();
    let original: Vec<_> = paths(&completed)
        .into_iter()
        .map(|p| {
            let bytes = fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect();
    fs::write(
        root.join("input.log"),
        "(0) vcan0 00090002#00\n(20) vcan0 00090002#01\n",
    )
    .unwrap();
    let spawn = || {
        let before = paths(&folder).len();
        let mut child = command(root)
            .arg("--realtime")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while paths(&folder).len() <= before
            || !paths(&folder)
                .iter()
                .any(|p| p.join(".writing").exists() && paths(p).len() >= 3)
        {
            assert!(
                child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(15)
            );
            thread::sleep(Duration::from_millis(10));
        }
        child
    };
    #[cfg(target_os = "linux")]
    {
        let mut child = spawn();
        // SAFETY: this pid belongs to the test's still-running recorder.
        assert_eq!(
            unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) },
            0
        );
        assert!(child.wait().unwrap().success());
        assert_eq!(
            paths(&folder)
                .iter()
                .filter(|d| d.join(".complete").exists())
                .count(),
            2
        );
    }
    let mut child = spawn();
    child.kill().unwrap();
    let _ = child.wait().unwrap();
    let restart = command(root).output().unwrap();
    assert!(
        restart.status.success()
            && String::from_utf8_lossy(&restart.stderr).contains("Incomplete segment preserved")
    );
    assert_eq!(
        paths(&folder)
            .iter()
            .filter(|p| p.join(".writing").exists())
            .count(),
        1
    );
    for (p, bytes) in original {
        assert_eq!(fs::read(p).unwrap(), bytes);
    }
    verify(root);
}
