#![cfg(unix)]

use std::{
    fs,
    io::{ErrorKind, Read},
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        process::ExitStatusExt,
    },
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

struct Processes {
    cli: Child,
    runner_group: Option<libc::pid_t>,
}

impl Drop for Processes {
    fn drop(&mut self) {
        let _ = self.cli.kill();
        let _ = self.cli.wait();
        if let Some(group) = self.runner_group {
            // SAFETY: The fixture reports the live runner's process group.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

fn wait_for<T>(what: &str, mut poll: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn ctrl_c_stops_the_runner_and_removes_the_local_crate() {
    let work = tempfile::tempdir().unwrap();
    let temp = work.path().join("tmp");
    fs::create_dir(&temp).unwrap();
    let input = work.path().join("main.rs");
    fs::write(&input, "fn main() {}").unwrap();
    let ready = work.path().join("ready");
    let pipe = work.path().join("runner-lifetime");
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    let mut reader = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&pipe)
        .unwrap();
    let cargo = work.path().join("cargo");
    fs::write(
        &cargo,
        r#"#!/bin/sh
exec 3>"$RV_TEST_PIPE"
(
    printf x >&3
    exec sleep 30
) &
printf '%s\n%s\n' "$PWD" "$$" > "$RV_TEST_READY.tmp"
mv "$RV_TEST_READY.tmp" "$RV_TEST_READY"
wait
"#,
    )
    .unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(
        std::iter::once(work.path().to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut processes = Processes {
        cli: Command::new(env!("CARGO_BIN_EXE_rustviz"))
            .arg("svg")
            .arg(input)
            .env("PATH", path)
            .env("TMPDIR", temp)
            .env("RV_RUNNER", "local")
            .env("RV_TEST_READY", &ready)
            .env("RV_TEST_PIPE", pipe)
            .spawn()
            .unwrap(),
        runner_group: None,
    };
    let marker = wait_for("the runner to start", || fs::read_to_string(&ready).ok());
    let mut marker = marker.lines();
    let crate_dir = std::path::Path::new(marker.next().unwrap());
    let group: libc::pid_t = marker.next().unwrap().parse().unwrap();
    processes.runner_group = Some(group);
    assert!(crate_dir.join("src/lib.rs").is_file());
    let mut byte = [0];
    wait_for("the descendant to write to the pipe", || {
        match reader.read(&mut byte) {
            Ok(1) => Some(()),
            Ok(0) => None,
            Err(error) if error.kind() == ErrorKind::WouldBlock => None,
            other => panic!("unexpected pipe read: {other:?}"),
        }
    });
    assert_eq!(byte, [b'x']);

    // The runner is in a separate process group, as it is at a terminal.
    // SAFETY: The CLI child is still running with this pid.
    assert_eq!(
        unsafe { libc::kill(processes.cli.id() as _, libc::SIGINT) },
        0
    );
    let status = wait_for("the CLI to exit", || processes.cli.try_wait().unwrap());
    assert_eq!(status.signal(), Some(libc::SIGINT));
    assert!(
        !crate_dir.parent().unwrap().exists(),
        "{} was left behind",
        crate_dir.display()
    );

    // Both the launcher and the sleeping descendant hold a write end.
    wait_for(
        "the runner and descendant to close the pipe",
        || match reader.read(&mut byte) {
            Ok(0) => Some(()),
            Err(error) if error.kind() == ErrorKind::WouldBlock => None,
            other => panic!("unexpected pipe read: {other:?}"),
        },
    );
    processes.runner_group = None;
    assert!(!work.path().join("main.timeline.svg").exists());
}
