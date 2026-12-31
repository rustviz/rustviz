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
extern crate rustc_lexer;
extern crate rustc_middle;
extern crate rustc_span;
extern crate rustc_session;
extern crate rustc_borrowck;
extern crate polonius_engine;
extern crate rustc_mir_dataflow;
extern crate rustc_mir_transform;
extern crate rustc_abi;


use std::{borrow::Cow, env};
use clap::Parser;
use rustc_plugin::{CrateFilter, RustcPlugin, RustcPluginArgs, Utf8Path};
use serde::{Deserialize, Serialize};
use rustc_utils::mir::borrowck_facts;
pub mod visitor;
pub mod plugin;
mod steps;
pub mod facts;
pub mod borrow_ends;
mod event_order;
mod end_placement;
pub mod utils;
pub mod expr_visitor;
pub mod expr_visitor_utils;
pub mod approx_notes;
pub mod annotated_source_gen;
pub mod mir_data;
pub mod ref_flow;
pub mod rustviz_library;
pub mod svg_generator;


pub use steps::selection::cli;
#[derive(Default)]
pub struct RVPlugin<'a> {
  stage: Option<&'a std::cell::OnceCell<tempfile::TempDir>>,
}

#[derive(Parser, Serialize, Deserialize, Debug)]
pub struct RVPluginArgs {
  #[arg(short, long)]
  write_to_cwd: bool, // write to cwd (from where the plugin is called)
  /// Source file to visualize, relative to the crate directory (e.g.
  /// `src/shapes.rs`). Must be a file the crate compiles. Defaults to the
  /// crate root (`src/lib.rs` or `src/main.rs`).
  #[arg(short, long)]
  file: Option<String>,
  /// Print a lesson trace as JSON for the selected file.
  #[arg(long, value_enum, conflicts_with = "write_to_cwd")]
  #[serde(default)]
  lesson: Option<steps::Trace>,
  #[arg(skip)]
  #[serde(default, skip_serializing_if = "Option::is_none")]
  stage: Option<std::path::PathBuf>,
}


/// Cargo doesn't know the plugin's arguments (they reach the driver in an
/// environment variable), so after a run with different arguments, such as
/// another `--file`, `cargo check` would call the build fresh and never run
/// the driver. Remember the last arguments next to the build and, when they
/// change, drop cargo's fingerprints so the next check re-runs the driver.
fn forget_cached_check_if_args_changed(target_dir: &Utf8Path, args: &RVPluginArgs) {
  let Ok(now) = serde_json::to_string(args) else { return };
  // The fact dump is asked for by environment (`RV3_FACTS`), which cargo's
  // freshness check doesn't see: a change of it reruns the driver too.
  let now = format!("{now} RV3_FACTS={:?}", env::var_os("RV3_FACTS"));
  let stamp = target_dir.join("rv-last-args");
  if std::fs::read_to_string(&stamp).ok().as_deref() == Some(now.as_str()) {
    return;
  }
  let _ = std::fs::remove_dir_all(target_dir.join("debug").join(".fingerprint"));
  let _ = std::fs::create_dir_all(target_dir);
  let _ = std::fs::write(&stamp, now);
}

// https://github.com/cognitive-engineering-lab/rustc_plugin
impl RustcPlugin for RVPlugin<'_> {
  type Args = RVPluginArgs;

  fn version(&self) -> Cow<'static, str> { 
    env!("CARGO_PKG_VERSION").into()
  }

  fn driver_name(&self) -> Cow<'static, str> {//which driver to use
    "rv-plugin-driver".into()
  }

  fn args(&self, target_dir: &Utf8Path) -> RustcPluginArgs<Self::Args> {
    let mut args = RVPluginArgs::parse_from(env::args().skip(1));
    forget_cached_check_if_args_changed(target_dir, &args);
    let filter = if let (Some(_), Some(cell)) = (args.lesson, self.stage) {
      if let Err(e) = steps::selection::prepare(&mut args, cell) {
        clap::Error::raw(clap::error::ErrorKind::Io, format!("rustviz: {e}\n")).exit();
      }
      CrateFilter::OnlyWorkspace
    } else {
      CrateFilter::AllCrates
    };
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
      config.override_queries = Some(borrowck_facts::override_queries);
      if self.args.stage.is_some() {
        steps::selection::track(config);
      }
    }

    fn after_analysis<'tcx>(
      &mut self,
      _compiler: &rustc_interface::interface::Compiler,
      tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
      match catch_plugin_panic(|| match self.args.lesson {
        Some(trace) => steps::emit(tcx, &self.args, trace),
        None => plugin::rv_visitor(tcx, &self.args),
      }) {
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

  result.map_err(|_| {
    let detail = LAST_PANIC
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .take()
      .unwrap_or_else(|| "unknown panic".to_string());
    // Keep it on one line: rustviz-lib looks for the prefix line-wise.
    let detail: String = detail.split_whitespace().collect::<Vec<_>>().join(" ");
    let detail = match detail.char_indices().nth(300) {
      Some((i, _)) => format!("{}...", &detail[..i]),
      None => detail,
    };
    format!(
      "{}RustViz can't visualize this program yet (internal error at {}). \
       Please report it at {} with your snippet.",
      UNSUPPORTED_PREFIX, detail, ISSUES_URL
    )
  })
}


 