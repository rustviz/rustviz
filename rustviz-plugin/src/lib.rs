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
extern crate rustc_lexer;
extern crate rustc_driver;
extern crate rustc_data_structures;
extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_index;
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
pub(crate) mod plugin;
pub(crate) mod checker;
pub(crate) mod drawing;
pub(crate) mod rustviz_library;
use checker::{budget::{self,TooLarge,WhyLeftOut},session};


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
/// variables that change the output (`RV_CLAIMS`, `RV3_FACTS`,
/// ...), and a check it calls fresh doesn't run the driver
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
    // Said twice on purpose. A project's incremental cache can be from an
    // earlier plugin, for which `shallow_lint_levels_on` had another result
    // (`checker::mutability::levels`): rustc takes that for a bug of its own and stops.
    // It leaves a cache alone that was made with other lint flags.
    compiler_args.extend(["--allow", "warnings"].map(str::to_owned));
    // rustc exposes region membership only in the NLL dump: all of its MIR
    // as text, for a large function most of the time. The page doesn't read
    // it, only the inventory for the tests does. Use a private directory for
    // this invocation, removed on drop.
    let dump = env::var_os("RV3_RUSTC_EVENTS").and_then(|_| tempfile::tempdir().ok());
    if let Some(path) = dump.as_ref().and_then(|dir| dir.path().to_str()) {
      compiler_args.extend(["-Zdump-mir=nll".into(), "-Zdump-mir-graphviz=no".into(),
                            format!("-Zdump-mir-dir={path}")]);
    }
    let mut callbacks = RVCallbacks { args: plugin_args, blocks:vec![] };
    rustc_driver::run_compiler(&compiler_args, &mut callbacks);
    Ok(())
  }
}

struct RVCallbacks {
  args: RVPluginArgs,
  blocks: Vec<serde_json::Value>,
}

impl rustc_driver::Callbacks for RVCallbacks {

    fn config(&mut self, config: &mut rustc_interface::Config) {
      config.override_queries = Some(if self.args.file.is_some() {
          session::install::<true>
      } else {
          session::install::<false>
      });
      // The plugin runs with `--allow warnings`, so a warning that an
      // `#[expect(..)]` waits for may never come. That mustn't fail a crate
      // that denies unfulfilled expectations and that plain rustc accepts.
      config.lint_caps.insert(
        rustc_session::lint::LintId::of(rustc_session::lint::builtin::UNFULFILLED_LINT_EXPECTATIONS),
        rustc_session::lint::Level::Allow);
    }

    fn after_crate_root_parsing(
        &mut self, _: &rustc_interface::interface::Compiler, krate: &mut rustc_ast::Crate
    ) -> rustc_driver::Compilation {
        if std::env::var("RV3_BORDERS").as_deref()==Ok("syntax") {
            self.blocks=checker::inventory::borders::syntax(krate);
        }
        rustc_driver::Compilation::Continue
    }

    // A separate resolver-only pass for the insertion tests. Even
    // `let _ = x` can extend a lifetime. Never ask for its borrowck MIR.
    fn after_expansion<'tcx>(
      &mut self,
      _compiler: &rustc_interface::interface::Compiler,
      tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
      if std::env::var("RV3_BORDERS").as_deref()==Ok("expanded") {
        let (_,krate)=&*tcx.resolver_for_lowering().borrow();
        println!("{}",serde_json::to_string(&checker::inventory::borders::syntax(krate)).unwrap());
        return rustc_driver::Compilation::Stop;
      }
      if std::env::var("RV3_BORDERS").as_deref()==Ok("syntax") {
        // The initial parse has the unexpanded statements. Expansion
        // also parses the blocks passed as arguments to a macro.
        let (_,krate)=&*tcx.resolver_for_lowering().borrow();
        let seen=self.blocks.iter().filter_map(|b|b[0][0].as_u64()).collect::<std::collections::BTreeSet<_>>();
        self.blocks.extend(checker::inventory::borders::syntax(krate).into_iter()
            .filter(|b|!seen.contains(&b[0][0].as_u64().unwrap())));
        println!("{}",serde_json::to_string(&self.blocks).unwrap());
        return rustc_driver::Compilation::Stop;
      }
      if std::env::var("RV3_SURVEY").as_deref() != Ok("resolve") {
        return rustc_driver::Compilation::Continue;
      }
      let names = checker::inventory::anchors::Names::scan(tcx);
      println!("{}", serde_json::to_string(&names.resolved()).unwrap());
      rustc_driver::Compilation::Stop
    }

    fn after_analysis<'tcx>(
      &mut self,
      _compiler: &rustc_interface::interface::Compiler,
      tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
      let _session = session::SessionGuard;
      match catch_plugin_panic(|| plugin::rv_visitor(tcx, &self.args)) {
        // allow compilation to continue.
        Ok(()) => rustc_driver::Compilation::Continue,
        Err(msg) => {
          // Report through rustc's own diagnostics rather than letting
          // the panic escape: cargo then prints a normal "could not
          // compile" summary instead of the panic, a backtrace hint and
          // the full driver command line.
          // (An empty message: rustc has reported an error of the program's
          // already, one `cargo check` doesn't look for but a build does.)
          if !msg.is_empty() { tcx.dcx().err(msg); }
          tcx.dcx().abort_if_errors();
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

/// A construct RustViz declines to draw on purpose
/// (an `async` body nothing explains):
/// `reason` says which ("or-patterns that … aren't supported yet"). The
/// function it is in is left out and the page gives the reason; with
/// `RV3_STRICT`, or where it is in none, the render fails with
/// "RustViz can't visualize this program yet: <reason>.",
/// not with a crash's "internal error at …" and "Please report it"
/// (walkthrough item 7): the limitation is known and has its issue.
#[derive(Debug)]
pub struct Refusal(pub String);

/// Refuse the program (see `Refusal`).
pub fn refuse(reason: String) -> ! {
  std::panic::panic_any(Refusal(reason))
}

/// A body RustViz couldn't draw: the fact layer, the drawing model or the
/// renderer panicked on it. The function is then left out and the page says
/// so (`plugin::rv_visitor`); a body is never left out silently (cx-rv3-crtri
/// CR04/CR05). With `RV3_STRICT` set, as in this repository's tests
/// (`.cargo/config.toml`), the render fails with a message naming the
/// function (`UNSUPPORTED_PREFIX`).
#[derive(Clone, Debug, serde::Serialize)]
#[serde(into = "String")]
pub struct BodyFailure {
  /// The body's def path (`main`, `<P as Greet>::greet`).
  pub func: String,
  /// The panic's `file:line: message`.
  pub detail: String,
  /// The body, and whether rustc reported an error of its own on it: then
  /// the program is at fault and nothing is left out.
  def: Option<rustc_hir::def_id::LocalDefId>,
  compile_error: bool,
}

impl From<BodyFailure> for String {
  fn from(f: BodyFailure) -> String { format!("{}: {}", f.func, f.detail) }
}

impl BodyFailure {
  pub(crate) fn incomplete(func:&str,reason:&drawing::Incomplete)->Self {
    Self {func:func.to_owned(),detail:format!("{reason:?}"),def:budget::current(),compile_error:false}
  }

  /// After a caught panic in `func`'s body: the panic the hook recorded.
  pub fn caught(func: &str, payload: &(dyn std::any::Any + Send)) -> Self {
    let recorded = LAST_PANIC.take();
    let detail = recorded.unwrap_or_else(|| payload.downcast_ref::<String>().cloned()
      .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
      .unwrap_or_else(|| "panic".into()));
    BodyFailure { func: func.to_owned(), detail, def: budget::current(), compile_error: payload.is::<rustc_data_structures::FatalErrorMarker>() }
  }

  /// The failure behind the panic that ended a render, if it can be told
  /// which body it was in.
  fn of_render(tcx: rustc_middle::ty::TyCtxt<'_>, payload: &(dyn std::any::Any + Send)) -> Option<Self> {
    if let Some(failure) = payload.downcast_ref::<BodyFailure>() { return Some(failure.clone()); }
    let def = budget::current()?;
    Some(Self::caught(&tcx.def_path_str(def.to_def_id()), payload))
  }

  /// Whether the failure is rustc's error on the program, so that nothing is
  /// to be left out. Not where the program brings its own `core`
  /// (`#![no_core]`) without all the traits the plugin asks rustc about.
  fn is_the_programs(&self, tcx: rustc_middle::ty::TyCtxt<'_>) -> bool {
    self.compile_error && tcx.lang_items().freeze_trait().is_some()
  }

  /// Fail the render with this failure (`catch_plugin_panic` words it).
  pub fn fail(self) -> ! {
    std::panic::panic_any(self)
  }
}

/// A test-only way to make a body fail (`BodyFailure`): set
/// `(phase, def path)`, and `maybe_fail(phase, func)` panics there. With a
/// panel's name (`code`, `timeline`) as the phase, that panel's V2 text fails.
#[cfg(test)]
pub(crate) static FAIL_BODY: std::sync::Mutex<Option<(&'static str, String)>> = std::sync::Mutex::new(None);

/// Whether `FAIL_BODY` names this phase and body. (Never outside unit tests.)
#[inline]
pub(crate) fn injected(_phase: &str, _func: &str) -> bool {
  #[cfg(test)]
  return FAIL_BODY.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_some_and(|(p, f)| *p == _phase && f == _func);
  #[cfg(not(test))]
  false
}

/// See `FAIL_BODY`. (No-op outside unit tests.)
#[inline]
pub(crate) fn maybe_fail(phase: &'static str, func: &str) {
  if injected(phase, func) {
    panic!("injected failure in {phase}");
  }
}

/// Run `render` until it comes through, each time without the function the
/// last run panicked in; the names of the functions left out.
pub(crate) fn leaving_out_failures<T>(tcx: rustc_middle::ty::TyCtxt<'_>, render: impl FnMut() -> T) -> T {
  let strict = env::var_os("RV3_STRICT").is_some_and(|v| !v.is_empty() && v != "0");
  leaving_out_failures_unless(tcx, strict, render)
}

fn leaving_out_failures_unless<T>(tcx: rustc_middle::ty::TyCtxt<'_>, strict: bool, mut render: impl FnMut() -> T) -> T {
  loop {
    budget::restart();
    let payload = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut render)) {
      Ok(done) => return done,
      Err(payload) => payload,
    };
    let failure = BodyFailure::of_render(tcx, &*payload).filter(|f| payload.is::<TooLarge>() || !strict && !f.is_the_programs(tcx));
    let Some((failure, def)) = failure.and_then(|f| f.def.map(|d| (f, d))) else { std::panic::resume_unwind(payload) };
    let why = if let Some(Refusal(reason)) = payload.downcast_ref() {
      WhyLeftOut::Refused(rustviz_page::code::display_text(reason))
    } else if payload.is::<TooLarge>() {
      WhyLeftOut::TooLarge
    } else {
      eprintln!("rustviz: left out `{}`: internal error at {}", failure.func, failure.detail);
      WhyLeftOut::Failed
    };
    if !session::leave_out(tcx, def, why) { std::panic::resume_unwind(payload) }
    forget_last_panic();
    // (rustc's `bug!` counts as an error of the program, which has none: the
    // render starts after the analysis went through.)
    tcx.dcx().reset_err_count();
  }
}

thread_local! {
  // catch_unwind and the body catchers consume the panic raised on
  // their own thread. A process-wide slot could report an unrelated
  // thread's assertion as the reason this render failed.
  static LAST_PANIC: std::cell::Cell<Option<String>> = const { std::cell::Cell::new(None) };
}

/// Forget a panic that was caught and handled inside the plugin run (a
/// fact-layer body), so a later panic is the one reported.
pub fn forget_last_panic() {
  LAST_PANIC.take();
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

  // Rust's hook belongs to the process. Two in-process renders must
  // install and restore it in pairs. Leave all other threads with
  // the hook they had before this render started.
  static HOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
  let _guard = HOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
  let owner = std::thread::current().id();
  forget_last_panic();
  let verbose = want_full_panic_output();
  let prev: Arc<dyn Fn(&panic::PanicHookInfo<'_>) + Send + Sync> = Arc::from(panic::take_hook());
  let prev_in_hook = Arc::clone(&prev);
  panic::set_hook(Box::new(move |info| {
    if std::thread::current().id() != owner {
      return prev_in_hook(info);
    }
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
    let msg = rustviz_page::code::display_text(&friendly_reason(&msg));
    let detail = LAST_PANIC.take().unwrap_or_else(|| match loc {
      Some(loc) => format!("{}: {}", loc, msg),
      None => msg,
    });
    LAST_PANIC.set(Some(detail));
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
    if let Some(Refusal(reason)) = payload.downcast_ref::<Refusal>() {
      forget_last_panic();
      let reason = one_line(&rustviz_page::code::display_text(reason));
      return format!("{}RustViz can't visualize this program yet: {}.", UNSUPPORTED_PREFIX, reason.trim_end_matches('.'));
    }
    let failure = payload.downcast_ref::<BodyFailure>();
    if payload.is::<rustc_data_structures::FatalErrorMarker>() || failure.is_some_and(|f| f.compile_error) {
      forget_last_panic();
      return String::new();
    }
    if let Some(failure) = failure {
      forget_last_panic();
      return format!(
        "{}RustViz can't visualize this program yet: it couldn't draw `{}` (internal error at {}). \
         Please report it at {} with your snippet.",
        UNSUPPORTED_PREFIX, failure.func, one_line(&failure.detail), ISSUES_URL
      );
    }
    let detail = LAST_PANIC.take().unwrap_or_else(|| "unknown panic".to_string());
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

  /// Held by a test that sets `FAIL_BODY`: it is the whole process's, and
  /// tests run side by side.
  static FAILING: std::sync::Mutex<()> = std::sync::Mutex::new(());

  /// `catch_plugin_panic`'s result on `tests/<fixture>.rs`.
  fn render(fixture: &str) -> Result<(), String> {
    with_tcx(fixture, |tcx| {
      let args = RVPluginArgs::parse_from(["rv-plugin"]);
      catch_plugin_panic(|| plugin::rv_visitor(tcx, &args))
    })
  }

  /// Run `f` on `tests/<fixture>.rs` where the driver renders.
  pub(crate) fn with_tcx<T: Send>(fixture: &str, f: impl FnOnce(rustc_middle::ty::TyCtxt<'_>) -> T + Send) -> T {
    with_tcx_at(&format!("{}/tests/{fixture}.rs", env!("CARGO_MANIFEST_DIR")), f)
  }

  pub(crate) fn with_tcx_at<T: Send>(path: &str, f: impl FnOnce(rustc_middle::ty::TyCtxt<'_>) -> T + Send) -> T {
    with_tcx_as(path, "bin", f)
  }

  pub(crate) fn with_tcx_as<T: Send>(path: &str, kind: &str, f: impl FnOnce(rustc_middle::ty::TyCtxt<'_>) -> T + Send) -> T {
    struct Run<F, T>(Option<F>, Option<T>);
    impl<T: Send, F: FnOnce(rustc_middle::ty::TyCtxt<'_>) -> T + Send> rustc_driver::Callbacks for Run<F, T> {
      fn config(&mut self, cfg: &mut rustc_interface::Config) {
        cfg.override_queries = Some(session::install::<false>);
      }
      fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: rustc_middle::ty::TyCtxt<'tcx>) -> rustc_driver::Compilation {
        let _session = session::SessionGuard;
        self.1 = self.0.take().map(|f| f(tcx));
        rustc_driver::Compilation::Stop
      }
    }
    let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
    let args = ["rustc", path, "--crate-type", kind, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(), "--edition=2024",
      "-Awarnings", "-Zidentify-regions", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
    // (The checked texts read rustc's region dump, as the driver asks for it.)
    let dump = tempfile::tempdir().unwrap();
    let args: Vec<String> = args.into_iter().chain(["-Zdump-mir=nll".into(), "-Zdump-mir-graphviz=no".into(),
      format!("-Zdump-mir-dir={}", dump.path().display())]).collect();
    let mut run = Run(Some(f), None);
    rustc_driver::run_compiler(&args, &mut run);
    run.1.expect("after_analysis ran")
  }

  /// cx-rv3-crtri CR04/CR05: a body whose facts or drawing model panics
  /// fails the whole render with the `UNSUPPORTED_PREFIX` message naming
  /// it; it used to be left out of the picture with no word (CR04: the
  /// fact layer's `errors` were never read; CR05: the model's panic was
  /// caught and the body skipped).
  #[test]
  fn a_failing_body_fails_the_render_and_is_named() {
    let _alone = FAILING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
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

  /// What a reader gets (no `RV3_STRICT`): the page without that function,
  /// whichever stage it failed in, and once around for a second one.
  #[test]
  fn a_failing_body_is_left_out_and_the_page_says_so() {
    let _alone = FAILING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let tries = std::sync::Mutex::new(Vec::new());
    let run = |fail: &'static str| with_tcx("trait_default_method_drawn", |tcx| {
      let args = RVPluginArgs::parse_from(["rv-plugin"]);
      leaving_out_failures_unless(tcx, false, || {
        tries.lock().unwrap().push(fail);
        *FAIL_BODY.lock().unwrap() = Some((fail, "Greet::greet".to_owned()));
        let page = plugin::render_crate(tcx, &args).expect("a page").1;
        FAIL_BODY.lock().unwrap().take();
        page
      })
    });
    for phase in ["facts", "model"] {
      let page = run(phase);
      assert_eq!(page.notes, ["RustViz couldn't draw this function: `Greet::greet`. Please report it at https://github.com/rustviz/rustviz/issues."]);
      assert!(page.panels.timeline_panel.contains("tooltip-trigger"), "{phase}: the other functions are drawn");
    }
    assert_eq!(*tries.lock().unwrap(), ["facts", "facts", "model", "model"]);
  }

  /// A function left out must not make a caption of another function false.
  /// Renders each program in `RV3_LEAVE_OUT_LIST` (a file with paths) once in
  /// full and once without each of its functions, and writes to
  /// `RV3_LEAVE_OUT_TO` every caption only the smaller page has. To be read:
  /// fewer captions are fine. (scripts/no_crash/README.md)
  #[test]
  #[ignore = "an audit over many programs; needs RV3_LEAVE_OUT_LIST"]
  fn captions_without_each_function() {
    use std::{collections::BTreeSet, io::Write};
    let captions = |svg: &str| svg.split("data-tooltip-text=\"").skip(1)
      .map(|c| c[..c.find('"').unwrap()].to_owned()).collect::<BTreeSet<_>>();
    let list = std::fs::read_to_string(env::var("RV3_LEAVE_OUT_LIST").unwrap()).unwrap();
    let mut out = std::fs::File::create(env::var("RV3_LEAVE_OUT_TO").unwrap()).unwrap();
    for path in list.lines() {
      let render = |name: Option<&str>| with_tcx_at(path, |tcx| {
        let args = RVPluginArgs::parse_from(["rv-plugin"]);
        let names: Vec<_> = checker::inventory::owners(tcx).into_iter().filter(|d| !tcx.is_closure_like(d.to_def_id()))
          .map(|d| (tcx.def_path_str(d.to_def_id()), d)).collect();
        if let Some(name) = name {
          let d = names.iter().find(|(n, _)| n == name).unwrap().1;
          assert!(session::leave_out(tcx, d, WhyLeftOut::Failed));
        }
        let page = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| plugin::render_crate(tcx, &args)));
        let page = page.ok().flatten().map(|(_, rv)| (captions(&rv.panels.timeline_panel), rv.warnings.clone()));
        (names.into_iter().map(|(n, _)| n).collect::<Vec<_>>(), page)
      });
      let (names, Some((full, _))) = render(None) else { writeln!(out, "{path}\t-\tNO PAGE IN FULL").unwrap(); continue };
      if names.len() < 2 { continue; }
      for name in &names {
        match render(Some(name)).1 {
          None => writeln!(out, "{path}\t{name}\tNO PAGE").unwrap(),
          Some((_, warnings)) if !warnings.is_empty() => writeln!(out, "{path}\t{name}\tWARNING {warnings:?}").unwrap(),
          Some((some, _)) => {
            writeln!(out, "{path}\t{name}\tpage: {} captions of {}", some.intersection(&full).count(), full.len()).unwrap();
            for new in some.difference(&full) { writeln!(out, "{path}\t{name}\tNEW {new}").unwrap(); }
          }
        }
      }
    }
  }

  /// Walkthrough item 7: a deliberate refusal (`check_unsupported`) reads
  /// "RustViz can't visualize this program yet: <reason>.", with no crash
  /// framing; a real panic keeps "internal error at <file:line>" and the
  /// request to report it.
  #[test]
  fn refusals_are_not_worded_as_crashes() {
    // The checker accepts this program. The two assignments to the
    // pattern binding used to be outside the renderer's model. Keep the
    // exact refusal formatting check with the former reason as input.
    assert_eq!(render("refused/or_pattern_mut_ref"),Ok(()));
    let msg = catch_plugin_panic(|| refuse("or-patterns that bind the mutable reference `r` from different places in the value being matched aren't supported yet".into())).expect_err("an explicit refusal fails");
    assert_eq!(msg, format!("{UNSUPPORTED_PREFIX}RustViz can't visualize this program yet: or-patterns that bind the mutable \
      reference `r` from different places in the value being matched aren't supported yet."));
    let crash = catch_plugin_panic(|| panic!("internal state: no column for x")).expect_err("a panic fails");
    assert!(crash.starts_with(&format!("{UNSUPPORTED_PREFIX}RustViz can't visualize this program yet (internal error at lib.rs:")), "{crash}");
    assert!(crash.ends_with(": no column for x). Please report it at https://github.com/rustviz/rustviz/issues with your snippet."), "{crash}");
  }

  #[test]
  fn render_crash_keeps_its_own_panic_detail() {
    // A simultaneous #[should_panic] can invoke the process hook
    // first. Make the ordering deterministic, without a timer.
    let crash = catch_plugin_panic(|| {
      let other = std::thread::spawn(|| panic!("other thread's assertion"));
      assert!(other.join().is_err());
      panic!("internal state: current render");
    }).expect_err("the render failed");
    assert!(crash.starts_with(&format!("{UNSUPPORTED_PREFIX}RustViz can't visualize this program yet (internal error at lib.rs:")), "{crash}");
    assert!(crash.ends_with(": current render). Please report it at https://github.com/rustviz/rustviz/issues with your snippet."), "{crash}");
  }
}

#[cfg(test)]
mod render_ctx_tests {
  use super::*;
  use std::path::PathBuf;

  const CRATE_A: &str = "n2_note_lanes";
  const CRATE_B: &str = "shadow_matrix_scopes";

  fn explanation(fixture: &str, start: &str) -> serde_json::Value {
    let page: serde_json::Value =
      serde_json::from_slice(&render_with_edition(fixture, "--edition=2024")).unwrap();
    let doc = roxmltree::Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let node = doc.descendants().find(|e|
      e.attribute("data-rv-id").is_some_and(|id| id.starts_with(start))
    ).unwrap_or_else(|| panic!("missing {start} on {fixture}"));
    serde_json::from_str(node.attribute("data-rv-details").unwrap()).unwrap()
  }

  #[test]
  fn a_skipped_lender_leaves_the_other_end_of_the_move_and_borrow_visible() {
    let fixture="inline/tooltip_explicit_skip_cannot_hide_either_visible_endpoint";
    let page:serde_json::Value=serde_json::from_slice(&render_with_edition(fixture,"--edition=2024")).unwrap();
    let doc=roxmltree::Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let ids=doc.descendants().filter_map(|e|e.attribute("data-rv-id")).collect::<Vec<_>>();
    for name in ["opt","secret","concealed"] {
      assert!(!ids.iter().any(|id|id.contains(name)),"{ids:?}");
    }
    for (id,text) in [
      ("source@L3:dot","source moves into concealed."),
      ("dest@L4:dot","concealed moves into dest."),
      ("r@L6:dot","r borrows opt immutably."),
      ("r@L7:dot","r isn’t used after this, so the immutable borrow of opt ends here."),
      ("holder@L10:dot","holder isn’t used after this, so the immutable borrow of secret ends here."),
    ] {
      let mark=doc.descendants().find(|e|e.attribute("data-rv-id").is_some_and(|i|i.starts_with(id))).unwrap();
      let words:serde_json::Value=serde_json::from_str(mark.attribute("data-rv-details").unwrap()).unwrap();
      assert_eq!(words["items"].as_array().unwrap().iter().filter(|w|w["text"]==text).count(),1,"{words}");
    }
  }

  #[test]
  fn a_skip_directive_belongs_to_one_let_and_all_its_bindings_and_captures() {
    for (fixture,absent,present) in [
      ("skipped_var_uncoloured_1313",&["q","n","cond","u","v"][..],&["c","s","p","r1"][..]),
      ("../../core.artifacts/round5/skipped/adjacent",&["second","one₂","v"],&["same","visible","one","one₃","label","other","after","x","z","f"][..]),
      ("../../core.artifacts/round5/skipped/projected",&["data","data.left","data.right","n","out","a","r"][..],&["name","s","view","b","t","one","two"][..]),
    ] {
      let page:serde_json::Value=serde_json::from_slice(&render_with_edition(fixture,"--edition=2024")).unwrap();
      let doc=roxmltree::Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
      let headers=doc.descendants().filter_map(|e|e.attribute("data-rv-id")?.strip_prefix("hdr:")?.split('@').next())
        .collect::<Vec<_>>();
      for name in absent {assert!(!headers.contains(name),"{fixture} {name} {headers:?}");}
      for name in present {assert!(headers.contains(name),"{fixture} {name} {headers:?}");}
    }
  }

  #[test]
  fn a_combining_accent_keeps_the_binding_and_the_original_source_range() {
    let fixture="rare/normalized_identifiers";
    let page:serde_json::Value=serde_json::from_slice(&render_with_edition(fixture,"--edition=2024")).unwrap();
    let code=roxmltree::Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let hashes=code.descendants().filter(|n|n.is_element() && matches!(n.text(),Some("a\u{301}"|"á")))
      .map(|n|n.attribute("data-hash").unwrap()).collect::<Vec<_>>();
    assert_eq!(hashes.len(),3);
    assert!(hashes.iter().all(|&h|h==hashes[0] && h!="0"));
    let header=explanation(fixture,"hdr:á");
    assert_eq!(header["pieces"],serde_json::json!([[[2,8,10]]]));
    let transfer=explanation(fixture,"á@L5:dot");
    assert!(transfer["items"].as_array().unwrap().iter().any(|item|item["text"]=="á moves into drop."));
  }

  #[test]
  fn a_loan_can_end_on_the_binding_that_took_it() {
    let hover = explanation("advanced_deref2", "x@L3:dot:");
    // First the borrow, then the completion of `mut y = & mut x`.
    assert_eq!(hover["pieces"], serde_json::json!([[[3,14,21]], [[3,6,21]]]));
    assert_eq!(hover["items"][0]["text"], "y borrows x mutably.");
    assert_eq!(hover["items"][1]["text"], "The mutable borrow of x ends here.");
  }

  #[test]
  fn checking_the_declared_type_finishes_the_binding_after_its_initializer() {
    // `let _: &[u8] = &y as &[u8];` has a MIR check pointing at the
    // first type. That check ends the loan of y made by the initializer.
    let hover = explanation("inline/converted_argument_no_shortcut_from_a_binding_or_across_a_merge",
                            "y@L11:dot:");
    assert_eq!(hover["items"][0]["text"], "y is borrowed immutably.");
    assert_eq!(hover["items"][1]["text"], "The immutable borrow of y ends here.");
    assert_eq!(hover["pieces"], serde_json::json!([[[11,19,21]], [[11,8,30]]]));
  }

  #[test]
  fn a_skipped_call_and_a_common_end_keep_their_own_pieces() {
    let end = "The immutable borrow of s ends here.";
    let holder = explanation("fx3_followups", "r@L6:dot");
    assert_eq!(holder["pieces"], serde_json::json!([[[6,29,30]],[[6,7,8]],[[6,14,31]]]));
    assert_eq!(holder["items"], serde_json::json!([
      {"text":"println! may borrow r immutably until it returns.","pieces":[1]},
      {"text":end,"pieces":[2,3]}
    ]));
    for id in ["s@L6:dot", "r>s@L6:arrow"] {
      let hover = explanation("fx3_followups", id);
      assert_eq!(hover["pieces"], serde_json::json!([[[6,7,8]],[[6,14,31]]]));
      assert_eq!(hover["items"], serde_json::json!([{"text":end,"pieces":[1,2]}]));
    }
  }

  #[test]
  fn an_incoming_loan_ends_before_a_new_one_on_the_same_loop_statement() {
    let hover = explanation("shapes/cr_o18_loop_later", "b@L9:dot:");
    // At the old restriction's end MIR points inside the test i == 0.
    // On the chosen way the entry belongs to `r = &b;`, before `&b`.
    assert_eq!(hover["pieces"], serde_json::json!([[[9,20,27]], [[9,24,26]]]));
    assert_eq!(hover["items"][0]["pieces"], serde_json::json!([1]));
    assert!(hover["items"][0]["text"].as_str().unwrap().contains("borrow of b"));
    assert_eq!(hover["items"][1]["pieces"], serde_json::json!([2]));
    assert_eq!(hover["items"][1]["text"], "r borrows b immutably.");
  }

  #[test]
  fn identical_end_words_stay_with_their_respective_loans() {
    let hover = explanation("known_bugs/1686_nested_chain", "v@L6:dot:");
    let items = hover["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    for (i, name, piece) in [(0,"first",1), (3,"last",3)] {
      assert_eq!(items[i]["text"], format!("{name} borrows v immutably."));
      assert_eq!(items[i+1]["text"], "The immutable borrow of v ends here.");
      for item in &items[i..=i+1] {
        assert_eq!(item["pieces"], serde_json::json!([piece]));
      }
    }
  }

  #[test]
  fn the_guard_begins_at_the_name_and_the_move_keeps_the_pattern() {
    let tip=explanation("inline/scope_conditions_a_guard_can_leave_the_payload_in_place","s@L3:dot:");
    assert_eq!(tip["pieces"],serde_json::json!([
        [[3,13,14]], [[3,19,31]], [[3,8,15]], [[3,35,42]], [[3,41,42]]
    ]));
    for pos in 0..5 {
      assert_eq!(tip["items"][pos]["pieces"],serde_json::json!([pos+1]));
    }
    let alternative=explanation("../../core.artifacts/round5/guards/controls/introduction","t@L44:dot:");
    assert_eq!(alternative["pieces"][0],serde_json::json!([[44,11,12]]));
    assert_eq!(alternative["pieces"][1],serde_json::json!([[44,20,21]]));
    assert_eq!(alternative["items"][0],serde_json::json!({
        "text":"Until the guard is done, you can only read t or borrow it immutably.",
        "pieces":[1,2]
    }));
  }

  #[test]
  fn the_guard_gives_the_name_a_line_before_the_arm_has_storage() {
    let fixture="../../core.artifacts/round5/guards/controls/guard_block";
    for (id,rule) in [
      ("w@b3_p0@L3-6:line:partial_privilege","Until the guard is done, you can only read w or borrow it immutably."),
      ("x@L14-17:line:partial_privilege","Until the guard is done, x can’t be reassigned or borrowed mutably."),
    ] {
      assert_eq!(explanation(fixture,id)["items"],serde_json::json!([{"text":rule,"pieces":[1]}]));
    }
  }

  #[test]
  fn two_drop_obligations_on_one_place_keep_both_owners() {
    let two = "../../core.artifacts/round5/holders/controls/two";
    let text = |mark| explanation(two,mark)["items"][0]["text"].as_str().unwrap().to_owned();
    let outer="s is borrowed immutably by the temporary H<'_>. You can only read s or borrow it immutably here.";
    assert_eq!(text("s@L4-6:line:"),outer);
    assert_eq!(text("s@L6-8:line:"),
        "s is borrowed immutably by the temporary H<'_> and the temporary H<'_>₂. You can only read s or borrow it immutably here.");
    assert_eq!(text("s@L8-10:line:"),outer);
    assert_eq!(text("s@L8:dot:"),format!("The immutable borrow of s ends here. {outer}"));
    assert_eq!(explanation(two,"s@L6:dot:")["items"][1]["text"],
        "s stays borrowed until the temporary H<'_>₂ is dropped on L8.");
  }

  #[test]
  fn both_iterators_are_kept_in_a_nested_loop() {
    let tip=explanation("../../core.artifacts/round5/holders/controls/groups","v@L65-66:line:");
    assert_eq!(tip["items"][0]["text"],
        "v is borrowed immutably by x, y, the loop on L64 and the loop on L65. Until L68, you can only read v or borrow it immutably.");
  }

  #[test]
  fn a_borrow_in_an_argument_can_end_before_the_call() {
    let hover = explanation("inline/temporary_intervals_later_argument_can_skip_the_call",
                            "the_temporary_String₂@L4:dot:");
    let first = explanation("inline/temporary_intervals_later_argument_can_skip_the_call",
                            "the_temporary_String@L3:dot:");
    assert_eq!(first["items"][1]["text"], "send borrows the temporary String immutably until it returns.");
    let items = hover["items"].as_array().unwrap();
    assert_eq!(items[1]["text"], "send borrows the temporary String₂ immutably.");
    assert_eq!(items[1]["pieces"], serde_json::json!([2]));
    // `&String::new()` is evaluated before the other argument can return.
    assert_eq!(hover["pieces"][1], serde_json::json!([[4,9,23]]));
    assert_eq!(items[2]["text"], "The immutable borrow of the temporary String₂ ends here.");
    assert_eq!(hover["pieces"][2], serde_json::json!([[4,35,41]]));
  }

  #[test]
  fn a_reservation_precedes_its_operands_and_ends_after_them() {
    // v.push(v.len())
    let tip = explanation("rv3_facts_constructs", "v@L22:dot:");
    let items = tip["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["text"], "push borrows v mutably. Until its arguments are done, v can still be read.");
    assert_eq!(items[1]["text"], "len borrows v immutably until it returns.");
    assert_eq!(items[2]["text"], "The mutable borrow of v ends here.");
    let sign = explanation("rv3_facts_constructs", "v@L22:call:");
    assert_eq!(sign["items"][0]["text"], "push");
    assert_eq!(sign["items"][1]["text"], "len");
  }

  #[test]
  fn format_arguments_borrow_in_evaluation_order_and_signs_stay_in_token_order() {
    // The format argument t is already borrowed during first_len(&t).
    // Inserting t.clear() in the latter argument gives E0502.
    let tip = explanation("if_exit_borrow_end", "t@L37:dot:");
    assert_eq!(tip["items"][0]["text"], "println! borrows t immutably until it returns.");
    assert_eq!(tip["items"][1]["text"], "first_len borrows t immutably until it returns.");
    // rustc borrows the first t at bytes 920..921, distinct from the
    // later &t in first_len. The macro span 890..937 contains both.
    assert_eq!(tip["pieces"], serde_json::json!([[[37,34,35]], [[37,37,50]]]));
    let sign = explanation("if_exit_borrow_end", "t@L37:call:");
    assert_eq!(sign["items"][0]["text"], "println!");
    assert_eq!(sign["items"][1]["text"], "first_len");
    assert_eq!(sign["pieces"], serde_json::json!([[[37,4,12]], [[37,37,46]]]));
  }

  const ORDER_CASES: &str = "../../core.artifacts/round5/order/controls/order";
  const CALL_CASES: &str = "../../core.artifacts/round5/order/more/calls";

  fn actions(file: &str, start: &str) -> Vec<String> {
    explanation(file, start)["items"].as_array().unwrap().iter()
      .map(|s|s["text"].as_str().unwrap().to_owned()).collect()
  }

  #[test]
  fn test_then_take_and_compute_then_replace() {
    let steps = actions(ORDER_CASES, "o@b3_p0@L2:dot:");
    // Only the failing branch leaves here. A successful binding
    // always moves the payload. Both paths read the discriminant.
    assert_eq!(steps, ["o is read.", "The value inside Some moves into s.", "o may go out of scope here."]);
    let steps = actions(ORDER_CASES, "s@b4_p1@L6:dot:");
    assert_eq!(steps, [
      "clone borrows s immutably until it returns.",
      "The String that s owned is dropped here.",
      "clone moves a String into s."
    ]);
    let steps = actions(CALL_CASES, "v@L10:dot:");
    assert_eq!(steps[0], "String::new moves a String into v.");
    assert_eq!(steps[1], "v moves into drop.");
    assert!(steps[2].starts_with("v goes out of scope."));
    let steps = actions(CALL_CASES, "the_temporary_[String;_2]@L17:dot:");
    assert_eq!(steps.len(), 2);
    assert!(steps[0].contains("is assigned"));
    assert!(steps[1].starts_with("k borrows "));
  }

  #[test]
  fn two_successive_values_keep_both_moves_and_both_drops() {
    let t = explanation(ORDER_CASES, "t@L11:dot:");
    assert_eq!(t["pieces"], serde_json::json!([[[11,4,11]],[[11,17,30]],[[11,32,39]]]));
    assert_eq!(t["items"], serde_json::json!([
      {"text":"t moves into drop.","pieces":[1]},
      {"text":"String::new moves a String into t.","pieces":[2]},
      {"text":"t moves into drop.","pieces":[3]}
    ]));
    let t = explanation(ORDER_CASES,"s@b7_p3@L15:dot:");
    assert_eq!(t["pieces"],serde_json::json!([[[15,11,12]],[[15,20,39]],[[15,41,42]]]));
    for (i, item) in t["items"].as_array().unwrap().iter().enumerate() {
      assert_eq!(item["pieces"],serde_json::json!([i+1]));
    }
    let steps = actions(ORDER_CASES,"s@b7_p3@L15:dot:");
    assert_eq!(steps, [
      "s moves into accept.", "String::from moves a String into s.", "s moves into accept."
    ]);
    let steps = actions("edition2024/assignment_replacements_p4", "pair.right@L66:dot:");
    assert_eq!(steps, [
      "The Trace that pair.right owned is dropped here.", "one moves into pair.right.",
      "The Trace that pair.right owned is dropped here.", "three moves into pair.right."
    ]);
    // Branches can share a sentence because neither can follow the other.
    let t = explanation(ORDER_CASES, "s@b9_p5@L24:dot:");
    assert_eq!(t["items"],serde_json::json!([{"text":"s moves into drop.","pieces":[1,2]}]));
  }

  #[test]
  fn a_receipt_has_all_the_alternatives_but_only_the_common_result_is_certain() {
    let f="../../core.artifacts/round5/handoff/controls/choose";
    assert_eq!(actions(f,"r@b3_p0@L2:dot:"),["r may borrow a immutably.", "r may borrow b immutably."]);
    let via=explanation(f,"z@L6:dot:");
    assert_eq!(via["pieces"],serde_json::json!([[[6,32,33]],[[6,49,50]]]));
    assert_eq!(via["items"],serde_json::json!([
      {"text":"z may reborrow what x points to mutably.","pieces":[1]},
      {"text":"z may reborrow what y points to mutably.","pieces":[2]}
    ]));
    assert_eq!(actions(f,"s@L10:dot:"),["d may move into s.","e may move into s."]);
    assert_eq!(actions(f,"t@L14:dot:"),["t borrows f immutably."]);
    assert_eq!(actions(f,"w@L27:dot:"),["a may move into w.","b may move into w.","c may move into w."]);
    assert_eq!(actions(f,"m@L23:dot:"),[
      "The String that m owned is dropped here.", "n moves into m.",
      "The String that m owned is dropped here.", "p moves into m."
    ]);
    // Both graph endpoints land on the same dot. Follow the
    // written order of the two introductions, with each own piece.
    let t=explanation("rv3_issues/1768_or_pattern_ref_nested_return","a8@L3:dot:");
    assert_eq!(t["pieces"],serde_json::json!([[[3,9,15]],[[3,32,38]]]));
    assert_eq!(t["items"],serde_json::json!([
      {"text":"a8 may borrow t8.0 immutably.", "pieces":[1]},
      {"text":"a8 may borrow t8.1 immutably.", "pieces":[2]}
    ]));
  }

  #[test]
  fn column_pieces_follow_the_field_selection_at_the_anchor() {
    let f="../../core.artifacts/round5/static-fields/controls/access";
    for id in ["hdr:TABLE@b7_p1.count","TABLE@b7_p1.count@L3-7:line:"] {
      assert_eq!(explanation(f,id)["pieces"],serde_json::json!([[[4,10,21]]]),"{id}");
    }

    let f="../../core.artifacts/round5/fields/controls/columns";
    for (id,row,start,end) in [
      ("hdr:ROOT@b11_p1",6,4,8),
      ("hdr:ROOT@b11_p1.left.a",6,4,15),
      ("hdr:ROOT@b11_p1.right.b",6,22,34),
      ("hdr:ROOT@b12_p2.left",9,11,20),
      ("hdr:ROOT@b12_p2.left.b",10,14,25),
      ("ROOT@b12_p2.left.b@L8-10:line:",10,14,25),
      ("hdr:p.left",12,5,6),
      ("hdr:p.left.b",12,5,6),
      ("hdr:T@b15_p1.0",14,20,23),
      ("hdr:T@b15_p1.1",14,30,33),
    ] {
      assert_eq!(explanation(f,id)["pieces"],serde_json::json!([[[row,start,end]]]),"{id}");
    }
  }

  #[test]
  fn a_copy_call_result_and_its_container_have_separate_receipts() {
    let f="../../core.artifacts/round5/components/controls/component";
    let tuple="len copies a usize into the new tuple.";
    for (id,row,start,end,words) in [
      ("len>p@L2:arrow:copy",2,13,20,tuple),
      ("p@L2:dot:",2,12,24,"p is assigned a tuple."),
      ("len>caller@L6:arrow:copy",6,5,12,tuple),
      ("len>caller@L9:arrow:copy",9,9,16,"len copies a usize into the new Option."),
      ("return>caller@L9:arrow:return",9,4,17,"An Option is returned to the caller."),
      ("len>n@L22:arrow:copy",22,10,17,"n is assigned a usize."),
      ("len>caller@L25:arrow:copy",25,37,44,tuple),
      ("len>caller@L25:arrow:copy#2",25,46,53,tuple),
      ("to_owned>caller@L35:arrow:move",35,5,17,"to_owned moves a String into the new tuple."),
      ("trim>caller@L35:arrow:copy",35,18,26,"trim copies a &str into the new tuple."),
    ] {
      let tip=explanation(f,id);
      assert_eq!(tip["pieces"],serde_json::json!([[[row,start,end]]]),"{id}");
      assert_eq!(tip["items"],serde_json::json!([{"text":words,"pieces":[1]}]),"{id}");
    }
  }

  #[test]
  fn an_end_at_a_replacement_still_names_the_previous_target() {
    let f="rv3_issues/1625_repoint_with_live_reborrow";
    let ended="The mutable borrow of what r pointed to ends here.";
    let dot=explanation(f,"r@L6:dot:");
    assert_eq!(dot["pieces"],serde_json::json!([[[6,8,14]],[[6,4,14]]]));
    assert_eq!(dot["items"],serde_json::json!([
      {"text":"r borrows y mutably.","pieces":[1]},
      {"text":ended,"pieces":[2]}
    ]));
    assert_eq!(actions(f,"a@L6:dot:"),[ended]);
    assert_eq!(actions(f,"a>r@L6:arrow:"),[ended]);
    let f="../../core.artifacts/round5/referent/controls/targets";
    assert_eq!(actions(f,"p@b5_p2>r@b5_p2@L18:arrow:"),["The immutable borrow of what r pointed to ends here."]);
    // The old loan already ended at p.clear() before the assignment,
    // even though the two statements occupy the same line.
    let current="p isn’t used after this, so the mutable borrow of what r points to ends here.";
    assert_eq!(actions(f,"p@b8_p5>r@b8_p5@L37:arrow:"),[current]);
    assert_eq!(actions(f,"p@b6_p3>r@b6_p3@L25:arrow:"),[current]);
    let f="../../core.artifacts/round5/referent/controls/written";
    assert_eq!(actions(f,"p@b6_p0>h.target@L5:arrow:"),["The mutable borrow of what h.target pointed to ends here."]);
    assert_eq!(actions(f,"p@b7_p1>pair@b7_p0.0@L11:arrow:"),["The mutable borrow of what pair.0 pointed to ends here."]);
  }

  #[test]
  fn a_reference_slot_and_its_referent_are_distinct_at_both_ends_of_an_arrow() {
    let f="../../core.artifacts/round5/addresses/controls/direct";
    for (from,to,line,words) in [
      ("y@b3_p0","h@b3_p0",2,"h borrows y immutably."),
      ("y@b5_p1","h@b5_p1",8,"h reborrows what y points to immutably."),
      ("y@b7_p2","h@b7_p2",13,"h reborrows what y points to immutably."),
      ("y@b9_p3.0","h@b9_p3",18,"h reborrows what y.0 points to immutably."),
      ("y@b11_p4","h@b11_p4",23,"h reborrows what an element of y points to immutably."),
      ("x@b14_p0","h@b14_p5",28,"h reborrows what x points to mutably."),
    ] {
      let arrow=explanation(f,&format!("{from}>{to}@L{line}:arrow:"));
      let dot=explanation(f,&format!("{to}@L{line}:dot:"));
      assert_eq!(arrow["pieces"],dot["pieces"]);
      assert_eq!(arrow["items"],serde_json::json!([{"text":words,"pieces":[1]}]));
      assert_eq!(arrow["items"],dot["items"]);
    }
    assert_eq!(actions(f,"h@b15_p6@L33:dot:"),[
       "h may reborrow what x points to immutably.", "h may reborrow what y points to immutably."
    ]);
    assert_eq!(actions(f,"z@b19_p5>caller@L40:arrow:"),["The caller reborrows what z points to immutably."]);
    assert_eq!(actions("rare/written_adjustments","text@L8:dot:"),[
       "text borrows the temporary String immutably."
    ]);
  }

  #[test]
  fn a_shared_reborrow_carries_the_restriction_without_giving_its_holder_write_access() {
    let file="../../core.artifacts/round5/handoff/controls/adjust";
    let both="s is borrowed mutably. r reborrows s immutably.";
    let arrow=explanation(file,"s>r@L2:arrow:");
    assert_eq!(arrow["pieces"],serde_json::json!([[[2,21,27]]]));
    assert_eq!(arrow["items"],serde_json::json!([{"text":both,"pieces":[1]}]));
    assert_eq!(actions(file,"s@L2:dot:"),[both]);
    assert_eq!(actions(file,"r@L2:dot:"),["r reborrows s immutably."]);
    assert_eq!(actions(file,"s@L2-3:line:"),[
      "The mutable borrow of s is kept alive by r. Until L3, you can’t use s."
    ]);
    assert_eq!(actions(file,"e@L15:dot:"),[
      "e is borrowed mutably. read reborrows e immutably until it returns."
    ]);
  }

  #[test]
  fn both_ends_of_an_exchange_keep_their_own_operation_on_a_reference() {
    let f="../../core.artifacts/round5/handoff/controls/reference";
    let t=explanation(f,"x@L2:dot:");
    assert_eq!(t["pieces"],serde_json::json!([[[2,17,18]],[[2,14,15]]]));
    assert_eq!(t["items"],serde_json::json!([
      {"pieces":[1],"text":"The old value of x moves into y."},
      {"pieces":[2],"text":"x reborrows what the old value of y points to mutably."}
    ]));
    assert_eq!(actions(f,"u@L6:dot:"),[
      "The old value of u is copied into v.",
      "u reborrows what the old value of v points to immutably."
    ]);
  }

  #[test]
  fn a_refill_names_the_value_that_left_and_keeps_the_two_transfer_instants() {
    let f="tuple_destructure_assign";
    let x=explanation(f,"x@L14:dot:");
    assert_eq!(x["pieces"],serde_json::json!([[[14,17,18]],[[14,14,15]]]));
    assert_eq!(x["items"],serde_json::json!([
      {"pieces":[1],"text":"The old value of x is copied into y."},
      {"pieces":[2],"text":"The old value of y is copied into x."}
    ]));
    let b=explanation(f,"b@L17:dot:");
    assert_eq!(b["pieces"],serde_json::json!([[[17,14,15]],[[17,17,18]]]));
    assert_eq!(b["items"],serde_json::json!([
      {"pieces":[1],"text":"The old value of b moves into a."},
      {"pieces":[2],"text":"The old value of a moves into b."}
    ]));
    assert_eq!(actions(f,"a>b@L17:arrow:"),["The old value of a moves into b."]);
  }

  #[test]
  fn a_receiver_precedes_its_argument_and_the_assignment_input_precedes_its_index() {
    let t = explanation(ORDER_CASES, "v@L42:dot:");
    assert_eq!(t["items"][0]["text"], "push borrows v mutably.");
    assert_eq!(t["items"][1]["heading"], "When ? returns early");
    assert_eq!(t["items"][2]["heading"], "When ? succeeds");
    let file = "../../core.artifacts/round5/order/controls/assign";
    let t = explanation(file, "s@b3_p0@L2:dot:");
    assert_eq!(t["pieces"],serde_json::json!([[[2,38,39]],[[2,16,29]]]));
    assert_eq!(t["items"][0]["text"],"The old value of s moves into names[{ s = String::new(); 0 }].");
    assert_eq!(t["items"][1]["text"],"String::new moves a String into s.");
    let names = actions(file, "names@b3_p0@L2:dot:");
    assert_eq!(names[2], t["items"][0]["text"].as_str().unwrap());
    assert!(names[1].contains("dropped here"));
    assert!(names[3].contains("ends here"));
  }

  #[test]
  fn formatting_an_argument_borrows_it_when_written() {
    let earlier = actions(CALL_CASES, "s@b3_p0@L2:dot:");
    let later = actions(CALL_CASES, "s@b4_p1@L6:dot:");
    assert_eq!(earlier, [
      "println! borrows s immutably until it returns.", "len borrows s immutably until it returns."
    ]);
    assert_eq!(later,earlier.into_iter().rev().collect::<Vec<_>>());
  }

  #[test]
  fn an_argument_points_to_the_use_even_inside_a_larger_expression() {
    let file = "../../core.artifacts/round5/arguments/operands";
    for (mark, expected) in [
      ("s@b7_p1@L10:dot:", serde_json::json!([[[10,22,23]],[[10,25,32]]])),
      ("s@b7_p1@L11:dot:", serde_json::json!([[[11,22,29]],[[11,31,32]]])),
      ("s@b7_p1@L12:dot:", serde_json::json!([[[12,22,23]],[[12,25,26]]])),
      ("v@b8_p0@L15:dot:", serde_json::json!([[[15,19,32]],[[15,34,35]],[[15,36,37]]])),
      ("v@b9_p1@L18:dot:", serde_json::json!([[[18,4,5]],[[18,11,18]],[[18,6,19]]])),
      ("s@b15_p3@L31:dot:", serde_json::json!([[[31,9,10]]])),
    ] {
      assert_eq!(explanation(file, mark)["pieces"], expected, "{mark}");
    }
  }

  #[test]
  fn repeated_uses_retain_the_pieces_on_every_way() {
    let tuple = explanation("../../core.artifacts/round5/order/controls/assign", "x@L9:dot:");
    assert_eq!(tuple["items"], serde_json::json!([
      {"text":"x is copied into the new tuple.","pieces":[1,2,3,4]}
    ]));
    let call = "../../core.artifacts/round5/arguments/operands";
    for (mark, text) in [
      ("index@L7:dot:", "index is copied into show."),
      ("s@b14_p2@L28:dot:", "two borrows s immutably until it returns."),
    ] {
      let tip=explanation(call,mark);
      assert_eq!(tip["items"],serde_json::json!([{"text":text,"pieces":[1,2]}]));
    }
  }

  #[test]
  fn the_continuing_restriction_follows_all_its_releases() {
    let tip = explanation("repoint_review", "s@b23_p2@L109:dot:");
    let items = tip["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items[1]["text"], "The immutable borrow of s ends here.");
    assert_eq!(items[1]["pieces"], serde_json::json!([2]));
    assert_eq!(items[2]["text"], "r borrows s immutably.");
    assert_eq!(items[3]["pieces"], serde_json::json!([4]));
    assert!(items[3]["text"].as_str().unwrap().starts_with(
        "r isn’t used after this, so the immutable borrow of s ends here. s is borrowed immutably by held."));
    let both = actions("ctor_literals_768", "s@L41:dot:");
    assert_eq!(both.len(), 2);
    assert!(!both[0].contains("by d and p"));
    assert!(both[1].contains("by d and p"));
  }

  #[test]
  fn a_common_heading_does_not_pull_a_later_exit_before_a_use() {
    let tip = explanation("aggregate_iterator_controls_agg7", "k@L13:dot:");
    assert_eq!(tip["pieces"], serde_json::json!([[[13,9,10]], [[13,23,46]], [[13,48,49]]]));
    let items = tip["items"].as_array().unwrap();
    assert_eq!(items[0]["heading"], "On each pass");
    assert_eq!(items[0]["text"], "k is assigned an i32.");
    assert_eq!(items[1]["text"], "k is copied into std::hint::black_box.");
    assert_eq!(items[2]["heading"], "On each pass");
    assert_eq!(items[2]["text"], "k goes out of scope.");
    for (i, item) in items.iter().enumerate() {
      assert_eq!(item["pieces"], serde_json::json!([i+1]));
    }
  }

  #[test]
  fn closure_frames_name_only_the_body_inside_each_border() {
    for (fixture, expected) in [
      ("learner/threads_scope_sum_chunks", 4),
      ("rare/adjacent_captures", 9),
    ] {
      let page: serde_json::Value =
        serde_json::from_slice(&render_in_process(fixture)).unwrap();
      let doc = roxmltree::Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
      let mut borders = std::collections::BTreeSet::new();
      let mut bodies = std::collections::BTreeSet::new();
      for frame in doc.descendants().filter(|e| e.attribute("data-rv-kind") == Some("closure_frame")) {
        let body = frame.attribute("data-rv-body").unwrap();
        assert!(body.parse::<u32>().is_ok() && bodies.insert(body));
        let mut boxes = frame.children().filter(|c| c.has_tag_name("rect"));
        let shape = |n: roxmltree::Node<'_, '_>| {
          ["x","y","width","height"].map(|key| n.attribute(key).unwrap().parse::<i32>().unwrap())
        };
        let border = shape(boxes.next().unwrap());
        assert!(borders.insert(border), "shared closure border at {border:?}");
        let hit = boxes.next().unwrap();
        assert_eq!(hit.attribute("pointer-events"), Some("stroke"));
        assert_eq!(border, shape(hit));
        let d: serde_json::Value =
          serde_json::from_str(frame.attribute("data-rv-details").unwrap()).unwrap();
        let facts = d["items"].as_array().unwrap();
        let title = facts[0]["text"].as_str().unwrap();
        assert!(title.starts_with("The body of the closure"));
        for capture in &facts[1..] {
          assert!(capture["text"].as_str().unwrap().contains(" captures "));
        }
        match title {
          "The body of the closure passed to spawn." => {
            assert_eq!(facts.len(), 3);
            assert_eq!(facts[1]["text"], "The closure captures part by value, so part is copied into the closure.");
            assert_eq!(facts[2]["text"], "The closure captures discount by value, so discount is copied into the closure.");
          }
          "The body of the closure passed to map." if facts.len() > 1 => {
            assert_eq!(facts.len(), 2);
            assert_eq!(facts[1]["text"], "The closure captures discount by immutable reference.");
          }
          _ => {}
        }
      }
      assert_eq!(bodies.len(), expected);
      assert_eq!(borders.len(), expected);
    }
  }

  /// Render `tests/<fixture>.rs` in-process through `plugin::render_crate`
  /// and return the serialized JSON bytes (identical to stdout output).
  fn render_in_process(fixture: &str) -> Vec<u8> {
    render_with_edition(fixture, "--edition=2021")
  }

  fn render_with_edition(fixture: &str, edition: &str) -> Vec<u8> {
    struct Run(Option<Result<Vec<u8>, String>>);
    impl rustc_driver::Callbacks for Run {
      fn config(&mut self, cfg: &mut rustc_interface::Config) {
        cfg.override_queries = Some(session::install::<false>);
      }
      fn after_analysis<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
      ) -> rustc_driver::Compilation {
        let _session = session::SessionGuard;
        let args = RVPluginArgs::parse_from(["rv-plugin"]);
        let mut rendered = None;
        let res = catch_plugin_panic(|| {
          let (_, rv) = plugin::render_crate(tcx, &args).expect("render_crate returned None");
          rendered = Some(serde_json::to_vec(&rv).expect("serialize Rustviz"));
        });
        self.0 = Some(res.map(|()| rendered.expect("rendered bytes")));
        rustc_driver::Compilation::Stop
      }
    }
    let sysroot = std::process::Command::new("rustc")
      .args(["--print", "sysroot"])
      .output()
      .expect("rustc --print sysroot");
    let path = format!("{}/tests/{fixture}.rs", env!("CARGO_MANIFEST_DIR"));
    let args = [
      "rustc",
      &path,
      "--crate-type=lib",
      "--sysroot",
      std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
      edition,
      "-Awarnings",
      "-Zidentify-regions",
      "-Zmir-opt-level=0",
      "-Zmaximal-hir-to-mir-coverage",
    ]
    .map(str::to_owned);
    // The driver's private dump directory (`RVPlugin::run`).
    let mut args = args.to_vec();
    let dump = tempfile::tempdir().expect("dump directory");
    if std::env::var_os("RV3_STR7_NO_DUMP").is_none() {
      args.extend(["-Zdump-mir=nll".into(), "-Zdump-mir-graphviz=no".into(),
                   format!("-Zdump-mir-dir={}", dump.path().display())]);
    }
    let mut run = Run(None);
    rustc_driver::run_compiler(&args, &mut run);
    run.0.expect("after_analysis ran").expect("render succeeded")
  }

  /// Spawn a fresh child process running `render_one_crate_subprocess` for
  /// `fixture` with optional extra env vars, returning its exact output bytes.
  fn render_in_separate_process(fixture: &str, extra_env: &[(&str, &str)]) -> Vec<u8> {
    render_and_log(fixture, extra_env).0
  }



  /// `render_in_separate_process`, with what the child wrote to stderr.
  fn render_and_log(fixture: &str, extra_env: &[(&str, &str)]) -> (Vec<u8>, String) {
    let exe = std::env::current_exe().expect("current test binary");
    let out_path: PathBuf = std::env::temp_dir().join(format!(
      "rv3-str7-{}-{}-{}.json",
      fixture.replace('/', "-"),
      std::process::id(),
      extra_env.len(),
    ));
    let _ = std::fs::remove_file(&out_path);
    let mut cmd = std::process::Command::new(exe);
    cmd.args([
      "--exact",
      "render_ctx_tests::render_one_crate_subprocess",
      "--ignored",
      "--nocapture",
    ]);
    cmd.env("RV3_STR7_FIXTURE", fixture);
    cmd.env("RV3_STR7_OUT", &out_path);
    for &(k, v) in extra_env {
      cmd.env(k, v);
    }
    let child = cmd.output().expect("spawn child test process");
    let log = String::from_utf8_lossy(&child.stderr).into_owned();
    assert!(child.status.success(), "child process failed for {fixture}: {}\n{log}", child.status);
    let bytes = std::fs::read(&out_path).expect("read child output");
    let _ = std::fs::remove_file(&out_path);
    (bytes, log)
  }

  #[test]
  #[ignore = "helper invoked in a fresh child process by multi_crate_in_process_renders_match_separate_processes"]
  fn render_one_crate_subprocess() {
    let fixture = std::env::var("RV3_STR7_FIXTURE").expect("RV3_STR7_FIXTURE");
    if let Ok(panel) = std::env::var("RV3_STR7_FAIL") {
      let phase = match panel.as_str() {
        "code" => "code",
        "mark" => "mark",
        "formatting" => "formatting",
        "related" => "related",
        "structure" => "structure",
        _ => "timeline",
      };
      *FAIL_BODY.lock().unwrap() = Some((phase, "main".to_owned()));
    }
    let out_path = std::env::var("RV3_STR7_OUT").expect("RV3_STR7_OUT");
    let bytes = render_in_process(&fixture);
    std::fs::write(&out_path, bytes).expect("write child output");
  }

  #[test]
  #[ignore = "helper invoked in a fresh child process with RV3_FACTS=1"]
  fn render_pair_with_facts_subprocess() {
    let a_sep = render_in_separate_process(CRATE_A, &[("RV3_FACTS", "1")]);
    let b_sep = render_in_separate_process(CRATE_B, &[("RV3_FACTS", "1")]);

    let a_ab = render_in_process(CRATE_A);
    let b_ab = render_in_process(CRATE_B);
    let b_ba = render_in_process(CRATE_B);
    let a_ba = render_in_process(CRATE_A);

    assert_eq!(a_ab, a_sep, "A (A->B) with RV3_FACTS=1 must match separate process");
    assert_eq!(b_ab, b_sep, "B (A->B) with RV3_FACTS=1 must match separate process");
    assert_eq!(a_ba, a_sep, "A (B->A) with RV3_FACTS=1 must match separate process");
    assert_eq!(b_ba, b_sep, "B (B->A) with RV3_FACTS=1 must match separate process");
    assert!(String::from_utf8_lossy(&a_sep).contains("\"identity\""), "the facts must be present");
    assert!(String::from_utf8_lossy(&b_sep).contains("\"identity\""), "the facts must be present");
  }

  /// S7 (CR70, CR10): rendering two different crates in one process, in both
  /// orders (`A -> B` and `B -> A`), produces byte-identical output to
  /// rendering each crate in its own process — both for normal SVG output and
  /// with `RV3_FACTS=1`.
  #[test]
  fn multi_crate_in_process_renders_match_separate_processes() {
    let a_sep = render_in_separate_process(CRATE_A, &[]);
    let b_sep = render_in_separate_process(CRATE_B, &[]);
    assert_ne!(a_sep, b_sep, "the two fixtures must render differently");
    assert!(String::from_utf8_lossy(&a_sep).contains("<svg"), "A must contain SVG");
    assert!(String::from_utf8_lossy(&b_sep).contains("<svg"), "B must contain SVG");

    // Order 1: A then B in this process.
    let a_ab = render_in_process(CRATE_A);
    let b_ab = render_in_process(CRATE_B);
    assert_eq!(a_ab, a_sep, "crate A in (A, B) order differed from separate process");
    assert_eq!(b_ab, b_sep, "crate B in (A, B) order differed from separate process");

    // Order 2: B then A in this process.
    let b_ba = render_in_process(CRATE_B);
    let a_ba = render_in_process(CRATE_A);
    assert_eq!(b_ba, b_sep, "crate B in (B, A) order differed from separate process");
    assert_eq!(a_ba, a_sep, "crate A in (B, A) order differed from separate process");

    // Also verify with RV3_FACTS=1 (in a child process so env
    // vars do not affect sibling unit tests).
    let exe = std::env::current_exe().expect("current test binary");
    let status = std::process::Command::new(exe)
      .args([
        "--exact",
        "render_ctx_tests::render_pair_with_facts_subprocess",
        "--ignored",
        "--nocapture",
      ])
      .env("RV3_FACTS", "1")
      .status()
      .expect("spawn child test process");
    assert!(status.success(), "multi-crate check failed: {status}");
  }

  /// Exercises `RenderCtx` and `session::SessionGuard` on the exact same OS
  /// thread (since `rustc_driver::run_compiler` spawns a fresh worker thread
  /// per compilation): two back-to-back `render_crate` calls on the same
  /// thread produce byte-identical output, and `SessionGuard` empties the
  /// compiler-session bridge on both normal return and unwind.
  #[test]
  fn same_thread_render_and_session_guard_cleanup() {
    struct Run(Option<Result<(), String>>);
    impl rustc_driver::Callbacks for Run {
      fn config(&mut self, cfg: &mut rustc_interface::Config) {
        cfg.override_queries = Some(session::install::<false>);
      }
      fn after_analysis<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
      ) -> rustc_driver::Compilation {
        let tid = std::thread::current().id();
        let res = catch_plugin_panic(|| {
          let (first, second, counts_during) = {
            let _session = session::SessionGuard;
            let args = RVPluginArgs::parse_from(["rv-plugin"]);
            let (_, rv1) = plugin::render_crate(tcx, &args).expect("first render_crate");
            let counts = session::session_counts();
            // An issued loan in this fixture survives into its use.
            // Removing all issuances must produce different relations,
            // even under the same body id. Only V2 needs a second read.
            let mut checked = false;
            for id in crate::checker::inventory::owners(tcx) {
              let bwf = session::facts(tcx, id);
              let Some(input) = bwf.input_facts.as_deref() else { continue };
              if input.loan_issued_at.is_empty() { continue; }
              let full = session::full_polonius(id.to_def_id(), input);
              let Some(loan) = input.loan_issued_at.iter().map(|&(_, k, _)| k)
                .find(|k| full.loan_live_at.values().any(|live| live.contains(k))) else { continue };
              let mut changed = input.clone();
              changed.loan_issued_at.clear();
              let without = session::full_polonius(id.to_def_id(), &changed);
              assert!(!without.loan_live_at.values().any(|live| live.contains(&loan)));
              let again = session::full_polonius(id.to_def_id(), input);
              assert!(std::rc::Rc::ptr_eq(&full, &again));
              checked = true;
              break;
            }
            assert!(checked, "test needs a loan live on at least one point");
            assert_eq!(std::thread::current().id(), tid);
            let (_, rv2) = plugin::render_crate(tcx, &args).expect("second render_crate");
            assert_eq!(std::thread::current().id(), tid);
            (
              serde_json::to_vec(&rv1).expect("serialize first"),
              serde_json::to_vec(&rv2).expect("serialize second"),
              counts,
            )
          };
          assert_eq!(first, second, "repeated same-thread render_crate must be byte-identical");
          assert!(counts_during.0 > 0, "borrowck_facts bridge must be populated during analysis");
          assert!(counts_during.1 > 0, "unreachable_built bridge must be populated during analysis");
          assert_eq!(
            session::session_counts(),
            (0, 0),
            "SessionGuard must clear SESSION on drop"
          );
          // Also verify cleanup on unwind on the same thread.
          let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _session = session::SessionGuard;
            session::record_unreachable_built(
              rustc_hir::def_id::CRATE_DEF_ID,
              vec![rustc_span::DUMMY_SP],
            );
            assert_eq!(session::session_counts(), (0, 1));
            panic!("synthetic unwind");
          }));
          assert!(unwound.is_err());
          assert_eq!(
            session::session_counts(),
            (0, 0),
            "SessionGuard must clear SESSION on unwind"
          );
        });
        self.0 = Some(res);
        rustc_driver::Compilation::Stop
      }
    }
    let sysroot = std::process::Command::new("rustc")
      .args(["--print", "sysroot"])
      .output()
      .expect("rustc --print sysroot");
    let path = format!("{}/tests/{CRATE_A}.rs", env!("CARGO_MANIFEST_DIR"));
    let args = [
      "rustc",
      &path,
      "--crate-type=lib",
      "--sysroot",
      std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
      "--edition=2021",
      "-Awarnings",
      "-Zidentify-regions",
      "-Zmir-opt-level=0",
      "-Zmaximal-hir-to-mir-coverage",
    ]
    .map(str::to_owned);
    let mut run = Run(None);
    rustc_driver::run_compiler(&args, &mut run);
    run.0.expect("after_analysis ran").expect("same-thread check succeeded");
  }
}

#[cfg(test)]
#[path = "../checks/boundaries.rs"]
mod code_boundaries;
