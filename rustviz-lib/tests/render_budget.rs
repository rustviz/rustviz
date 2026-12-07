//! Render-time budget for long programs (S0; crtri CR02, D76.4).
//!
//! The playground kills a render after `RV_INNER_TIMEOUT_SECS` (default
//! 18 s, `playground/runner/rv-runner.sh`). The longest shapes programs
//! must render well inside that on CI's runners, so a structural round
//! that makes rendering slower fails here instead of in the playground:
//!
//! | program | lines | budget |
//! |---|---|---|
//! | `shapes/cr_p27_big` | 184, one function | 18 s (the playground's timeout) |
//! | `shapes/v13_s39_big150` | 150, many functions | 6 s |
//!
//! Margin rule: the budget is the wall clock of one `Rustviz::new` (a fresh
//! crate, as the playground does). A render over budget is retried once and
//! the test fails only if both runs are over, so one noisy neighbour on a
//! shared runner doesn't fail it; a real slowdown does. The measured times
//! are written to the GitHub job summary (`$GITHUB_STEP_SUMMARY`) on every
//! CI run, and to stderr (`--nocapture`), so the margin can be watched.
//! Measured on 2026-12-07 at intR12 (`aaec22d1`), release plugin, Linux
//! (Threadripper 3970X): p27_big 13.5-13.6 s idle (load 1.5), 13.5-13.9 s
//! pinned to 4 cores (`taskset -c 0-3`, like a CI runner), 14.4 s during a
//! full gate at load 57; s39_big150 0.8 s throughout. So p27_big has about
//! 25% headroom; s39's budget is loose on purpose (a blow-up detector for
//! a many-function program, with room for slower Windows/macOS runners).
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
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("rustviz-plugin").join("tests").join("shapes")
}

/// The `cargo-rv-plugin` cargo would run: `$CARGO_HOME/bin` first, then
/// `PATH` (cargo's own lookup order for subcommands).
fn installed_plugin() -> Option<PathBuf> {
    let exe = format!("cargo-rv-plugin{}", std::env::consts::EXE_SUFFIX);
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(".cargo")));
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
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join(".crates2.json")).ok()?).ok()?;
    json["installs"]
        .as_object()?
        .iter()
        .find(|(k, _)| k.starts_with("rustviz-plugin "))
        .and_then(|(_, v)| v["profile"].as_str().map(str::to_owned))
}

fn render_secs(src: &str) -> f64 {
    let start = Instant::now();
    let rv = Rustviz::new(src).unwrap_or_else(|e| panic!("the plugin failed: {e}"));
    let secs = start.elapsed().as_secs_f64();
    assert!(rv.timeline_panel_string().contains("tooltip-trigger"), "rendered without annotations");
    secs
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

#[test]
fn long_programs_render_within_budget() {
    let scale = match std::env::var("RV_RENDER_BUDGET").ok().as_deref() {
        Some("off") => {
            eprintln!("render budget skipped: RV_RENDER_BUDGET=off");
            return;
        }
        Some(f) => f.parse::<f64>().unwrap_or_else(|_| panic!("RV_RENDER_BUDGET must be `off` or a factor, got {f:?}")),
        None => 1.0,
    };
    let plugin = installed_plugin().expect("`cargo rv-plugin` is not installed: run `cargo install --locked --path rustviz-plugin`");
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
    let os = std::env::consts::OS;
    let mut over = Vec::new();
    for (name, budget) in BUDGETS {
        let budget = budget * scale;
        let src = std::fs::read_to_string(shapes_dir().join(format!("{name}.rs"))).unwrap();
        let mut runs = vec![render_secs(&src)];
        if runs[0] > budget {
            runs.push(render_secs(&src));
        }
        let best = runs.iter().cloned().fold(f64::INFINITY, f64::min);
        let shown: Vec<String> = runs.iter().map(|s| format!("{s:.1} s")).collect();
        summary(&format!(
            "render budget ({os}): {name} ({} lines): {} (budget {budget:.1} s)",
            src.lines().count(),
            shown.join(", then ")
        ));
        if best > budget {
            over.push(format!("{name}: {} against a budget of {budget:.1} s", shown.join(" and ")));
        }
    }
    assert!(
        over.is_empty(),
        "rendering is over budget (both runs), see the table in this file's header:\n  {}",
        over.join("\n  ")
    );
}
