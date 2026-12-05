#![cfg(target_os = "linux")]

mod common;

use common::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

fn read_only(path: &std::path::Path, read_only: bool) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    permissions.set_mode(if read_only { 0o500 } else { 0o700 });
    fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn failed_registry_and_stderr_writes_do_not_stop_persistence() {
    let s = Session::new();
    let state = s.root.join("state/remuda-core/test");
    fs::create_dir_all(&state).unwrap();
    symlink("/dev/full", state.join("core.log")).unwrap();
    let before = run(&s, &["sleep", "600"]);
    // A state directory that cannot be written to fails the registry snapshot.
    read_only(&state, true);
    let (_, error) = s.err(&["--json", "run", "--bg", "--name", "during", "sleep", "600"]);
    read_only(&state, false);
    assert_eq!(error["error"]["kind"], "unavailable", "{error}");
    assert!(error["error"]["message"].as_str().unwrap().contains("may already have completed"), "{error}");
    wait_until("failed registry save retried without another mutation", || {
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(state.join("terminals.json")).unwrap()).unwrap();
        saved["terminals"].as_object().unwrap().len() == 2
    });
    let terminals = [before.as_str(), "during"];
    let pids: Vec<_> = terminals.iter().map(|id| get(&s, id)["pid"].clone()).collect();
    s.json(&["server", "restart"]);
    for (id, pid) in terminals.iter().zip(pids) {
        assert_eq!(get(&s, id)["pid"], pid, "{id} survives restart");
    }
}

#[test]
fn failed_environment_and_stderr_writes_do_not_block_restart() {
    let s = Session::new();
    let state = s.root.join("state/remuda-core/test");
    fs::create_dir_all(&state).unwrap();
    symlink("/dev/full", state.join("core.log")).unwrap();
    let t = run(&s, &["sleep", "600"]);
    let pid = get(&s, &t)["pid"].clone();
    fs::create_dir(state.join("restart-env.json")).unwrap();
    let first = s.json(&["server", "status"])["pid"].clone();
    assert_ne!(s.json(&["server", "restart"])["pid"], first);
    assert_eq!(get(&s, &t)["pid"], pid);
}

#[test]
fn server_stop_replies_when_the_registry_cannot_be_saved() {
    let s = Session::new();
    let state = s.root.join("state/remuda-core/test");
    fs::create_dir_all(&state).unwrap();
    symlink("/dev/full", state.join("core.log")).unwrap();
    s.json(&["server", "status"]);
    while !state.join("terminals.json").exists() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // A stalled or read-only disk must not keep `server stop` from answering.
    read_only(&state, true);
    let mut stop = s.cmd();
    stop.args(["server", "stop"]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let stop = stop.spawn().unwrap();
    let stop = stop.wait_with_output().unwrap();
    read_only(&state, false);
    assert!(stop.status.success(), "{}", String::from_utf8_lossy(&stop.stderr));
    let stop: serde_json::Value = serde_json::from_slice(&stop.stdout).unwrap();
    assert_eq!(stop["stopped"], true);
}
