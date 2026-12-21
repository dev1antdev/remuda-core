#![cfg(unix)]

mod common;

use common::holder::{raw_hello, raw_send, raw_spawn};
use common::*;
use remuda_core::holder_proto as proto;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

/// Starts the program with only `limit` file descriptors to spare, soft and hard alike.
fn limit_nofile(cmd: &mut Command, limit: u64) {
    unsafe {
        cmd.pre_exec(move || {
            let mut current = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut current) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            current.rlim_cur = limit;
            current.rlim_max = limit;
            if libc::setrlimit(libc::RLIMIT_NOFILE, &current) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// A raw process killed and reaped when the test ends or panics.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn low_nofile_startup_can_hold_one_hundred_terminals() {
    let s = Session::new();
    let mut cmd = s.cmd();
    cmd.args(["server", "status"]);
    unsafe {
        cmd.pre_exec(|| {
            let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            limit.rlim_cur = 256;
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let out = cmd.output().unwrap();
    if !out.status.success() {
        eprintln!("core log: {:?}", std::fs::read_to_string(s.root.join("state/remuda-core/test/core.log")));
    }
    assert!(out.status.success(), "{out:?}");
    let status: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let pid = status["pid"].as_u64().unwrap();
    for n in 0..100 {
        let out = s.rc(&["run", "--bg", "sleep", "600"]);
        if n % 10 == 0 || !out.status.success() {
            let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).map(|fds| fds.count()).ok();
            let opened = n + usize::from(out.status.success());
            let holder = s.json(&["server", "status"])["holder"]["pid"].as_u64().unwrap();
            let holder_fds = std::fs::read_dir(format!("/proc/{holder}/fd")).map(|fds| fds.count()).ok();
            eprintln!("{opened} terminals: core fds={fds:?}, holder fds={holder_fds:?}");
        }
        assert!(out.status.success(), "terminal {} failed: {}", n + 1, String::from_utf8_lossy(&out.stderr));
    }
    let out = s.rc(&["exec", "sh", "-c", "ulimit -Sn"]);
    assert!(out.status.success(), "{out:?}");
    let limit: u64 = String::from_utf8(out.stdout).unwrap().trim().parse().unwrap();
    eprintln!("program inherited NOFILE={limit}");
    assert!(limit >= 1024, "program inherited NOFILE={limit}");
}

#[test]
fn a_core_out_of_file_descriptors_keeps_serving_once_they_free_up() {
    const LIMIT: u64 = 64;
    let s = Session::new();
    let log = s.root.join("serve.stderr");
    let stderr = std::fs::File::create(&log).unwrap();
    let mut cmd = s.cmd();
    cmd.env("SSH_CONNECTION", "test-direct").arg("serve").stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr);
    limit_nofile(&mut cmd, LIMIT);
    let mut serve = Killed(cmd.spawn().unwrap());
    wait_until("the core listening", || s.connect_ok());
    let pid = s.json(&["server", "status"])["pid"].as_u64().unwrap();
    let mut clients = Vec::new();
    while !std::fs::read_to_string(&log).unwrap_or_default().contains("core: accept failed:") {
        let stderr = std::fs::read_to_string(&log).unwrap_or_default();
        assert!(
            serve.0.try_wait().unwrap().is_none(),
            "the core ended at an accept error after {} connections: {stderr}",
            clients.len()
        );
        assert!(clients.len() < 2 * LIMIT as usize, "no accept error after {} connections: {stderr}", clients.len());
        clients.push(UnixStream::connect(s.socket()).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(serve.0.try_wait().unwrap().is_none(), "the core ended at an accept error");
    drop(clients);
    assert_eq!(s.json(&["server", "status"])["pid"], serde_json::json!(pid), "the core kept its place");
    s.json(&["server", "stop"]);
    assert!(serve.0.wait().unwrap().success(), "the core stopped on its own terms");
}

#[test]
fn a_holder_out_of_file_descriptors_keeps_its_terminals() {
    const LIMIT: u64 = 64;
    let s = Session::new();
    let socket = s.root.join("run/holder.sock");
    let log = s.root.join("holder.stderr");
    let stderr = std::fs::File::create(&log).unwrap();
    let mut cmd = s.cmd();
    cmd.env("RC_HOLDER_GRACE_MS", "60000")
        .arg("hold")
        .arg("--socket")
        .arg(&socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    limit_nofile(&mut cmd, LIMIT);
    let mut holder = Killed(cmd.spawn().unwrap());
    wait_until("the holder listening", || UnixStream::connect(&socket).is_ok());
    let (mut core, _) = raw_hello(&socket);
    raw_spawn(&mut core, 1, &["sleep", "600"]);
    let (kind, id, _) = proto::read(&mut core).unwrap().unwrap();
    assert_eq!((kind, id), (proto::SPAWNED, 1));
    let mut clients = Vec::new();
    while !std::fs::read_to_string(&log).unwrap_or_default().contains("holder: accept failed:") {
        let stderr = std::fs::read_to_string(&log).unwrap_or_default();
        assert!(
            holder.0.try_wait().unwrap().is_none(),
            "the holder ended at an accept error after {} connections: {stderr}",
            clients.len()
        );
        assert!(clients.len() < 2 * LIMIT as usize, "no accept error after {} connections: {stderr}", clients.len());
        clients.push(UnixStream::connect(&socket).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(holder.0.try_wait().unwrap().is_none(), "the holder ended at an accept error");
    drop(clients);
    let (mut next, welcome) = raw_hello(&socket);
    assert_eq!(welcome.terminals.len(), 1);
    let held = &welcome.terminals[0];
    assert_eq!((held.id, held.exit), (1, None));
    assert!(pid_alive(i64::from(held.pid)), "the terminal's program is still running");
    raw_send(&mut next, proto::json_frame(proto::GOODBYE, 0, &proto::Goodbye::Shutdown));
}
