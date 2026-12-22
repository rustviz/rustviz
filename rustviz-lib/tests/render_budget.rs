//! Render-time budget for long programs (S0; crtri CR02, D76.4).
//!
//! Measure CPU work, not the playground's wall-clock deadline: a shared
//! runner can spend most of its time waiting to be scheduled. Each
//! `Rustviz::new_uncached` (never served from the render cache) is charged the user + system CPU of its child process tree
//! (cargo, the plugin driver, and their descendants), including exited
//! processes. Unix uses RUSAGE_CHILDREN (each launcher waits for its child);
//! Windows uses a Job Object, subtracting this test process's CPU time.
//!
//! Each program runs once in each tooltip mode, with an independent
//! retry under the same CPU limit. Check the rendered mode as well.
//!
//! | program | lines | budget |
//! |---|---|---|
//! | `shapes/cr_p27_big` | 184, one function | 18 CPU s |
//! | `shapes/v13_s39_big150` | 150, many functions | 6 CPU s |
//!
//! Margin rule: retry once if CPU exceeds the budget; fail only if both
//! attempts exceed it. Scheduling delays and I/O waits do not spend the
//! budget, so 4x contention need not fail it; an ~80 CPU s regression still
//! does. A relative calibration could hide a slowdown shared by the target
//! and calibration, so use absolute CPU budgets. CPU speed/cache contention
//! can still affect them; these are regression guards, not wall-time SLAs.
//! Both CPU and diagnostic wall times go to stderr and GITHUB_STEP_SUMMARY.
//! Before rendering, a synthetic grandchild pins that CPU work is included
//! and a sleep is excluded. No rendering or Rust wording is changed.
//!
//! The budgets hold for a release build of the plugin (what `cargo install`
//! and `cargo xtask setup` make). The test skips itself, saying why, when
//! the installed plugin is a debug build (`cargo install --debug`), and when
//! `RV_RENDER_BUDGET=off`. `RV_RENDER_BUDGET=<factor>` scales every budget
//! (e.g. `2` on a slow machine).
//!
//! It is its own test binary so nothing else in it renders while it
//! measures (cargo runs test binaries one at a time).

use rustviz_lib::Rustviz;
use std::path::{Path, PathBuf};
use std::time::Instant;

const BUDGETS: &[(&str, f64)] = &[("cr_p27_big", 18.0), ("v13_s39_big150", 6.0)];

fn shapes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("rustviz-plugin")
        .join("tests")
        .join("shapes")
}

/// The `cargo-rv-plugin` cargo would run: `$CARGO_HOME/bin` first, then
/// `PATH` (cargo's own lookup order for subcommands).
fn installed_plugin() -> Option<PathBuf> {
    let exe = format!("cargo-rv-plugin{}", std::env::consts::EXE_SUFFIX);
    let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| {
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(".cargo"))
    });
    let mut dirs: Vec<PathBuf> = cargo_home.into_iter().map(|h| h.join("bin")).collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// The cargo profile the plugin was installed with (`release`, or `dev`
/// for `cargo install --debug`), from the install root's `.crates2.json`.
fn installed_profile(plugin: &Path) -> Option<String> {
    let root = plugin.parent()?.parent()?;
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".crates2.json")).ok()?).ok()?;
    json["installs"]
        .as_object()?
        .iter()
        .find(|(k, _)| k.starts_with("rustviz-plugin "))
        .and_then(|(_, v)| v["profile"].as_str().map(str::to_owned))
}

// This module is test-only; no production runner or timeout is changed.
#[cfg(unix)]
mod cpu {
    pub struct Children;

    impl Children {
        pub fn new() -> Self {
            Self
        }

        pub fn seconds(&self) -> f64 {
            let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
            // SAFETY: getrusage initializes this correctly sized output on success.
            let result = unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) };
            assert_eq!(result, 0, "getrusage: {}", std::io::Error::last_os_error());
            let usage = unsafe { usage.assume_init() };
            let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1_000_000.0;
            seconds(usage.ru_utime) + seconds(usage.ru_stime)
        }
    }
}

#[cfg(windows)]
mod cpu {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    // Win32 ABI, kept here to avoid adding a production dependency for a test.
    // https://learn.microsoft.com/windows/win32/api/winnt/ns-winnt-jobobject_basic_accounting_information
    #[repr(C)]
    #[derive(Default)]
    struct Accounting {
        user: i64,
        kernel: i64,
        period_user: i64,
        period_kernel: i64,
        faults: u32,
        processes: u32,
        active: u32,
        terminated: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn QueryInformationJobObject(
            job: *mut c_void,
            class: i32,
            info: *mut c_void,
            size: u32,
            returned: *mut u32,
        ) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(
            process: *mut c_void,
            created: *mut FileTime,
            exited: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    pub struct Children(*mut c_void);

    impl Children {
        pub fn new() -> Self {
            // SAFETY: null attributes/name create an unnamed job with defaults.
            let job = Self(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) });
            assert!(
                !job.0.is_null(),
                "CreateJobObjectW: {}",
                std::io::Error::last_os_error()
            );
            // All subsequently spawned descendants inherit this job. Windows 8+
            // supports nesting inside a CI runner's job. No limits/breakaway flags.
            let ok = unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) };
            assert_ne!(ok, 0, "AssignProcessToJobObject: {}", std::io::Error::last_os_error());
            job
        }

        pub fn seconds(&self) -> f64 {
            let mut info = Accounting::default();
            // SAFETY: live job handle, class 1 = JobObjectBasicAccountingInformation,
            // matching repr(C) output and size. Totals retain terminated processes.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0,
                    1,
                    (&mut info as *mut Accounting).cast(),
                    std::mem::size_of::<Accounting>() as u32,
                    null_mut(),
                )
            };
            assert_ne!(ok, 0, "QueryInformationJobObject: {}", std::io::Error::last_os_error());
            let (mut created, mut exited, mut kernel, mut user) = (
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
            );
            // SAFETY: current-process pseudo-handle and four valid FILETIME outputs.
            let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) };
            assert_ne!(ok, 0, "GetProcessTimes: {}", std::io::Error::last_os_error());
            let ticks = |t: FileTime| ((t.high as u64) << 32 | t.low as u64) as f64;
            (info.user as f64 + info.kernel as f64 - ticks(user) - ticks(kernel)) / 10_000_000.0
        }
    }

    impl Drop for Children {
        fn drop(&mut self) {
            // SAFETY: the handle is owned by this value; no kill-on-close limit.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct Timing {
    cpu: f64,
    wall: f64,
}

fn measure(clock: &cpu::Children, work: impl FnOnce()) -> Timing {
    let before = clock.seconds();
    let start = Instant::now();
    work();
    Timing {
        cpu: clock.seconds() - before,
        wall: start.elapsed().as_secs_f64(),
    }
}

fn render_time(clock: &cpu::Children, src: &str, v2: bool) -> Timing {
    measure(clock, || {
        let rv = Rustviz::new_uncached(src).unwrap_or_else(|e| panic!("the plugin failed: {e}"));
        let panel = rv.timeline_panel_string();
        assert!(panel.contains("tooltip-trigger"), "rendered without annotations");
        assert_eq!(panel.contains("data-tooltip-brief="), v2, "wrong tooltip mode");
    })
}

fn probe_child(mode: &str) {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "cpu_accounting_probe", "--nocapture"])
        .env("RV_BUDGET_CPU_PROBE", mode)
        .status()
        .expect("start accounting probe");
    assert!(status.success(), "CPU accounting probe failed");
}

#[test]
fn cpu_accounting_probe() {
    match std::env::var("RV_BUDGET_CPU_PROBE").ok().as_deref() {
        Some("child") => probe_child("grandchild"),
        Some("grandchild") => {
            // Fixed work, not a wall-time spin: still consumes CPU under contention.
            let mut value = 1_u64;
            for _ in 0..20_000_000 {
                value = std::hint::black_box(value.wrapping_mul(6364136223846793005).wrapping_add(1));
            }
            std::hint::black_box(value);
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        None => {} // Only the isolated subprocess invocation performs work.
        Some(other) => panic!("unknown CPU probe mode {other}"),
    }
}

fn check_accounting(clock: &cpu::Children) {
    let timing = measure(clock, || probe_child("child"));
    summary(&format!(
        "CPU accounting probe: {:.3} CPU s, {:.3} wall s",
        timing.cpu, timing.wall
    ));
    assert!(timing.cpu > 0.01, "grandchild CPU was not counted");
    assert!(timing.wall - timing.cpu > 0.4, "sleep was charged as CPU time");
}

fn summary(line: &str) {
    eprintln!("{line}");
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }
}

// SMT and cache contention can raise *CPU* time too. If a Linux run
// exceeded its limit, look for a quiet window before spending the retry.
// Use recent runnable counts instead of a one-minute average that can
// outlast a burst. No extra margin or exemption, even on a busy runner.
fn busy(sample: &str, cpus: usize) -> Option<bool> {
    let runnable: usize = sample
        .split_whitespace()
        .nth(3)?
        .split_once('/')?
        .0
        .parse()
        .ok()?;
    Some(runnable > (cpus / 2).max(1))
}

fn before_retry() {
    #[cfg(target_os = "linux")]
    {
        let Some(n) = std::thread::available_parallelism().ok().map(usize::from) else {
            return;
        };
        let congested = || {
            std::fs::read_to_string("/proc/loadavg")
                .ok()
                .and_then(|s| busy(&s, n))
                == Some(true)
        };
        if !congested() {
            return;
        }
        let mut quiet = 0;
        for seconds in 1..=120 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            quiet = if congested() { 0 } else { quiet + 1 };
            if quiet == 3 || seconds == 120 {
                summary(&format!(
                    "render budget: waited {seconds}s before retry, quiet samples {quiet}"
                ));
                break;
            }
        }
    }
}

#[test]
fn short_term_contention() {
    assert_eq!(busy("0 0 0 50/2300 3", 64), Some(true));
    assert_eq!(busy("100 100 100 1/100 3", 64), Some(false));
    assert_eq!(busy("0 0 0 1/100 3", 1), Some(false));
    assert_eq!(busy("unknown", 64), None);
}

#[test]
fn long_programs_render_within_budget() {
    let scale = match std::env::var("RV_RENDER_BUDGET").ok().as_deref() {
        Some("off") => {
            eprintln!("render budget skipped: RV_RENDER_BUDGET=off");
            return;
        }
        Some(f) => f
            .parse::<f64>()
            .unwrap_or_else(|_| panic!("RV_RENDER_BUDGET must be `off` or a factor, got {f:?}")),
        None => 1.0,
    };
    assert!(
        scale.is_finite() && scale > 0.0,
        "RV_RENDER_BUDGET factor must be finite and positive"
    );
    let plugin = installed_plugin()
        .expect("`cargo rv-plugin` is not installed: run `cargo install --locked --path rustviz-plugin`");
    match installed_profile(&plugin).as_deref() {
        Some("release") | None => {}
        Some(other) => {
            eprintln!(
                "render budget skipped: {} is a `{other}` build; the budgets are for a release build \
                 (`cargo install --locked --path rustviz-plugin`, without --debug)",
                plugin.display()
            );
            return;
        }
    }
    std::env::set_var("RV_RUNNER", "local");
    let clock = cpu::Children::new();
    check_accounting(&clock);
    let os = std::env::consts::OS;
    let mut over = Vec::new();
    let previous = std::env::var_os("RV3_TOOLTIP_V2");
    for (mode, v2) in [("V1 opt-out", false), ("default", true)] {
        if v2 {
            std::env::remove_var("RV3_TOOLTIP_V2");
        } else {
            std::env::set_var("RV3_TOOLTIP_V2", "0");
        }
        for (name, budget) in BUDGETS {
            let budget = budget * scale;
            let src = std::fs::read_to_string(shapes_dir().join(format!("{name}.rs"))).unwrap();
            let mut runs = vec![render_time(&clock, &src, v2)];
            if runs[0].cpu > budget {
                before_retry();
                runs.push(render_time(&clock, &src, v2));
            }
            let best = runs.iter().map(|s| s.cpu).fold(f64::INFINITY, f64::min);
            let shown: Vec<String> = runs
                .iter()
                .map(|s| format!("{:.2} CPU s ({:.2} wall s)", s.cpu, s.wall))
                .collect();
            summary(&format!(
                "render budget ({os}, {mode}): {name} ({} lines): {} (budget {budget:.1} CPU s)",
                src.lines().count(),
                shown.join(", then ")
            ));
            if best > budget {
                over.push(format!(
                    "{mode} {name}: {} against a budget of {budget:.1} CPU s",
                    shown.join(" and ")
                ));
            }
        }
    }
    match previous {
        Some(v) => std::env::set_var("RV3_TOOLTIP_V2", v),
        None => std::env::remove_var("RV3_TOOLTIP_V2"),
    }
    assert!(
        over.is_empty(),
        "rendering is over budget (both runs), see the table in this file's header:\n  {}",
        over.join("\n  ")
    );
}
