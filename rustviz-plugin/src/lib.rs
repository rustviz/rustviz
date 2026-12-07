// This file is based on the rust plugin example.
#![feature(
  rustc_private,
  min_specialization,
  unboxed_closures,
)]
// Clippy runs in CI with only these two lints (see the "clippy" step in
// .github/workflows/build.yml). std HashMap/HashSet iterate in a per-process
// random order, and letting that order reach the output made diagrams differ
// between runs (#211); clippy.toml lists the banned methods. Where the order
// provably can't matter, opt out on the smallest statement with
// `#[expect(clippy::..., reason = "...")]`.
#![deny(clippy::disallowed_methods, clippy::iter_over_hash_type)]

// Need to include rustc crates like this
// Haven't figured out how to ignore the red lines in rust-analyzer
extern crate rustc_ast;
extern crate rustc_driver;
extern crate rustc_data_structures;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_span;
extern crate rustc_borrowck;
extern crate polonius_engine;
extern crate rustc_mir_dataflow;
extern crate rustc_mir_transform;
extern crate rustc_abi;
extern crate rustc_session;


use std::{borrow::Cow, env};
use clap::Parser;
use rustc_plugin::{CrateFilter, RustcPlugin, RustcPluginArgs, Utf8Path};
use serde::{Deserialize, Serialize};
pub mod visitor;
pub mod plugin;
pub mod facts;
pub mod borrow_ends;
mod event_order;
mod end_placement;
pub mod utils;
pub mod expr_visitor;
pub mod annotations;
pub mod expr_visitor_utils;
pub mod approx_notes;
pub mod annotated_source_gen;
pub mod mir_data;
pub mod ref_flow;
pub mod rustviz_library;
pub mod svg_generator;
pub mod portable;
pub mod row_space;
pub mod ty_notes;


pub struct RVPlugin;

#[derive(Parser, Serialize, Deserialize, Debug)]
pub struct RVPluginArgs {
  #[arg(short, long)]
  write_to_cwd: bool, // write to cwd (from where the plugin is called)
  /// Source file to visualize, relative to the crate directory (e.g.
  /// `src/shapes.rs`). Must be a file the crate compiles. Defaults to the
  /// crate root (`src/lib.rs` or `src/main.rs`).
  #[arg(short, long)]
  file: Option<String>,
}


/// Every `cargo rv-plugin` run re-runs the driver on the crate's own
/// packages. Cargo's freshness check sees neither the plugin's arguments
/// (they reach the driver in an environment variable) nor the environment
/// variables that change the output (`RV_UNWIND_NOTES`, `RV3_FACTS`,
/// `RV3_CONTRACT`, ...), and a check it calls fresh doesn't run the driver
/// at all: the run would print nothing and exit 0 (cx-rv3-crtri CR09).
/// So drop the fingerprints of the workspace members (the crates the
/// driver visualizes) before cargo looks at them. Dependencies keep theirs:
/// cargo only runs the driver on workspace members, so they stay checked.
fn forget_cached_check(target_dir: &Utf8Path) {
  let fingerprints = target_dir.join("debug").join(".fingerprint");
  let Ok(entries) = std::fs::read_dir(&fingerprints) else { return };
  let members = workspace_member_names();
  for entry in entries.flatten() {
    let name = entry.file_name();
    let Some(name) = name.to_str() else { continue };
    // `<package name>-<16 hex digits>`.
    let Some((package, hash)) = name.rsplit_once('-') else { continue };
    if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && members.iter().any(|m| m == package) {
      let _ = std::fs::remove_dir_all(entry.path());
    }
  }
}

/// The package names of the workspace `cargo rv-plugin` runs in (all of
/// them, from `cargo metadata`; none if it fails, in which case `cli_main`
/// fails on the same command right after).
fn workspace_member_names() -> Vec<String> {
  let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let Ok(out) = std::process::Command::new(cargo)
    .args(["metadata", "--no-deps", "--offline", "--format-version", "1"])
    .stderr(std::process::Stdio::null())
    .output() else { return Vec::new() };
  let Ok(meta) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else { return Vec::new() };
  let members: Vec<&str> = meta["workspace_members"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).collect();
  meta["packages"].as_array().into_iter().flatten()
    .filter(|p| p["id"].as_str().is_some_and(|id| members.contains(&id)))
    .filter_map(|p| p["name"].as_str().map(str::to_owned))
    .collect()
}

// https://github.com/cognitive-engineering-lab/rustc_plugin
impl RustcPlugin for RVPlugin {
  type Args = RVPluginArgs;

  fn version(&self) -> Cow<'static, str> { 
    env!("CARGO_PKG_VERSION").into()
  }

  fn driver_name(&self) -> Cow<'static, str> {//which driver to use
    "rv-plugin-driver".into()
  }

  fn args(&self, target_dir: &Utf8Path) -> RustcPluginArgs<Self::Args> {
    let args = RVPluginArgs::parse_from(env::args().skip(1));//read command line arguments
    forget_cached_check(target_dir);
    let filter = CrateFilter::AllCrates; //decide which crate to compile
    RustcPluginArgs { args, filter }
  }


  //'run' is called when the plugin is executed by the Rust compiler
  fn run(
    self,
    compiler_args: Vec<String>, //vector of command line arguments
    plugin_args: Self::Args, //any plugin-specific arguments
  ) -> rustc_interface::interface::Result<()> {
    let mut compiler_args=compiler_args;
    compiler_args.extend(
      "-Z identify-regions -Z mir-opt-level=0 -Z track-diagnostics=yes -Z maximal-hir-to-mir-coverage --allow warnings"
      .split(' ')
      .map(|s| s.to_owned()),
    );
    let mut callbacks = RVCallbacks { args: plugin_args };
    rustc_driver::run_compiler(&compiler_args, &mut callbacks);
    Ok(())
  }
}

struct RVCallbacks {
  args: RVPluginArgs,
}

impl rustc_driver::Callbacks for RVCallbacks {

    fn config(&mut self, config: &mut rustc_interface::Config) {
      // You MUST configure rustc to ensure `get_body_with_borrowck_facts` will work.
      config.override_queries = Some(portable::override_queries);
    }

    fn after_analysis<'tcx>(
      &mut self,
      _compiler: &rustc_interface::interface::Compiler,
      tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
      match catch_plugin_panic(|| plugin::rv_visitor(tcx, &self.args)) {
        // allow compilation to continue.
        Ok(()) => rustc_driver::Compilation::Continue,
        Err(msg) => {
          // Report through rustc's own diagnostics rather than letting
          // the panic escape: cargo then prints a normal "could not
          // compile" summary instead of the panic, a backtrace hint and
          // the full driver command line.
          tcx.dcx().err(msg);
          rustc_driver::Compilation::Stop
        }
      }
    }
}

/// Stable prefix of the one-line message the plugin prints when it hits a
/// construct it can't handle. `rustviz-lib` matches on it to tell "RustViz
/// can't visualize this yet" apart from "this program doesn't compile";
/// keep the two in sync (`rustviz_lib::UNSUPPORTED_PREFIX`).
pub const UNSUPPORTED_PREFIX: &str = "rustviz: unsupported: ";

const ISSUES_URL: &str = "https://github.com/rustviz/rustviz/issues";

/// A body RustViz couldn't draw: the fact layer, the drawing model or the
/// renderer panicked on it. The render then fails with a message naming
/// the function (`UNSUPPORTED_PREFIX`); a body is never left out silently
/// (cx-rv3-crtri CR04/CR05).
#[derive(Clone, Debug, serde::Serialize)]
#[serde(into = "String")]
pub struct BodyFailure {
  /// The body's def path (`main`, `<P as Greet>::greet`).
  pub func: String,
  /// The panic's `file:line: message`.
  pub detail: String,
}

impl From<BodyFailure> for String {
  fn from(f: BodyFailure) -> String { format!("{}: {}", f.func, f.detail) }
}

impl BodyFailure {
  /// After a caught panic in `func`'s body: the panic the hook recorded.
  pub fn caught(func: &str, payload: &(dyn std::any::Any + Send)) -> Self {
    let recorded = LAST_PANIC.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    let detail = recorded.unwrap_or_else(|| payload.downcast_ref::<String>().cloned()
      .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
      .unwrap_or_else(|| "panic".into()));
    BodyFailure { func: func.to_owned(), detail }
  }

  /// Fail the render with this failure (`catch_plugin_panic` words it).
  pub fn fail(self) -> ! {
    std::panic::panic_any(self)
  }
}

/// A test-only way to make a body fail (`BodyFailure`): set
/// `(phase, def path)`, and `maybe_fail(phase, func)` panics there.
#[cfg(test)]
pub(crate) static FAIL_BODY: std::sync::Mutex<Option<(&'static str, String)>> = std::sync::Mutex::new(None);

/// See `FAIL_BODY`. (No-op outside unit tests.)
#[inline]
pub(crate) fn maybe_fail(_phase: &'static str, _func: &str) {
  #[cfg(test)]
  if FAIL_BODY.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_some_and(|(p, f)| *p == _phase && f == _func) {
    panic!("injected failure in {_phase}");
  }
}

/// Panic message and location captured by the hook in `catch_plugin_panic`.
static LAST_PANIC: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Forget a panic that was caught and handled inside the plugin run (a
/// fact-layer body), so a later panic is the one reported.
pub fn forget_last_panic() {
  LAST_PANIC.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
}

/// Developers get the stock panic output (and a backtrace, with
/// `RUST_BACKTRACE=1`) by setting `RUSTVIZ_DEBUG=1` or `RUST_BACKTRACE`.
fn want_full_panic_output() -> bool {
  let set = |k: &str| env::var(k).is_ok_and(|v| !v.is_empty() && v != "0");
  set("RUSTVIZ_DEBUG") || set("RUST_BACKTRACE")
}

/// A short reason a student can read for a plugin panic. Our own
/// `panic!("internal state: ...")` guards say what went wrong; the std
/// messages from an `unwrap()` / `expect()` / index on a missing entry
/// ("called `Option::unwrap()` on a `None` value") say nothing, so those
/// are replaced by a generic reason (the file:line is kept for maintainers).
fn friendly_reason(msg: &str) -> String {
  if let Some(rest) = msg.strip_prefix("internal state: ") {
    return rest.to_string();
  }
  if let Some(rest) = msg.strip_prefix("unsupported: ") {
    return rest.to_string();
  }
  if msg.starts_with("called `Option::unwrap()`") || msg.starts_with("called `Result::unwrap()`") {
    return "an internal lookup found nothing where RustViz expected something".to_string();
  }
  msg.to_string()
}

/// Run `f`, turning a panic into the one-line `rustviz: unsupported: ...`
/// message. The panic hook is swapped only for the duration of `f`, so
/// rustc's own handling of panics elsewhere is unchanged.
fn catch_plugin_panic(f: impl FnOnce()) -> Result<(), String> {
  use std::{panic, sync::Arc};

  let verbose = want_full_panic_output();
  let prev: Arc<dyn Fn(&panic::PanicHookInfo<'_>) + Send + Sync> = Arc::from(panic::take_hook());
  let prev_in_hook = Arc::clone(&prev);
  panic::set_hook(Box::new(move |info| {
    let msg = info
      .payload()
      .downcast_ref::<&str>()
      .map(|s| (*s).to_string())
      .or_else(|| info.payload().downcast_ref::<String>().cloned())
      .unwrap_or_else(|| "unknown panic".to_string());
    let loc = info.location().map(|l| {
      let file = std::path::Path::new(l.file())
        .file_name()
        .map_or_else(|| l.file().to_string(), |f| f.to_string_lossy().into_owned());
      format!("{}:{}", file, l.line())
    });
    // (Without the marks of a same-named variable's column, #598.)
    let msg = crate::expr_visitor_utils::display_text(&friendly_reason(&msg));
    let mut slot = LAST_PANIC.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.is_none() {
      *slot = Some(match loc {
        Some(loc) => format!("{}: {}", loc, msg),
        None => msg,
      });
    }
    drop(slot);
    if verbose {
      prev_in_hook(info);
    }
  }));

  let result = panic::catch_unwind(panic::AssertUnwindSafe(f));
  panic::set_hook(Box::new(move |info| prev(info)));

  result.map_err(|payload| {
    let one_line = |detail: &str| {
      // Keep it on one line: rustviz-lib looks for the prefix line-wise.
      let detail: String = detail.split_whitespace().collect::<Vec<_>>().join(" ");
      match detail.char_indices().nth(300) {
        Some((i, _)) => format!("{}...", &detail[..i]),
        None => detail,
      }
    };
    if let Some(failure) = payload.downcast_ref::<BodyFailure>() {
      forget_last_panic();
      return format!(
        "{}RustViz can't visualize this program yet: it couldn't draw `{}` (internal error at {}). \
         Please report it at {} with your snippet.",
        UNSUPPORTED_PREFIX, failure.func, one_line(&failure.detail), ISSUES_URL
      );
    }
    let detail = LAST_PANIC
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .take()
      .unwrap_or_else(|| "unknown panic".to_string());
    let detail = one_line(&detail);
    format!(
      "{}RustViz can't visualize this program yet (internal error at {}). \
       Please report it at {} with your snippet.",
      UNSUPPORTED_PREFIX, detail, ISSUES_URL
    )
  })
}


 
#[cfg(test)]
mod body_failure_tests {
  use super::*;

  /// Render `tests/<fixture>.rs` the way the driver does, returning
  /// `catch_plugin_panic`'s result.
  fn render(fixture: &str) -> Result<(), String> {
    struct Run(Option<Result<(), String>>);
    impl rustc_driver::Callbacks for Run {
      fn config(&mut self, cfg: &mut rustc_interface::Config) {
        cfg.override_queries = Some(portable::override_queries);
      }
      fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: rustc_middle::ty::TyCtxt<'tcx>) -> rustc_driver::Compilation {
        let args = RVPluginArgs::parse_from(["rv-plugin"]);
        self.0 = Some(catch_plugin_panic(|| plugin::rv_visitor(tcx, &args)));
        rustc_driver::Compilation::Stop
      }
    }
    let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
    let path = format!("{}/tests/{fixture}.rs", env!("CARGO_MANIFEST_DIR"));
    let args = ["rustc", &path, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(), "--edition=2021",
      "-Awarnings", "-Zidentify-regions", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
    let mut run = Run(None);
    rustc_driver::run_compiler(&args, &mut run);
    run.0.expect("after_analysis ran")
  }

  /// cx-rv3-crtri CR04/CR05: a body whose facts or drawing model panics
  /// fails the whole render with the `UNSUPPORTED_PREFIX` message naming
  /// it; it used to be left out of the picture with no word (CR04: the
  /// fact layer's `errors` were never read; CR05: the model's panic was
  /// caught and the body skipped).
  #[test]
  fn a_failing_body_fails_the_render_and_is_named() {
    let fixture = "trait_default_method_drawn";
    assert_eq!(render(fixture), Ok(()));
    for phase in ["facts", "model"] {
      *FAIL_BODY.lock().unwrap() = Some((phase, "Greet::greet".to_owned()));
      let got = render(fixture);
      FAIL_BODY.lock().unwrap().take();
      let msg = got.expect_err(phase);
      assert!(msg.starts_with(UNSUPPORTED_PREFIX), "{phase}: {msg}");
      assert!(msg.contains("it couldn't draw `Greet::greet`"), "{phase}: {msg}");
    }
  }
}
